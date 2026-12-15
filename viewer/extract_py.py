"""Extract a component tree and dependency edges from a Python source tree.

Usage: python3 extract_py.py <src_dir> <out.json> [--title "Name"]

The tree is the package/module hierarchy. Edges are imports between modules
inside the tree (including imports made inside functions). Each module is also
tagged with the kinds of outside effect it can reach (database, files, network,
and so on) and with module-level state that persists between calls.
"""
import ast, json, sys
from pathlib import Path

EFFECTS = {
    "database": {"sqlite3", "sqlite_vec", "sqlalchemy"},
    "files": {"pathlib", "os", "shutil", "tempfile", "glob", "zipfile", "io"},
    "network": {"httpx", "requests", "urllib", "socket", "smtplib", "email", "aiohttp"},
    "web server": {"fastapi", "starlette", "uvicorn"},
    "AI model": {"claude_agent_sdk", "anthropic", "typesafe_sdk", "fastembed", "openai"},
    "processes": {"subprocess", "threading", "asyncio", "concurrent", "multiprocessing", "signal"},
    "clock or randomness": {"time", "datetime", "secrets", "uuid", "random"},
    "terminal": {"typer", "click", "argparse"},
}
LIB_EFFECT = {lib: cat for cat, libs in EFFECTS.items() for lib in libs}
MUTABLE_CALLS = {"dict", "list", "set", "defaultdict", "OrderedDict", "deque", "Counter", "Lock", "RLock", "local"}
HARMLESS_CLASSES = {"Path", "PurePath", "TypeVar", "ParamSpec", "NewType", "Field", "Literal", "Template"}
CACHE_DECORATORS = {"lru_cache", "cache", "cached_property"}


def module_name(path: Path, root: Path) -> str:
    parts = list(path.relative_to(root).with_suffix("").parts)
    return ".".join(parts)


def call_name(node):
    f = node.func if isinstance(node, ast.Call) else node
    if isinstance(f, ast.Attribute): return f.attr
    if isinstance(f, ast.Name): return f.id
    return ""


def analyse(path: Path, name: str, modules: set, packages: set):
    src = path.read_text(encoding="utf-8", errors="replace")
    tree = ast.parse(src)
    pkg = name.rsplit(".", 1)[0] if "." in name else ""
    if path.name == "__init__.py":
        pkg = name[: -len(".__init__")]
    imports, external = {}, set()

    def internal(target: str, item: str | None):
        # Resolve "target" (and optionally "target.item") to a module in the tree.
        for cand in ([f"{target}.{item}"] if item else []) + [target]:
            if cand in modules: return cand
            if cand in packages: return cand + ".__init__"
        return None

    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            for a in node.names:
                m = internal(a.name, None)
                if m: imports.setdefault(m, set()).add(a.name.rsplit(".", 1)[-1])
                else: external.add(a.name.split(".")[0])
        elif isinstance(node, ast.ImportFrom):
            base = node.module or ""
            if node.level:
                up = pkg.split(".") if pkg else []
                up = up[: len(up) - (node.level - 1)] if node.level > 1 else up
                base = ".".join(up + ([base] if base else []))
            top = base.split(".")[0]
            hit = False
            for a in node.names:
                m = internal(base, a.name)
                if m:
                    imports.setdefault(m, set()).add(a.name); hit = True
            if not hit and top: external.add(top)

    state = []
    for node in tree.body:
        targets, value = [], None
        if isinstance(node, ast.Assign): targets, value = node.targets, node.value
        elif isinstance(node, ast.AnnAssign) and node.value is not None: targets, value = [node.target], node.value
        for t in targets:
            if not isinstance(t, ast.Name) or t.id.isupper() or t.id.startswith("__"): continue
            mutable = isinstance(value, (ast.Dict, ast.List, ast.Set, ast.ListComp, ast.DictComp, ast.SetComp)) or (
                isinstance(value, ast.Call) and call_name(value) in MUTABLE_CALLS)
            if mutable: state.append(f"{t.id} (module-level container)")
            elif isinstance(value, ast.Call) and call_name(value)[:1].isupper() and call_name(value) not in HARMLESS_CLASSES:
                state.append(f"{t.id} (module-level {call_name(value)} object)")
    for node in ast.walk(tree):
        if isinstance(node, ast.Global):
            for n in node.names: state.append(f"{n} (reassigned via global)")
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
            for d in node.decorator_list:
                if call_name(d) in CACHE_DECORATORS: state.append(f"{node.name}() (cached results)")
    state = sorted(set(state))

    defs = []
    for node in tree.body:
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            kind = "class" if isinstance(node, ast.ClassDef) else "function"
            defs.append({"name": node.name, "kind": kind, "lines": (node.end_lineno or node.lineno) - node.lineno + 1})

    effects = {}
    stdlib = sys.stdlib_module_names
    other = set()
    for lib in external:
        cat = LIB_EFFECT.get(lib)
        if cat: effects.setdefault(cat, set()).add(lib)
        elif lib not in stdlib and lib != "__future__": other.add(lib)
    imports.pop(name, None)
    return {
        "lines": src.count("\n") + 1,
        "imports": {k: sorted(v) for k, v in imports.items()},
        "effects": {k: sorted(v) for k, v in effects.items()},
        "libraries": sorted(other),
        "state": state,
        "defs": defs,
    }


def main():
    root = Path(sys.argv[1]).resolve()
    out = Path(sys.argv[2])
    title = sys.argv[sys.argv.index("--title") + 1] if "--title" in sys.argv else root.name
    files = sorted(p for p in root.rglob("*.py") if "__pycache__" not in p.parts)
    names = {p: module_name(p, root) for p in files}
    modules = set(names.values())
    packages = {n[: -len(".__init__")] for n in modules if n.endswith(".__init__")}

    nodes = {"": {"id": "", "name": title, "parent": None, "children": [], "kind": "group"}}

    def ensure(pid: str):
        if pid in nodes: return
        parent = pid.rsplit(".", 1)[0] if "." in pid else ""
        ensure(parent)
        nodes[pid] = {"id": pid, "name": pid.rsplit(".", 1)[-1], "parent": parent, "children": [], "kind": "group"}
        nodes[parent]["children"].append(pid)

    edges = []
    for p, n in names.items():
        info = analyse(p, n, modules, packages)
        if p.name == "__init__.py" and info["lines"] <= 3 and not info["imports"]:
            continue  # empty package marker
        parent = n.rsplit(".", 1)[0] if "." in n else ""
        ensure(parent)
        nodes[n] = {"id": n, "name": n.rsplit(".", 1)[-1], "parent": parent, "children": [], "kind": "leaf",
                    "lines": info["lines"], "effects": info["effects"], "libraries": info["libraries"],
                    "state": info["state"], "defs": info["defs"]}
        nodes[parent]["children"].append(n)
        for target, items in info["imports"].items():
            edges.append({"from": n, "to": target, "label": ", ".join(items)})
    edges = [e for e in edges if e["to"] in nodes]

    out.write_text(json.dumps({"title": title, "source": "python-imports", "nodes": list(nodes.values()), "edges": edges}))
    leaves = [n for n in nodes.values() if n["kind"] == "leaf"]
    print(f"{len(leaves)} modules, {sum(n['lines'] for n in leaves)} lines, {len(edges)} import edges -> {out}")


if __name__ == "__main__":
    main()
