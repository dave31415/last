#!/usr/bin/env python3
"""The names of a system's parts, and renaming them.

Each system keeps a naming file, names.toml, beside pow.toml: one record for every branch and part
of the tree that exists (the root is named in pow.toml, not here). A record says where the node is,
the name it should have, whether that name is decided, and why. Choosing names is done with a person
(see the naming-parts skill); this tool keeps the file in step with the tree and applies the
decided names.

    rename.py init  <system_dir>   write names.toml, or add a record for each node that has none
    rename.py check <system_dir>   one record per node, none for a node that is gone, names well formed
    rename.py plan  <system_dir>   what apply would change, without changing anything
    rename.py apply <system_dir>   rename every node whose decided name differs from its own, and
                                   update names.toml so each record follows its node

A record:

    [[node]]
    path = "readers/membership/sessions"   # where the node is now
    name = "active_sign_ins"               # the name proposed for it (its own name while open)
    status = "decided"                     # open, proposed or decided
    override = ""                          # the developer's own choice; when set, it wins and counts as decided
    distinction = "..."                    # what is in it and what is not, in a sentence
    reason = "..."                         # why this name
    alternatives = ["logins"]
    findings = ["..."]                     # what naming turned up that is not about names
    was = ["readers/membership/sessions"]  # where it has been, oldest first; written by apply

What apply changes: the folders; each parent's `children` and wires; `groups` and store branches in
pow.toml; the crate names (c_..., g_...) in the system's own files; and, for a part whose state is
kept, a `kept = "<old place>"` line so what it holds follows it. It does not change sentences: it
lists those that still use an old name, for a person to reword. Afterwards run `pow.py check`.
"""
import re
import shutil
import sys
import tomllib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import pow as tool  # noqa: E402

FILE = "names.toml"
STATUSES = ("open", "proposed", "decided")
FIELDS = ("path", "name", "status", "override", "distinction", "reason", "alternatives", "findings", "was")
HEADER = """# The names of this system's parts: one record for every branch and part that exists.
# Kept in step with the tree by tool/rename.py; see its help for what each field means.
# status: open (not looked at), proposed (a name is suggested), decided (agreed).
# override: the developer's own choice of name; when set, it wins and counts as decided.
"""


# ---------------------------------------------------------------- the tree and the file

def tree(system: Path):
    rep = tool.Report()
    root = tool.load(system / "root", (), None, rep)
    if rep.errors:
        sys.exit("The tree does not load, so its names cannot be worked on:\n  " + "\n  ".join(rep.errors))
    cfg = tomllib.loads((system / "pow.toml").read_text())
    return root, cfg


def nodes(root):
    """Every node but the root, in tree order: {path string: Comp}."""
    return {c.label: c for c in tool.walk(root) if c.path}


def read(system: Path):
    f = system / FILE
    if not f.exists():
        return []
    try:
        return [dict(r) for r in tomllib.loads(f.read_text()).get("node", [])]
    except tomllib.TOMLDecodeError as e:
        sys.exit(f"{FILE} does not parse: {e}")


def q(s):
    return '"' + str(s).replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n") + '"'


def write(system: Path, records):
    out = [HEADER]
    for r in records:
        out.append("[[node]]")
        for k in FIELDS:
            v = r.get(k)
            if k in ("path", "name", "status"):
                out.append(f"{k} = {q(v or '')}")
            elif isinstance(v, list):
                if v:
                    out.append(f"{k} = [" + ", ".join(q(x) for x in v) + "]")
            elif v:
                out.append(f"{k} = {q(v)}")
        out.append("")
    (system / FILE).write_text("\n".join(out))


def effective(r):
    """The name a record says the node should have, and whether that is decided."""
    if r.get("override"):
        return r["override"], True
    return r.get("name") or r["path"].split("/")[-1], r.get("status") == "decided"


# ---------------------------------------------------------------- check

def problems(system: Path, root, records):
    errors, warnings = [], []
    have = nodes(root)
    seen = {}
    for r in records:
        p = r.get("path", "")
        if p in seen:
            errors.append(f"{p}: two records")
        seen[p] = r
        if p not in have:
            errors.append(f"{p or '(no path)'}: no such node in the tree; the record is left over from a node that is gone, or its path is wrong")
            continue
        if r.get("status", "open") not in STATUSES:
            errors.append(f"{p}: status must be one of {', '.join(STATUSES)}")
        for k in ("name", "override"):
            v = r.get(k)
            if v and not tool.NAME.match(v):
                errors.append(f"{p}: {k} '{v}' must be lower_snake_case")
        name, _ = effective(r)
        if len(name.split("_")) > 3:
            warnings.append(f"{p}: '{name}' is more than three words; the node may be doing more than one thing")
    for p in have:
        if p not in seen:
            errors.append(f"{p}: no record; run `rename.py init` to add one")
    # The names a parent's children would have must differ from each other and from its ports.
    for c in tool.walk(root):
        if c.leaf:
            continue
        wanted = {}
        for k in c.children:
            r = seen.get(k.label)
            n = effective(r)[0] if r and effective(r)[1] else k.path[-1]
            if n in wanted:
                errors.append(f"{c.label}: two children would be called '{n}' ({wanted[n]} and {k.label})")
            wanted[n] = k.label
            if n in c.ports:
                errors.append(f"{k.label}: '{n}' is already a port name of {c.label}")
    return errors, warnings


# ---------------------------------------------------------------- plan

def renames(root, records):
    """{old path: new path} for every node whose place changes, because it or a branch above it is renamed."""
    by = {r["path"]: r for r in records}
    moved = {}
    for c in tool.walk(root):
        if not c.path:
            continue
        new = []
        for i in range(len(c.path)):
            p = "/".join(c.path[: i + 1])
            r = by.get(p)
            n, decided = effective(r) if r else (c.path[i], False)
            new.append(n if decided else c.path[i])
        if tuple(new) != c.path:
            moved[c.label] = "/".join(new)
    return moved


def crate_names(old, new, prefix):
    return prefix + old.replace("/", "__"), prefix + new.replace("/", "__")


# ---------------------------------------------------------------- apply

def edit(path: Path, change):
    text = path.read_text()
    after = change(text)
    if after != text:
        path.write_text(after)
        return True
    return False


def apply(system: Path, root, cfg, records, moved):
    comps = nodes(root)
    own = {p: n for p, n in moved.items() if p.split("/")[-1] != n.split("/")[-1]}   # nodes whose own name changes
    changed = set()

    # 1. Each renamed node's parent: its children list and the wires that name the child.
    for p, n in own.items():
        c = comps[p]
        old, new = c.path[-1], n.split("/")[-1]
        mf = c.parent.dir / "component.toml"
        def fix(text, old=old, new=new):
            text = re.sub(rf'"{old}"', f'"{new}"', text)
            return re.sub(rf'^(\s*(?:from|to)\s*=\s*"){old}\.', rf"\g<1>{new}.", text, flags=re.M)
        if edit(mf, fix):
            changed.add(mf)

    # 2. A part whose state is kept, and whose place changes, keeps the name it was kept under.
    if cfg.get("storage"):
        for p in moved:
            c = comps[p]
            if c.leaf and tool.keeps_state(c) and c.kept == c.label:
                mf = c.dir / "component.toml"
                if edit(mf, lambda t, p=p: f'kept = "{p}"   # where this part was when its state was first kept\n' + t):
                    changed.add(mf)

    # 3. pow.toml: groups and store branches name branches by their place. (Layouts name parts by
    #    the name their state is kept under, which step 2 keeps, so they stay as they are.)
    def place(s):
        best = max((o for o in moved if s == o or s.startswith(o + "/")), key=len, default=None)
        return moved[best] + s[len(best):] if best else s
    def fix_pow(text):
        text = re.sub(r'(groups\s*=\s*\[)([^\]]*)(\])', lambda m: m.group(1) + re.sub(r'"([^"]*)"', lambda s: q(place(s.group(1))), m.group(2)) + m.group(3), text)
        return re.sub(r'(branch\s*=\s*)"([^"]*)"', lambda m: m.group(1) + q(place(m.group(2))), text)
    if edit(system / "pow.toml", fix_pow):
        changed.add(system / "pow.toml")

    # 4. Crate names in the system's own files: a leaf's c_..., a group's g_...
    swaps = []
    for o, n in moved.items():
        swaps.append(crate_names(o, n, "c_"))
        swaps.append(crate_names(o, n, "g_"))
        a, b = o.replace("/", "__"), n.replace("/", "__")
        swaps.append(("groups/" + a, "groups/" + b))   # a generated group's folder, named in Cargo.toml paths
    swaps.sort(key=lambda s: -len(s[0]))
    pattern = re.compile(r"\b(" + "|".join(re.escape(a) for a, _ in swaps) + r")\b") if swaps else None
    table = dict(swaps)
    if pattern:
        for f in system.rglob("*"):
            parts = f.relative_to(system).parts
            if not f.is_file() or f.suffix not in (".rs", ".toml") or parts[0] in ("target", "generated") or "target" in parts:
                continue
            if edit(f, lambda t: pattern.sub(lambda m: table[m.group(1)], t)):
                changed.add(f)

    # 5. The folders, the deepest first, so each move happens inside a folder not yet moved.
    for p in sorted(own, key=lambda p: -p.count("/")):
        c = comps[p]
        c.dir.rename(c.dir.with_name(own[p].split("/")[-1]))

    # 6. Generated groups under their old names are stale; pow.py makes them again under the new.
    for g in cfg.get("groups", []):
        if g in moved or any(g.startswith(o + "/") for o in moved):
            stale = system / "generated" / "groups" / g.replace("/", "__")
            if stale.exists():
                shutil.rmtree(stale)

    # 7. names.toml follows the nodes.
    for r in records:
        if r["path"] in moved:
            r.setdefault("was", [])
            r["was"] = list(r["was"]) + [r["path"]]
            r["path"] = moved[r["path"]]
    write(system, records)
    return changed


STRUCTURE = {"path", "from", "to", "children", "kept", "name", "type", "request", "reply", "dir", "part", "branch", "groups", "leaf", "test", "ports", "reads"}


def old_words_in_text(system: Path, moved):
    """Sentences that still use a node's old name, for a person to reword."""
    words = {}
    for o, n in moved.items():
        a, b = o.split("/")[-1], n.split("/")[-1]
        if a != b:
            words[a] = b
    if not words:
        return []
    rx = re.compile(r"\b(" + "|".join(re.escape(w) for w in sorted(words, key=len, reverse=True)) + r")\b", re.I)
    hits = []
    for f in sorted(system.rglob("*")):
        parts = f.relative_to(system).parts
        if not f.is_file() or parts[0] in ("target", "generated") or "target" in parts or f.suffix not in (".toml", ".md") or f.name in (FILE, "Cargo.toml"):
            continue
        for i, line in enumerate(f.read_text().splitlines(), 1):
            key = re.match(r"\s*(\w+)\s*=", line)
            if f.suffix == ".toml" and key and key.group(1) in STRUCTURE:
                continue
            for m in rx.finditer(line):
                hits.append(f"{f.relative_to(system)}:{i}: '{m.group(1)}' (now '{words[m.group(1).lower()]}')")
    return hits


# ---------------------------------------------------------------- main

def main():
    if len(sys.argv) != 3 or sys.argv[1] not in ("init", "check", "plan", "apply"):
        print(__doc__)
        sys.exit(2)
    cmd, system = sys.argv[1], Path(sys.argv[2]).resolve()
    root, cfg = tree(system)
    records = read(system)

    if cmd == "init":
        have = {r["path"] for r in records}
        added = [{"path": p, "name": p.split("/")[-1], "status": "open"} for p in nodes(root) if p not in have]
        order = list(nodes(root))
        records = sorted(records + added, key=lambda r: order.index(r["path"]) if r["path"] in order else len(order))
        write(system, records)
        print(f"{FILE}: {len(added)} records added, {len(records)} in all")
        return

    errors, warnings = problems(system, root, records)
    for w in warnings:
        print("note:", w)
    if errors:
        print("\n".join("error: " + e for e in errors))
        print(f"FAIL: {FILE} does not match the tree")
        sys.exit(1)
    if cmd == "check":
        counts = {s: sum(1 for r in records if r.get("status", "open") == s) for s in STATUSES}
        print(f"PASS: {len(records)} records, one for each node ({', '.join(f'{v} {k}' for k, v in counts.items())}; {sum(1 for r in records if r.get('override'))} overridden)")
        return

    moved = renames(root, records)
    if not moved:
        print("Nothing to rename: every decided name is already the node's own.")
        return
    for o, n in moved.items():
        print(f"  {o}  ->  {n}")
    if cmd == "plan":
        print(f"{len(moved)} nodes would change place. Nothing was changed.")
        return
    changed = apply(system, root, cfg, records, moved)
    print(f"Renamed. {len(changed)} files edited, {FILE} updated.")
    hits = old_words_in_text(system, moved)
    if hits:
        print(f"\nSentences that still use an old name ({len(hits)}), to reword by hand:")
        print("\n".join("  " + h for h in hits))
    print(f"\nNext: python3 tool/pow.py check {sys.argv[2]}")


if __name__ == "__main__":
    main()
