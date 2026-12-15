"""Embed an extracted graph into the viewer. Usage: python3 build.py <graph.json> <out.html>"""
import json, sys
from pathlib import Path

data = json.loads(Path(sys.argv[1]).read_text())
tpl = (Path(__file__).parent / "template.html").read_text()
payload = json.dumps(data).replace("</", "<\\/")
html = tpl.replace("/*DATA*/null", payload).replace("__TITLE__", data["title"])
Path(sys.argv[2]).write_text(html)
print(f"wrote {sys.argv[2]} ({len(html)//1024} KB)")
