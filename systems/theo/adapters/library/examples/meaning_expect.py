"""What the original's reader search (`theo.search.library`, by words and meaning) finds for a list of
searches, as JSON, for comparing the library adapter's search against (`meaning_run.rs` beside this
file runs the same list through the adapter). Also the original's query vectors (`--embed`), and
its agent's `st search` with the vectors (through `st_expect.py`).

The original's code must be run without writing anything into the original's folder, so make a
scratch copy first: its `src/` and installed libraries (`.venv/lib/python3.12/site-packages`),
its `catalog.yaml` beside `src/`, the small `data/*.yaml` under `data/`, and links
`data/theology.db` and `data/vectors` to the library being compared. The model is found in the
library's `models/bge-small-en-v1.5` (the original's fastembed would otherwise download it):

    ST_DATA=<scratch>/data PYTHONDONTWRITEBYTECODE=1 python3 -I meaning_expect.py <scratch> <library> --sample <cases.json>
    ST_DATA=<scratch>/data PYTHONDONTWRITEBYTECODE=1 python3 -I meaning_expect.py <scratch> <library> <cases.json> <expected.json>
    cargo run --release --example meaning_run -- <library> <cases.json> <got.json>
    python3 meaning_expect.py - - --compare <expected.json> <got.json> <cases.json>

The agent's `st search`, with the vectors: `--st` runs `st_expect.py`'s list of commands with the
original's model found as above (ST_DIRECT=1 as well); `st_run.rs` and `st_expect.py --compare` as usual.

    ST_DIRECT=1 ST_DATA=<scratch>/data PYTHONDONTWRITEBYTECODE=1 python3 -I meaning_expect.py <scratch> <library> --st <commands.json> <expected.json>
"""
import json, sys, time

SCRATCH, LIBRARY = sys.argv[1], sys.argv[2]
SHOW = 12          # differences printed by --compare
if SCRATCH != "-":
    sys.path[:0] = [SCRATCH + "/site", SCRATCH + "/src"]


def use_local_model():
    """fastembed's model from the library's folder, not downloaded: nothing else changes."""
    from functools import lru_cache
    from fastembed import TextEmbedding
    from st.index import vectors as V
    V._model = lru_cache(maxsize=1)(lambda: TextEmbedding(V.MODEL, threads=1, specific_model_path=LIBRARY + "/models/bge-small-en-v1.5"))


def sample(out):
    import random, sqlite3
    random.seed(7)
    db = sqlite3.connect(f"file:{LIBRARY}/theology.db?immutable=1", uri=True)
    topics = json.load(open(LIBRARY + "/topics.json"))
    terms = [r[0] for r in db.execute("select term from glossary order by term")]
    headings = [r[0] for r in db.execute("select heading from nodes where kind='body' and length(heading) between 12 and 80 and rowid % 211 = 0")]
    names = [t["name"] for l in topics["loci"] for t in l["topics"]]
    definitions = [t["definition"][:120] for l in topics["loci"] for t in l["topics"]]
    asked = ["the prodigal son", "what happens when we die", "is it wrong to doubt", "how should I pray when God seems silent",
             "why does God allow suffering", "can a Christian lose their salvation", "what is the gospel", "does baptism save",
             "God's love for sinners", "comfort for those who grieve", "how to read the Bible", "the meaning of the Lord's supper",
             "were the apostles infallible", "what did Jesus mean by born again", "the church and the state", "forgiving those who hurt us",
             "fear of death", "the end of the world", "angels and demons", "work and calling", "Sunday rest", "money and greed",
             "pride and humility", "the image of God in man", "free will and God's sovereignty", "does God change his mind",
             "infant baptism", "the virgin birth", "miracles today", "the problem of evil", "is hell eternal", "heaven",
             "\"state of grace\"", "\"means of grace\"", "\"covenant of works\"", "Rom 8:28", "John 3:16", "Psalm 23", "x", "the",
             "justification sanctification difference", "Christ's descent into hell", "Mary mother of God", "the pope antichrist",
             "assurance faith feeling", "love of neighbour", "marriage divorce remarriage", "the Holy Spirit's work in conversion"]
    queries = asked + random.sample(terms, min(110, len(terms))) + random.sample(names, min(90, len(names))) + random.sample(headings, min(90, len(headings))) + random.sample(definitions, min(40, len(definitions)))
    shelves = ["theology", "commentaries", "standards", "practical", "fathers"]
    works = [r[0] for r in db.execute("select id from works order by id")]
    authors = ["John Calvin", "John Owen", "Jonathan Edwards", "Augustine of Hippo", "Matthew Henry"]
    within = ["hodge.vol3", "calvin_inst.3", "berkhof.part4", "wcf", "owen_mortification"]
    cases = []
    for i, q in enumerate(queries):
        base = {"q": q, "shelf": "", "author": "", "work": "", "within": "", "k": 3, "limit": 25}
        for owner in (True, False):
            cases.append(base | {"owner": owner})
        if i % 4 == 0:
            cases.append(base | {"owner": i % 8 == 0, "shelf": shelves[i % len(shelves)]})
        if i % 6 == 1:
            cases.append(base | {"owner": True, "author": authors[i % len(authors)], "k": 5})
        if i % 7 == 2:
            cases.append(base | {"owner": False, "work": works[i % len(works)], "k": 10})
        if i % 9 == 3:
            cases.append(base | {"owner": True, "within": within[i % len(within)], "k": 6})
        if i % 11 == 4:
            cases.append(base | {"owner": False, "k": 1, "limit": 60})
    json.dump(cases, open(out, "w"), ensure_ascii=False)
    print(len(cases), "searches from", len(queries), "queries")


def expect(cases_file, out):
    use_local_model()
    from pathlib import Path
    from st import licence
    from st.index.database import IndexDb
    from theo import search as S
    index = IndexDb(Path(LIBRARY) / "theology.db")
    dbs = {owner: index.connect(frozenset(licence.hidden(owner))) for owner in (True, False)}
    results = []
    for c in json.load(open(cases_file)):
        q = " ".join(c["q"].split())[:300]
        began = time.time()
        ref = None if c["within"] or c["work"] else S.reference(q)
        if ref:
            found = {"kind": "reference", "ref": ref}
        else:
            r = S.library(dbs[c["owner"]], q, c["shelf"], c["author"], c["work"], c["within"], c["k"], max(1, min(c["limit"], 60)))
            found = {"kind": "library", "exact": r["exact"], "hits": [{
                "node_id": h["node_id"], "chunk_id": h["chunk_id"], "cite": h["cite"], "page": h["page"] or None, "path": h["path"],
                "snippet": h["snippet"]["text"], "marks": [list(m) for m in h["snippet"]["marks"]], "anchor": h["anchor"]} for h in r["hits"]]}
        found["ms"] = (time.time() - began) * 1000
        results.append(found)
    json.dump(results, open(out, "w"), ensure_ascii=False)
    print(len(results), "searches run")


def embed(queries_file, out):
    use_local_model()
    from st.index import vectors as V
    res = []
    for q in json.load(open(queries_file)):
        began = time.time()
        v = V.embed_query(q)
        res.append({"q": q, "tokens": V._model().model.tokenizer.encode(q).ids, "vector": [float(x) for x in v], "ms": (time.time() - began) * 1000})
    json.dump(res, open(out, "w"))
    print(len(res), "queries embedded")


def compare(expected, got, cases_file=None):
    exp, got = json.load(open(expected)), json.load(open(got))
    cases = json.load(open(cases_file)) if cases_file else [{}] * len(exp)
    tally = {"identical": 0, "same passages, same order": 0, "same passages, other order": 0, "other passages": 0}
    top5, shown, kinds = [], 0, 0
    for c, e, g in zip(cases, exp, got):
        if e["kind"] != g["kind"]:
            kinds += 1
            continue
        if e["kind"] == "reference":
            tally["identical" if e["ref"] == g["ref"] else "other passages"] += 1
            continue
        strip = lambda hits: [{k: v for k, v in h.items()} for h in hits]
        en, gn = [h["node_id"] for h in e["hits"]], [h["node_id"] for h in g["hits"]]
        if strip(e["hits"]) == strip(g["hits"]) and e["exact"] == g["exact"]:
            tally["identical"] += 1
        elif en == gn:
            tally["same passages, same order"] += 1
        elif sorted(en) == sorted(gn):
            tally["same passages, other order"] += 1
        else:
            tally["other passages"] += 1
        if en[:5] or gn[:5]:
            top5.append(len(set(en[:5]) & set(gn[:5])) / max(len(en[:5]), len(gn[:5])))
        if en != gn and shown < SHOW:
            shown += 1
            print("DIFFERS:", c.get("q"), {k: v for k, v in c.items() if k != "q" and v not in ("", 3, 25)})
            print("   original:", en[:8])
            print("   here:    ", gn[:8])
    print(tally, "kind differs:", kinds)
    print(f"top-5 overlap: mean {sum(top5) / len(top5):.4f}; all five the same in {sum(1 for x in top5 if x == 1)} of {len(top5)}")
    ms = lambda rs: sorted(r["ms"] for r in rs)
    for who, rs in (("original", exp), ("here", got)):
        t = ms(rs)
        print(f"{who}: median {t[len(t) // 2]:.0f} ms, 90% {t[len(t) * 9 // 10]:.0f} ms, max {t[-1]:.0f} ms")


if __name__ == "__main__":
    if sys.argv[3] == "--sample":
        sample(sys.argv[4])
    elif sys.argv[3] == "--st":
        use_local_model()
        import os
        sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
        import st_expect
        st_expect.expect(sys.argv[4], sys.argv[5])
    elif sys.argv[3] == "--embed":
        embed(sys.argv[4], sys.argv[5])
    elif sys.argv[3] == "--compare":
        compare(sys.argv[4], sys.argv[5], sys.argv[6] if len(sys.argv) > 6 else None)
    else:
        expect(sys.argv[3], sys.argv[4])
