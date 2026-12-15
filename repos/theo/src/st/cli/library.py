"""Finding and reading the books: topic, works, search, toc, read, find, near, sources, cite, term."""

from __future__ import annotations

from typing import Optional

import typer

from st import catalog, licence, topic_cache
from st import rerank as R
from st import topics as T
from st.index import glossary as G
from st.index import query as Q
from st.index import vectors as V
from st.render import node_markdown
from st.rerank import rerank_hits
from st.cli.app import _db, _judge, _settings, _size, app


@app.command()
def topic(ctx: typer.Context,
          name: Optional[str] = typer.Argument(None, help="Topic ID or name (omit to list the topics)"),
          works: Optional[str] = typer.Option(None, "--works", "-w", help="Comma-separated work IDs"),
          category: str = typer.Option("all", "--category", "-c", help="Shelves, comma-separated, or 'all'"),
          tag: Optional[str] = typer.Option(None, "--tag", "-t"),
          k: int = typer.Option(3, "--k", "-k", help="Passages per work"),
          threshold: float = typer.Option(0.5, "--threshold", help="Least Jev probability to list a passage")):
    """Each work's passages on a topic from the topic map (data/loci.yaml), judged by Jev.

    Finds candidates with the topic's definition and its synonyms (the books' own words, old and
    new), then keeps those Jev judges to treat the subject itself. Without a name, lists the topics."""
    loci, all_topics = T.load()
    if not name:
        for locus in loci:
            typer.echo(f"\n## {locus['name']}")
            for t in locus["topics"]:
                typer.echo(f"- **{t['id']}**: {t['name']}")
        return
    t = T.lookup(name)
    settings = _settings(ctx)
    if not V.available(settings.index_db):
        typer.echo("**`st topic` needs the vectors, which are out of date:** run `uv run st index`.")
        raise typer.Exit(1)
    # The agent often runs the same topic again to see more of it (| sed -n 70,200p), and working
    # one out takes seconds: a finished result is kept, and a repeat is served from it.
    kept = topic_cache.folder(settings.data)
    key = topic_cache.key(settings.index_db, t.id, works, category, tag, k, threshold, settings.hidden)
    if (saved := topic_cache.get(kept, key)) is not None:
        typer.echo(saved, nl=False)
        return
    out: list[str] = []
    complete = _topic_text(_db(ctx), _judge(ctx), t, works, category, tag, k, threshold, out)
    text = "".join(out)
    typer.echo(text, nl=False)
    topic_cache.put(kept, key, text, complete)


def _topic_text(db: Q.Connection, judge: R.Judge, t, works, category, tag, k, threshold,
                out: list[str]) -> bool:
    """`st topic`'s output, into `out`; False if it is incomplete (failed Jev judgments: it is
    kept only briefly)."""
    def echo(s: str = "") -> None:
        out.append(s + "\n")
    cats = None if category == "all" else category.split(",")
    pairs, failed = T.find(db, judge, t, works.split(",") if works else None, cats, tag.split(",") if tag else None,
                           k=k, threshold=threshold)
    echo(f"# {t.name}\n\n{t.definition}\n")
    if failed:
        echo(f"**Note: {failed} Jev judgments failed**; those candidates are left out.\n")
    if not pairs:
        echo("No passage reaches the threshold. Try `st search` with other words.")
        return not failed
    cat_of = {w["id"]: w["category"] for w in Q.works(db)}
    rank = {c: i for i, c in enumerate(catalog.category_order())}
    shelves: dict[str, list] = {}
    for h, p in pairs:
        shelves.setdefault(cat_of.get(h.work_id, "?"), []).append((h, p))
    for cat in sorted(shelves, key=lambda c: rank.get(c, len(rank))):
        echo(f"## {cat}")
        for h, p in shelves[cat]:
            mark = f"jev {p:.2f}" if p is not None else "not judged (kept local)"
            echo(f"- `{h.node_id}` ({h.level}, {_size(h.words)}) — {h.cite} · {mark}")
            echo(f"  {h.path}")
        echo("")
    return not failed


@app.command()
def works(ctx: typer.Context):
    """List the works in the library."""
    db = _db(ctx)
    cat = None
    for w in Q.works(db):
        if w["category"] != cat:
            cat = w["category"]
            typer.echo(f"\n## {cat}")
        by = f"{w['author']}, " if w["author"] else ""
        typer.echo(f"- **{w['id']}** — {by}*{w['title']}* ({w['year']}); {w['tradition']}")
        tags = f"  [{w['tags']}]" if w["tags"] else ""
        typer.echo(f"  {w['page_note']}{tags}")


def rerank_search(db: Q.Connection, judge: R.Judge, query, works, within, k, include_apparatus, cats,
                  tags, pool: int = 400):
    """Hybrid candidates, pooled round-robin across works (every work's best candidate first),
    then judged by Jev. Returns [(Hit, probability or None)]."""
    cand = V.hybrid_search(db, query, works, within, max(k * 3, 5), include_apparatus, cats, tags)
    rank_in_work: dict[str, int] = {}
    order = []
    for h in cand:
        rank_in_work[h.work_id] = rank_in_work.get(h.work_id, 0) + 1
        order.append((rank_in_work[h.work_id], -h.score, h))
    cand = [h for *_, h in sorted(order, key=lambda t: (t[0], t[1]))][:pool]
    return rerank_hits(db, judge, query, cand, k, threads=16)


@app.command()
def search(
    ctx: typer.Context,
    query: str,
    works: Optional[str] = typer.Option(None, "--works", "-w", help="Comma-separated work IDs"),
    within: Optional[str] = typer.Option(None, help="Only inside this node's subtree"),
    k: int = typer.Option(3, "--k", "-k", help="Results per work"),
    all_: bool = typer.Option(False, "--all", help="Include study aids / apparatus"),
    category: Optional[str] = typer.Option(None, "--category", "-c",
                                 help="Folder(s) under texts/, comma-separated: theology, theology/systematic, "
                                      "standards, standards/confessions, apologetics, history, practical, "
                                      "ministry, commentaries, reference, background, fathers — or 'all'. Default: theology "
                                      "(all categories when --tag is given). Ignored with --works/--within."),
    tag: Optional[str] = typer.Option(None, "--tag", "-t", help="Only works with any of these tags (comma-separated)"),
    keyword: bool = typer.Option(False, "--keyword", help="Keyword (BM25) ranking only, without vectors"),
    rerank: bool = typer.Option(False, "--rerank", "-r",
                                help="Rerank candidates with Jev (TypeSafe): best for plain-English questions"),
    pool: int = typer.Option(400, "--pool", help="With --rerank: most candidates sent for judging"),
):
    """Search, balanced across works (top K nodes per work).

    Default ranking fuses keyword (BM25) and local vector similarity, so a question in everyday
    words finds passages that use the books' vocabulary. A query that is just a Bible reference
    lists sermons on that text, then passages citing it. --rerank asks Jev whether each candidate
    actually addresses the question (copyrighted works are not sent and keep their order)."""
    category = category or ("all" if tag else "theology")
    cats = None if category == "all" else category.split(",")
    wl = works.split(",") if works else None
    tl = tag.split(",") if tag else None
    use_vectors = not keyword and V.available(_settings(ctx).index_db)
    db = _db(ctx)
    probs: list = []
    if rerank and use_vectors and not Q._refs(query):
        judge = _judge(ctx)
        pairs = rerank_search(db, judge, query, wl, within, k, all_, cats, tl, pool)
        hits, probs = [h for h, _ in pairs], [p for _, p in pairs]
        n_err, first = judge.failures
        if n_err:
            typer.echo(f"**Note: {n_err} of the Jev judgments failed** ({first}). Those candidates keep "
                       "their search order, marked *not judged*.\n")
    elif use_vectors:
        hits = V.hybrid_search(db, query, wl, within, k, all_, cats, tl)
    elif rerank and not keyword and not Q._refs(query):
        typer.echo("**Note: --rerank was not applied.** The vectors are out of date with the index, so this "
                   "is keyword search only. Run `uv run st index` to fix it.\n")
        hits = Q.search(db, query, wl, within, k, all_, cats, tl)
    else:
        hits = Q.search(db, query, wl, within, k, all_, cats, tl)
    if not hits:
        typer.echo("No matches.")
        return
    for i, h in enumerate(hits):
        p = probs[i] if probs else None
        why = "licence keeps it from judges" if probs and not licence.may_send(h.work_id, "judges") else "not judged"
        tagp = f" · jev {p:.2f}" if p is not None else (f" · not reranked ({why})" if probs else "")
        typer.echo(f"- `{h.node_id}` ({h.level}, {_size(h.words)}) — {h.cite}{tagp}")
        typer.echo(f"  {h.path}")
        typer.echo(f"  > {h.snippet}")


@app.command()
def toc(ctx: typer.Context, node: str, depth: int = typer.Option(1, "--depth", "-d")):
    """Outline of a work or node: children with sizes (and summaries, when present)."""
    db = _db(ctx)
    w = Q.work(db, node)
    if w:
        typer.echo(f"# {w['author']}, {w['title']}")
    else:
        n = Q.get(db, node)
        typer.echo(f"# {Q.path_str(db, node)}  ({_size(n['total_words'])}; own text {_size(n['own_words'])})")

    def show(nid: str, d: int, indent: str):
        for c in Q.children(db, nid):
            extra = f" — {c['summary']}" if c["summary"] else ""
            kind = f" [{c['kind']}]" if c["kind"] != "body" else ""
            pages = f", p. {c['page_start']}" if c["page_start"] else ""
            typer.echo(f"{indent}- `{c['id']}` {c['heading']} ({_size(c['total_words'])}{pages}){kind}{extra}")
            if d > 1:
                show(c["id"], d - 1, indent + "  ")

    show(node, depth, "")


@app.command()
def read(ctx: typer.Context, node: str, max_words: int = typer.Option(3000, "--max-words", "-m"),
         pages: bool = typer.Option(False, "--pages", help="Keep <!-- p.N --> page markers")):
    """Read a node. Includes its children if the whole fits in --max-words;
    otherwise shows its own text plus the outline of its children."""
    typer.echo(node_markdown(_db(ctx), node, max_words, pages))


@app.command()
def find(ctx: typer.Context,
         query: str = typer.Argument(..., help='Words (all must appear) and/or "an exact phrase"'),
         within: str = typer.Option(..., "--within", "-i", help="Node or work ID to look inside, or 'all' for the whole library"),
         limit: int = typer.Option(5, "--limit", "-n"),
         word: bool = typer.Option(False, "--word", "-W", help="Whole words only: 'Paris' without 'parish'")):
    """Find the paragraphs inside a section (or a whole work) that contain a phrase or words,
    with their section ID, page and citation. Use it instead of grep for long sections.
    Words match as prefixes ('predestinat') unless --word is given."""
    db = _db(ctx)
    total, hits = Q.find(db, query, within, limit, whole_words=word)
    if not hits:
        typer.echo(f"No paragraph in `{within}` contains that.")
        return
    typer.echo(f"{total} matching paragraph{'s' if total != 1 else ''} in `{within}`"
               + (f" (showing {len(hits)}; use -n for more)" if total > len(hits) else "") + "\n")
    for nid, page, excerpt in hits:
        typer.echo(f"- `{nid}` — {Q.cite(db, nid, page)}")
        typer.echo(f"  > {excerpt}\n")


@app.command()
def near(ctx: typer.Context, node: str):
    """Parent, previous and next sibling of a node."""
    db = _db(ctx)
    n = Q.get(db, node)
    sib = Q.children(db, n["parent_id"])
    i = [s["id"] for s in sib].index(node)
    par = Q.node(db, n["parent_id"])
    typer.echo(f"- parent: `{n['parent_id']}` {par['heading'] if par else '(work)'}")
    if i > 0:
        typer.echo(f"- previous: `{sib[i-1]['id']}` {sib[i-1]['heading']} ({_size(sib[i-1]['total_words'])})")
    if i + 1 < len(sib):
        typer.echo(f"- next: `{sib[i+1]['id']}` {sib[i+1]['heading']} ({_size(sib[i+1]['total_words'])})")


@app.command()
def sources(ctx: typer.Context, nodes: list[str] = typer.Argument(..., help="Node IDs")):
    """A readable Sources list: one bullet per node with author, book, headings and pages."""
    db = _db(ctx)
    for n in nodes:
        typer.echo(f"- {Q.source_line(db, n)}")


@app.command()
def cite(ctx: typer.Context, node: str):
    """Citation for a node in the author's own divisions."""
    db = _db(ctx)
    Q.get(db, node)
    typer.echo(Q.cite(db, node))


@app.command()
def term(ctx: typer.Context,
         name: Optional[str] = typer.Argument(None, help="A term, one of its other forms, or its ID: 'infralapsarian' (omit to list them)")):
    """A theological or biblical term defined in the library's own words (the glossary,
    data/glossary.yaml): every definition, with its citation and node, and related terms. Quote
    one to define a term in an answer, or link the term as [term](#term:ID)."""
    db = _db(ctx)
    if not name:
        terms = G.terms(db)
        for grp, label in G.GROUPS.items():
            here = [t for t in terms if t["group"] == grp]
            if here:
                typer.echo(f"\n## {label}\n" + ", ".join(f"{t['term']} (`{t['id']}`)" for t in here))
        return
    t = G.resolve(db, name)
    if not t:
        found = G.search(db, name)
        if not found:
            raise SystemExit(f"No glossary term {name!r}. Try `st search`, or `st term` for the list.")
        typer.echo(f"No glossary term is called {name!r}. Close:")
        for f in found:
            typer.echo(f"- `{f['id']}` {f['term']}")
        return
    aka = f"; also {', '.join(t['aka'])}" if t["aka"] else ""
    typer.echo(f"# {t['term']} (`{t['id']}`; {t['group_name']}{aka})\n")
    for d in t["defs"]:
        typer.echo(f"- {d['cite']} — `{d['node']}`")
        typer.echo(f"  > “{d['quote']}”\n")
    if t["related"]:
        typer.echo("Related: " + ", ".join(f"{r['term']} (`{r['id']}`)" for r in t["related"]))
