# Systematic Theology Library

A personal study tool that answers questions in systematic theology **from a library of source
texts**, citing the page or section. You can ask questions in a Claude Code session (study mode)
or through **Theo**, a web front end for a few invited readers. Its perspective is Reformed,
specifically that of the Presbyterian Church in America: the Westminster Standards, in the PCA's
text, are the confessional reference point. Other traditions are presented fairly for comparison.

The library includes:
- **Scripture:** 12 public-domain Bibles: the KJV, ASV, Revised Version, Geneva, Berean Standard,
  World English and Dutch Statenvertaling; the Greek TR and SBLGNT; the Hebrew WLC; and the
  Septuagint in Greek and in Brenton's English.
- **Standards:** the Westminster Standards (the PCA text, plus the 1647 text), the creeds, the
  Three Forms of Unity, the Scots, Second Helvetic, Thirty-Nine Articles, Savoy and 1689
  confessions, the Catechism for Young Children, and the 1645 Westminster Form of Government and
  Directory for Worship.
- **Systematic theology:** Calvin's *Institutes*, Hodge, Strong, Berkhof, Boyce, Bavinck and
  Grudem, Watson's *Body of Divinity* and Aquinas's *Summa*, with Arminius's *Works*, Edwards' *Freedom of the Will* and Owen's *Death of
  Death*.
- **Commentaries:** Calvin's commentaries (45 volumes), Matthew Henry and Jamieson-Fausset-Brown
  on the whole Bible, Barnes on the New Testament, Hodge on Ephesians and Wesley's *Notes*, looked up by passage.
- **Sermons:** Spurgeon's *Metropolitan Tabernacle Pulpit*, all 63 volumes (3,557 sermons).
- **Starter shelves:** reference, apologetics, history, practical divinity and ministry (Easton,
  Butler, Orr, Bavinck, Schaff's *Creeds* in three volumes, the Church Fathers, Owen, Edwards, Ryle, Wesley's sermons, Baxter,
  Spurgeon…).

How it fits together:
- **Each book keeps its own structure.** Hodge's volumes, parts and §s, the WCF's chapters and
  sections, Heidelberg's Lord's Days, and so on.
- **`st`** is a command-line tool over a SQLite full-text index plus local embeddings: search,
  outlines, reading, finding within a section, citations, Bible lookup, and commentaries and
  sermons on a passage.
- **Study mode** (`study/`) is a Claude Code session whose instructions say to answer from the
  books, cite everything, quote only verbatim, and keep general knowledge separate.
- **Theo** (`src/theo/`, `web/`) runs study mode behind a web interface: a FastAPI backend that
  drives each chat through the Claude Agent SDK, and a React client. It has invited accounts,
  saved conversations, answer feedback and an owner's usage page. Copyrighted works are shown
  only to the owner.

See `DESIGN.md` for the full design and `FRONTEND.md` for Theo.

## The texts are not in this repository

Some of the books are under copyright, so this repository holds only code and *recipes*.
`catalog.yaml` lists every work and source file with its URL, licence and checksum, and `st fetch`
downloads them from the original sites: CCEL, eBible.org, pcaac.org, spurgeongems.org, and pinned
GitHub collections.

Four books can't be downloaded and must be supplied by you, at the paths given in
`catalog.yaml`:

| Book | Why |
|---|---|
| Grudem, *Systematic Theology* | © Zondervan/IVP |
| Bavinck, *The Wonderful Works of God* (Monergism 2024 edition) | © 2024 |
| Strong, *Systematic Theology* (1907) and Boyce, *Abstract of Systematic Theology* (1887) | Public domain, but the PDFs' source wasn't recorded. The importers expect these particular files. |

Any book that's missing is simply skipped.

## Setup

Requirements: Python 3.12 with [uv](https://docs.astral.sh/uv/), Poppler (`pdftotext`, `pdfinfo`)
and [Claude Code](https://claude.com/claude-code). Theo also needs Node 20.

```sh
uv sync
uv run st fetch      # download the public sources into texts/ (~650 MB, mostly Spurgeon's PDFs)
                     # copy any user-supplied books into place, as listed by st fetch
uv run st ingest     # extract every work into data/books/
uv run st index      # build data/theology.db and the search embeddings (computed locally)
```

Optional: a TypeSafe API key (`TYPESAFE_API_KEY`) turns on relevance reranking
(`st search --rerank`) and `st topic`. Without it, ordinary search results are used.

## Use

```sh
cd study && claude                    # ask questions in plain language
```

Or browse by hand:

```sh
uv run st search "justification forensic" -k 2
uv run st search "mortify sin" -c practical
uv run st read wcf.11.1
uv run st find "secondary helps" -i calvin_inst.b1.ch8
uv run st verse "Rom 5:12" -v kjv,rv,geneva,sblgnt
uv run st commentary "Rom 5:12"       # commentaries and sermons on a passage
uv run st --help
```

Study mode saves each conversation to `conversations/` (not tracked). It records problems it
notices in `improvements/log.md`, which are reviewed and fixed in development sessions.

### Theo, the web front end

```sh
cd web && npm install && npm run build && cd ..
uv run theo user add NAME --owner     # the owner's account
uv run theo serve                     # http://127.0.0.1:8000
```

`theo serve --no-auth` skips sign-in on this machine, and `theo invite` creates an invitation for
someone else. For development, run `uv run theo serve --reload` and `npm run dev` in `web/`.
To deploy to a server, see `deploy/README.md`.

## Tests

```sh
uv run pytest tests
uv run ruff check src tests eval
cd web && npm test
```

CI runs all three.

## Licence

The code is proprietary: © 2026 Dryfe Sands, LLC, all rights reserved (see `LICENSE`). It may not be
copied or used without written permission. The source texts keep their own licences, recorded in
`catalog.yaml` and the READMEs under `texts/`. Notably, the SBL Greek New Testament is CC BY 4.0
(© 2010 Society of Biblical Literature and Logos Bible Software), the Reformed Standards
compendium is Apache-2.0, and the spurgeongems.org edition of Spurgeon's sermons is © its
publishers (Spurgeon's own text is public domain).
