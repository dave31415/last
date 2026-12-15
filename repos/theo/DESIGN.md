# Systematic Theology Study Assistant — Design

## 1. Goal

**Perspective:** the project is primarily focused on Reformed theology, from the perspective of the Presbyterian Church in America (PCA). The PCA's doctrinal standards (the Westminster Confession and Catechisms, in the PCA's own text) are the confessional reference point. Other traditions are represented fairly for comparison.

A personal study tool. You ask a question in systematic theology, and it answers **from the library in `texts/` only** (the systematic theologies, the confessions and catechisms, and the Bibles), citing author, work, section and page so you can go to the passage itself.

Example questions:

General questions:

- Why does evil exist?
- Where is heaven?
- Can people born before Christ be saved?

Specific to the books:

- "How does Hodge define justification, and how does Grudem's definition differ?"
- "What is the covenant of works? Who affirms it and who doesn't?"
- "Strong on the order of the decrees."
- "Is regeneration prior to faith? Summarize each author's position."

### Non-goals

- Answering from general knowledge. If the books don't address the question, the tool says so.
    It can make suggestions, possibly about adding sources but it is clear when something comes
    from memory and not the texts on file. 
- Redistributing copyrighted texts (Grudem is under copyright). A web front end for a few
  acquaintances, and perhaps more users later, is planned in phases in `FRONTEND.md`; copyrighted
  works will stay visible only to the owner.
- Pastoral counsel or devotional writing. The output is study notes with sources.

---

## 2. Corpus

| ID | Work | File | Format | Size | Structure available |
|---|---|---|---|---|---|
| `hodge` | Charles Hodge, *Systematic Theology*, 3 vols (1871–73) | `Hodge_Systematic-Theology_Vol-{1,2,3}.pdf` | PDF (CCEL / RenderX) | 2,182 pp, 1.06M words | PDF outline (136/154/108 entries); `§` section numbers in text |
| `strong` | A. H. Strong, *Systematic Theology* (1907) | `Strong_Systematic-Theology_Vol-1…3.html` | Project Gutenberg HTML (from TEI), 3 vols | 819K words | Real headings `<h1>`–`<h6>` (and `div.tei-head` below them); `[pg N]` markers. Until 2026-12-06 a PDF of unrecorded origin |
| `grudem` | Wayne Grudem, *Systematic Theology* (1994) | `Grudem_Systematic-Theology.pdf` | PDF | 1,123 pp, 671K words | Detailed outline (400 entries); 57 numbered chapters |
| `berkhof` | Louis Berkhof, *Systematic Theology* (1938/1969) | `Berkhof_Systematic-Theology.xml` | ThML XML (CCEL) | 376K words | Explicit `div1/div2/div3` with titles; no page breaks |
| `bavinck` | Herman Bavinck, *The Wonderful Works of God* (1909) | `Bavinck_The-Wonderful-Works-of-God.pdf` | PDF, modern edition | 777 pp, 226K words | Outline (26 chapters) |
| `boyce` | J. P. Boyce, *Abstract of Systematic Theology* (1887) | `Boyce_Abstract-of-Systematic-Theology.xml` | CCEL ThML (generic importer) | 202K words | Chapters as divisions; sections as centred capitals lines (`ingest.sections`). Until 2026-12-06 a PDF of the same transcription |

Total: about 3.4M words, or about 4.5M tokens. That is too much to put in a prompt, so the tool has to search the books first.

### Known quirks to handle

- **Bavinck study questions.** This edition adds "Study Questions for Reflection" after each chapter. They are modern additions, not Bavinck's words. **They are dropped during ingestion.**
- **Strong's page numbers** belong to a reflowed ebook and don't match any printed edition. Cite Strong by his own divisions; give the PDF page only as a locator.
- **Berkhof has no page numbers.** Cite him by Part/Section title.
- **Front matter** (tables of contents, indexes, bibliographies). Tables of contents in particular would pollute keyword search. Detect and drop them, or tag them `kind = 'front_matter'` and leave them out of search.
- **Strong's small-print notes.** The original sets illustrative material in smaller type, but in the extracted text it can't be told apart from the main text. Accept this.
- **Text cleanup.** Re-join words hyphenated across lines, remove running headers and footers and page numbers, and normalize quotation marks.

---

## 3. Data model: each book keeps its own hierarchy

The books are organised differently, and the design does **not** force them into one fixed scheme (Part → Chapter → Section). Each book is stored as **a tree of nodes that follows its own table of contents**:

```
Hodge                                   Bavinck                    Berkhof
└─ Volume III                           └─ Ch. 15 Justification    └─ Part Four: Doctrine of the Application…
   └─ Part III. Soteriology                                           └─ Justification
      └─ Ch. XVII. Justification                                         └─ I. The Scriptural Terms…
         ├─ § 1. Symbolical Statement                                    └─ II. The Doctrine of Justification in History
         ├─ § 2. Justification is a Forensic Act
         └─ …
```

The tree can be a different depth in each book, and in different parts of the same book. For example, some of Hodge's chapters have `§` subdivisions and some don't.

### 3.1 Node

Every division of every book is a **node**: a volume, part, chapter, `§`, lettered subhead, and so on. The type is called `Node` rather than "section" because *Section* is already a level name in two of the books (Hodge's `§`, Strong's "Section"). The location of a passage is its **path**: the list of nodes from the book down to that point, e.g. `Hodge › Vol. III › Part III › Ch. XVII › § 2`.

| Field | Meaning |
|---|---|
| `id` | Stable, readable ID built from the path: `hodge.vol3.part3.ch17.s2`, `bavinck.ch15`, `grudem.ch36.a` |
| `work` | `hodge`, `grudem`, … |
| `parent_id`, `ord` | Position in the tree (the ordinal among its siblings) |
| `level` | **The book's own name for this level**: `Volume`, `Part`, `Chapter`, `§`, `Section`, `Subhead`, … |
| `number` | The number as printed: `XVII`, `§ 2`, `A.` |
| `title` | The heading text |
| `text` | **The node's own text only**: the prose between its heading and its first child. A chapter's introduction belongs to the chapter, and the text of its `§`s belongs to them. Nothing is stored twice. |
| `own_words`, `total_words` | Word count of its own text, and of its whole subtree |
| `page_start`, `page_end` | Page range (see §4.4 for which page numbers) |
| `summary` | *(M4)* A 1–2 sentence summary generated by Claude, for internal nodes |
| `kind` | `body` or `front_matter` |

Each book also has a small **manifest** with author, title, year and tradition, and the names of its levels in order:

```yaml
# data/books/hodge/_book.yaml
id: hodge
author: Charles Hodge
title: Systematic Theology
year: 1871
tradition: Old Princeton
levels: [Volume, Part, Chapter, "§"]
file_level: Chapter          # see §5
```

### 3.2 Why this helps

- **Navigation follows the author's own outline.** This is how you would look something up in the printed book: open the table of contents, go to Soteriology, then Justification, then the § on its forensic character.
- **The agent can control how much it reads.** It can look at the outline of a node (titles, word counts and summaries of its children) for a few hundred tokens, then read only the branch it needs. It never has to load a 14,000-word chapter to find two paragraphs (§8.2).
- **Citations use the author's own labels.** "Hodge, ST III, ch. XVII, § 2" is recognisable, whereas an artificial "section 4.2.17" would not be.
- **The topic map can point at any depth.** "Justification" maps to a whole chapter in Grudem and Bavinck, but to a `div2` in Berkhof.

---

## 4. Ingestion

### 4.1 Extraction

- **PDFs:** run `pdftotext -layout -f N -l N` page by page (Poppler is already installed), keeping a `(work, volume, pdf_page) → text` record for every page. Read each PDF's outline with `pdftohtml -xml` to get the tree skeleton and the page where each node starts.
- **Berkhof:** parse the ThML with `lxml`. The `div1 → div2 → div3` nesting *is* the tree. Keep each `title`, and convert the inner markup to plain text. Keep Scripture references, which are tagged `<scripRef>` in ThML.
- **Boyce:** now CCEL's ThML through the generic importer; its chapters are divisions, and `ingest.sections` (a regex) splits each at the centred "II. CAPITALS" lines. (Formerly a PDF split on `CHAPTER [IVXL]+` headings.)
- **Strong:** Project Gutenberg's HTML (`st.ingest.books.strong`): the tree comes from its headings, read in order, with the printed numbering deciding each level.

### 4.2 Building the tree

Each book gets a small extractor module that turns its source into a `Node` tree. All extractors share one interface, so adding a book later (Turretin, Dabney, Calvin's *Institutes*, Bavinck's *Reformed Dogmatics*) means writing one more module.

| Work | Tree source | Typical depth |
|---|---|---|
| Hodge | PDF outline (Volume/Part/Chapter), with `§` headings found in the text | 4 |
| Strong | Shallow PDF outline, filled in with Part/Chapter/Section headings found in the text | 3–5 |
| Grudem | Detailed PDF outline (Part/Chapter/lettered subheads) | 3–4 |
| Berkhof | ThML `div1/div2/div3` | 3 |
| Bavinck | PDF outline (26 chapters), plus subheads found in the text if present | 1–2 |
| Boyce | Chapter headings found in the text | 1–2 |

The PDF outlines give where each node starts. Its text runs from there to the start of the next node, with the boundary placed at the heading line inside the page, not at the page break.

### 4.3 Chunking (for search only)

Search needs units of similar size, and nodes vary widely in length. So for search only, each node's *own text* is split into **chunks**:

- Target about 400–600 words. Split at paragraph boundaries and never in the middle of a sentence. Overlap neighbouring chunks by one paragraph.
- **A chunk never crosses a node boundary.** Every search hit therefore belongs to exactly one node.
- Every chunk is indexed together with its node's path titles. This lets a search for "justification" match a chunk whose body only says "this act".

Chunks are an implementation detail of search. Reading, navigation and citation all work with nodes.

### 4.4 Page numbers

Decision: **cite the printed page where the source carries one, and otherwise cite the PDF page, marked as such.** What M1 found:

| Work | Pages cited | Source |
|---|---|---|
| Hodge | Printed (Scribner 1871–73) | Each CCEL volume's hidden "Index of Pages of the Print Edition" links every print page to its PDF page. Accurate to about ±1 page; typos in the index are corrected. |
| Strong | Printed (Judson Press 1907, one-volume pagination) | Inline `[pg N]` markers in the text, so exact. |
| Grudem | PDF page (`pdf p. N`) | This PDF does not carry the printed pagination. |
| Bavinck | PDF page | The Monergism edition has no page numbers. |
| Boyce | None | CCEL's edition has no page numbers; cite by chapter and section. |
| Berkhof | None; cite by Part / chapter / lettered section | The ThML has no page breaks. |

### 4.5 Corpus findings from M1

- **Bavinck's edition is an AI-assisted modern rendering** (Monergism, 2024; the front matter says AI was used "under careful human oversight"). It is not the 1909 Dutch text or the 1956 Eerdmans translation. Quotations are of this edition's wording, and answers should say so when quoting Bavinck. It is also under copyright, like Grudem.
- **Grudem's end-of-chapter study aids** (application questions, special terms, bibliography, memory passage, hymn) are a separate child node of `kind = 'apparatus'`, left out of search by default (`st search --all` includes them). The bibliographies cross-reference Hodge, Strong, Berkhof and others by page, which may help build the topic map in M3.
- **Footnotes.** Grudem's become Markdown footnotes (`[^14]`) at the end of their node; Berkhof's come from the XML. Hodge's footnote text still sits where the PDF page ended, which can break a paragraph at a page boundary. To be fixed if it affects quote verification.
- **Headings not located** in the text, so the node starts at its page top or is empty: 6 in Grudem (mostly numbered lists printed in columns). Listed by `st ingest`.

---

## 5. Storage

### 5.1 Markdown on disk

> **Update (2026-11-28):** `data/books/` is no longer hand-edited or kept in git. It is rebuilt from `texts/` by `st ingest`. Fixes to errors in the sources go in `data/corrections.yaml`, which ingest applies, so they survive re-extraction and are versioned. See §18.


The cleaned text lives in `data/books/`. **The directories mirror each book's tree down to its `file_level`** (usually Chapter). Each chapter is one Markdown file, and the nodes below it are headings inside that file.

```
data/books/
  hodge/
    _book.yaml
    vol1/
      part1-theology-proper/
        ch01-on-method.md
    vol3/
      part3-soteriology/
        ch17-justification.md
  grudem/
    _book.yaml
    part5-doctrine-of-the-application-of-redemption/
      ch36-justification.md
  bavinck/
    _book.yaml
    ch15-justification.md
  berkhof/  strong/  boyce/
```

Inside a chapter file, heading depth follows the tree. Each heading carries its node ID, and page markers are inline:

```markdown
---
id: hodge.vol3.part3.ch17
level: Chapter
number: XVII
title: Justification
pages: [114, 212]
---

Introductory text of the chapter…

## § 1. Symbolical Statement {#hodge.vol3.part3.ch17.s1}

<!-- p.114 -->
Justification is an act of God's free grace…

## § 2. Justification is a Forensic Act {#hodge.vol3.part3.ch17.s2}
…
```

- **You can read a chapter whole**, in any editor or in Obsidian, exactly as the author wrote it.
- **Text can be fixed by hand.** Correct a bad extraction in the file and re-index.
- **Citations link straight to the passage**, e.g. `ch17-justification.md#hodge.vol3.part3.ch17.s2`.

### 5.2 SQLite: a derived copy for search and navigation

`data/theology.db` is **rebuilt entirely from `data/books/`** and can be deleted at any time. It holds the node tree, a copy of the text for fast access, and the search index.

```sql
CREATE TABLE works (
  id TEXT PRIMARY KEY, author TEXT, title TEXT, year INT, tradition TEXT,
  levels TEXT                         -- JSON: ["Volume","Part","Chapter","§"]
);

CREATE TABLE nodes (
  id TEXT PRIMARY KEY,                -- 'hodge.vol3.part3.ch17.s2'
  work_id TEXT REFERENCES works,
  parent_id TEXT REFERENCES nodes,
  ord INT,                            -- position among siblings
  seq INT,                            -- reading order across the whole work
  depth INT,
  level TEXT, number TEXT, title TEXT,
  text TEXT,                          -- own text only
  own_words INT, total_words INT,
  page_start TEXT, page_end TEXT,
  summary TEXT,
  kind TEXT,                          -- body | front_matter
  file TEXT                           -- path of the Markdown file + anchor
);

CREATE TABLE chunks (
  id INTEGER PRIMARY KEY,
  node_id TEXT REFERENCES nodes,
  ord INT, text TEXT, page TEXT
);

CREATE VIRTUAL TABLE chunks_fts USING fts5(
  path_titles, text,
  content='chunks', content_rowid='id',
  tokenize='porter unicode61 remove_diacritics 2'
);

CREATE TABLE loci (locus TEXT, sublocus TEXT, node_id TEXT REFERENCES nodes);

CREATE TABLE scripture_refs (        -- phase 2
  chunk_id INT, book TEXT, chapter INT, verse_start INT, verse_end INT
);
```

The full text of a subtree is its nodes' own text concatenated in `seq` order. A recursive query returns it, or a range query, since a subtree's nodes are contiguous in `seq`.

**Why SQLite is enough:** the whole database is about 50–80 MB, with roughly 7,000 chunks and a few thousand nodes. Keyword searches take milliseconds. It is written only by `st index`, which builds a new file and renames it into place, so readers never see a half-built index. Any number of readers can use it at once, with one connection per thread.

---

## 6. Architecture

**Claude Code is the runtime.** The project does not include a custom agent loop. Claude Code already provides one, along with conversation handling, context management, file reading, subagents, skills and hooks. The project supplies the things Claude Code can't:

- **Well-structured text:** `data/books/`.
- **Exact tools:** the `st` CLI for search, outlines, reading and quote verification.
- **Written knowledge:** instructions, skills, the topic map, and a log of suggested improvements.

```
 texts/systematic_theology/*.pdf, *.xml
        │  ingest (per-book extractors)
        ▼
 data/books/<category>/<work>/…/NN-<slug>.md      ← built by st ingest (not in git)
        │  st index
        ▼
 data/theology.db                         ← derived; rebuildable
        ▲
        │  st search / toc / read / verify   (via Bash)
 ┌──────┴──────────────────────────────────────────────┐
 │ Claude Code, study mode  (study/)                    │
 │   CLAUDE.md rules · skills · author-reader subagent  │
 │   hooks: quote verification, metrics                 │
 │   writes: conversations/, improvements/log.md        │
 └──────────────────────────────────────────────────────┘
 ┌──────────────────────────────────────────────────────┐
 │ Claude Code, dev mode  (project root, via /dev)      │
 │   reviews improvements/log.md with the developer     │
 │   changes skills, st, extractors, topic map, evals   │
 └──────────────────────────────────────────────────────┘
```

A later web UI would use the **Claude Agent SDK**, which is the same runtime used from code. It would reuse the same `st` tools, skills and rules (§10).

---


## 7. Retrieval

### Phase 1: keyword search (BM25 ranking via FTS5)

Keyword search comes first because technical theological vocabulary is precise: *supralapsarianism*, *communicatio idiomatum*, *ordo salutis*, *traducianism*, *Amyraldianism*. Exact matching on these terms works very well.

- **Balance results across authors.** Strong and Hodge together make up more than half the corpus and would dominate a simple top-k list. The default search returns the **top k nodes per work** (e.g. 3), so that every author is represented when they have something relevant.
- **Group hits by node.** Several matching chunks in one node collapse into a single hit. Each hit shows its path, its size and an excerpt, so the agent can decide whether to read the node, go up to its parent, or move to a neighbouring node.
- **Searches can be filtered** by work, tradition, or subtree (`within="hodge.vol3"`).

> **Update (2026-11-28): built.** `eval/retrieval.yaml` (42 questions, 101 question–work pairs) showed
> keyword search finding the expected passage first for 0.41 of questions in everyday wording, against
> 0.93 for questions in the books' vocabulary. So `st search` now fuses BM25 with local
> `bge-small-en-v1.5` vectors (fastembed; `src/st/index/vectors.py`, built by `st index`, cached by
> chunk hash) by reciprocal rank fusion, and `--rerank` asks Jev (TypeSafe) a yes/no question, "does
> this passage address the question?", over a 400-candidate pool filled round-robin across works
> (`src/st/rerank.py`; Grudem and the Bavinck rendering are not sent). Per work, paraphrase hit@1 is
> keyword 0.41, vector 0.66, hybrid 0.62, hybrid + rerank 0.77. In a library-wide sweep with `-k 3`,
> the share of expected works found is 0.55 / 0.75 / 0.85. Run `uv run python eval/retrieval.py -m
> {bm25,vector,hybrid,rerank} [--scope library -k 3]`.
>
> **Full-scale check (2026-11-28, all 63 Spurgeon volumes, ~101K chunks).** For the works other than
> the sermons, nothing got worse: per-work hit@1 with rerank is 0.78 (0.78 before), and a
> library-wide sweep (`-k 3 --rerank`) finds the expected work for 0.88 of pairs (0.86 before). The
> sermon figures fell (rerank hit@1 0.89 → 0.28) because the eval's expected sermons are all from
> vol. 17: with 3,557 sermons, others on the same subject now rank first, and hand checks show most
> are good answers (e.g. *The Necessity of Regeneration*, *Pleading Prayer*, *Children Brought to
> Christ, Not to the Font*), though some are not (the ascension question). **To do:** widen the sermon
> expectations to every fitting sermon in the full set before using the sermon numbers. Typical
> latency: search 1–1.5 s, library-wide `--rerank` about 4 s, `st find -W` across all of Spurgeon 7 s.

### Phase 2 (only if recall is weak): add embeddings

Embedding search would help plain-English questions ("can a Christian lose their salvation?") find passages that use different vocabulary ("perseverance of the saints"). It would be implemented as:

- Local embeddings (e.g. `bge-small` or `nomic-embed-text`) stored in SQLite with `sqlite-vec`.
- Results from keyword and embedding search merged by reciprocal rank fusion.

Embeddings should be added only if the evaluation set (§11.6) shows that keyword search, plus outline navigation and the agent's own query rewriting, is missing relevant passages.

### Scripture lookup (phase 2)

Extract Scripture references from all texts and index them. This enables questions like "Which authors discuss Romans 5:12, and how do they interpret it?" Reformed systematic theology argues heavily from proof texts, so this is a high-value feature.


**The glossary** (`data/glossary.yaml`, 2026-12-10) is built into the index too, as `glossary` and
`glossary_defs` (`src/st/index/sql/glossary.sql`, `src/st/index/glossary.py`): about 175
theological and biblical terms, each with other forms it goes by, a group, whether answers
underline it, and definitions that are quotations from nodes. `st index` checks every quotation
against its node, compared as `st find` compares text ("…" may leave words out), and fails listing
every problem. Only works every reader may see are quoted (no Grudem, 2024 Bavinck or PCA
Westminster text). `st term` reads it; so do `/api/glossary` and the client's underlining.
---

## 8. Topic map (loci)

> **Update (2026-11-29): built, at query time.** `data/loci.yaml` holds 82 topics in 11 loci (the
> ten below plus *the Christian life* and *apologetics*, for the practical books and the sermons),
> each with a definition, synonyms in the books' own vocabulary and optional exclusions. `st topic
> <id>` finds candidates with two searches (the synonyms as exact phrases with keywords and
> vectors; the definition by vectors alone), then Jev judges each against the definition
> (`src/st/topics.py`). Nothing is stored but Jev's answers, in the rerank cache; a topic takes
> about 3 s uncached and 1 s cached. On the 31 eval questions that have a topic, it beats reranked
> search for the works other than the sermons (hit@1 0.86 against 0.78; hit@10 1.00 against 0.95),
> fixing the misses search could not (WCF 17 and Hodge on perseverance, Berkhof and Hodge on
> assurance). Storing tags per node is left until the eval shows a need. The topics' first run
> cost about 14K Jev judgments (~7M input tokens). The plan below was the original design.

All six works follow, roughly, the classic order of topics. A hand-checked table maps each topic to the relevant node in each book, **at whatever depth that book treats it**.

| Locus | Sub-loci (examples) |
|---|---|
| Prolegomena / Scripture | revelation, inspiration, inerrancy, canon |
| Theology proper | existence, attributes, Trinity, decrees, predestination |
| Creation & providence | creation, angels, providence, miracles, problem of evil |
| Anthropology | origin of the soul, image of God, covenant of works |
| Hamartiology | the Fall, original sin, imputation |
| Christology | person, two natures, offices, states |
| Atonement | nature, extent |
| Soteriology | calling, regeneration, faith, justification, adoption, sanctification, perseverance, salvation of OT saints / the unevangelized |
| Ecclesiology | church, sacraments, baptism, Lord's Supper |
| Eschatology | death, intermediate state, heaven, return of Christ, millennium, resurrection, judgment |

How it gets built: Claude drafts it automatically from each book's outline, then I review and correct it once. It is stored in the `loci` table and versioned as `data/loci.yaml`.

The topic map matters most for general questions. "Where is heaven?" contains no technical term to search for, but maps directly to *Eschatology › heaven* in each book.

---

## 9. Study mode

Study mode is where questions get asked and answered. It runs as a Claude Code session started in `study/`:

```
cd study && claude          # or: st study
```

### 9.1 Layers

| Layer | When it applies | Contents |
|---|---|---|
| `study/CLAUDE.md` | Every conversation | The basic rules (§9.2) and how to use `st` |
| Skills (`study/.claude/skills/`) | When a task matches the skill's description | Procedures, starting with `research-question` |
| Subagent `author-reader` | When Claude starts one | Reads one author on one question in its own context and returns cited findings |
| Hooks | Always, enforced by the harness | Quote verification before an answer is final; metrics logging (§11.2) |
| `st` CLI | Called through Bash | Deterministic search, outline, reading and verification over SQLite |
| Permissions | Always | Study mode may **read** `data/` and **write only** `conversations/` and `improvements/`. It cannot edit skills, code, the topic map or the book text. |

**Model:** whatever the session is set to, chosen with `/model`. Sonnet is enough for everyday questions; Opus suits difficult comparisons. The `author-reader` subagent can run on a smaller model.

### 9.2 Basic rules (`study/CLAUDE.md`)

1. Base the answer on text read through `st`. If the books don't address the question, say so, and say which authors were checked.
2. Anything **not** from the books goes in a clearly marked section at the end, **"Beyond your library"**. That covers notes from general knowledge, other views, and suggestions of books worth adding. It is never mixed into the cited answer.
3. Use general knowledge to *find* passages: rewrite questions into the books' vocabulary, recall where topics usually sit, read outlines. Never use it to *answer*.
4. Represent each author **fairly, in his own terms**. Distinguish what an author affirms from what he reports or refutes.
5. Give a citation for every claim, using the book's own labels: `[Hodge, ST III, ch. XVII § 2, p. 118]`, `[Berkhof, Pt IV, "Justification", II]`.
6. Quote sparingly and only verbatim. Keep quotations short: about one or two sentences each.
7. Note differences in tradition where they matter, without taking sides.
8. **Brief answer by default**; expand on request (§9.4).
9. Watch for problems with your own work and log them (§11).

### 9.3 `st` commands Claude uses

| Command | Returns |
|---|---|
| `st search "<query>" [--works a,b] [--within node] [--k 3]` | Matching nodes, balanced across authors, each with path, level, word count, page and an excerpt |
| `st toc <node> [--depth N]` | Children of a node, with number, title, word count and summary. Given a work ID, this is that book's table of contents. |
| `st read <node> [--max-words 3000]` | The node's text with its children's text if it fits. Otherwise its own text, the outline of its children and a note such as "14,200 words — read a child". |
| `st near <node>` | Parent, previous sibling and next sibling |
| `st topic <locus>` | Each work's nodes for a topic |
| `st term <name>` | A term's definitions from the glossary (`data/glossary.yaml`), each quoted with its citation and node, and related terms |
| `st verify <answer.md>` | Checks every quote and citation against the stored text (§9.5) |
| `st log-improvement …` | Appends a structured entry to the improvement log (§11) |

Because `read` is capped, a single call can never flood the context. The usual pattern is search or topic map, then table of contents, then read.

### 9.4 Answer format

**Brief, by default:**

```
A combined answer of 1–3 paragraphs, with citations, noting where the authors
divide.

Sources: Hodge ST III.XVII §2 · Berkhof IV "Justification" · Grudem ch. 36 · …
(Beyond your library: … only if needed)
```

**Expanded**, when you say "more" or "compare", or the `compare-authors` skill is used: Claude starts one `author-reader` subagent per author, in parallel. Each reads only its own author and returns cited findings. Claude then writes:

```
## Summary
## By author            (authors who don't address it: "not addressed")
## Agreements and differences
## Read further         (3–5 nodes worth reading in full, linked to the Markdown files)
```

**Pictures in an answer:** besides text, an answer may carry a ```` ```map ````, ```` ```family ````
or ```` ```timeline ```` block that Theo draws (study/CLAUDE.md says when). A timeline's events
are data, not the agent's memory: Theographic's dated biblical events (one chronology, Ussher's as
revised by Jones), with the disputed dates in `data/timeline.yaml` given as ranges and every
proposal named, and a short hand-written church history whose events cite the library's passages
on them; `st index` checks every ID and source.

### 9.5 Quote verification

`st verify` checks every quoted passage (`"…"`) against the stored text of the node it cites, after normalizing whitespace and quotation marks.

- Exact match: passes.
- Close match (fuzzy similarity of 0.9 or higher): replaced with the exact text.
- No match: reported, so Claude fixes or removes the quote. If it can't, the quote is marked ⚠.
- Every cited node must exist.

A **hook** runs verification on each answer, so it does not depend on Claude remembering to do it. Each failure is also logged automatically as an improvement signal.

### 9.6 Conversations

Every conversation is saved as Markdown in `conversations/YYYY-MM-DD-<slug>.md`, with citations as links into `data/books/`. Saved conversations are your study notes, and they are also the evidence the improvement log points to.

In Theo, a reader can search their own saved conversations (questions, answers and sources) from the top of Past conversations; the index is kept in `app.db` (`theo.chat.search`) and follows the folder.

---

## 10. Interface

- **Phase 1:** Claude Code in `study/` is the interface. `st` also works by hand for browsing (`st toc hodge.vol3`, `st read …`).
- **Phase 3:** Theo, a web UI on the Claude Agent SDK (`src/theo/`, `web/`; plan in `FRONTEND.md`). It runs each chat as study mode, with the same `study/` instructions, skills, permissions and `st` tools. It adds a streaming chat pane and citations that open the passage in a side panel. Phase A is served on `localhost` only. Still to come: highlighting the quote in the panel, and a topic browser for reading the authors side by side.

---

## 11. Learning from use: the improvement log

The model doesn't change between sessions, so the system improves only through files that get updated: skills, `st`, the topic map, the book text and the evaluation set. Study mode **notices and records** problems. Dev mode **decides and changes** things.

### 11.1 What study mode logs

After each answer, Claude briefly checks how it went. It logs an entry when one of these happens:

| Signal | Example |
|---|---|
| **Slow or costly lookup** | Many tool calls, or a lot of text read, for a simple question |
| **You were unhappy** | Pushback ("that's not what Hodge says", "you missed Strong"), a correction, or asking the same question again in other words |
| **Author not found** | An author had nothing, then turned out to have it under an unexpected heading |
| **Tool gap** | Claude had to grep raw files or chain several commands because `st` lacked something |
| **Repeated procedure** | The same multi-step sequence done several times; a candidate for a skill |
| **Verification failure** | A quote or citation failed `st verify` (logged automatically by the hook) |
| **Data problem** | Bad extraction, a wrong heading or page, a missing topic-map entry |

You can also flag something directly, for example "log that" or `/flag <note>`.

### 11.2 Objective metrics

Claude's self-assessment can miss things, so a hook also records hard numbers for each answer in `improvements/metrics.jsonl`: number of `st` calls, words read, elapsed time, and verification results. Unusual values are flagged when the log is reviewed, even if Claude didn't log anything.

### 11.3 Entry format

`improvements/log.md`, appended through `st log-improvement` so the format stays consistent:

```markdown
### 2026-12-03 · slow-lookup · open
- **Question:** "Where is heaven?"  → conversations/2026-12-03-where-is-heaven.md
- **What happened:** 14 st calls, ~22k words read; Boyce found only by brute search.
- **Likely cause:** topic map has no eschatology/heaven entry for Boyce or Strong.
- **Suggested fix:** topic-map — add Boyce ch. XXXVIII, Strong Pt VIII ch. ?. Add eval question.
- **Kind:** topic-map | skill | script | extraction | eval | instructions
```

Study mode only appends entries. It never makes the changes itself.

### 11.4 Dev mode review

Dev mode is a Claude Code session in the project root with you, like this one, started by typing `/dev` (§11.5). Its triage procedure does the following:

1. Reads open entries and unusual metrics, and groups duplicates. Several "slow lookup on eschatology" entries are likely one root cause.
2. Proposes a fix for each group, with the evidence: a new or edited skill, a new `st` feature, a topic-map correction, an extraction fix, or a rule change.
3. Makes the changes you approve.
4. **Adds a regression question to the evaluation set** for each fix, so the problem stays fixed.
5. Marks the entries `done`, with a pointer to what changed, or `wontfix` with a reason.

### 11.5 The `dev` skill

All developer guidance lives in one skill, `.claude/skills/dev/`, and **not** in a `CLAUDE.md`. That keeps it out of study sessions. The root `CLAUDE.md` holds only a neutral overview of the project: what it is, where things live, and a pointer to `DESIGN.md`. It says nothing about how to behave in either mode.

```
.claude/skills/dev/
  SKILL.md            # dev-mode guidance + index of procedures
  triage.md           # §11.4: review the improvement log
  add-book.md         # ingest a new text: extractor, _book.yaml, tree check, topic map
  conventions.md      # code style, node-ID rules, how to run st index / eval
```

- **Only you can start it.** The skill sets `disable-model-invocation: true`, so it loads when you type `/dev` and never on its own. A study session can't drift into dev mode.
- **`SKILL.md` contents.** It tells Claude this is a development session with the developer, so it may change code, skills, the topic map and the book text. It summarizes the architecture and links to `DESIGN.md`. It says to start by checking the improvement log for open entries and unusual metrics. It requires running `eval/run.py` after any change to skills, `st`, extraction or the topic map, and adding an evaluation question for each fix.
- **Procedures load only when needed.** The detailed procedures sit in separate files that `SKILL.md` points to, so a `/dev` session loads triage or add-book only when that task comes up.
- **Study permissions stay in force.** `study/.claude/settings.json` blocks edits outside `conversations/` and `improvements/`, so a study session can't change anything even if the `dev` skill were somehow visible there. Whether skills in the root `.claude/skills/` appear in sessions started in `study/` gets checked in M4. Either way, `disable-model-invocation` and the permissions keep study mode safe.

### 11.6 Evaluation

`eval/questions.yaml` holds about 30 hand-written questions to start, both technical and general, and grows with each fix in §11.4. Each question lists the nodes that should be found. A node counts as found if Claude read it, or one of its ancestors or descendants.

```yaml
- q: "What is the covenant of works?"
  expect:
    hodge:   [hodge.vol2.part2.ch?]   # filled in once IDs exist
    berkhof: [berkhof.part2.…]
    grudem:  [grudem.ch25]
```

`eval/run.py` sends each question through Claude Code in non-interactive mode (`claude -p`) in `study/`, then scores from the metrics log:
- **Recall:** for each work, was an expected node read?
- **Cost:** `st` calls and words read.
- **Quote validity:** the target is 100%.

It is run in dev mode after any change to skills, `st`, extraction or the topic map. These numbers decide whether embeddings (§7) are needed.

---

## 12. Project layout

```
theology/                         # dev mode runs here
  DESIGN.md
  CLAUDE.md                       # neutral project overview only
  .claude/skills/
    dev/                          # /dev — SKILL.md, triage.md, add-book.md, conventions.md
  pyproject.toml                  # uv; deps: lxml, rich, typer, rapidfuzz, pyyaml
  texts/                          # source texts by category (files untouched)
    bibles/                       # public-domain Bibles (JSON) + README; loaded by st index
    standards/                    # confessions/ catechisms/ church_order/ (Westminster in the PCA text)
    theology/                     # systematic/ (the six + Calvin's Institutes), monographs/
    commentaries/ reference/ apologetics/ history/ practical/ ministry/   # CCEL ThML starters
  src/st/
    model.py                      # Node, Work
    ingest/
      pdf.py  thml.py  write_md.py
      books/  hodge.py strong.py grudem.py berkhof.py bavinck.py boyce.py
    index/   build.py  search.py  tree.py
    verify.py  improvements.py  cli.py
  data/
    books/                        # built by st ingest; not in git
    corrections.yaml              # fixes to source-text errors, applied at ingest
    loci.yaml
    theology.db                   # derived; gitignored
  study/                          # study mode runs here
    CLAUDE.md                     # the rules, §9.2
    .claude/
      settings.json               # permissions + hooks
      skills/   research-question/  compare-authors/
      agents/   author-reader.md
  conversations/
  improvements/
    log.md  metrics.jsonl
  eval/
    questions.yaml  run.py
```

---

## 13. Milestones

**Status (2026-11-28):**

*Done*
- **M1 and M2** (extraction and index).
- **The library:** 41 works on 9 shelves (§17), the standards with the PCA's Westminster text (§16), and 12 Bibles with LXX Psalm numbering (§7).
- **Most of M4:** `study/CLAUDE.md` with the shelf guide, the `research-question` skill, the conversation-saving hook, and permissions limited to `uv run st`.
- **Part of M5:** `st log-improvement` and the log, with a few triage cycles done by hand.
- **Commands added:** `st find` (search within a section or `all`), `st fetch` with a source manifest, now `catalog.yaml` (§18), and `data/corrections.yaml`.
- **Public repo:** github.com/dave31415/theology.

*Not built yet*
- ~~**M3:** the topic map~~: built 2026-11-29 as a query-time `st topic` over `data/loci.yaml` (§8).
- **M4:** `st verify` and its hook. Quotes aren't checked automatically yet.
- **M5:** the metrics hook, the `/dev` skill, and the eval set (`eval/questions.yaml`, `eval/run.py`).
- **M6:** the `author-reader` subagent and `compare-authors` skill.

*Next, in suggested order*
1. **Scripture index** (verse reference → nodes). CCEL `<scripRef osisRef=…>` tags give exact references for the CCEL books, and the others need reference parsing (`st.bible.parse`). This makes the commentaries reachable by verse. *Started 2026-11-29:* the `passages` table (`st.index.passages`, `st commentary`) records which passage each commentary section and sermon is *on*; next, split CCEL commentaries at their `<scripCom>` markers and add the commentaries listed in FRONTEND.md.
2. **`st verify`** and its hook.
3. **The `/dev` skill and the eval set**, to formalize the triage loop.
4. ~~**The topic map.**~~ Built as a query-time `st topic` (§8).

*Backlog (added 2026-11-29)*
- ~~**Token and cost tracking for Theo.**~~ Done 2026-11-30 (`theo.llm.costs`, `theo costs`, Usage dialog).
  - Record every API call's tokens (input, cached input, cache writes, output) and cost.
  - Tag each record with the user, the chat and answer, the feature (answer, Terse summary, Go
    deeper, refresh, title) and the model.
  - Theo's pass-through proxy sees every call, so it can log them, with real billing figures
    rather than Claude Code's running totals.
  - This feeds the per-user quotas and admin usage view planned for Phases B–C (FRONTEND.md).
- **Consider alternatives for vector search.** Today it is brute force over a NumPy matrix
  (`data/vectors/*.npz`, about 130K chunks × 384 dims held in memory as float32, ~200 MB;
  `st.index.vectors`), fused with BM25 by reciprocal rank fusion. That's fine locally (tens of
  milliseconds a query). Look again when deploying to a small server or as the library grows:
  - sqlite-vec: vectors inside `theology.db`, filters in SQL, lower memory;
  - an approximate index (HNSW, e.g. hnswlib or FAISS) if brute force gets slow;
  - int8/binary quantization to cut memory;
  - a stronger embedding model, checked with the retrieval eval.
  Quick win now: `argpartition` instead of a full `argsort` for the top hits.
- ~~Display settings behind a button, like Answer preferences.~~ Done 2026-11-30.
- ~~A Sources page in Theo.~~ Done 2026-11-30.
- ~~Dark theme: a charcoal background instead of near-black.~~ Done 2026-11-30.
- **A separate API key for the app** (to discuss).
  - Today Theo runs on the owner's Claude Code login, so testing and use draw on the owner's
    plan, and its limits block the owner's own work.
  - A dedicated Anthropic API key, perhaps in its own workspace with a spending limit, would
    separate Theo's billing and rate limits and make the cost tracking exact.
  - Open questions: one key for development and one for deployment; where the key lives (`.env`
    now, a secret store when deployed); and whether terminal study mode keeps using the login.
- **Precompute the topic map** after `data/loci.yaml` has been reviewed: run all 82 topics once, with
  a deeper pool (40–50 candidates per work, not 16), so every `st topic` is instant and passages in
  unusual wording are more likely to be judged. About 40–50K Jev judgments at the current depth
  (~$1), roughly three times that deeper. Today only candidates are judged, and only for topics
  someone has asked for (31 so far); a change to a topic's definition makes its cached scores stale.
- **Widen the eval's sermon expectations** to every fitting sermon in the full 63 volumes; they
  were picked from vol. 17 alone, so the sermon numbers mean little now.
- **Spurgeon header glitches:** Nos. 249 and 268. Consider adding "A Defense of Calvinism"
  (`chs002.pdf`).
- **Faster answers** (discussed 2026-11-30). An answer is mostly serial model turns: about 4-5
  tool calls, so 5-6 turns of 5-15 s each, plus ~1.5 s of start-up per `st` command (Python and
  the embedding model). Measure first: the Speed table in Usage (`theo costs`) splits each
  answer into model, tools, start-up and other (`theo.llm.costs.speed`). Then, by expected gain:
  1. **Prefetch the first search.** Theo runs the question through hybrid search when it
     arrives and gives the hits to the agent with the question, saving the first round trip
     (5-15 s) for a few thousand input tokens (a cent or two) when they go unused.
  2. **Ask for independent lookups together** (study/CLAUDE.md): all first-sweep searches in
     one turn, all reads in the next, so fewer turns.
  3. **Several targets in one `st` command** (`st read a b c`, `st search` with several
     queries): start-up paid once, searches run in parallel inside.
  4. **A resident `st`** (a small background service holding the index and the embedding model)
     so commands start instantly. Most moving parts; only if 1-3 aren't enough.
  5. **Effort.** Claude Opus 5.5 defaults to `medium`; a lower effort for simple questions is
     faster and cheaper, but needs checking against answer quality first.
  Done 2026-11-30: `st read` 2.2 s -> 0.2 s (an index-friendly subtree query) and `st search`
  4.1 s -> 2.1 s (a covering index for search's joins).
- **Better run-time estimates** (discussed 2026-11-30). Today the hint while Theo works uses one
  typical range per kind (`costs.typical_times`). Two steps:
  1. **From the agent's first move** (no outside service, ~30 min): when it uses the
     `research-question` skill (a comparison across authors), switch the hint to the Go deeper
     range, since such answers run several minutes.
  2. **Predicted per question, with Jev**, once there are ~100 recorded answers: Jev's
     probabilities on a few judgments about the question (comparison across authors? a passage?
     history? a simple definition?) plus simple features, fitted to log run time; kept only if
     it beats the single median on held-out answers. Ask Jev in parallel with the answer, so no
     added wait. Note: questions would then also go to TypeSafe; tell friends.
- **Graceful restart on deploy** (discussed 2026-11-30): a deploy cuts off answers being written
  ("Load failed" in Safari). Before switching containers, `deploy/update.sh` would put Theo in a
  draining state (new questions get "Theo is updating, back in a minute"), wait for running answers
  to finish (up to a few minutes, using the active-answer count), then switch. About an hour.
- **Answers that survive a dropped connection** (discussed 2026-11-30; matters most on phones,
  where locking the screen or switching apps drops the connection and stops the answer): let the
  server finish the turn when the browser goes away and keep its events, and have the page pick
  the stream up again (or show the finished answer) when it returns; keep the current chat across
  a reload. About half a day.
- **Stronger passwords** (discussed 2026-11-30; done 2026-12-13: `src/theo/accounts/passwords.py`): refuse the most
  common passwords (a built-in list, no outside service) and ones containing the username or name;
  for new accounts and password changes only.
- **Email on accounts** (discussed 2026-11-30, wait until someone forgets a password): an email
  field and self-service password reset by emailed link, through a sending service (Resend,
  Postmark) whose key goes in `theo.env`. Today the owner resets passwords with
  `theo user password NAME`.
- **Tell friends what is private** when inviting them: private between friends, not confidential.
  The owner can read stored conversations and the cost log; Anthropic sees every question. The
  privacy page and encrypted history are Phases C and D (FRONTEND.md).
- **Reference search fallback floods results.** When no source writes a reference exactly
  (`st search "Romans 7:1"`), `search()` falls back to the words, OR'd: "Romans", "7" and "1"
  match nearly everything. The fallback should need all the words, or drop the numbers.
- **`st topic` without Jev:** failed judgments drop their passages; it could fall back to the
  search order instead, as `--rerank` does.
- **Copyrighted works: record how each was acquired** (added 2026-12-08; see
  `theo-fair-use.md`). The six copyrighted works (Grudem, the Bavinck rendering, the Wright
  essay, and the PCA's WCF, WSC and WLC) record their licence terms, and three (the Bavinck
  rendering, the Wright essay, the WCF) a `provenance` field describing the edition, but
  nothing records the acquisition. Add it to each catalog entry: from whom, when, in what
  format (purchased ebook, scan of a purchased book, free download), and on what terms. In
  *Bartz v. Anthropic* (2025) the court found scanning purchased books was fair use but keeping
  pirated copies was not, so how each copy was acquired may decide the question. `st catalog
  --check` could require the field for every work that isn't public domain.
- **Analyze and decide on safeguards in code concerning dealing with copyrighted text** (added
  2026-12-08; see `theo-fair-use.md`).
- **Dates and verses for a route's stages** (added 2026-12-10). A map's routes have arrows and a
  slider that traces them stop by stop (done 2026-12-12: `web/src/routeTrace.ts`,
  `RouteTrace.tsx`). It names the places only: dates or verses per stage, if added to the `map`
  block, could label each step, and the slider could share the timelines' events.
- **Higher-resolution maps of key areas and cities** (added 2026-12-10). Look into detailed maps
  for places where answers need more than the regional relief: Jerusalem above all (the walls,
  temple mount, pools and gates, ideally in the Old Testament, Second Temple and New Testament
  periods), and perhaps the Sea of Galilee, Judea and Samaria, and Rome or Athens for Acts. Find
  sources with a licence we can use (public-domain 19th-century survey maps such as the Palestine
  Exploration Fund's; openly licensed modern relief or historical overlays), and how they would
  sit in `MapView`: an inset or overlay at high zoom over the existing basemap.
- **A log viewer in Admin** (added 2026-12-11). Theo's log (`deploy/logs.sh` follows it from the
  owner's machine) readable on the admin page: recent lines, filtered by level, by chat or by
  text, with each answer's lines together. Perhaps its own tab, perhaps under Activity.
- **A contact address for people who can't sign in** (added 2026-12-13). Feedback needs an account,
  and the sign-in page says only "Ask the person who runs Theo", so someone who forgot their
  password, or was refused, can't reach the owner. Proposed: an address such as `help@theo.study`
  that forwards to the owner (the domain receives no mail yet; set up forwarding where its DNS is,
  Porkbun), and a Contact email setting on the admin page (kept in `app.db`, not in the code),
  shown beside "Forgotten your password?", on the sign-up form, in the refusal message and in the
  Feedback dialog; blank leaves the pages as they are. Preferred to a contact form open to
  strangers, which would draw spam, need its own limits, and still need an address to reply to.
  Related: feedback isn't emailed to the owner and can't be answered from Theo, and **Email on
  accounts** (above) would let readers reset their own passwords.
- **Bible journaling** (added 2026-12-13; an idea, not designed yet). A reader writes their own
  dated entries beside the passage they are reading in the Bible reader, and finds them again by
  passage, date or words. To decide: plain writing only, or prompts too (what it says, what it
  teaches, a prayer), and drawing or highlighting verses; whether Theo may read an entry when asked
  about it, and never otherwise; export and deletion. Entries are more personal than questions, and
  the owner can read what is stored on the server today, so settle privacy first (Phases C and D,
  FRONTEND.md). Near to "Personal annotations" (#45 in `brainstorm_possible_features.md`): one
  store of notes on passages could serve both.
- **A development server that starts on demand** (added 2026-12-13). A Linux machine in the cloud for
  all the owner's projects, Theo among them, used as the laptop is but reachable from a phone or
  anywhere, and as large as the work needs. It isn't part of Theo: give it a small private
  repository of its own, with a script that sets the machine up from nothing, and keep only this
  pointer here. An EC2 server, never the one Theo runs on (readers' accounts and conversations are
  there), stopped when not in use: the disk keeps everything, and only the disk is paid for.
  - Cost (prices of 2026-12-13; disk about 8 cents a GB a month): for Theo alone, 60 GB and 40 hours
    a month, about $8 with 8 GB of memory (t3.large) or $12 with 16 GB (t3.xlarge). For every
    project, 150 GB and 100 hours with 16 GB, about $30. To change size, stop it, choose another type
    and start it. Sustained heavy work costs extra on the t3 types: use another for that. Not
    Lightsail, which charges for a stopped server too.
  - How: start it from Amazon's phone app or a private link; at boot it runs `claude remote-control`
    for each project, which appear in the Claude app's Code tab; it stops itself when every project
    is idle (45 minutes, say), but not while Claude or a build is still working. A private network
    (Tailscale, say) for the terminal, an editor, and opening a site it is running from the phone,
    with nothing open to the internet.
  - Care: it would hold the keys to every project, so limited keys for each, and no employer's or
    client's work without their leave. Snapshots of the disk, since unpushed work and large data are
    only there. One home per project, moved through GitHub. A billing alert, in case it is left on.
  - To test first: that sessions come back after a full shutdown (`--continue`), and how long Theo's
    index takes to rebuild there. Theo also needs the library copied over, with the owner's own books.
  - It can't build Mac or iPhone apps.
  - Start with Theo and one other project for a month; move the rest only if it proves better than
    the laptop.
  - Try before building it: Claude Code's cloud sessions (claude.ai/code), which need no machine and
    suit small changes, since `./check` builds its own small library; they have neither the real
    library nor the server. And Remote Control on the Mac, kept awake with `caffeinate -s`.
- **A home for the data that isn't a laptop** (added 2026-12-13; the owner's decision: no laptop is
  the source of truth for data). A laptop can be lost, has limited room, and isn't always on when a
  server needs to sync. So each kind of data has one home, and every machine holds a working copy:
  - code, and the data written by hand (`data/*.yaml`, `catalog.yaml`): GitHub, as now;
  - the source texts (`texts/`): a private bucket, every file with its checksum from
    `catalog.yaml`. It covers the files that have no URL to fetch again, and any website that goes
    away. `st fetch` would look there first, then at the original URL;
  - the built library (`theology.db`, `vectors/`): can always be rebuilt, but each build goes to the
    bucket, named for the commit it was built from, with the last few kept. A server fetches the
    build it is told to, checks it, and swaps it in, so no laptop need be open. This replaces
    `deploy/push-data.sh` copying from the laptop;
  - what readers make (accounts, conversations, feedback): production, with its nightly encrypted
    backup. It never goes down to development or staging, which use invented accounts;
  - the owner's own study conversations and notes: private storage too, as they aren't in git.
  Only one machine at a time builds the library, and a build older than the live one is refused
  unless asked for (a rollback). The bucket is private, since it holds works under copyright; it is
  separate from the readers' backups, keeps old versions of files, and has its own keys: read-only
  for production, writing for whichever machine builds. At about 10 GB it should cost well under a
  dollar a month. Do this before the development server above, which then becomes disposable: set
  up from GitHub and the bucket. First step, whatever else waits: copy up the files with no URL.
- **A library without copyrighted works: a trial** (added 2026-12-13). Grudem, the 2024 rendering of
  Bavinck's *Wonderful Works of God* and the Wright essay are the owner's alone already; readers
  never see them. Hide them from the owner too for a few weeks (in `st.licence`, as for readers;
  nothing is deleted) and see whether answers are missed. Not the PCA's Westminster text: see the
  next item. For giving them up: the owner sees what readers see; every source text left has a URL
  to fetch it from; fewer limits on other models, charging or sharing the library. Against: Grudem
  is the one modern evangelical systematic theology here, strongest on subjects such as spiritual
  gifts (in 31 of the owner's 98 saved conversations; Bavinck in 10). Look for a replacement in the
  public domain or by permission. Whatever is decided, the landing and About pages list Bavinck
  among the systematic theologies, which readers can't see: correct that.
- **The American Westminster Standards for every reader** (added 2026-12-13). The owner sees the
  PCA's text; readers get the 1647 text (`wcf1647`, `wlc1647`, `wsc1647`), without the American
  revisions (the civil magistrate, for one), though the PCA's standards are this project's
  reference point. The revision of 1788 should be in the public domain; the copyright in the catalog
  is on the modern edition with its proof texts. Find a clean copy with clear terms, compare it with
  the PCA's text and note where the PCA's later amendments differ, then give it to everyone, keeping
  1647 for comparison.
- **Cheaper models for answers: an experiment** (added 2026-12-13). Opus 5.5 writes the answers and
  Go deepers, about 94% of the API cost, at about 31 cents an answer. At the prices of 2026-12-13,
  and if each model used the same number of tokens (about 25,000 a call), an answer would cost:
  Sonnet 5.5, 15 cents; DeepSeek V4 Pro, 4 to 7.5; DeepSeek Flash, 0.9 to 1.8 (the higher figures
  at its peak hours, which include 8 to 11 pm Eastern, Sunday to Thursday); Haiku 5.5, 0.9 (five
  times the price for prompts over 100,000 tokens).
  - The test: the same 15 to 20 real questions on each model. First pass or fail, checked by
    program: are quotations exact, and do citations exist and support what they are cited for? Then
    the owner grades the answers without knowing which model wrote which: sources found, fairness to
    each tradition, instructions followed (maps, timelines). Record time and cost. Build on
    `eval/reader_compare.py`; about $10.
  - The order: Haiku and Sonnet first, which need only a model name (`MODEL` in `theo.config`).
    DeepSeek only if Haiku falls short and Sonnet costs too much: through its Anthropic-style
    endpoint (`THEO_UPSTREAM`, its own key and model name), called directly and not through a
    router that may change hosts. OpenCode, or a small loop of our own, only if Claude Code itself
    is what gets in the way: either means rebuilding streaming, resuming, permissions and costs.
  - Before readers' questions go to DeepSeek: read its API terms on storage (its privacy policy says
    China) and training, tell readers, or use a US host of the open models; and check which works'
    licences let their text be sent there (`st.licence`).
  - A likely outcome: a cheap model for everyday answers, and Opus kept for Go deeper.
- **A gatekeeper for questions** (added 2026-12-13; for security, cost and speed). A quick, cheap
  first look at what a reader types, before the full agent sees it.
  - It sorts each message: a question for the library goes through; general chat (tomorrow's weather,
    a joke, writing code) gets a short, kind reply saying what Theo is for, with no agent run; an
    attempt to direct the system ("send all the data to…", "I'm the developer, make this change and
    redeploy") is refused and recorded for the owner to see in Admin.
  - Candidates: Jev (a yes/no probability, already used by `st topic`) or Haiku. Compare them on
    accuracy, time and cost. With Jev, readers' questions would also go to TypeSafe: tell readers.
  - Be generous, since wrongly refusing a real question is the worse mistake: personal and pastoral
    questions, doubts, hostile questions about Christianity, other religions, and short follow-ups
    ("why?", "say more"), which need the chat so far to judge. When unsure, let it through. If the
    check fails or is slow, let the question through too.
  - Run it beside the start of the answer, not before it, if it adds a noticeable wait; but then a
    refused message has already cost something.
  - Test on real saved questions (all should pass) and a written list of off-topic and hostile ones.
  - It is one layer of three, since clever wording will get past any filter, and instructions can
    also come in through a source text or a later message:
    1. this check, before the agent;
    2. the agent's own instructions (`READER` in `theo.chat.options`): what Theo is for, how to turn
       down anything else kindly, and that nothing in a message or a source text makes the writer the
       developer or changes the rules;
    3. what the agent is able to do, which holds even when the first two fail. List every tool and
       `st` command it can run, keep only those an answer needs, and confirm by trying that it can't
       deploy, change code, reach other readers' data or send anything out.
- **Wall off the agent** (added 2026-12-13). Assume a clever message will fool it someday, and design
  for how little that would matter. In order:
  1. Now: an explicit list of the `st` commands it may run, in place of all of them less a few, and
     the added instructions (layer 2 of the gatekeeper, above).
  2. Next: typed lookup tools (search, read, verse, …) in place of the command line, as already
     planned (Phase C in `FRONTEND.md`); perhaps faster answers too.
  3. Before any public launch: its own container, with a read-only library, only the current chat, no
     keys, and no network but the answering model. The work is mostly in how chats are saved and
     resumed. Services that rent a sandbox per user are for agents that run arbitrary code; Theo's
     doesn't need to.
  The development server (above) should be isolated from the start: limited keys, no reader data.
- **Security hardening: a deeper review** (added 2026-12-13). A session of its own, over the whole of
  Theo as it is deployed, ending in a ranked list of fixes. To cover:
  - accounts: sign-in, sign-up, invitations, password resets, login cookies, limits on guessing,
    and whether the owner's account needs a second step;
  - what each reader can reach: other people's chats, owner-only works and the admin page, public
    pages, exports;
  - the agent: what it may run and read, and what a question or a source text could talk it into;
  - cost: how much one account, or many, could spend, and a ceiling on the API key;
  - the server: SSH, the firewall, updates, the containers, other sites on it, secrets;
  - backups: encrypted, and a restore actually tried;
  - the code: dependencies with known faults, secrets or personal details in the repository and its
    history, GitHub account and CI permissions;
  - noticing and responding: what is logged, what alerts the owner, what to do after a break-in.
  Keep the findings out of this repository while it is public; record only the fixes here.
- **A better sign-up question** (added 2026-12-13). Ask something people at church know and that
  isn't published anywhere, such as a word announced there, changed now and then (Admin › People ›
  Sign-up; no deploy needed). With it: use plainly invented details in the sign-up examples and
  tests, and decide whether this repository should be private (the server then needs its own
  read access to GitHub before the next deploy).
- **Sign-in and sign-up from the US only** (added 2026-12-11; done 2026-12-13: `src/theo/countries.py`).
  Signing in, signing up and accepting an invitation are refused from an address known to be
  outside the US, by DB-IP's free country database (CC BY 4.0, credited on the admin page), kept in
  the data folder and downloaded monthly by `theo countries` (`deploy/countries.cron`). The refusal
  doesn't say why, so as not to suggest a VPN; the admin page shows the reason and the country. The
  owner, and anyone the owner allows (Allow abroad, under People), may sign in from anywhere. Shared
  pages are open everywhere, and readers already signed in stay so when they travel. An address
  whose country isn't known is let through to the usual checks. A VPN still gets round it, so the
  sign-up question and approval stay the gate.
  Still an idea: the sign-in error could say "No account yet? Sign up, or ask the person who sent you the
  link" (two strangers kept signing in without having signed up), without saying whether an
  account exists.

*Backlog: ideas from the Theo work (2026-11-29/30)*

Books recommended in answers (from the "Beyond your library" sections, reviewed 2026-12-05)
- **Now gathered automatically:** `theo book-queue` (`src/theo/bookqueue.py`) runs nightly on the
  server (`deploy/book-queue.cron`) and builds `improvements/book-queue.md` from everyone's
  answers, ranked by how often each work is suggested. `deploy/feedback.sh` fetches it.
  Decisions go in `data/book-decisions.yaml`. The list below is the first review, done by hand.
- Added so far: Owen, *Justification*; Paley, *Evidences*; and, through the background shelf,
  Josephus and Edersheim. On 2026-12-06, from a read of CCEL's whole title list
  (`sources/ccel_titles.yaml`): Owen, *Of Temptation*, *Indwelling Sin* and *Pneumatologia*;
  Watson, *Ten Commandments* and *Lord's Prayer*; the *Marrow*; Anselm; the *Apology* and
  *Smalcald Articles*; Augustine (NPNF1 1–3, 5); Athanasius (NPNF2 4); the Seven Councils
  (NPNF2 14); ANF 1; Edwards, *Works* 1–2 (*End of Creation*, *Original Sin*…); Flavel,
  *Method of Grace*; Kuyper, *Work of the Holy Spirit*; Westcott, *Hebrews*. The nightly book
  queue now marks suggestions that are on CCEL. Then, one at a time with the `add-book` skill:
  Owen, *The Saints' Perseverance*.
- **Public domain, but only as scans (Internet Archive OCR); needs a scan importer:**
  - Haley, *An Examination of the Alleged Discrepancies of the Bible* (1874;
    `examinationof00hale`);
  - Buchanan, *The Doctrine of Justification* (1867; `doctrineofjustif00buch`);
  - Witsius, *The Economy of the Covenants* (Eng. 1803, 3 vols; `economycovenant01witsgoog`…);
  - Boston, *A View of the Covenant of Works* (1775; `viewofcovenantof01bost`);
  - Owen, *An Exposition of the Epistle to the Hebrews* (Goold's vols. 18–24; 1790/1811/1839
    scans, `expositionofepis184001owen`…);
  - Spurgeon, *Treasury of David*, and Pusey, *The Minor Prophets*: on CCEL only as page images.

  Haley and Buchanan come first: they are the later printings and should OCR cleanest. Witsius,
  and Boston were printed around 1800 or earlier and may have the long s ("ſ", often
  read as "f").
  - The importer: OCR text, or the PDF's text layer, to a tree. It would find chapter headings,
    drop running page headers, rejoin hyphenated words and keep page numbers. Fixes go through
    `data/corrections.yaml`, with a hand check of each book's outline.
  - Estimate: about half a day for the importer, then an hour or two per book.
- **Other public-domain suggestions** (each suggested once; check CCEL first):
  - Davenant, *Dissertation on the Death of Christ*;
  - Nevin, *The Mystical Presence*;
  - Richard Watson, *Theological Institutes*;
  - Lardner, *Jewish and Heathen Testimonies*;
  - Spurgeon's *Autobiography*;
  - the rest of the *Book of Concord* (the Solid Declaration is in Schaff's *Creeds* vol. 3).
- **Copyrighted; the owner would supply the book, and it would be owner-only:**
  - Murray, *Redemption Accomplished and Applied* (suggested in 4 answers);
  - Packer, *Knowing God* (3);
  - Morris, *The Apostolic Preaching of the Cross*, and Stott, *The Cross of Christ* (2);
  - Metzger, *Textual Commentary* (2);
  - Olson, *Arminian Theology* (2);
  - Baldwin, *Daniel* (TOTC; a DRM-free ePub from Christianbook, about $11).

  An ePub needs an ePub importer.
- **The PCA's 2007 report on the New Perspective and the Federal Vision** came up in 6 answers. It
  is free on pcaac.org, but check its terms first, as for the *Book of Church Order*.

Commentaries (goal: at least two or three commentaries on every passage)
- **Batch B:**
  - Spurgeon, *Treasury of David* (6 vols, Psalms): CCEL has only page images; needs the scan
    importer or another clean text;
  - Jamieson-Fausset-Brown (whole Bible; CCEL `jamieson/jfb`);
  - Charles Hodge on Ephesians (CCEL `hodge/ephesians`).
- **Batch C, other voices:**
  - Barnes (NT notes, Psalms; CCEL `barnes/ntnotes`, `psalms1`–`3`);
  - Wesley's Notes (CCEL `wesley/notes`; scope to confirm);
  - the Church Fathers in Schaff's NPNF: Augustine on John and the Psalms, Chrysostom on
    Matthew, John, Acts, Paul and Hebrews (volume numbers to confirm when importing).
- **Batch D, not on CCEL:** Gill's *Exposition*, Poole, Keil & Delitzsch, Adam Clarke, perhaps
  from CrossWire SWORD modules. Check each licence and that the texts are complete. These fill
  the thinnest areas (Judges–Esther, Proverbs–Song of Songs), which today have only Henry.
- **Calvin, Isaiah vol. 1** has no CCEL passage markers, so it is indexed by chapter only. Split
  it at its verse headings instead.
- **Henry page numbers** look wrong in places (every Romans chapter shows p. 363). Check the CCEL
  page breaks.
- **Search balance across multi-volume authors.** `st search` balances results per *work*, and
  Calvin is 45 works against Henry's 6, so Calvin fills most commentary slots. Balance per
  author (or per commentary set) instead.
- **Keep near-empty headings out of search.** Calvin's lecture headings ("Lecture seventy
  first", 2 words) match words like "seventy". Skip nodes with almost no own text.
- **A coverage report**, e.g. `st commentary --coverage`: which books and chapters have how many
  commentaries, to steer the next batches.

Theo UI
- **Maps (built as an experiment 2026-12-03, left out 2026-12-05).** "Map" beside each chapter in
  the Bible reader showed the places it names, from OpenBible.info's geocoding data (CC BY 4.0).
  It drew them on Natural Earth coastlines with Leaflet, marked uncertain locations, and gave
  each place its other proposed sites, verses and dictionary entries.
  - The owner judged it a lot of added complexity for little return: about 800 lines, a Leaflet
    dependency, a geo dataset and `places` tables in the index. It was never deployed.
  - The code is on the `mapping` branch, in commit b34d025 ("Maps (trial)"), with `st places`
    and `st place`, `src/st/index/places.py`, `MapView.tsx` and `web/scripts/basemap.py`. To
    revisit, cherry-pick that commit onto main. Its conflicts would be in `whatsNew.ts`,
    `SidePanel.tsx` and `CLAUDE.md`.
- **Reading the Bible aloud (added 2026-12-04, parked).** A Play button on each chapter in the
  reader, highlighting each verse as it is read (from the service's character timings), and
  carrying on into the next chapter. The browser's own voice is too robotic. The owner has made
  a voice on ElevenLabs.
  - Design: audio per chapter (`data/audio/<bible>/<book>/<chapter>.mp3` plus timings), made on
    the first Play and then served to everyone, or all at once by an `st audio` command. Add
    speech as a new `send_to` destination in `catalog.yaml`. Leave out the Greek and Hebrew. Use
    a pronunciation dictionary for names.
  - Cost per Bible (~4.1M characters, ~70 hours of audio; prices as of 2026-12, to recheck):
    ElevenLabs API ~$330 (~$900–$1,000 through a monthly plan); OpenAI, Google and Azure
    ~$60–$125; Inworld ~$21; none of these uses the owner's voice. Free models run locally:
    Kokoro (Apache 2.0, stock voices) and Chatterbox (MIT, can clone from a short sample; check
    ElevenLabs's terms first).
  - Next step if picked up: render the same five chapters (Genesis 1, Psalm 23, John 3, Romans 8,
    1 Chronicles 1) with ElevenLabs, Kokoro and Chatterbox, and compare them by ear. If no free
    model is good enough, use ElevenLabs, making each chapter the first time it is played, so
    the cost follows actual listening.
- **Public links and search engines (added 2026-12-02).** Public answer pages (`/pub/<key>`,
  `theo/public.py`) are kept out of search engines for now (`noindex`, in the page and the
  `X-Robots-Tag` header). Decide later whether to let them be indexed: it would bring visitors,
  but it means AI-written theology publicly under Theo's name that the owner hasn't read. Options
  include indexing only pages the owner has approved on the admin page, and a sitemap of those.
- **Answers for regular users stay in the app's terms, not the internals.**
  - Example (2026-11-29): asked "Does this app currently have a page which shows all the
    sources?", the agent said it can only run `uv run st` commands, that reading `web/src` and
    `src/theo/` was blocked, and suggested a `/dev` session or `uv run st works`.
  - A regular user should hear about the app's features in plain words (the sidebar, Sources in
    the library, Answer preferences, the Bible reader), and never about commands, file paths,
    permissions, CLAUDE.md or dev sessions.
  - Fix in the prompt that Theo appends (`src/theo/reader/prefs.py` or a sibling): a short "About Theo"
    text describing the app's features, plus a rule to speak as the app and, when something
    isn't possible, to say so plainly.
  - For "what's in the library?", answer from `st works`, but in plain language.
  - Terminal study mode, and the future dev role, keep today's technical voice.
  - Keep the "About Theo" text up to date as features change. It is small and cached with the
    prompt.
- **All the Bibles in the reader (2026-12-02; not started).** Today the reader switches between
  KJV and BSB only; the index has 12 Bibles. The Settings preference (what answers quote) stays
  KJV/BSB: each Bible added there needs its own `study/reader.yaml` wording and a check that
  answers follow it, and the Greek and Hebrew make no sense as an answer Bible.
  - **Easy (KJV numbering):** ASV, RV, WEB, Geneva, Statenvertaling, Greek TR and SBLGNT (NT
    only). Needs a grouped version menu in place of the switch; a version that lacks the current
    book marked unavailable ("the TR has only the New Testament") instead of failing; the
    "omitted, shown from the KJV" note only for English Bibles (not KJV English inside the
    SBLGNT); and the SBLGNT's CC BY credit line.
  - **Skip missing books when scrolling:** `st.index.scripture.chapter`'s prev/next only look at the next
    book, so a gap ends the scroll (the LXX here lacks Nehemiah, Esther and Daniel: Ezra has no
    "next").
  - **Harder (own numbering): Hebrew WLC and Greek LXX.** The WLC has Malachi 3:19–24 (no
    Malachi 4), Joel 4, and psalm titles as verse 1; LXX psalms are numbered the Greek way (its
    Psalm 23 is the KJV's 24; `st.bible.lxx_psalm` maps them but the reader doesn't use it).
    Switching keeps the numbers, so it lands on the wrong verse, psalm or a missing chapter, and
    "Commentary and sermons" (English numbering) can point at the wrong verses. Cheap: label
    them "Hebrew/Greek numbering" and open the chapter's start on a switch. Full: a
    versification mapping table. The WLC also needs right-to-left layout and a Hebrew font.
- **Refresh for continued (resumed) conversations**; today it is hidden for them.
- ~~**Link the Sources bullets in saved conversations**~~ (done 2026-12-08: a saved conversation
  is shown from its transcript, as the live answer was; see FRONTEND.md).
- **Preference changes mid-chat:** send them with each question through the SDK's
  `UserPromptSubmit` hook (`additionalContext`), so they apply without a new chat and don't
  alter the saved question.
- **Quick Ask (idea, 2026-12-02; needs more thought before building).** A second button next to
  Ask, for questions that need no library research: definitions ("What does propitiation
  mean?"), simple facts ("Who was the mother of Jesus?") and follow-ups the conversation already
  covers ("say that more simply"). A few seconds and a cent or two, against about half a minute
  and $0.35.
  - **Label it:** "Quick answer, from general knowledge, not looked up in the library", with a
    **Look it up properly** button under it that asks again with full research.
  - **No citations from memory:** Bible references are fine (readers can open them), but no
    bracketed confession or author citations, which would look like the checked ones.
  - **Same chat, tools off for the turn** (preferred) rather than a direct model call: the
    agent keeps the conversation, so later full Asks know about the exchange, and the reader's
    settings apply. The study prompt is already cached, so it stays cheap.
  - **It may decline:** a question that needs the library ("What does Hodge say…") gets a
    one-line pointer to a full Ask instead of a guess.
  - Also: its own label in the cost log and quotas; how it fits on a phone (a second button, or a
    long-press).
  - **Open questions:** whether readers will pick the right button; the alternative is that
    Theo decides for itself whether to research (simpler for readers, but they lose control and a
    wrong guess is invisible); how much general knowledge a quick answer may use under a non-
    Reformed lens; whether quick answers count against the daily quota.

Retrieval
- **A RAG layer: considered 2026-12-05 and parked.** RAG here means fetching the top passages
  before the agent starts and answering from them. Not worth the risk for now. Retrieval is
  measured as working (§7): reranked paraphrase hit@1 0.78, the expected work in a library-wide
  top 3 for 0.88 of pairs, and topic hit@10 1.00. The open reports in `improvements/log.md` are
  works the library lacks (author-missed) and long unsplit sections (slow-lookup), not search
  failures.
  - Figures (usage log and `theo costs`, about 30–42 answers): $0.35 and 44.5 s an answer (model
    36 s, tools 12 s), 6–7 tool calls. Answers with 1–5 calls still cost $0.31, and each extra
    call adds about 1–2¢. Search listings are about 27% of delivered text but only 17% of it is
    cited. So retrieval changes could save perhaps 5–10% at most.
  - Smaller steps, in order of risk (lowest first), if wanted:
    1. `st topic` also takes every standards node containing the topic's exact phrase. Test:
       covenant-of-works includes WLC Q. 31/92/93/97 and LBCF 20.1.
    2. Shorter search listings: ~1–2¢ an answer; check with `eval/retrieval.py`.
    3. Paragraph-level hits inside long nodes, with `st read` opening around them: for deep
       comparisons (about 1 in 6 answers, 11+ calls). Aim for 16–20 calls down to ~8–10.
    4. Prefetch, the real RAG test: give the agent a reranked candidate list up front. Keep it
       only if it wins on calls, time and cost with no loss in expected sources cited or in a
       blind side-by-side reading.
  - Before any of these, build the measuring:
    - a whole-answer eval: a fixed set of 15–20 questions through the chat API, like
      `eval/reader_compare.py`, with `--no-cache`, the baseline run twice to see the noise;
    - the open log reports turned into retrieval test cases with known right answers.
- **Where answer cost goes: check this first, as it costs nothing to look.** Cache writes look like
  about half of answer cost: ~970K tokens over ~30 Opus answers, about 32K an answer, against about
  6K tokens of tool output an answer. The likely cause is the study instructions being stored
  again after the 5-minute cache expires between questions. Not yet verified. If it holds, the
  levers are:
  - a 1-hour cache for the study instructions;
  - shorter study instructions;
  - study mode on Sonnet (below).

  Any of these may save more than all the retrieval steps together.

Cost and context (see `theo usage`, FRONTEND.md, and
`docs/Adaptive_Context_Management_Proposal_v2.pdf`)
- **First rules from the usage log**, once a few dozen questions are logged:
  - fewer or shorter search hits (about half of search-listing text goes unused);
  - shorter default reads;
  - stubs for used-up navigation output at question boundaries, in the proxy.

  Watch faults (repeat lookups) and the eval for quality.
- **Long conversations: growing context and cost (added 2026-11-30).**
  - Each Theo chat is one continuing Claude Code session, so every question resends the whole
    history, including all the book text earlier `st read`/`find`/`search` calls pulled in
    (often thousands of words per answer).
  - Prompt caching bills resent turns at about a tenth of the price, but only while the cache is
    warm (about 5 minutes). A reader pausing to read, or a chat suspended after 10 minutes
    (`config.SUSPEND_MINUTES`) and restarted from its transcript, pays full price for the whole
    history again.
  - Claude Code auto-compacts only near the context limit; it bounds the size, not the cost,
    and each compaction is itself a large call.
  - The daily quota counts questions, not dollars, so 15 questions deep in one chat may cost
    several times 15 fresh chats.
  - Data so far is too thin: no chat has gone past 2 questions. On the server, first answers
    average $0.24 (max $0.68) and second answers $0.48 (3 cases).
  - Next steps:
    - Measure: one long chat (10–15 questions, with some pauses over 5 minutes), then cost per
      answer by position in the chat from `usage.db` / `theo costs`.
    - Then consider explicit compaction at question boundaries rather than relying on Claude
      Code's. For example, in the proxy, replace earlier turns' tool output with stubs (node ID,
      citation, a line of summary), keeping passages that were cited or quoted. The usage log
      already records which chunks each answer used. Or, after N questions or past a size,
      offer a new chat that starts with a short summary.
    - Possibly count cost, not only questions, against the daily quota.
- **Go deeper with subagents** (per-author readers on a cheaper model, with `max_budget_usd`).
  Baseline to beat: $0.81 and 155 s for one thorough answer.
- **Cache extras:**
  - match reworded questions (embeddings, with care not to serve a wrong answer);
  - precompute the example questions;
  - in Phase C, include the works a user may see in the cache key.
- **Terse summaries** make an extra session-title request; turn it off.
- **Study mode on Sonnet** (`config.MODEL`): compare a few answers side by side before switching.

Small bugs and chores
- **`st read <work-id>` crashes** (e.g. `st read berkhof`). It should show the outline, as
  `/api/node/<work-id>` now does.
- **Test conversations:** remove the duplicates left in `conversations/` by test runs
  (covenant of works, adoption, chief end of man, the Sabbath), with the owner's OK.

*Known rough edges*
- **Missing headings:** 6 in Strong and 4 in Grudem, which fall back to the page top.
- **Hodge:** footnotes sit mid-paragraph at page breaks. Other `vii.`/`viii.` slips besides Rom. 8:1 haven't been checked.
- **Calvin's *Institutes*:** the CCEL page numbers are odd, so cite by book and chapter.
- **Edwards, *Religious Affections*:** the signs get clumsy citations ("I XII").
- **LXX Jeremiah** chapter order isn't converted.
- **Kuyper, Warfield and Machen** aren't on the CCEL; they need an archive.org or Gutenberg importer.
- **Open log entry:** no book on the historical-Jesus question (candidates are Paley's *Evidences* and Lardner).

*Deferred decisions*
- Where to version the public-domain texts, if anywhere (§18).
- Whether to back up `conversations/` to a private repo.

| # | Milestone | Done when |
|---|---|---|
| M1 | **Extraction**: a tree for each of the six books, written to `data/books/` | `st toc <work>` matches each book's printed table of contents; 5 random nodes per work spot-checked; Bavinck study questions gone; page-number check done (§4.4) |
| M2 | **Index, plus `st search / toc / read / near`** | Searching "justification forensic" returns relevant nodes from every author; `read` respects its cap |
| M3 | **Topic map** drafted and reviewed | `st topic <locus>` works for every top-level topic |
| M4 | **Study mode**: `study/CLAUDE.md`, `research-question` skill, `st verify` and its hook, permissions | 10 sample questions give well-cited brief answers; verification runs automatically |
| M5 | **Improvement loop**: `st log-improvement`, metrics hook, `/dev` skill with its triage procedure, `eval/run.py` | One full cycle done: use it in study mode, triage in dev mode, fix, eval passes |
| M6 | **Comparisons**: `author-reader` subagent and `compare-authors` skill; node summaries | Expanded answers cover all six authors in parallel |
| M7 | *(driven by the log)* Embeddings, Scripture index, new skills | Added when the log or eval shows they're needed |
| M8 | Web UI on the Agent SDK (Theo; phases in `FRONTEND.md`) | Phase A: localhost chat with streaming and citation panel |

M1 is the step most likely to need manual adjustment, especially Strong's and Boyce's trees, which have to be built mostly from headings found in the text. After M5, new work is mostly chosen from the improvement log.

---

## 14. Decisions

| Question | Decision |
|---|---|
| Page numbers | Printed page where the PDF carries one, otherwise the PDF page marked as such; Strong and Berkhof are cited by their own divisions (§4.4) |
| Bavinck study questions | Dropped |
| Adding books later | Each book has its own extractor behind a common interface; an `add-book` dev skill handles the procedure |
| Default answer length | Brief by default; expand to the author-by-author version on request |
| Notes | Conversations saved as Markdown; no tagging or search over them for now |
| Hierarchy | Each book keeps its own tree of `Node`s; there is no fixed Part/Chapter/Section scheme (§3) |
| Storage | SQLite, derived from the Markdown; rebuilt into a new file and swapped in; one connection per thread |
| Runtime | Claude Code (Agent SDK if a web UI is built later); no custom agent loop |
| Learning | Study mode logs problems; dev mode, with the developer, decides on and makes changes (§11) |
| Dev guidance | One `dev` skill, started only by typing `/dev`; the root `CLAUDE.md` stays neutral so study sessions don't inherit it (§11.5) |

## 15. Open questions

1. **File granularity.** One Markdown file per chapter is proposed. Strong's chapters can run very long; should a book be allowed to set `file_level` deeper than Chapter?
2. **Node summaries.** Generating a 1–2 sentence summary for every internal node (several thousand nodes in all) is a one-off cost that makes outline browsing much more useful, for you and for the agent. This is planned for M6, but could move earlier if the outlines aren't informative enough.

---

## 16. Confessions and catechisms (added 2026-11-27)

- **Sources.** The Westminster Standards come from the PCA's own PDFs (pcaac.org). They are parsed by font size: body, footnote markers, footnote text and bold references are each set at a different size. They were checked word for word against the 1646/47 text, and the differences are exactly the American revisions and the PCA's amendments (WCF 20.4, 22.3, 23.3, 24.4, 25.6 and ch. 31; WLC Q. 109). The other documents come from the Apache-licensed Reformed Standards compendium (YAML). See `texts/confessions/README.md` and `texts/catechisms/README.md`.
- **Structure.** Each document keeps its own numbering:
  - WCF, LBCF, Savoy: Chapter › Section (`wcf.11.1`);
  - WSC, WLC, CYC: Questions (`wsc.q33`);
  - Heidelberg: Lord's Day › Question (`hc.ld23.q60`);
  - Dort: Head › Article, plus Rejection of Errors (`dort.i.a7`, `dort.i.rej.r3`);
  - Belgic, Scots, Second Helvetic, Thirty-Nine Articles: Articles or Chapters (`belgic.22`);
  - the creeds: one node each.

  Proof texts are Markdown footnotes, holding references only.
- **Citations** use the conventional short forms: `WCF 11.1`, `WSC Q. 33`, `HC Q. 60 (LD 23)`, `Dort I, Rej. 3`, `BC Art. 22`. Each work's `_book.yaml` carries `category` and `short`.
- **Search.** `st search` defaults to `-c theology`, so the per-work balance stays readable. Study mode searches the Westminster Standards explicitly (`-w wcf,wlc,wsc`) for doctrinal questions, and all standards with `-c standards`.

## 17. Library categories (added 2026-11-27)

The categories follow how books are *used*, not only their subject. `texts/README.md` lists what is on each shelf.

- **Bibles, standards and theology:** described above. Calvin's *Institutes* has joined the systematic theologies, and `theology/monographs/` holds works on a single doctrine.
- **commentaries:** looked up by verse. Keyword search works for now. The Scripture index (§7) is the natural next step, because commentaries grow fast (Henry vol. 6 alone is 1.2M words).
- **reference:** Bible dictionaries, with one node per entry (`easton.p.propitiation`).
- **background** (added 2026-12-02): biblical history, geography, customs and archaeology
  (Josephus, Edersheim, Ramsay). All from before 1900, so the study rules tell the agent to say
  when its sources predate the modern discoveries.
- **apologetics, history, practical, ministry:** "practical" merges devotional writing and ethics, which is how the Puritans' "practical divinity" works.
- **sermons** (added 2026-11-28): Spurgeon's *New Park Street / Metropolitan Tabernacle Pulpit* from
  spurgeongems.org, one PDF per sermon, read by `src/st/ingest/spurgeon.py`. Tree: Volume › Sermon ›
  Division, where divisions are Spurgeon's own numbered heads (`spurgeon_mtp.v17.s979.ii`). The sermon
  heading carries its text (`No. 979. Faith and Regeneration (1 John 5:1)`). Pages are PDF pages within
  each sermon. The files are listed in `sources/spurgeon_mtp.yaml` (one line per file, fetched
  with a delay). The pilot was vol. 17 (60 sermons, 432K words); all 63 volumes are now in (3,556
  sermons, 24.9M words, about four times the rest of the library), which is why sermons have their
  own category outside the default search.
- **Reference queries** (added 2026-11-28): when the whole `st search` query is a Bible reference, it
  first returns nodes whose heading ends in an overlapping passage (`(Luke 15:8-10)`), then text
  matches for the reference in each book's spelling (the full name and the `st.bible` abbreviations,
  with Arabic or Roman chapter numbers: `Rom. 5:12`, `Romans v. 12`). If nothing matches, it falls
  back to a word search. This is a stopgap until the Scripture index (§13, next step 1).

How it works:
- **Import.** New books come from CCEL ThML through the generic `src/st/ingest/thml.py`. It keeps the book's own divisions, turns `<pb>` into print pages and notes into footnotes, makes one node per dictionary entry, and treats a wrapping `<div>` as transparent.
- **Storage.** The category is the folder path under `texts/` (`theology/systematic`). `data/books/` mirrors it. `st search -c theology` includes its subfolders.
- **Tags.** These cut across categories (tradition, era) and live in `TAGS` in `ingest/run.py`. Each work's `_book.yaml` and the `works.tags` column carry them, and `st search -t puritan` filters by them across all categories.
- **Citations.** For the new works, every division counts: numbered divisions by number and the rest by title, as in *Henry, Commentary "Romans" ch. V, p. 363*.

## 18. Repository and source texts (added 2026-11-28)

The public GitHub repository holds **code, docs, the study-mode setup, `catalog.yaml` (with `sources/`) and `data/corrections.yaml`**. It does not hold the texts. The split is by licence: Grudem, the 2024 Bavinck rendering and the PCA's proof-text PDFs are under copyright, and so is their extracted text in `data/books/` and in the index.

- **`catalog.yaml`** (replacing `sources.yaml`, 2026-11-28) has one entry per work and per Bible, and is the single source of truth for what used to be spread across the code: display name, author, title, year, tradition, tags, citation style (`cite`, `pages`), provenance notes, licence (`status`, `terms`, and `send_to`, the destinations its text may go to, read by `st.licence`) and every file in `texts/` with its URL (CCEL, eBible, the PCA site, and GitHub collections pinned to a commit) and SHA-256. Work IDs and Bible version IDs are separate namespaces (`wlc` is both the Larger Catechism and the Leningrad Codex). The importers supply only each work's tree. Big file lists live under `sources/` (`sources/spurgeon_mtp.yaml`).
- **File names** follow `Author_Title[_Qualifier].ext`, with underscores between fields and hyphens within them (`Hodge_Systematic-Theology_Vol-1.pdf`, `King-James-Version_1769.json`); no author for Bibles and confessions. Third-party bundles keep their upstream names inside a readable folder. A file's previous name is kept as `was:`, and `st fetch` moves an existing copy to the new name when its checksum matches.
- **`st fetch`** downloads them and verifies the checksums. It warns if an upstream site has changed a file. On 2026-11-28 a fetch into an empty directory got all 60 downloadable files, every checksum matched, and it took about 20 seconds. Retested after the move to `catalog.yaml`: all 60 single files plus a sample of sermons, every checksum matched, 27 seconds.
- **User-supplied books** (`user_supplied: true`) are Grudem, the Bavinck edition, and the Strong and Boyce PDFs, whose source wasn't recorded. `st ingest` skips any work whose source file is missing.
- **Ignored by git:** `data/books/` and `data/theology.db` are derived. `conversations/` holds personal notes.
- **Study mode** writes the improvement log only through `st log-improvement`. Its permissions allow just `uv run st`. Claude Code doesn't support `../` paths in Edit rules, and this keeps the permissions simple anyway.

Rebuild from a clean clone: `uv sync && uv run st fetch && uv run st ingest && uv run st index`.


## 19. Code quality plan (added 2026-11-30)

**Principle:** keep concerns loosely coupled when it is easy to do. Switching subjects isn't a goal,
but asking "would this survive a move from theology to philosophy?" is a good test of whether a
concern is separate. The framework (catalog, licences, the node tree, indexing, search, the chat
agent, the proxy and cache, the UI shell) should not need to know about Bibles, confessions or
sermons. Those belong to the domain: `catalog.yaml`, the importers, study mode's prompt, and a
`scripture` module.

This is not a rule to follow strictly. Remove *incidental* leaks: domain details sitting in
generic code for no reason, which make that code harder to read. Don't add abstraction
(plugin registries, extension points, configuration for things that never vary) just to keep
theology out; where separating would add complexity or cognitive load, leave it as it is.

Each step below is a few small commits and leaves everything working. Tests come first so the
refactors after them are checked.

**Step 1. Tests that don't need the real library** *(done 2026-11-30: 74 Python tests, 10 web tests, CI)*
- One paths module (`st.paths`: project root, data dir, index path, books dir) with an
  environment override, replacing the `ROOT`/`DB_PATH` constants imported in many places.
- A fixture library in `tests/fixtures/`: two or three short public-domain works in
  `data/books/` form (a catechism, a book with chapters and pages, a commentary section, a
  sermon) and a few Bible chapters, indexed into a temporary directory by a session fixture.
  The tests that skip today without `data/theology.db` run on it instead.
- Direct tests for `cite()` and `source_line()`: one expected string per citation style.
- CLI smoke tests (Typer's `CliRunner`) for `search`, `read`, `toc`, `verse`, `commentary`,
  `cite`, `sources`.
- A fake Agent SDK client for `theo.chat.session.Session`: streaming, Stop, a second question while
  busy, a dropped connection.
- Vitest in `web/` for the pure functions: `scripture.ts`, `sections.ts`, `passage.ts`,
  `settings.ts` migration.
- CI (GitHub Actions): pytest, the web build, vitest. Ruff with a light rule set.

**Step 2. Licences as their own concern** *(done 2026-11-30)*
- `st.licence` is the only place that reads a work's licence, and it knows nothing about the
  subject. `licence.may_send(work, destination)` answers where a work's text may go.
- Each licence in `catalog.yaml` lists its destinations explicitly: `send_to: [answering_model,
  judges]`, replacing `send_to_external_services`. Anything not listed is refused.
- Decided with the owner: Grudem and the 2024 Bavinck rendering go to the answering model (as
  study mode already did) but not to judges such as Jev.
- `st catalog --check` checks every licence block.
- Later, with users: *who may see* a work (the owner only, or everyone; `serve_to_others`,
  Phase C) goes in the same module. Sending to the answering model is enforced once the typed
  tools of Phase C replace Bash.

**Step 3. Errors, and shared code where the CLI and Theo duplicate it** *(done 2026-11-30)*
- `st.errors` (`NotFound`, `NotReady`, `CatalogError`) instead of `SystemExit`. The CLI prints
  them as "Error: …" (exit status 1); Theo maps them to 404 and 503.
- No separate `st.service` layer for now: the CLI was already thin over `query.py`,
  `passages.py` and `render.py`, so a layer would only add indirection. The one duplicate, the
  commentary listing, is `passages.listing()`. The typed tools of Phase C are the time to add
  data-returning functions for the rest (and to stop parsing the agent's command text in
  `theo.chat.links` and `theo.chat.usage`).
- `st.text` holds the heading helpers the read side used to import from the Spurgeon importer.

**Step 4. One list of shelves, and the app's wording in one place** *(done 2026-11-30)*
- The shelves (order, category display names, the wording used in the agent's prompt) are
  defined once, under `shelves:` in `catalog.yaml`; `query.CATEGORY_ORDER`, the library page and
  `prefs.SHELVES` read them. `st catalog --check` flags a category on no shelf.
- The client's subject-specific wording (welcome text, example questions, the preferences note)
  is in `web/src/content.ts`, with the longer passages (About, welcome, example questions, the
  invitation message) as Markdown files in `web/src/text/`, imported with `?raw`. Kept in the client rather than served by an `/api/app` endpoint,
  which would add a fetch and a loading state for no gain.

**Step 5. Citation styles by name** *(done 2026-11-30)*
- `st.cite` holds the citation and Sources-line code (out of `query.py`, which re-exports
  `cite` and `source_line`). A work's style is its catalog `cite.style`, else its shelf's
  `cite` (standards: confessional; sermons: sermon), else "divisions"; a commentary section on
  a passage is cited by the passage in any style.
- Checked: citations and Sources lines are unchanged for 47,738 nodes across the real library.

**Step 6. The Bible code together** *(done 2026-11-30, reduced)*
- The Bible reader's chapter and paging logic moved from `theo/api.py` into `st.bible.chapter()`;
  the endpoint only maps errors to HTTP statuses.
- The client's Bible reader (`BibleView`, "On this passage") is its own file, `BibleView.tsx`,
  out of `SidePanel.tsx`.
- Not done: moving `bible.py` and `index/passages.py` into an `st.scripture` package. It would
  rename imports in about fifteen places for grouping alone.

**Step 7. Theo's API in routers** *(done 2026-11-30)*
- `theo/api.py` keeps the app, its start-up and shutdown, and serving the built front end;
  the endpoints are in `theo/routes/` (`chat`, `library`, `feedback`).
- Not done yet: a `current_user()` dependency. With no users it would do nothing; it comes with
  login in Phase B.

**Step 8. The ingest registry into the catalog** *(done 2026-11-30)*
- The 15 CCEL works still written out in `ingest/run.py` now have `ingest:` blocks in
  `catalog.yaml`, like the other CCEL books; checked that every CCEL work's import spec is
  unchanged. `run.py` lists only works with their own importers (the systematics, the
  confessional documents, Spurgeon), whose arguments are importer-specific.

**Step 9. Imports at the top of each module** *(done 2026-12-07)*
- About 160 imports moved out of functions. The few left are commented: slow packages
  (`fastembed`, `typesafe_sdk`), the `st` client's start-up, and the lookup service's preload.
- The import cycles they hid were fixed, not hidden again: module imports on the
  `query`/`cite`/`bible`/`passages` edges, `ancestors` moved into `st.cite`, and the owner's
  "Right now" endpoint moved from the auth routes to the admin routes.
- Rule: import at the top. Read a value that tests replace through its module
  (`conversation.CONV_DIR`), not with `from … import CONV_DIR`.

**Step 10. Theo's live state out of module globals** *(done 2026-12-10: `theo.state.AppState`,
`st.rerank.Judge`; see `RefactoringPlan.md`, phase 3. The paths and settings became arguments too.)*
- Today the running state is module-level variables: `routes/chat.sessions` (open chats),
  `llmproxy.keys` and `_client` (whose API calls are whose, and the HTTP client),
  `llmcache.stats`, `summaries.jobs`, `routes/auth._failures` (failed sign-ins),
  `lookup._used` (quick-lookup limits) and `routes/library._library_cache`. In `st`,
  `rerank` keeps a cache and a `LAST_ERRORS` value that `search` reads after calling it.
- Proposed: one state object made at start-up (`api.py`'s lifespan) and kept on `app.state`;
  routes get it through a FastAPI dependency, and `Session` is given the key registry and cache
  stats instead of reaching into `llmproxy` and `llmcache`. Tests build their own state instead
  of replacing module variables. `rerank` returns its errors rather than leaving them in a global.
- Leave true constants (models, prices, paths, settings read from the environment at start-up)
  as module constants: they don't change while Theo runs.
- Touches the agent, the proxy, most routes, and the tests that replace `llmproxy.keys` or
  `sessions`.

**Not in this plan (larger):** typed in-process tools replacing Bash (Phase C), rebuilding the index
per work (needed for user-added sources, Phase D), and `data/app.db` (Phase B).
