"""Regroup the import graph of the original Theo under the boxes of the new design, so the two
pictures can be laid side by side.

    python3 viewer/same_scope.py viewer/out/theo-before.json viewer/out/theo-before-same-scope.json

Each Python file keeps its own imports; only the grouping changes. A file goes under the box of
the new design that took over its work. Files whose work is outside the new frame (the library's
lookups, storage and the host, the AI gateway) are kept, in groups marked "outside", because the
files inside depend on them. Files with no counterpart at all (building the library, the command
lines, the book queue) are left out, and so are the imports that touch them.
"""
import json, sys

BOXES = [
    ("readers", "readers", ["theo.accounts.", "theo.reader.", "theo.settings", "theo.countries", "theo.attention", "theo.llm.costs", "theo.routes.auth", "theo.routes.admin"]),
    ("conversations", "conversations", ["theo.chat.", "st.conversation", "theo.public", "theo.pictures", "theo.feedback", "theo.routes.chat", "theo.routes.export", "theo.routes.feedback", "theo.routes.public"]),
    ("bible_reader", "bible_reader", ["theo.scripture.", "theo.routes.summaries"]),
    ("browsing", "browsing", ["theo.search", "theo.routes.library"]),
    ("outside_library", "outside: the library's lookups", ["st.index.query", "st.index.passages", "st.index.people", "st.index.places", "st.index.events", "st.index.glossary", "st.index.scripture", "st.index.verselist", "st.index.vectors", "st.index.database", "st.index.schema", "st.bible", "st.cite", "st.catalog", "st.licence", "st.excerpt", "st.render", "st.model", "st.errors", "st.paths", "st.text", "st.settings"]),
    ("outside_host", "outside: storage, the web server, the log", ["theo.store.", "theo.state", "theo.api", "theo.config", "theo.paths", "theo.log", "theo.lookups"]),
    ("outside_ai", "outside: the AI gateway", ["theo.llm.llmproxy", "theo.llm.llmcache", "st.jev", "st.rerank", "st.topics", "st.topic_cache"]),
]
# Order matters only where one prefix is inside another: the first box that claims a file has it.

def box_of(module):
    for gid, _, claims in BOXES:
        for c in claims:
            if module == c or (c.endswith(".") and module.startswith(c)) or module.startswith(c + "."):
                return gid
    return None

def main(src, dst):
    data = json.load(open(src))
    leaves = [n for n in data["nodes"] if n.get("kind") != "group"]
    placed = {n["id"]: box_of(n["id"]) for n in leaves}
    kept = {m for m, b in placed.items() if b}
    # The viewer reads containment from an id's prefix, so a file's id begins with its group's.
    new_id = lambda m: placed[m] + "." + m
    nodes = [{"id": "", "name": "The original Theo, grouped as the new design is", "parent": None, "children": [g for g, _, _ in BOXES], "kind": "group"}]
    for gid, name, _ in BOXES:
        nodes.append({"id": gid, "name": name, "parent": "", "children": sorted(m for m in kept if placed[m] == gid), "kind": "group"})
    for n in leaves:
        if n["id"] in kept:
            nodes.append({**n, "id": new_id(n["id"]), "name": n["id"], "parent": placed[n["id"]], "children": []})
    for g in nodes[1:1 + len(BOXES)]:
        g["children"] = [new_id(m) for m in g["children"]]
    edges = [e for e in data["edges"] if e["from"] in kept and e["to"] in kept]
    drawn = [{**e, "from": new_id(e["from"]), "to": new_id(e["to"])} for e in edges]
    json.dump({"title": "The original Theo, grouped as the new design is", "source": data.get("source", "python-imports"), "nodes": nodes, "edges": drawn}, open(dst, "w"))

    left_out = sorted(m for m, b in placed.items() if not b)
    lines = lambda ms: sum(n.get("lines", 0) for n in leaves if n["id"] in ms)
    print(f"kept {len(kept)} files ({lines(kept)} lines), {len(edges)} imports; left out {len(left_out)} files ({lines(set(left_out))} lines)")
    for gid, name, _ in BOXES:
        mine = {m for m in kept if placed[m] == gid}
        print(f"  {name}: {len(mine)} files, {lines(mine)} lines")
    # Between the groups: which imports which, and how many loops the picture of groups has.
    between = {}
    for e in edges:
        a, b = placed[e["from"]], placed[e["to"]]
        if a != b:
            between[(a, b)] = between.get((a, b), 0) + 1
    print("imports between groups (from -> to: how many):")
    for (a, b), n in sorted(between.items()):
        back = " (and back)" if (b, a) in between else ""
        print(f"  {a} -> {b}: {n}{back}")
    def loops(node_set, pairs):
        und = {tuple(sorted(p)) for p in pairs if p[0] != p[1]}
        parent = {n: n for n in node_set}
        def find(x):
            while parent[x] != x:
                parent[x] = parent[parent[x]]; x = parent[x]
            return x
        for a, b in und:
            parent[find(a)] = find(b)
        return len(und) - len(node_set) + len({find(n) for n in node_set})
    inside = [g for g, _, _ in BOXES if not g.startswith("outside_")]
    print("loops among the four boxes alone:", loops(set(inside), [p for p in between if p[0] in inside and p[1] in inside]))
    print("loops among all seven groups:", loops({g for g, _, _ in BOXES}, list(between)))
    print("loops among the kept files:", loops(kept, [(e["from"], e["to"]) for e in edges]))
    for gid, name, _ in BOXES:
        mine = {m for m in kept if placed[m] == gid}
        print(f"  loops inside {name}:", loops(mine, [(e["from"], e["to"]) for e in edges if e["from"] in mine and e["to"] in mine]))
    print("left out:", ", ".join(left_out))

if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
