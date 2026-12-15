"""Draw every low-level piece and every connection, for the original Theo and for the new design.

    python3 viewer/all_modules.py viewer/out/theo-before.json systems/theo figures/theo-all-modules.html

Left: every Python file of the original and every import between two of them. Right: every part
(leaf) of the new design and every wire that carries a message from one part to another. Both are
drawn the same way: the pieces round a circle, grouped, one line per connection.
"""
import html, json, math, sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
sys.path.insert(0, str(Path(__file__).parent.parent / "tool"))
import same_scope
import pow as tool

COLOURS = {"readers": "#4c9be8", "conversations": "#e8894c", "bible_reader": "#5fbf77", "browsing": "#c678dd",
           "outside_library": "#b8a45a", "outside_host": "#8f9aa6", "outside_ai": "#e06c75", "none": "#5d6670"}
NAMES = {"readers": "readers", "conversations": "conversations", "bible_reader": "bible_reader", "browsing": "browsing",
         "outside_library": "the library's lookups", "outside_host": "storage, web server, log", "outside_ai": "the AI gateway",
         "none": "no counterpart (building the library, command lines)"}
ORDER = list(NAMES)
SIZE, R = 860, 290

def loops(nodes, pairs):
    und = {tuple(sorted(p)) for p in pairs if p[0] != p[1]}
    parent = {n: n for n in nodes}
    def find(x):
        while parent[x] != x: x = parent[x]
        return x
    for a, b in und: parent[find(a)] = find(b)
    return len(und), len(und) - len(nodes) + len({find(n) for n in nodes})

def circle(pieces, edges, label_size):
    """pieces: [(id, label, group)] in drawing order; edges: [(from, to)]."""
    n, c = len(pieces), SIZE / 2
    at = {}
    out = [f'<svg viewBox="0 0 {SIZE} {SIZE}" role="img">']
    for i, (pid, label, group) in enumerate(pieces):
        a = 2 * math.pi * i / n - math.pi / 2
        at[pid] = (c + R * math.cos(a), c + R * math.sin(a), a)
    out.append('<g class="edges">')
    for f, t in edges:
        (x1, y1, _), (x2, y2, _) = at[f], at[t]
        group = next(g for p, _, g in pieces if p == f)
        # Pull each line towards the centre, less for near neighbours, so that bundles can be seen.
        pull = 0.15 + 0.6 * (1 - math.hypot(x2 - x1, y2 - y1) / (2 * R))
        mx, my = (x1 + x2) / 2, (y1 + y2) / 2
        qx, qy = mx + (c - mx) * (1 - pull) * 0.9, my + (c - my) * (1 - pull) * 0.9
        out.append(f'<path d="M{x1:.1f},{y1:.1f} Q{qx:.1f},{qy:.1f} {x2:.1f},{y2:.1f}" stroke="{COLOURS[group]}" data-a="{html.escape(f)}" data-b="{html.escape(t)}"/>')
    out.append('</g><g class="nodes">')
    for pid, label, group in pieces:
        x, y, a = at[pid]
        deg = math.degrees(a)
        flip = math.cos(a) < 0
        lx, ly = c + (R + 9) * math.cos(a), c + (R + 9) * math.sin(a)
        rot = deg + 180 if flip else deg
        out.append(f'<g class="node" data-id="{html.escape(pid)}"><circle cx="{x:.1f}" cy="{y:.1f}" r="3.6" fill="{COLOURS[group]}"/>'
                   f'<text x="{lx:.1f}" y="{ly:.1f}" font-size="{label_size}" text-anchor="{"end" if flip else "start"}" dominant-baseline="middle" transform="rotate({rot:.1f} {lx:.1f} {ly:.1f})">{html.escape(label)}</text></g>')
    out.append("</g></svg>")
    return "\n".join(out)

def original(src):
    data = json.load(open(src))
    leaves = [n for n in data["nodes"] if n.get("kind") != "group"]
    group = {n["id"]: same_scope.box_of(n["id"]) or "none" for n in leaves}
    pieces = sorted(((n["id"], n["id"], group[n["id"]]) for n in leaves), key=lambda p: (ORDER.index(p[2]), p[0]))
    edges = sorted({(e["from"], e["to"]) for e in data["edges"] if e["from"] in group and e["to"] in group})
    return pieces, edges, sum(n.get("lines", 0) for n in leaves)

def new_design(system):
    rep = tool.Report()
    root = tool.load(Path(system) / "root", (), None, rep)
    dests = tool.check_wires(root, rep)
    leaves = [c for c in tool.walk(root) if c.leaf]
    # The colour says which box a part is in, so the label leaves the box's name off.
    pieces = sorted(((c.label, "/".join(c.path[1:]), c.path[0]) for c in leaves), key=lambda p: (ORDER.index(p[2]), p[0]))
    edges = set()
    for c in leaves:
        for port, spec in c.ports.items():
            if spec["dir"] == "out":
                for kind, owner, _ in tool.resolve(root, dests, c, port):
                    if kind == "leaf" and owner is not c: edges.add((c.label, owner.label))
    lines = sum(f.read_text().count("\n") + 1 for c in leaves for f in (c.dir / "src").rglob("*.rs") if f.name != "ports.rs")
    return pieces, sorted(edges), lines

def main(src, system, dst):
    op, oe, ol = original(src)
    np_, ne, nl = new_design(system)
    (opairs, oloops), (npairs, nloops) = loops([p[0] for p in op], oe), loops([p[0] for p in np_], ne)
    key = lambda pieces: " ".join(f'<span><i style="background:{COLOURS[g]}"></i>{html.escape(NAMES[g])}</span>' for g in ORDER if any(p[2] == g for p in pieces))
    page = f"""<!doctype html><meta charset="utf-8"><title>Theo: every piece and every connection</title>
<style>
:root {{ color-scheme: light dark; --bg:#fff; --fg:#1b1f24; --muted:#5b6672; --line:#c9d1d9; }}
@media (prefers-color-scheme: dark) {{ :root {{ --bg:#14181d; --fg:#e6ebf0; --muted:#9aa5b1; --line:#333c46; }} }}
body {{ margin:0; padding:24px 28px 40px; background:var(--bg); color:var(--fg); font:15px/1.5 -apple-system, "Segoe UI", sans-serif; }}
h1 {{ font-size:20px; margin:0 0 4px; }} h2 {{ font-size:16px; margin:0 0 2px; }} p {{ margin:6px 0; max-width:80ch; }} .muted {{ color:var(--muted); }}
.pair {{ display:flex; gap:24px; flex-wrap:wrap; margin-top:16px; }} .side {{ flex:1 1 560px; min-width:420px; border:1px solid var(--line); border-radius:12px; padding:16px; }}
svg {{ width:100%; height:auto; display:block; }} .edges path {{ fill:none; stroke-width:1; opacity:.42; }} .node text {{ fill:var(--fg); font-family:-apple-system, sans-serif; cursor:default; }}
svg.lit .edges path {{ opacity:.04; }} svg.lit .edges path.on {{ opacity:1; stroke-width:1.8; }} svg.lit .node {{ opacity:.25; }} svg.lit .node.on {{ opacity:1; }}
.key span {{ display:inline-block; margin-right:14px; font-size:13px; white-space:nowrap; }} .key i {{ display:inline-block; width:10px; height:10px; border-radius:50%; margin-right:5px; }}
.big {{ font-size:13px; color:var(--muted); margin-top:4px; }} .big b {{ font-size:22px; color:var(--fg); font-variant-numeric:tabular-nums; margin-right:4px; }} .big span {{ margin-right:18px; white-space:nowrap; }}
</style>
<h1>Theo: every piece and every connection</h1>
<p class="muted">Both pictures are drawn the same way: every low-level piece round a circle, one line for each connection between two pieces, coloured by the piece it starts from. Point at a name to see only its connections.</p>
<div class="pair">
<div class="side"><h2>The original Python: every file and every import</h2>
<p class="big"><span><b>{len(op)}</b>files</span><span><b>{ol:,}</b>lines</span><span><b>{len(oe)}</b>imports</span><span><b>{oloops}</b>loops</span></p>
<p class="key">{key(op)}</p>{circle(op, oe, 7.2)}</div>
<div class="side"><h2>The new design: every part and every wire between parts</h2>
<p class="big"><span><b>{len(np_)}</b>parts</span><span><b>{nl:,}</b>lines</span><span><b>{len(ne)}</b>connections</span><span><b>{nloops}</b>loops</span></p>
<p class="key">{key(np_)}</p>{circle(np_, ne, 11)}</div>
</div>
<p class="muted">A loop is counted ignoring direction: connected pairs, minus pieces, plus separate clusters. A tree scores 0.</p>
<p class="muted">What the two sides leave out, so that they are measured alike. Left: the outside libraries each file uses (the database, the web server, the AI). Right: the wires to and from the outside, and each part's reading of the library; the adapters outside the frame are not drawn. The right-hand side is also never read this way: a person looks at one box at a time, in the diagram page.</p>
<script>
for (const svg of document.querySelectorAll('svg')) {{
  const paths = [...svg.querySelectorAll('.edges path')], nodes = [...svg.querySelectorAll('.node')];
  for (const node of nodes) {{
    node.addEventListener('mouseenter', () => {{
      const id = node.dataset.id, near = new Set([id]);
      for (const p of paths) {{ const on = p.dataset.a === id || p.dataset.b === id; p.classList.toggle('on', on); if (on) {{ near.add(p.dataset.a); near.add(p.dataset.b); }} }}
      for (const n of nodes) n.classList.toggle('on', near.has(n.dataset.id));
      svg.classList.add('lit');
    }});
    node.addEventListener('mouseleave', () => svg.classList.remove('lit'));
  }}
}}
</script>
"""
    open(dst, "w").write(page)
    print(f"wrote {dst}: original {len(op)} files, {len(oe)} imports ({opairs} pairs), {oloops} loops; new {len(np_)} parts, {len(ne)} connections ({npairs} pairs), {nloops} loops")

if __name__ == "__main__":
    main(*sys.argv[1:4])
