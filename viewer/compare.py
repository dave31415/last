"""Draw the original Theo and the new design side by side, as the same seven groups.

    python3 viewer/compare.py viewer/out/theo-before-same-scope.json figures/theo-compare.html

Left: the original's imports between the groups, from same_scope.py. Right: the new design's
connections between the same groups, read off the manifests by hand (listed in NEW below).
"""
import html, json, math, sys

GROUPS = {  # id: (label, x, y, inside the new frame?)
    "readers": ("readers", 150, 70, True),
    "conversations": ("conversations", 390, 70, True),
    "bible_reader": ("bible_reader", 80, 225, True),
    "browsing": ("browsing", 460, 225, True),
    "outside_host": ("storage, web, log", 125, 390, False),
    "outside_library": ("the library's lookups", 270, 440, False),
    "outside_ai": ("the AI gateway", 415, 390, False),
}
W, H, BW, BH = 540, 490, 150, 40

# The new design, from systems/theo/root/component.toml and each part's `reads`.
NEW = [
    ("conversations", "readers", "asks whether a reader may ask; reports each question and its cost"),
    ("bible_reader", "readers", "reports what each study aid cost"),
    ("readers", "outside_host", "the password hasher"),
    ("conversations", "outside_ai", "the AI agent, and the small model for short versions"),
    ("bible_reader", "outside_ai", "the small model for study aids"),
    ("conversations", "outside_library", "reads the library"),
    ("bible_reader", "outside_library", "reads the library"),
    ("browsing", "outside_library", "reads the library"),
]

def edge_point(a, b):
    """Where the line from the centre of box a towards box b leaves box a."""
    (ax, ay), (bx, by) = GROUPS[a][1:3], GROUPS[b][1:3]
    dx, dy = bx - ax, by - ay
    t = min((BW / 2 + 4) / abs(dx) if dx else 9e9, (BH / 2 + 4) / abs(dy) if dy else 9e9)
    return ax + dx * t, ay + dy * t

def loops(pairs):
    und = {tuple(sorted(p)) for p in pairs}
    parent = {g: g for g in GROUPS}
    def find(x):
        while parent[x] != x: x = parent[x]
        return x
    for a, b in und: parent[find(a)] = find(b)
    return len(und), len(und) - len(GROUPS) + len({find(g) for g in GROUPS})

def picture(directed, counts=None, notes=None):
    und = {}
    for a, b in directed:
        und.setdefault(tuple(sorted((a, b))), set()).add((a, b))
    out = [f'<svg viewBox="0 0 {W} {H}" role="img">']
    out.append(f'<rect x="20" y="30" width="{W-40}" height="250" rx="14" class="frame"/><text x="34" y="24" class="small">inside the new design\'s frame</text><text x="34" y="{H-8}" class="small">outside it</text>')
    for (a, b), ways in sorted(und.items()):
        both = len(ways) == 2
        n = sum((counts or {}).get(w, 1) for w in ways)
        (x1, y1), (x2, y2) = edge_point(a, b), edge_point(b, a)
        if not both and (b, a) in ways: (x1, y1), (x2, y2) = (x2, y2), (x1, y1)
        width = 1.4 + (1.6 * math.log2(n) if counts else 0.6)
        cls = "both" if both else "one"
        title = f"{GROUPS[a][0]} and {GROUPS[b][0]} import each other ({n} imports)" if both else next(iter(notes.values())) if False else ""
        if not both:
            (f, t), = ways
            title = f"{GROUPS[f][0]} depends on {GROUPS[t][0]}" + (f" ({n} imports)" if counts else f": {notes[(f, t)]}")
        ends = f'marker-end="url(#{cls})"' + (f' marker-start="url(#{cls}s)"' if both else "")
        out.append(f'<line x1="{x1:.1f}" y1="{y1:.1f}" x2="{x2:.1f}" y2="{y2:.1f}" class="{cls}" stroke-width="{width:.1f}" {ends}><title>{html.escape(title)}</title></line>')
        if counts:
            mx, my = (x1 + x2) / 2, (y1 + y2) / 2
            out.append(f'<circle cx="{mx:.1f}" cy="{my:.1f}" r="9" class="dot"/><text x="{mx:.1f}" y="{my + 3.5:.1f}" class="count">{n}</text>')
    for gid, (label, x, y, inside) in GROUPS.items():
        out.append(f'<rect x="{x - BW/2}" y="{y - BH/2}" width="{BW}" height="{BH}" rx="8" class="{"box" if inside else "box out"}"/><text x="{x}" y="{y + 5}" class="label">{html.escape(label)}</text>')
    out.append("</svg>")
    return "\n".join(out)

def main(src, dst):
    data = json.load(open(src))
    group = lambda node_id: node_id.split(".")[0]
    counts = {}
    for e in data["edges"]:
        a, b = group(e["from"]), group(e["to"])
        if a != b: counts[(a, b)] = counts.get((a, b), 0) + 1
    old_pairs, old_loops = loops(counts)
    new_pairs, new_loops = loops([(a, b) for a, b, _ in NEW])
    two_way = sum(1 for (a, b) in counts if (b, a) in counts) // 2
    inside = [g for g, v in GROUPS.items() if v[3]]
    old_in = loops([p for p in counts if p[0] in inside and p[1] in inside])
    new_in = loops([(a, b) for a, b, _ in NEW if a in inside and b in inside])
    page = f"""<!doctype html><meta charset="utf-8"><title>Theo: the original and the new design, as the same seven groups</title>
<style>
:root {{ color-scheme: light dark; --bg:#fff; --fg:#1b1f24; --muted:#5b6672; --line:#c9d1d9; --box:#eef3f8; --boxline:#5b7fa6; --one:#5b7fa6; --both:#c2571a; --out:#f6f1e7; --outline:#a89a78; }}
@media (prefers-color-scheme: dark) {{ :root {{ --bg:#14181d; --fg:#e6ebf0; --muted:#9aa5b1; --line:#333c46; --box:#1e2c3d; --boxline:#6f9bd1; --one:#6f9bd1; --both:#f0883e; --out:#2a2619; --outline:#8f8260; }} }}
body {{ margin:0; padding:24px 28px 40px; background:var(--bg); color:var(--fg); font:15px/1.5 -apple-system, "Segoe UI", sans-serif; }}
h1 {{ font-size:20px; margin:0 0 4px; }} h2 {{ font-size:16px; margin:0 0 2px; }} p {{ margin:6px 0; max-width:78ch; }} .muted {{ color:var(--muted); }}
.pair {{ display:flex; gap:28px; flex-wrap:wrap; margin-top:18px; }} .side {{ flex:1 1 460px; min-width:380px; border:1px solid var(--line); border-radius:12px; padding:16px 16px 8px; }}
svg {{ width:100%; height:auto; display:block; margin-top:8px; }}
.frame {{ fill:none; stroke:var(--line); stroke-dasharray:5 5; }} .box {{ fill:var(--box); stroke:var(--boxline); stroke-width:1.5; }} .box.out {{ fill:var(--out); stroke:var(--outline); }}
.label {{ font:600 13px -apple-system, sans-serif; fill:var(--fg); text-anchor:middle; }} .small {{ font:11px -apple-system, sans-serif; fill:var(--muted); }}
.one {{ stroke:var(--one); }} .both {{ stroke:var(--both); }} .dot {{ fill:var(--bg); stroke:var(--line); }} .count {{ font:10px -apple-system, sans-serif; fill:var(--fg); text-anchor:middle; }}
table {{ border-collapse:collapse; margin-top:22px; }} td, th {{ padding:5px 16px 5px 0; text-align:left; border-bottom:1px solid var(--line); }} td.n, th.n {{ text-align:right; font-variant-numeric:tabular-nums; }}
.key span {{ display:inline-block; width:26px; height:0; border-top:3px solid; vertical-align:middle; margin:0 6px 0 14px; }}
</style>
<svg width="0" height="0" style="position:absolute"><defs>
<marker id="one" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto" markerUnits="userSpaceOnUse"><path d="M0,0 L10,5 L0,10 z" fill="var(--one)"/></marker>
<marker id="both" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto" markerUnits="userSpaceOnUse"><path d="M0,0 L10,5 L0,10 z" fill="var(--both)"/></marker>
<marker id="boths" viewBox="0 0 10 10" refX="1" refY="5" markerWidth="7" markerHeight="7" orient="auto" markerUnits="userSpaceOnUse"><path d="M10,0 L0,5 L10,10 z" fill="var(--both)"/></marker>
</defs></svg>
<h1>Theo: the original and the new design, as the same seven groups</h1>
<p class="muted">The same work, grouped the same way. An arrow points from the group that depends to the group it depends on.
<span class="key"><span style="border-color:var(--one)"></span>one way<span style="border-color:var(--both)"></span>each depends on the other</span></p>
<div class="pair">
<div class="side"><h2>The original Python</h2><p class="muted">86 files, 12,918 lines. Each line is every import between two groups; the number is how many.</p>{picture(list(counts), counts)}</div>
<div class="side"><h2>The new design</h2><p class="muted">25 parts. Each line is the wires, or the reading of the library, between two groups. Hover a line for what it carries.</p>{picture([(a, b) for a, b, _ in NEW], None, {(a, b): n for a, b, n in NEW})}</div>
</div>
<table><tr><th></th><th class="n">Original</th><th class="n">New design</th></tr>
<tr><td>Pairs of groups that are connected (of 21 possible)</td><td class="n">{old_pairs}</td><td class="n">{new_pairs}</td></tr>
<tr><td>Pairs where each depends on the other</td><td class="n">{two_way}</td><td class="n">0</td></tr>
<tr><td>Loops among the seven groups</td><td class="n">{old_loops}</td><td class="n">{new_loops}</td></tr>
<tr><td>Connected pairs among the four boxes inside the frame</td><td class="n">{old_in[0]}</td><td class="n">{new_in[0]}</td></tr>
<tr><td>Loops among those four boxes</td><td class="n">{old_in[1]}</td><td class="n">{new_in[1]}</td></tr></table>
<p class="muted">A loop is counted ignoring the direction of arrows: connections, minus groups, plus separate pieces. A tree scores 0.</p>
<p class="muted">Where each original file was put is a judgement, written down in <code>viewer/same_scope.py</code>. Each web-route file is with the box it serves.
Thirty files with no counterpart in the new design (building the library, the command lines, the book queue) are left out.
In the new design, storage is not drawn at all yet: every part keeps its state in memory, so the left-hand group has only the password hasher going to it.</p>
"""
    open(dst, "w").write(page)
    print(f"wrote {dst}: original {old_pairs} pairs, {two_way} two-way, {old_loops} loops; new {new_pairs} pairs, {new_loops} loops; inside original {old_in}, new {new_in}")

if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
