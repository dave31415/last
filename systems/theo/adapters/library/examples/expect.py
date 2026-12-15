"""What the original's rules give on many inputs, as JSON, for comparing the library adapter against.

The original's code must be run without writing anything into the original's folder, so make a
scratch copy first: the snapshot's `src/` (repos/theo/src), the original's `catalog.yaml` beside
it, and its `data/book_intros.yaml` under `data/`. Then, from anywhere:

    PYTHONDONTWRITEBYTECODE=1 PYTHONPATH=<scratch>/src python3 -B expect.py <index> <expected.json>
    cargo run --example compare -- <data folder> <expected.json>

It needs PyYAML. On 2026-12-15 the adapter agreed on all 2,639 comparisons.
"""
import json, sqlite3, sys
from st import bible
from st.index import query as Q, passages
db = sqlite3.connect(f"file:{sys.argv[1]}?immutable=1", uri=True)
db.row_factory = sqlite3.Row
typed = ["john 3 16", "jn 3v16", "joihn 3 16", "first corinthians 13 4", "romans", "Rom. 5:12-21", "1 Cor 13", "John 3:16, 18; 4:24",
         "Gen 1:1-2:3", "Ps. 23.1", "Isa 52-53", "Jude 3", "revelations 21", "what is grace", "2 tim 3:16", "II Tim. 3:16", "1cor 13",
         "song of songs 2", "cant 2:1", "philipp 2 5", "mathew 5", "phil 2:5-11", "philem 6", "obadiah 4", "3 john 4", "ps 119:105",
         "psalm 23", "psalms 23", "rev 21:1-4", "apoc 1", "acts 2:38", "ac 2", "jud 5", "jude 5", "judges 5", "eccl 3:1", "qoh 1",
         "1 sam 17", "i samuel 17", "second kings 2", "2nd peter 1:3", "heb. 11:1ff", "matt 5:3-12", "mk 1:1", "luk 2", "john chapter 3",
         "John chapter 3 verse 16", "gen 1 1", "exodus 20 vs 3", "ex 20:3", "deut. 6:4", "dt 6", "josh 1:8", "job 19:25", "prov 3:5-6",
         "isaiah 53", "jer 31:31-34", "lam 3:22", "ezek 37", "dan 9:24", "hos 6:6", "joel 2:28", "amos 5:24", "jonah 2", "mic 6:8",
         "nah 1", "hab 2:4", "zeph 3:17", "hag 2", "zech 9:9", "mal 3:1", "rom 8 28", "galatians 2 20", "eph 2:8-9", "col 1:15",
         "1 thess 4:13", "2 thess 2", "titus 3:5", "james 2:14-26", "1 pet 3:15", "2 pet 3:9", "1 john 4:8", "2 john 1", "grace", "x",
         "the doctrine of election", "john", "ruth", "john 3:16-4:2", "john 3-16", "1 jn 5:7", "numb 6:24", "gn 3:15", "Romans 9; 11", "Rom 3:23a"]
out = {"understand": {}, "cite": {}, "source": {}, "on": {}, "intros": {}}
for t in typed:
    r = bible.resolve(t)
    first = None
    if r:
        ref = bible._verses_of_one_chapter(bible.parse(r[0]))[0]
        o = [n for n, _ in bible.BOOKS].index(ref.book) + 1
        if db.execute("select 1 from verses where version='kjv' and book_ord=? and chapter=? limit 1", (o, ref.ch1)).fetchone():
            first = str(ref)
    out["understand"][t] = first
for (nid,) in db.execute("select id from nodes where rowid % 97 = 0").fetchall():
    out["cite"][nid] = Q.cite(db, nid)
    out["source"][nid] = Q.source_line(db, nid)
refs = ["Romans 8:28", "Romans 8", "John 3:16", "Genesis 1", "Psalm 23", "Isaiah 53:5", "Matthew 5:1-12", "Ephesians 2:8-9", "Hebrews 11",
        "Revelation 21", "Daniel 9:24", "1 John 5:1", "Acts 2", "Jude 1:3", "Exodus 20:1-17", "Galatians 2:20", "Job 19:25", "Luke 15"]
for ref in refs:
    out["on"][ref] = [r["id"] for r in Q.passage_listing(db, bible.parse(ref)[:1])]
for name, _ in bible.BOOKS:
    out["intros"][bible.DISPLAY[name]] = {"intros": passages.book_intros(db, name), "dictionary": passages.dictionary_entries(db, name),
                                          "sections": [list(s) for s in passages.sections(db, name)]}
json.dump(out, open(sys.argv[2], "w"), ensure_ascii=False, indent=0, sort_keys=True)
print({k: len(v) for k, v in out.items()})
