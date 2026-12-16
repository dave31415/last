"""What the original's `st` prints for a list of commands, as JSON, for comparing the agent's
lookups here against (`st_run.rs` beside this file runs the same list through the adapter).

The original's code must be run without writing anything into the original's folder, so make a
scratch copy first: its `src/`, its `catalog.yaml` beside that, the small `data/*.yaml` files
under `data/`, and a link `data/theology.db` to the index being compared. Without the vectors
both search by words; with them (a link `data/vectors`), run this through `meaning_expect.py --st`,
which finds the original's model in the library's folder. Then, from anywhere:

    ST_DIRECT=1 ST_DATA=<scratch>/data PYTHONDONTWRITEBYTECODE=1 PYTHONPATH=<scratch>/src:<the original's installed libraries> \
        python3 -B st_expect.py <commands.json> <expected.json>
    cargo run --release --example st_run -- <data folder> <commands.json> <got.json>
    python3 st_expect.py --compare <expected.json> <got.json>

`commands.json` is a list of {"argv": [...], "hide": [...]}; `st_expect.py --sample <index> <commands.json>`
writes one. What a command prints is its output and its errors together, in the order they come.
"""
import io, json, sqlite3, sys


def sample(index, out):
    db = sqlite3.connect(f"file:{index}?immutable=1", uri=True)
    cmds = []
    def add(*argv, hide=()):
        cmds.append({"argv": list(argv), "hide": list(hide)})
    nodes = [r[0] for r in db.execute("select id from nodes where rowid % 397 = 0")]
    works = [r[0] for r in db.execute("select id from works order by id")]
    readers = ["wcf", "wsc", "wlc"]                 # what a reader who is not the owner is not shown
    owners = ["wcf1647", "wsc1647", "wlc1647"]      # what the owner is not shown
    for i, n in enumerate(nodes):
        add("near", n); add("cite", n); add("toc", n)
        add("read", n, hide=readers if i % 2 else owners)
        if i % 5 == 0: add("read", n, "-m", "400")
        if i % 7 == 0: add("toc", n, "-d", "2")
    for i in range(0, len(nodes), 4):
        add("sources", *nodes[i:i + 4])
    for w in works:
        add("toc", w, hide=owners)
    for w in works[::9]:
        add("toc", w, "-d", "2")
    add("works"); add("works", hide=readers); add("works", hide=owners)
    add("bibles"); add("term"); add("term", hide=readers); add("topic")
    for t, in db.execute("select id from glossary"):
        add("term", t, hide=owners)
    for t in ["infralapsarian", "grace", "nosuch", "supra", "Lord's Supper", "ordo salutis", "elect", "justif", "sacrament"]:
        add("term", t, hide=readers)
    queries = ["justification by faith", "does God change his mind", "immutability", "\"state of grace\"", "effectual calling", "perseverance of the saints",
               "Rom 5:12", "1 John 5:1", "John 3:16", "Ps 70", "federal headship", "the heathen", "covenant of works", "baptism of infants", "Lord's supper",
               "assurance of salvation", "mortification of sin", "problem of evil", "Hittites", "temple in Jesus' day", "predestination AND reprobation",
               "imputation", "sabbath", "prayer", "union with Christ", "Trinity", "x", "zzzqqq", "Gen 1:1", "Romans 9"]
    for i, q in enumerate(queries):
        add("search", q, "--keyword", hide=readers if i % 2 else owners)
        add("search", q, "--keyword", "-c", "all", "-k", "1", hide=readers)
        add("search", q, "--keyword", "-c", "standards", "-k", "2", hide=owners)
        add("search", q, "--keyword", "-w", "wcf,wlc,wsc")
        add("search", q, "--keyword", "-w", "wcf,wlc,wsc", hide=readers)
        add("search", q, "--keyword", "-c", "commentaries,sermons", "-k", "1")
        add("search", q, "--keyword", "-t", "lutheran")
        add("search", q, "--keyword", "--within", "hodge.vol3", "-k", "5")
        add("search", q, "--keyword", "-c", "theology/systematic", "--all")
        add("bible-search", q); add("bible-search", q, "-v", "kjv,bsb", "-k", "3"); add("bible-search", q, "-v", "all", "-k", "20")
    finds = [("alone instrument", "wcf.11"), ("\"alone instrument\"", "wcf"), ("justif", "wcf"), ("predestinat", "hodge.vol1"), ("\"free will\" grace", "calvin_inst"),
             ("Paris", "schaff_hcc8"), ("covenant works", "wcf1647"), ("faith", "wsc"), ("nothing-here-zz", "wcf"), ("grace", "nosuch"), ("regeneration", "berkhof.part4"),
             ("\"means of grace\"", "all"), ("immutab", "strong"), ("the", "wsc.q1"), ("Antioch Orontes", "all")]
    for q, i in finds:
        add("find", q, "-i", i); add("find", q, "-i", i, "-n", "2", hide=readers); add("find", q, "-i", i, "-W", hide=owners)
    refs = ["Rom 8:28", "Romans 8", "John 3:16", "John 3:16-18", "Gen 1:1", "Genesis 1", "Ps 23", "Ps. 23.1", "Isa 53:5", "Matt 5:1-12", "Eph 2:8-9", "Heb 11", "Rev 21",
            "Dan 9:24", "1 John 5:1", "1 John 5:7", "Acts 8:37", "Acts 2", "Jude 3", "Exod 20:1-17", "Gal 2:20", "Job 19:25", "Luke 15", "Rom 9:11", "Rom. 5:12-21",
            "John 3:16, 18; 4:24", "Gen 1:1-2:3", "Matt 17:21", "Ps 116:12", "Ps 147", "Mal 4:1", "Obadiah 4", "3 John 4", "Foo 3", "what is grace", "John 3:x",
            "John 15:5; 1 Cor. 6:17; Gal. 2:20", "Romans 3:21-26", "Hab 2:4", "James 2:14-26", "Phil 2:5-11", "Rom 3:25", "Titus 3:5", "2 Tim 3:16", "Heb 6:4-6", "Zzz 1:1"]
    for i, r in enumerate(refs):
        add("verse", r); add("verse", r, "-v", "all"); add("verse", r, "-v", "bsb,lxx_en,sblgnt", "-m", "3"); add("verse", r, "-v", "zzz")
        add("commentary", r, hide=readers); add("commentary", r, "--no-sermons", "-k", "1"); add("commentary", r, "-k", "10", hide=owners)
        add("cited", r, hide=readers); add("cited", r, hide=owners); add("cited", r, "--kind", "proof"); add("cited", r, "-c", "standards", "-k", "10", hide=readers)
        add("cited", r, "--kind", "text", "-c", "theology,commentaries", "-k", "1"); add("cited", r, "--kind", "bad")
        add("places", r); add("people", r); add("events", r)
    for b in ["Romans", "1 Cor", "Psalms", "Gen", "Hebrews", "Revelation", "Jude", "Song of Songs", "Nope", "Matthew", "Isaiah", "2 Kings", "Philemon", "Daniel"]:
        add("intros", b)
    for n in ["wcf.11.1", "wcf.11", "wsc.q1", "wlc.q109", "wcf.1", "wcf1647.11.1", "hc.ld23.q60", "belgic.22", "lbcf.11.1", "savoy.11", "hodge.vol1", "nosuch.1", "wcf", "dort.i.a7", "wsc.q33", "wcf.28", "wcf.3.3"]:
        add("proofs", n); add("proofs", n, "--refs-only", hide=readers); add("proofs", n, "-v", "bsb", hide=owners); add("proofs", n, "-v", "zz")
    for n in ["nosuch.1", "wcf", "nosuch"]:
        add("near", n); add("cite", n); add("toc", n); add("sources", "wcf.11.1", n); add("read", n, hide=readers)
    people = [r[0] for r in db.execute("select id from people where rowid % 61 = 0")] + ["Abraham", "Joseph", "Mary", "Zzz", "abraham_58", "Paul", "David", "Ruth", "Herod", "John"]
    for p in people:
        add("person", p); add("events", p)
    places = [r[0] for r in db.execute("select id from places where rowid % 47 = 0")] + ["Antioch", "Bethel", "Jerusalem", "Zzz", "philippi", "Red Sea", "Babylon", "Dan"]
    for p in places:
        add("place", p); add("events", p)
    for p in people[::2]:
        add("person", p, "--page"); add("person", p, "--page", "-v", "bsb", hide=readers)
    for p in places[::2]:
        add("place", p, "--page"); add("place", p, "--page", "-v", "asv", hide=readers)
    add("person", "Abraham", "--page", "-v", "zz"); add("place", "philippi", "--page", "-v", "zz")
    events = [r[0] for r in db.execute("select id from events where rowid % 13 = 0")] + ["council", "exodus-from-egypt", "zzzz", "fall"]
    for e in events:
        add("event", e)
    for q in ["-1050..-580", "1500..1650", "1050 BC..580 BC", "council", "Moses", "exile", "30..70", "zzzz"]:
        add("events", "--", q); add("events", "--kind", "church", "--", q); add("events", "-k", "period", "--", q)
    json.dump(cmds, open(out, "w"), ensure_ascii=False)
    print(len(cmds), "commands")


def expect(commands, out):
    import click, typer
    from st import settings as S
    from st.cli import app
    base = S.load()
    results = []
    for c in json.load(open(commands)):
        buf = io.StringIO()
        old = sys.stdout, sys.stderr
        sys.stdout = sys.stderr = buf
        how = "ok"
        try:
            import dataclasses
            app(c["argv"], prog_name="st", obj=dataclasses.replace(base, hidden=frozenset(c["hide"])), standalone_mode=False)
        except SystemExit as e:
            if e.code not in (None, 0) and not isinstance(e.code, int):
                buf.write(str(e.code) + "\n")
            how = "stop"
        except click.exceptions.Exit:
            how = "stop"
        except click.exceptions.UsageError as e:
            how = "usage"
        except Exception as e:
            how = "crash: " + type(e).__name__
        finally:
            sys.stdout, sys.stderr = old
        results.append({"argv": c["argv"], "hide": c["hide"], "text": buf.getvalue(), "how": how})
    json.dump(results, open(out, "w"), ensure_ascii=False)
    print(len(results), "commands run")


NOTE = "**Note:"


def compare(expected, got):
    exp, got = json.load(open(expected)), json.load(open(got))
    by = {}
    shown = 0
    for e, g in zip(exp, got):
        assert e["argv"] == g["argv"]
        cmd = e["argv"][0]
        tally = by.setdefault(cmd, {"same": 0, "differ": 0, "original_usage_or_crash": 0})
        if e["how"] == "usage" or e["how"].startswith("crash"):
            tally["original_usage_or_crash"] += 1
            continue
        if e["text"] == g["text"]:
            tally["same"] += 1
        else:
            tally["differ"] += 1
            if shown < int(sys.argv[4]) if len(sys.argv) > 4 else shown < 6:
                shown += 1
                el, gl = e["text"].split("\n"), g["text"].split("\n")
                at = next((i for i, (a, b) in enumerate(zip(el, gl)) if a != b), min(len(el), len(gl)))
                print("DIFFERS:", e["argv"], "hide", e["hide"], "line", at)
                print("   original:", repr("\n".join(el[at:at + 2]))[:400])
                print("   here:    ", repr("\n".join(gl[at:at + 2]))[:400])
    total = {"same": 0, "differ": 0, "original_usage_or_crash": 0}
    for cmd, t in sorted(by.items()):
        print(f"{cmd:14} same {t['same']:5}  differ {t['differ']:4}  not compared (the original stops on a fault of its own) {t['original_usage_or_crash']}")
        for k in total: total[k] += t[k]
    print("ALL", total)


if __name__ == "__main__":
    if sys.argv[1] == "--sample":
        sample(sys.argv[2], sys.argv[3])
    elif sys.argv[1] == "--compare":
        compare(sys.argv[2], sys.argv[3])
    else:
        expect(sys.argv[1], sys.argv[2])
