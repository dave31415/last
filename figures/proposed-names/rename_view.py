"""Copy a generated viewer page with proposed names put in place of the current ones.

Usage: python3 rename_view.py <names.json> <in.html> <out.html>
names.json maps a current node id (dotted, e.g. "readers.membership.sessions") to its new short name.
Only what is shown changes: each node's name, and the part paths ports use in their explanations.
Ids stay as they are, so the page works the same.
"""
import json, re, sys
from pathlib import Path

names = json.loads(Path(sys.argv[1]).read_text())
html = Path(sys.argv[2]).read_text()
m = re.search(r'const DATA\s*=\s*', html)
data, end = json.JSONDecoder().raw_decode(html[m.end():])
nodes = {n["id"]: n for n in data["nodes"]}

def new_path(slash_path):
    """'readers/membership/accounts' -> 'users/account_management/identity_and_access'."""
    if slash_path == "outside":
        return slash_path
    parts, out = slash_path.split("/"), []
    for i in range(len(parts)):
        nid = ".".join(parts[: i + 1])
        out.append(names.get(nid, parts[i]))
    return "/".join(out)

missing = [k for k in names if k not in nodes]
if missing:
    sys.exit(f"not in the tree: {missing}")
for n in data["nodes"]:
    if n["id"] in names:
        n["name"] = names[n["id"]]
    for k in ("senders", "receivers", "replyTo"):
        if k in n:
            n[k] = [new_path(p) for p in n[k]]
data["title"] = data["title"] + " (proposed names)"

payload = json.dumps(data).replace("</", "<\\/")
out = html[: m.end()] + payload + html[m.end() + end :]
out = re.sub(r"<title>(.*?)</title>", lambda t: f"<title>{t.group(1)} (proposed names)</title>", out, count=1)
Path(sys.argv[3]).write_text(out)
print(f"wrote {sys.argv[3]}: {sum(1 for k in names)} names changed")
