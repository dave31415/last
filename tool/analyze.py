#!/usr/bin/env python3
"""Graph analysis of an existing Python codebase, to plan a rewrite as a tree of components.

    python3 tool/analyze.py <src-dir> <graph.json> [--json out.json]

<graph.json> is the import graph written by viewer/extract_py.py.

It reports:
  1. Data access: which module reads and writes which database table, found from the SQL text
     in the source. Two modules that touch the same table are coupled through the database even
     when neither imports the other.
  2. Kinds of module: pure (no effects or state anywhere beneath it, so it can become shared
     definitions and stop being a connection), or not.
  3. Tree skeleton: the block-cut tree of the dependency graph. A "lump" is a set of modules in
     which every one is on a loop with the others; everything outside the lumps is already a tree.
"""
import ast
import json
import re
import sys
from collections import defaultdict
from pathlib import Path

SQL_VERB = re.compile(r"\b(SELECT|INSERT|UPDATE|DELETE|CREATE\s+(?:VIRTUAL\s+)?TABLE|REPLACE\s+INTO)\b")
CREATE = re.compile(r"CREATE\s+(?:VIRTUAL\s+)?TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?([A-Za-z_][A-Za-z0-9_]*)", re.I)
WRITE = re.compile(r"\b(?:INSERT\s+(?:OR\s+\w+\s+)?INTO|REPLACE\s+INTO|UPDATE(?:\s+OR\s+\w+)?|DELETE\s+FROM)\s+([A-Za-z_][A-Za-z0-9_]*)", re.I)
READ = re.compile(r"\b(?:FROM|JOIN)\s+([A-Za-z_][A-Za-z0-9_]*)", re.I)


def module_id(src: Path, f: Path) -> str:
    return ".".join(f.relative_to(src).with_suffix("").parts)


def sql_strings(tree: ast.AST):
    """Every string in the file that looks like SQL, with f-string pieces joined. Docstrings are skipped."""
    doc = set()
    for node in ast.walk(tree):
        if isinstance(node, (ast.Module, ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)) and node.body:
            first = node.body[0]
            if isinstance(first, ast.Expr) and isinstance(first.value, ast.Constant) and isinstance(first.value.value, str):
                doc.add(id(first.value))
    inside_joined = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.JoinedStr):
            for v in node.values:
                inside_joined.add(id(v))
            text = "".join(v.value if isinstance(v, ast.Constant) and isinstance(v.value, str) else " ? " for v in node.values)
            if SQL_VERB.search(text):
                yield text
    for node in ast.walk(tree):
        if isinstance(node, ast.Constant) and isinstance(node.value, str) and id(node) not in doc and id(node) not in inside_joined:
            if SQL_VERB.search(node.value):
                yield node.value


def data_access(src: Path):
    texts = {}
    for f in sorted(src.rglob("*.py")):
        try:
            texts[module_id(src, f)] = list(sql_strings(ast.parse(f.read_text())))
        except SyntaxError:
            continue
    defined = defaultdict(set)
    for mod, strings in texts.items():
        for s in strings:
            for t in CREATE.findall(s):
                defined[t.lower()].add(mod)
    for f in sorted(src.rglob("*.sql")):          # schema files: the table belongs to that database file
        for t in CREATE.findall(f.read_text()):
            defined[t.lower()].add("schema " + f.relative_to(src).as_posix())
    tables = set(defined)
    reads, writes = defaultdict(set), defaultdict(set)
    for mod, strings in texts.items():
        for s in strings:
            for t in WRITE.findall(s):
                if t.lower() in tables: writes[t.lower()].add(mod)
            for t in READ.findall(s):
                if t.lower() in tables: reads[t.lower()].add(mod)
    return {t: {"defined": sorted(defined[t]), "writers": sorted(writes[t]), "readers": sorted(reads[t])} for t in sorted(tables)}


def blocks(nodes, pairs):
    """Biconnected components and articulation points of an undirected graph (iterative Tarjan)."""
    adj = defaultdict(set)
    for a, b in pairs:
        if a != b and a in nodes and b in nodes:
            adj[a].add(b); adj[b].add(a)
    index, low, comps, cuts, stack, counter = {}, {}, [], set(), [], [0]
    for root in nodes:
        if root in index: continue
        index[root] = low[root] = counter[0]; counter[0] += 1
        work, root_children = [(root, None, iter(sorted(adj[root])))], 0
        while work:
            v, parent, it = work[-1]
            advanced = False
            for w in it:
                if w == parent: continue
                if w not in index:
                    stack.append((v, w)); index[w] = low[w] = counter[0]; counter[0] += 1
                    work.append((w, v, iter(sorted(adj[w])))); advanced = True
                    if v == root: root_children += 1
                    break
                if index[w] < index[v]:
                    stack.append((v, w)); low[v] = min(low[v], index[w])
            if advanced: continue
            work.pop()
            if work:
                u = work[-1][0]
                low[u] = min(low[u], low[v])
                if low[v] >= index[u]:
                    if u != root: cuts.add(u)
                    comp = set()
                    while True:
                        e = stack.pop(); comp.update(e)
                        if e == (u, v): break
                    comps.append(comp)
        if root_children > 1: cuts.add(root)
    return comps, cuts


def loops(nodes, pairs):
    und = {tuple(sorted(p)) for p in pairs if p[0] != p[1] and p[0] in nodes and p[1] in nodes}
    parent = {n: n for n in nodes}
    def find(x):
        while parent[x] != x:
            parent[x] = parent[parent[x]]; x = parent[x]
        return x
    for a, b in und: parent[find(a)] = find(b)
    return len(und) - len(nodes) + len({find(n) for n in nodes}), len(und)


def skeleton(nodes, pairs):
    comps, cuts = blocks(nodes, pairs)
    lumps = sorted((c for c in comps if len(c) >= 3), key=len, reverse=True)
    in_lump = set().union(*lumps) if lumps else set()
    n_loops, n_edges = loops(nodes, pairs)
    return {"modules": len(nodes), "connections": n_edges, "loops": n_loops, "lumps": [sorted(c) for c in lumps],
            "in_lumps": len(in_lump), "already_tree": len(nodes) - len(in_lump), "cut_points": sorted(cuts)}


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    src, graph = Path(args[0]), json.loads(Path(args[1]).read_text())
    leaves = {n["id"]: n for n in graph["nodes"] if n["kind"] == "leaf"}
    edges = [(e["from"], e["to"]) for e in graph["edges"] if e["from"] in leaves and e["to"] in leaves]
    out = defaultdict(set)
    for a, b in edges: out[a].add(b)

    # Pure: no effects and no state in this module or in anything it depends on.
    own_impure = {m for m, n in leaves.items() if n.get("effects") or n.get("state")}
    memo = {}
    def impure(m, seen=()):
        if m in memo: return memo[m]
        if m in seen: return False
        r = m in own_impure or any(impure(d, seen + (m,)) for d in out[m])
        memo[m] = r
        return r
    pure = {m for m in leaves if not impure(m)}

    tables = data_access(src)
    hidden, shared = set(), {}
    connected = {tuple(sorted(p)) for p in edges}
    for t, info in tables.items():
        users = sorted(set(info["writers"]) | set(info["readers"]))
        if len(users) > 1: shared[t] = users
        for w in info["writers"]:
            for u in users:
                if u != w and tuple(sorted((w, u))) not in connected: hidden.add((w, u, t))

    all_nodes = set(leaves)
    impure_nodes = all_nodes - pure
    data_pairs = [(w, u) for w, u, _ in hidden]
    report = {
        "modules": len(leaves), "pure_modules": sorted(pure),
        "tables": tables, "tables_touched_by_several_modules": shared,
        "hidden_data_connections": sorted(hidden),
        "skeleton_imports": skeleton(all_nodes, edges),
        "skeleton_without_pure": skeleton(impure_nodes, edges),
        "skeleton_without_pure_plus_data": skeleton(impure_nodes, edges + data_pairs),
    }
    if "--json" in sys.argv:
        Path(sys.argv[sys.argv.index("--json") + 1]).write_text(json.dumps(report, indent=1))

    print(f"{len(leaves)} modules, of which {len(pure)} are pure (no effects or state beneath them)\n")
    print(f"TABLES: {len(tables)} found; {len(shared)} are read or written by more than one module")
    for t, users in sorted(shared.items(), key=lambda kv: -len(kv[1])):
        w = tables[t]["writers"]
        print(f"  {t:<22} {len(users):>2} modules, {len(w)} of them write" + ("   <-- several writers" if len(w) > 1 else ""))
    pairs_hidden = {tuple(sorted((w, u))) for w, u, _ in hidden}
    print(f"\nHIDDEN CONNECTIONS: {len(pairs_hidden)} pairs of modules share a table that one of them writes, with no import between them")
    for label, key in (("All imports", "skeleton_imports"), ("Without pure modules", "skeleton_without_pure"), ("Without pure, plus hidden data connections", "skeleton_without_pure_plus_data")):
        s = report[key]
        print(f"\nTREE SKELETON: {label}")
        print(f"  {s['modules']} modules, {s['connections']} connections, {s['loops']} loops")
        print(f"  already a tree: {s['already_tree']} modules; inside lumps: {s['in_lumps']} modules in {len(s['lumps'])} lumps (sizes {[len(l) for l in s['lumps']]})")


if __name__ == "__main__":
    main()
