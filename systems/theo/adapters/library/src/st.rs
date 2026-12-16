//! The agent's lookup tool, `st`: one command in (as its words), the text it prints out.
//!
//! Ported command for command from the original Theo's `st/cli`, so that the same command prints
//! the same text here as there: the agent's instructions, and the part that describes lookups to
//! the reader, were both written against that text. `examples/st_compare.rs` checks it against
//! the original's own code.
//!
//! Like every lookup, a command is not told who is asking. It is run on a view of the index that
//! leaves out the works it is told to leave out (as the original's `st` does with `ST_HIDE`), and
//! it reports every work its text draws on, so that the part that asked can check them.
//!
//! What is not the original's: there is no judging service here (the original asks one, Jev, in
//! `search --rerank` and `topic`). `search --rerank` says so and searches as without it; `topic`
//! finds its candidates as the original does, by meaning and by the topic's names, and lists
//! them unjudged, and says so. Without the vectors (`meaning`), search is by words and says so.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use rusqlite::types::Value as Sql;
use rusqlite::{Connection, Row};

use crate::catalog::Catalog;
use crate::index::{self, number, strip_markers, text};
use crate::meaning::{self, Meaning, Only};
use crate::{bible, cite};

/// What a command came to: its text so far, and whether it stopped on an error.
pub struct St<'a> {
    pub db: &'a Connection,
    pub catalog: &'a Catalog,
    pub data: &'a Path,
    /// Search by meaning, when the library has its vectors.
    pub meaning: Option<&'a Meaning>,
    pub out: RefCell<String>,
    /// Every work the text draws on.
    pub drawn: RefCell<BTreeSet<String>>,
}

/// A command that stopped: what it says instead of going on.
pub type Stop = String;

/// A row of `nodes`.
#[derive(Debug, Clone, Default)]
pub struct N {
    pub id: String,
    pub work: String,
    pub parent: String,
    pub seq: i64,
    pub depth: i64,
    pub level: String,
    pub heading: String,
    pub text: String,
    pub own_words: i64,
    pub total_words: i64,
    pub page_start: String,
    pub summary: String,
    pub kind: String,
    pub file: String,
}

fn read_n(r: &Row) -> rusqlite::Result<N> {
    Ok(N {
        id: text(r, "id")?, work: text(r, "work_id")?, parent: text(r, "parent_id")?, seq: number(r, "seq")?, depth: number(r, "depth")?,
        level: text(r, "level")?, heading: text(r, "heading")?, text: text(r, "text")?, own_words: number(r, "own_words")?,
        total_words: number(r, "total_words")?, page_start: text(r, "page_start")?, summary: text(r, "summary")?, kind: text(r, "kind")?, file: text(r, "file")?,
    })
}

/// 1234567 as "1,234,567".
pub fn thousands(n: i64) -> String {
    let digits = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 { out.push(','); }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

pub fn size(words: i64) -> String {
    format!("{}w", thousands(words))
}

/// A text as the original's language prints it inside a message: in quotes.
pub fn quoted(s: &str) -> String {
    if s.contains('\'') && !s.contains('"') { format!("\"{s}\"") } else { format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'")) }
}

fn s_if(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The words of a command sorted into what is looked up and its options.
pub struct Args {
    pub pos: Vec<String>,
    valued: BTreeMap<&'static str, String>,
    flags: BTreeSet<&'static str>,
}

impl Args {
    /// `valued` and `flags`: each option's spellings, the first being the name it is asked for by.
    pub fn read(command: &str, words: &[String], valued: &[&[&'static str]], flags: &[&[&'static str]]) -> Result<Args, Stop> {
        let mut out = Args { pos: Vec::new(), valued: BTreeMap::new(), flags: BTreeSet::new() };
        let (mut it, mut only_pos) = (words.iter(), false);
        while let Some(word) = it.next() {
            if only_pos || !word.starts_with('-') || word == "-" || word.chars().nth(1).is_some_and(|c| c.is_ascii_digit()) && !word.starts_with("--") {
                out.pos.push(word.clone());
                continue;
            }
            if word == "--" { only_pos = true; continue; }
            let (name, given) = match word.split_once('=') {
                Some((n, v)) if word.starts_with("--") => (n, Some(v.to_string())),
                _ => (word.as_str(), None),
            };
            if let Some(names) = valued.iter().find(|names| names.contains(&name)) {
                let value = match given { Some(v) => v, None => it.next().cloned().ok_or_else(|| format!("Error: Option '{name}' requires an argument.\n"))? };
                out.valued.insert(names[0], value);
            } else if let Some(names) = flags.iter().find(|names| names.contains(&name)) {
                out.flags.insert(names[0]);
            } else {
                return Err(format!("Usage: st {command} [OPTIONS]\nError: No such option: {name}\n"));
            }
        }
        Ok(out)
    }
    pub fn get(&self, name: &str) -> Option<&str> {
        self.valued.get(name).map(String::as_str)
    }
    pub fn flag(&self, name: &str) -> bool {
        self.flags.contains(name)
    }
    pub fn number(&self, name: &str, default: i64) -> Result<i64, Stop> {
        match self.get(name) {
            None => Ok(default),
            Some(v) => v.parse().map_err(|_| format!("Error: Invalid value for '{name}': {} is not a valid integer.\n", quoted(v))),
        }
    }
    /// The one thing looked up, where a command takes exactly one.
    pub fn one(&self, command: &str, what: &str) -> Result<&str, Stop> {
        match self.pos.as_slice() {
            [one] => Ok(one),
            [] => Err(format!("Usage: st {command} [OPTIONS] {what}\nError: Missing argument '{what}'.\n")),
            [_, more @ ..] => Err(format!("Usage: st {command} [OPTIONS] {what}\nError: Got unexpected extra argument{} ({}). Put a phrase or a reference of several words in quotes.\n", s_if(more.len()), more.join(" "))),
        }
    }
    pub fn list(&self, name: &str) -> Option<Vec<String>> {
        self.get(name).map(|v| v.split(',').map(String::from).collect())
    }
}

/// One passage found by a search.
pub struct Hit {
    pub node: String,
    pub work: String,
    pub level: String,
    pub words: i64,
    pub path: String,
    pub snippet: String,
    pub cite: String,
}

struct Match {
    chunk: i64,
    node: String,
    work: String,
    page: String,
}

static FTS_SYNTAX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""|\b(AND|OR|NOT|NEAR)\b|\*"#).unwrap());
static FTS_TERM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\w’']+").unwrap());
static PLAIN_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\w+").unwrap());
static HAS_DIGIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d").unwrap());
static PARAGRAPHS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n\s*\n").unwrap());
static PAGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<!-- p\.(\S+?) -->").unwrap());
static IN_QUOTES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""([^"]+)""#).unwrap());
static QUOTED_OR_EMPTY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""[^"]*""#).unwrap());
static FIND_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\w']+").unwrap());

/// Plain words are any of them (the ranking prefers passages with more); quoted phrases and
/// explicit search syntax pass through.
pub fn fts_query(q: &str) -> String {
    if FTS_SYNTAX.is_match(q) {
        return q.to_string();
    }
    let terms: Vec<String> = FTS_TERM.find_iter(q).map(|m| m.as_str()).filter(|t| t.chars().count() > 1).map(|t| format!("\"{t}\"")).collect();
    if terms.is_empty() { "\"\"".to_string() } else { terms.join(" OR ") }
}

fn roman(mut n: u32) -> String {
    let mut out = String::new();
    for (v, r) in [(100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] {
        while n >= v {
            out.push_str(r);
            n -= v;
        }
    }
    out
}

/// The query as Bible references, if it is one ("1 John 5:1", "Ps 70").
pub fn refs_of(q: &str) -> Option<Vec<bible::Ref>> {
    if !HAS_DIGIT.is_match(q) { None } else { bible::parse(q.trim()) }
}

/// Search phrases for a reference as the books write it: "Romans 5:12", "Rom. 5:12", "Rom. v. 12".
fn ref_query(refs: &[bible::Ref]) -> String {
    let mut phrases = BTreeSet::new();
    for r in refs {
        let shown = bible::display(r.book);
        let mut names: Vec<&str> = vec![&shown, r.book];
        names.extend(bible::BOOKS.iter().find(|(b, _)| *b == r.book).map(|(_, a)| a.iter().copied()).into_iter().flatten());
        for name in names {
            let lower = name.to_lowercase();
            let toks: Vec<&str> = PLAIN_WORD.find_iter(&lower).map(|m| m.as_str()).collect();
            for ch in [r.ch1.to_string(), roman(r.ch1)] {
                let mut all: Vec<String> = toks.iter().map(|t| t.to_string()).collect();
                all.push(ch);
                if let Some(v) = r.v1 { all.push(v.to_string()); }
                phrases.insert(all.join(" "));
            }
        }
    }
    format!("text : ({})", phrases.iter().map(|p| format!("\"{p}\"")).collect::<Vec<_>>().join(" OR "))
}

/// What narrows a search: these works, this part of one, these shelves, these tags.
#[derive(Default, Clone)]
pub struct Narrow {
    pub works: Option<Vec<String>>,
    pub within: Option<String>,
    pub apparatus: bool,
    pub categories: Option<Vec<String>>,
    pub tags: Option<Vec<String>>,
}

impl Narrow {
    /// The conditions on `nodes n`, and their arguments.
    fn sql(&self) -> (Vec<String>, Vec<Sql>) {
        let (mut conditions, mut args): (Vec<String>, Vec<Sql>) = (Vec::new(), Vec::new());
        let t = |s: &str| Sql::Text(s.to_string());
        let some = |list: &Option<Vec<String>>| list.as_ref().filter(|l| !l.is_empty()).cloned();
        let (works, categories, tags) = (some(&self.works), some(&self.categories), some(&self.tags));
        let within = self.within.as_ref().filter(|w| !w.is_empty());
        if let (Some(categories), None, None) = (&categories, &works, within) {
            let any = categories.iter().map(|_| "category = ? OR category LIKE ?").collect::<Vec<_>>().join(" OR ");
            conditions.push(format!("n.work_id IN (SELECT id FROM works WHERE {any})"));
            for c in categories { args.extend([t(c), t(&format!("{c}/%"))]); }
        }
        if let (Some(tags), None) = (&tags, &works) {
            let any = tags.iter().map(|_| "(',' || tags || ',') LIKE ?").collect::<Vec<_>>().join(" OR ");
            conditions.push(format!("n.work_id IN (SELECT id FROM works WHERE {any})"));
            args.extend(tags.iter().map(|tag| t(&format!("%,{tag},%"))));
        }
        if let Some(works) = &works {
            conditions.push(format!("n.work_id IN ({})", vec!["?"; works.len()].join(",")));
            args.extend(works.iter().map(|w| t(w)));
        }
        if let Some(within) = within {
            conditions.push("(n.id = ? OR (n.id > ? AND n.id < ?))".to_string());
            args.extend([t(within), t(&format!("{within}.")), t(&format!("{within}/"))]);
        }
        if !self.apparatus {
            conditions.push("n.kind = 'body'".to_string());
        }
        (conditions, args)
    }
}

/// One row of the passages table that overlaps what was asked for.
pub struct OnRow {
    pub node: String,
    pub work: String,
    pub kind: String,
    pub span: String,
    start: i64,
    width: i64,
    year: i64,
}

impl<'a> St<'a> {
    pub fn echo(&self, line: &str) {
        let mut out = self.out.borrow_mut();
        out.push_str(line);
        out.push('\n');
    }
    fn draw(&self, work: &str) {
        if !work.is_empty() && !self.drawn.borrow().contains(work) {
            self.drawn.borrow_mut().insert(work.to_string());
        }
    }
    pub fn rows<T>(&self, sql: &str, args: Vec<Sql>, read: impl FnMut(&Row) -> rusqlite::Result<T>) -> Vec<T> {
        index::all(self.db, sql, rusqlite::params_from_iter(args), read)
    }
    pub fn node(&self, id: &str) -> Option<N> {
        let found = index::one(self.db, "SELECT * FROM nodes WHERE id=?", [id], read_n);
        if let Some(n) = &found { self.draw(&n.work); }
        found
    }
    pub fn work(&self, id: &str) -> Option<index::WorkRow> {
        let found = index::work(self.db, id);
        if found.is_some() { self.draw(id); }
        found
    }
    /// A division by its name; nothing for the name of a whole work; a stop for neither.
    pub fn get(&self, id: &str) -> Result<Option<N>, Stop> {
        match self.node(id) {
            Some(n) => Ok(Some(n)),
            None if self.work(id).is_some() => Ok(None),
            None => Err(format!("Error: No such node: {id}\n")),
        }
    }
    pub fn children(&self, id: &str) -> Vec<N> {
        index::all(self.db, "SELECT * FROM nodes WHERE parent_id=? ORDER BY ord", [id], read_n)
    }
    fn subtree(&self, id: &str) -> Vec<N> {
        index::all(self.db, "SELECT * FROM nodes WHERE (id = ?1 OR (id > ?2 AND id < ?3)) ORDER BY seq", [id.to_string(), format!("{id}."), format!("{id}/")], read_n)
    }
    pub fn cite(&self, node: &str, page: Option<&str>) -> String {
        cite::cite(self.db, self.catalog, node, page)
    }
    fn path(&self, node: &str) -> String {
        index::ancestors(self.db, node).iter().map(|n| n.heading.as_str()).collect::<Vec<_>>().join(" › ")
    }

    // ---------------------------------------------------------------- search

    /// The best-matching piece of each division whose text matches, best first.
    fn matches(&self, query: &str, narrow: &Narrow, skip: &BTreeSet<String>) -> Vec<Match> {
        let (conditions, args) = narrow.sql();
        let mut all = vec!["chunks_fts MATCH ?".to_string()];
        all.extend(conditions);
        let sql = format!(
            "SELECT c.id AS chunk, c.node_id, n.work_id, c.page, bm25(chunks_fts, 2.0, 1.0) AS score \
             FROM chunks_fts JOIN chunks c ON c.id = chunks_fts.rowid JOIN nodes n ON n.id = c.node_id \
             WHERE {} ORDER BY score LIMIT 2000", all.join(" AND "));
        let mut params = vec![Sql::Text(query.to_string())];
        params.extend(args);
        let (mut seen, mut best) = (BTreeSet::new(), Vec::new());
        for m in self.rows(&sql, params, |r| Ok(Match { chunk: number(r, "chunk")?, node: text(r, "node_id")?, work: text(r, "work_id")?, page: text(r, "page")? })) {
            if !skip.contains(&m.node) && seen.insert(m.node.clone()) {
                best.push(m);
            }
        }
        best
    }

    fn hit(&self, m: &Match, query: &str) -> Hit {
        let node = self.node(&m.node).unwrap_or_default();
        let snip = index::one(self.db, "SELECT snippet(chunks_fts, 1, '«', '»', ' … ', 24) AS s FROM chunks_fts WHERE chunks_fts MATCH ?1 AND rowid = ?2", rusqlite::params![query, m.chunk], |r| text(r, "s")).unwrap_or_default();
        Hit { node: m.node.clone(), work: m.work.clone(), level: node.level, words: node.total_words, path: self.path(&m.node), snippet: snip.split_whitespace().collect::<Vec<_>>().join(" "), cite: self.cite(&m.node, Some(&m.page)) }
    }

    /// The best pieces for a query of words, at most `k` a work, best first.
    pub fn matched(&self, query: &str, narrow: &Narrow, k: i64) -> Vec<Hit> {
        let mut per: BTreeMap<String, i64> = BTreeMap::new();
        let mut hits = Vec::new();
        for m in self.matches(query, narrow, &BTreeSet::new()) {
            let n = per.entry(m.work.clone()).or_default();
            if *n < k {
                *n += 1;
                hits.push(self.hit(&m, query));
            }
        }
        hits
    }

    /// Commentary sections and sermons on a passage overlapping any of `refs`. Within each work,
    /// sections that fit inside what was asked for are listed at their largest; a section larger
    /// than what was asked is listed only if nothing more specific matches.
    pub fn on(&self, refs: &[bible::Ref], kinds: &[&str]) -> Vec<OnRow> {
        let mut found: BTreeMap<String, (OnRow, bool)> = BTreeMap::new();
        let mut met: Vec<String> = Vec::new();
        for r in refs {
            let (Some(ord), lo) = (bible::ord(r.book), (r.ch1 * 1000 + r.v1.unwrap_or(0)) as i64) else { continue };
            let hi = (r.ch2 * 1000 + r.v2.unwrap_or(999)) as i64;
            let sql = format!("SELECT p.node_id, p.work_id, p.kind, p.start, p.stop, p.span, w.year FROM passages p JOIN works w ON w.id = p.work_id \
                               WHERE p.book_ord=? AND p.start<=? AND p.stop>=? AND p.kind IN ({})", vec!["?"; kinds.len()].join(","));
            let mut args = vec![Sql::Integer(ord as i64), Sql::Integer(hi), Sql::Integer(lo)];
            args.extend(kinds.iter().map(|k| Sql::Text(k.to_string())));
            for (row, stop) in self.rows(&sql, args, |r| {
                let (start, stop) = (number(r, "start")?, number(r, "stop")?);
                Ok((OnRow { node: text(r, "node_id")?, work: text(r, "work_id")?, kind: text(r, "kind")?, span: text(r, "span")?, start, width: stop - start, year: number(r, "year")? }, stop))
            }) {
                let inside = row.start >= lo && stop <= hi;
                let before = found.get(&row.node).is_some_and(|(_, was)| *was);
                if !found.contains_key(&row.node) { met.push(row.node.clone()); }
                found.insert(row.node.clone(), (row, inside || before));
            }
        }
        let ids: BTreeSet<String> = found.keys().cloned().collect();
        let mut drop = BTreeSet::new();
        for (id, (_, inside)) in &found {
            let dropped = if *inside {
                let pieces: Vec<&str> = id.split('.').collect();
                (1..pieces.len()).map(|i| pieces[..i].join(".")).any(|a| found.get(&a).is_some_and(|(_, fits)| *fits))
            } else {
                let under = format!("{id}.");
                ids.iter().any(|o| o.starts_with(&under))
            };
            if dropped { drop.insert(id.clone()); }
        }
        let mut keep: Vec<OnRow> = met.iter().filter(|id| !drop.contains(*id)).filter_map(|id| found.remove(id)).map(|(row, _)| row).collect();
        keep.sort_by(|a, b| (a.kind != "commentary", a.year, &a.work, a.start, a.width).cmp(&(b.kind != "commentary", b.year, &b.work, b.start, b.width)));
        for row in &keep { self.draw(&row.work); }
        keep
    }

    /// Search by words. A query that is a Bible reference first lists what is preached or written
    /// on that passage, then the passages that write the reference out.
    pub fn search(&self, q: &str, narrow: &Narrow, k: i64) -> Vec<Hit> {
        let refs = refs_of(q);
        let query = match &refs { Some(refs) => ref_query(refs), None => fts_query(q) };
        let (mut on_text, mut per): (Vec<Hit>, BTreeMap<String, i64>) = (Vec::new(), BTreeMap::new());
        if let Some(refs) = &refs {
            let (conditions, args) = narrow.sql();
            let filter: String = conditions.iter().map(|c| format!(" AND {c}")).collect();
            for row in self.on(refs, &["commentary", "sermon"]) {
                let mut params = vec![Sql::Text(row.node.clone())];
                params.extend(args.clone());
                let Some(n) = self.rows(&format!("SELECT n.* FROM nodes n WHERE n.id=? {filter}"), params, read_n).into_iter().next() else { continue };
                let count = per.entry(n.work.clone()).or_default();
                if *count >= k { continue; }
                *count += 1;
                let what = if row.kind == "sermon" { "on this text" } else { "commentary on" };
                on_text.push(Hit { path: self.path(&n.id), cite: self.cite(&n.id, None), node: n.id, work: n.work, level: n.level, words: n.total_words, snippet: format!("{what}: {}", row.span) });
            }
        }
        let seen: BTreeSet<String> = on_text.iter().map(|h| h.node.clone()).collect();
        let mut hits = Vec::new();
        for m in self.matches(&query, narrow, &seen) {
            let n = per.entry(m.work.clone()).or_default();
            if *n < k {
                *n += 1;
                hits.push(self.hit(&m, &query));
            }
        }
        let spaced = q.replace(':', " ");
        if refs.is_some() && hits.is_empty() && on_text.is_empty() && spaced != q {
            // No book writes the reference exactly so: fall back to its words.
            hits = self.search(&spaced, narrow, k).into_iter().filter(|h| !seen.contains(&h.node)).collect();
        }
        for h in on_text.iter().chain(&hits) { self.draw(&h.work); }
        on_text.extend(hits);
        on_text
    }

    /// The works a search by meaning may look in, or None for every work (`vectors._allowed_nodes`):
    /// as the search by words is narrowed, and always listed when this view of the index leaves
    /// some works out (the vectors cover every work).
    fn works_for_meaning(&self, narrow: &Narrow) -> Option<Vec<String>> {
        let some = |list: &Option<Vec<String>>| list.as_ref().filter(|l| !l.is_empty()).cloned();
        let (works, categories, tags) = (some(&narrow.works), some(&narrow.categories), some(&narrow.tags));
        let within = narrow.within.as_ref().filter(|w| !w.is_empty());
        let (mut conditions, mut args): (Vec<String>, Vec<Sql>) = (Vec::new(), Vec::new());
        let t = |s: &str| Sql::Text(s.to_string());
        if let Some(works) = &works {
            conditions.push(format!("id IN ({})", vec!["?"; works.len()].join(",")));
            args.extend(works.iter().map(|w| t(w)));
        } else {
            if let (Some(categories), None) = (&categories, within) {
                conditions.push(format!("({})", categories.iter().map(|_| "category = ? OR category LIKE ?").collect::<Vec<_>>().join(" OR ")));
                for c in categories { args.extend([t(c), t(&format!("{c}/%"))]); }
            }
            if let Some(tags) = &tags {
                conditions.push(format!("({})", tags.iter().map(|_| "(',' || tags || ',') LIKE ?").collect::<Vec<_>>().join(" OR ")));
                args.extend(tags.iter().map(|tag| t(&format!("%,{tag},%"))));
            }
        }
        let count = |table: &str| index::one(self.db, &format!("SELECT count(*) AS n FROM {table}"), [], |r| number(r, "n")).unwrap_or(0);
        let hiding = count("works") != count("main.works");
        if conditions.is_empty() && !hiding {
            return None;
        }
        let filter = if conditions.is_empty() { String::new() } else { format!(" WHERE {}", conditions.join(" AND ")) };
        Some(self.rows(&format!("SELECT id FROM works{filter}"), args, |r| text(r, "id")))
    }

    /// A passage found by meaning alone, at its nearest piece (`vectors._hit_from_chunk`).
    fn nearest_hit(&self, node: &str, chunk: i64) -> Hit {
        let n = self.node(node).unwrap_or_default();
        let (body, page) = index::one(self.db, "SELECT text, page FROM chunks WHERE id=?", [chunk], |r| Ok((text(r, "text")?, text(r, "page")?))).unwrap_or_default();
        let words: Vec<&str> = body.split_whitespace().collect();
        let snippet = format!("{}{}", words[..words.len().min(40)].join(" "), if words.len() > 40 { " …" } else { "" });
        Hit { node: node.to_string(), work: n.work.clone(), level: n.level, words: n.total_words, path: self.path(node), snippet, cite: self.cite(node, Some(&page)) }
    }

    /// The passages nearest a query's meaning, as hits (`vectors.search`, then `_hit_from_chunk`).
    fn nearest(&self, meaning: &Meaning, q: &str, narrow: &Narrow, depth: usize) -> Result<Vec<Hit>, Stop> {
        let works = self.works_for_meaning(narrow);
        let within = narrow.within.as_deref().filter(|w| !w.is_empty());
        let near = meaning.nearest(q, &Only { works: works.as_deref(), within, body: !narrow.apparatus }, depth).map_err(|e| format!("Error: {e}\n"))?;
        Ok(near.iter().map(|m| self.nearest_hit(&m.node, m.chunk)).collect())
    }

    /// Search by words and meaning, fused (`vectors.hybrid_search`): `depth` deep in each work in
    /// each list, at most `k` a work in the end. A Bible reference is searched for by words alone.
    pub fn hybrid(&self, meaning: &Meaning, q: &str, narrow: &Narrow, k: i64, depth: usize) -> Result<Vec<Hit>, Stop> {
        if refs_of(q).is_some() {
            return Ok(self.search(q, narrow, k));
        }
        let works = self.works_for_meaning(narrow);
        if works.as_ref().is_some_and(|w| w.is_empty()) {
            return Ok(Vec::new());
        }
        let query = fts_query(q);
        let mut per: BTreeMap<String, usize> = BTreeMap::new();
        let by_words: Vec<Match> = self.matches(&query, narrow, &BTreeSet::new()).into_iter().filter(|m| {
            let n = per.entry(m.work.clone()).or_default();
            *n += 1;
            *n <= depth
        }).collect();
        let within = narrow.within.as_deref().filter(|w| !w.is_empty());
        let near = meaning.nearest(q, &Only { works: works.as_deref(), within, body: !narrow.apparatus }, depth).map_err(|e| format!("Error: {e}\n"))?;
        let listed: Vec<(String, String)> = by_words.iter().map(|m| (m.node.clone(), m.work.clone())).collect();
        let hits: Vec<Hit> = meaning::fuse(&listed, &near, k.max(0) as usize, None).into_iter().map(|(node, _, from, _)| match from {
            meaning::From::Words(i) => self.hit(&by_words[i], &query),
            meaning::From::Meaning(chunk) => self.nearest_hit(&node, chunk),
        }).collect();
        for h in &hits { self.draw(&h.work); }
        Ok(hits)
    }

    fn cmd_search(&self, words: &[String]) -> Result<(), Stop> {
        let a = Args::read("search", words, &[&["--works", "-w"], &["--within"], &["--k", "-k"], &["--category", "-c"], &["--tag", "-t"], &["--pool"]], &[&["--all"], &["--keyword"], &["--rerank", "-r"]])?;
        let query = a.one("search", "QUERY")?;
        let tags = a.list("--tag");
        let category = a.get("--category").map(String::from).unwrap_or_else(|| if tags.is_some() { "all".into() } else { "theology".into() });
        let narrow = Narrow { works: a.list("--works"), within: a.get("--within").map(String::from), apparatus: a.flag("--all"), categories: (category != "all").then(|| category.split(',').map(String::from).collect()), tags };
        let k = a.number("--k", 3)?;
        let is_reference = refs_of(query).is_some();
        let meaning = self.meaning.filter(|_| !a.flag("--keyword"));
        // Said plainly, because the agent's instructions describe what the original does.
        if a.flag("--rerank") && !is_reference {
            let how = if meaning.is_some() { "by words and meaning, not reranked" } else { "by words only" };
            self.echo(&format!("**Note: --rerank was not applied.** This library has no judging service; the search below is {how}.\n"));
        } else if meaning.is_none() && !a.flag("--keyword") && !is_reference {
            self.echo("**Note: this search was by words only.** The vectors for search by meaning are not with this library, so a passage that puts the matter in other words is missed: try the books' own terms, and two or three phrasings.\n");
        }
        let hits = match meaning {
            Some(m) => self.hybrid(m, query, &narrow, k, 30)?,
            None => self.search(query, &narrow, k),
        };
        if hits.is_empty() {
            self.echo("No matches.");
            return Ok(());
        }
        for h in hits {
            self.echo(&format!("- `{}` ({}, {}) — {}", h.node, h.level, size(h.words), h.cite));
            self.echo(&format!("  {}", h.path));
            self.echo(&format!("  > {}", h.snippet));
        }
        Ok(())
    }

    // ---------------------------------------------------------------- the books

    fn cmd_works(&self) -> Result<(), Stop> {
        struct W { id: String, author: String, title: String, year: Option<i64>, tradition: Option<String>, tags: String, page_note: Option<String>, category: String }
        let mut works = index::all(self.db, "SELECT * FROM works ORDER BY year, id", [], |r| Ok(W { id: text(r, "id")?, author: text(r, "author")?, title: text(r, "title")?, year: r.get("year")?, tradition: r.get("tradition")?, tags: text(r, "tags")?, page_note: r.get("page_note")?, category: text(r, "category")? }));
        works.sort_by_key(|w| self.catalog.rank(&w.category));
        let none = || "None".to_string();
        let mut shelf = None;
        for w in works {
            self.draw(&w.id);
            if shelf.as_ref() != Some(&w.category) {
                self.echo(&format!("\n## {}", w.category));
                shelf = Some(w.category.clone());
            }
            let by = if w.author.is_empty() { String::new() } else { format!("{}, ", w.author) };
            self.echo(&format!("- **{}** — {by}*{}* ({}); {}", w.id, w.title, w.year.map(|y| y.to_string()).unwrap_or_else(none), w.tradition.unwrap_or_else(none)));
            let tags = if w.tags.is_empty() { String::new() } else { format!("  [{}]", w.tags) };
            self.echo(&format!("  {}{tags}", w.page_note.unwrap_or_else(none)));
        }
        Ok(())
    }

    fn cmd_toc(&self, words: &[String]) -> Result<(), Stop> {
        let a = Args::read("toc", words, &[&["--depth", "-d"]], &[])?;
        let (node, depth) = (a.one("toc", "NODE")?, a.number("--depth", 1)?);
        match self.work(node) {
            Some(w) => self.echo(&format!("# {}, {}", w.author, w.title)),
            None => {
                let n = self.get(node)?.unwrap_or_default();
                self.echo(&format!("# {}  ({}; own text {})", self.path(node), size(n.total_words), size(n.own_words)));
            }
        }
        self.toc_under(node, depth, "");
        Ok(())
    }

    fn toc_under(&self, node: &str, depth: i64, indent: &str) {
        for c in self.children(node) {
            let extra = if c.summary.is_empty() { String::new() } else { format!(" — {}", c.summary) };
            let kind = if c.kind != "body" { format!(" [{}]", c.kind) } else { String::new() };
            let pages = if c.page_start.is_empty() { String::new() } else { format!(", p. {}", c.page_start) };
            self.echo(&format!("{indent}- `{}` {} ({}{pages}){kind}{extra}", c.id, c.heading, size(c.total_words)));
            if depth > 1 {
                self.toc_under(&c.id, depth - 1, &format!("{indent}  "));
            }
        }
    }

    fn cmd_read(&self, words: &[String]) -> Result<(), Stop> {
        let a = Args::read("read", words, &[&["--max-words", "-m"]], &[&["--pages"]])?;
        let (node, most, pages) = (a.one("read", "NODE")?, a.number("--max-words", 3000)?, a.flag("--pages"));
        // The original fails here with a fault of its own; a plain sentence is more use.
        let Some(n) = self.get(node)? else { return Err(format!("Error: `{node}` is a whole work, not a section of one. `st toc {node}` lists its parts.\n")) };
        let clean = |t: &str| if pages { t.to_string() } else { strip_markers(t).replace("\n\n\n\n", "\n\n") };
        let mut out: Vec<String> = vec![format!("# {}", self.path(node)), format!("Cite as: {}  ·  file: data/books/{}\n", self.cite(node, None), n.file)];
        if n.total_words <= most {
            for r in self.subtree(node) {
                if r.id != node {
                    let depth = (r.depth - n.depth + 1).clamp(0, 5) as usize;
                    out.push(format!("\n{} {}  (`{}`)\n", "#".repeat(depth + 1), r.heading, r.id));
                }
                if !r.text.is_empty() {
                    out.push(clean(&r.text).trim().to_string());
                }
            }
        } else {
            let own: Vec<&str> = n.text.split_whitespace().collect();
            if own.len() as i64 > most {
                out.push(format!("{} …", clean(&own[..most.max(0) as usize].join(" "))));
                out.push(format!("\n[own text continues: {} words in all; use --max-words to read more]", thousands(own.len() as i64)));
            } else if !n.text.is_empty() {
                out.push(clean(&n.text).trim().to_string());
            }
            let kids = self.children(node);
            if !kids.is_empty() {
                out.push(format!("\n[{} words in all — too long to show whole. Read a child:]", thousands(n.total_words)));
                out.extend(kids.iter().map(|c| format!("- `{}` {} ({})", c.id, c.heading, size(c.total_words))));
            }
        }
        self.echo(&out.join("\n"));
        Ok(())
    }

    fn cmd_find(&self, words: &[String]) -> Result<(), Stop> {
        let a = Args::read("find", words, &[&["--within", "-i"], &["--limit", "-n"]], &[&["--word", "-W"]])?;
        let query = a.one("find", "QUERY")?;
        let Some(within) = a.get("--within") else { return Err("Usage: st find [OPTIONS] QUERY\nError: Missing option '--within' / '-i'.\n".to_string()) };
        let (limit, whole) = (a.number("--limit", 5)?.max(0) as usize, a.flag("--word"));
        let (total, hits) = self.find(query, within, limit, 120, whole)?;
        if hits.is_empty() {
            self.echo(&format!("No paragraph in `{within}` contains that."));
            return Ok(());
        }
        let showing = if total > hits.len() { format!(" (showing {}; use -n for more)", hits.len()) } else { String::new() };
        self.echo(&format!("{total} matching paragraph{} in `{within}`{showing}\n", s_if(total)));
        for (node, page, excerpt) in hits {
            self.echo(&format!("- `{node}` — {}", self.cite(&node, Some(&page))));
            self.echo(&format!("  > {excerpt}\n"));
        }
        Ok(())
    }

    /// The paragraphs inside `within` (a division, a whole work, or "all") that hold the query:
    /// quoted phrases exactly, every other word somewhere, as the start of a word unless `whole`.
    fn find(&self, q: &str, within: &str, limit: usize, window: usize, whole: bool) -> Result<(usize, Vec<(String, String, String)>), Stop> {
        let phrases: Vec<String> = IN_QUOTES.captures_iter(q).map(|c| normalise(&c[1])).collect();
        let rest = plain_quotes(&QUOTED_OR_EMPTY.replace_all(q, " ")).to_lowercase();
        let wanted: Vec<String> = FIND_WORD.find_iter(&rest).map(|m| m.as_str().to_string()).filter(|w| w.chars().count() > 1).collect();
        let mut patterns: Vec<(String, bool)> = wanted.iter().map(|w| (w.clone(), whole)).collect();
        if whole { patterns.extend(phrases.iter().map(|p| (p.clone(), true))); }
        if phrases.is_empty() && patterns.is_empty() {
            return Ok((0, Vec::new()));
        }
        let mut rows = if within == "all" { index::all(self.db, "SELECT * FROM nodes WHERE kind='body' ORDER BY work_id, seq", [], read_n) } else { self.subtree(within) };
        if rows.is_empty() {
            self.get(within)?;
            rows = index::all(self.db, "SELECT * FROM nodes WHERE work_id=? ORDER BY seq", [within], read_n);
        }
        let (mut total, mut out) = (0, Vec::new());
        for r in rows {
            let mut page = r.page_start.clone();
            for para in PARAGRAPHS.split(&r.text) {
                let start_page = page.clone();
                if let Some(last) = PAGE.captures_iter(para).last() { page = last[1].to_string(); }
                let n = normalise(para);
                if n.is_empty() || !phrases.iter().all(|p| n.contains(p.as_str())) || !patterns.iter().all(|(p, whole)| begins_a_word(&n, p, *whole)) {
                    continue;
                }
                total += 1;
                if out.len() >= limit { continue; }
                self.draw(&r.work);
                let stripped = strip_markers(para);
                let shown: Vec<&str> = stripped.split_whitespace().collect();
                let excerpt = if shown.len() > 2 * window {
                    let key = phrases.first().unwrap_or(&wanted[0]);
                    let i = n.find(key.as_str()).map(|at| n[..at].split_whitespace().count()).unwrap_or(0);
                    let lo = i.saturating_sub(window);
                    format!("{}{} …", if lo > 0 { "… " } else { "" }, shown[lo..(lo + 2 * window).min(shown.len())].join(" "))
                } else {
                    shown.join(" ")
                };
                out.push((r.id.clone(), start_page, excerpt));
            }
        }
        Ok((total, out))
    }

    fn cmd_near(&self, words: &[String]) -> Result<(), Stop> {
        let a = Args::read("near", words, &[], &[])?;
        let node = a.one("near", "NODE")?;
        let Some(n) = self.get(node)? else { return Err(format!("Error: `{node}` is a whole work, with nothing beside it. `st toc {node}` lists its parts.\n")) };
        let siblings = self.children(&n.parent);
        let i = siblings.iter().position(|s| s.id == node).unwrap_or(0);
        let parent = self.node(&n.parent).map(|p| p.heading).unwrap_or_else(|| "(work)".to_string());
        self.echo(&format!("- parent: `{}` {parent}", n.parent));
        if i > 0 {
            self.echo(&format!("- previous: `{}` {} ({})", siblings[i - 1].id, siblings[i - 1].heading, size(siblings[i - 1].total_words)));
        }
        if let Some(next) = siblings.get(i + 1) {
            self.echo(&format!("- next: `{}` {} ({})", next.id, next.heading, size(next.total_words)));
        }
        Ok(())
    }

    fn cmd_sources(&self, words: &[String]) -> Result<(), Stop> {
        let a = Args::read("sources", words, &[], &[])?;
        if a.pos.is_empty() {
            return Err("Usage: st sources [OPTIONS] NODES...\nError: Missing argument 'NODES...'.\n".to_string());
        }
        for node in &a.pos {
            let line = cite::source_line(self.db, self.catalog, node).ok_or_else(|| format!("Error: No such node: {node}\n"))?;
            self.node(node);
            self.echo(&format!("- {line}"));
        }
        Ok(())
    }

    fn cmd_cite(&self, words: &[String]) -> Result<(), Stop> {
        let a = Args::read("cite", words, &[], &[])?;
        let node = a.one("cite", "NODE")?;
        self.get(node)?;
        self.echo(&self.cite(node, None));
        Ok(())
    }

    // ---------------------------------------------------------------- the glossary

    fn term_defs(&self, term: &str) -> Vec<(String, String, String)> {
        let sql = "SELECT d.node_id, d.quote, d.page, n.work_id FROM glossary_defs d JOIN nodes n ON n.id = d.node_id JOIN works w ON w.id = n.work_id WHERE d.term_id=? ORDER BY d.ord";
        index::all(self.db, sql, [term], |r| Ok((text(r, "node_id")?, text(r, "quote")?, text(r, "page")?, text(r, "work_id")?))).into_iter().map(|(node, quote, page, work)| {
            self.draw(&work);
            (self.cite(&node, Some(&page)), node, quote)
        }).collect()
    }

    fn cmd_term(&self, words: &[String]) -> Result<(), Stop> {
        struct T { id: String, term: String, aka: Vec<String>, group: String, related: Vec<String> }
        let read = |r: &Row| -> rusqlite::Result<T> {
            let list = |s: String| serde_json::from_str::<Vec<String>>(&s).unwrap_or_default();
            Ok(T { id: text(r, "id")?, term: text(r, "term")?, aka: list(text(r, "aka")?), group: text(r, "grp")?, related: list(text(r, "related")?) })
        };
        const GROUPS: [(&str, &str); 4] = [("theology", "Theology"), ("bible", "Bible"), ("church", "Church and worship"), ("latin", "Latin and Greek terms")];
        let a = Args::read("term", words, &[], &[])?;
        let Some(name) = a.pos.first() else {
            let terms: Vec<T> = index::all(self.db, "SELECT * FROM glossary ORDER BY lower(term)", [], read).into_iter().filter(|t| !self.term_defs(&t.id).is_empty()).collect();
            for (group, label) in GROUPS {
                let here: Vec<String> = terms.iter().filter(|t| t.group == group).map(|t| format!("{} (`{}`)", t.term, t.id)).collect();
                if !here.is_empty() {
                    self.echo(&format!("\n## {label}\n{}", here.join(", ")));
                }
            }
            return Ok(());
        };
        if a.pos.len() > 1 { a.one("term", "[NAME]")?; }
        let by_id = |id: &str| index::one(self.db, "SELECT * FROM glossary WHERE id=?", [id], read).filter(|t| !self.term_defs(&t.id).is_empty());
        let search = |name: &str, limit: i64| {
            let key = name.trim().to_lowercase();
            index::all(self.db, "SELECT * FROM glossary WHERE lower(term) LIKE ?1 OR lower(aka) LIKE ?1 ORDER BY lower(term) NOT LIKE ?2, lower(term) LIMIT ?3", rusqlite::params![format!("%{key}%"), format!("{key}%"), limit], read)
        };
        let key = name.trim().to_lowercase();
        let found = by_id(&key.replace(' ', "-")).or_else(|| search(&key, 50).into_iter().find(|t| std::iter::once(&t.term).chain(&t.aka).any(|n| n.to_lowercase() == key)).and_then(|t| by_id(&t.id)));
        let Some(t) = found else {
            let close = search(name, 12);
            if close.is_empty() {
                return Err(format!("No glossary term {}. Try `st search`, or `st term` for the list.\n", quoted(name)));
            }
            self.echo(&format!("No glossary term is called {}. Close:", quoted(name)));
            for f in close { self.echo(&format!("- `{}` {}", f.id, f.term)); }
            return Ok(());
        };
        let aka = if t.aka.is_empty() { String::new() } else { format!("; also {}", t.aka.join(", ")) };
        let group = GROUPS.iter().find(|(g, _)| *g == t.group).map(|(_, label)| *label).unwrap_or("");
        self.echo(&format!("# {} (`{}`; {group}{aka})\n", t.term, t.id));
        for (cite, node, quote) in self.term_defs(&t.id) {
            self.echo(&format!("- {cite} — `{node}`"));
            self.echo(&format!("  > “{quote}”\n"));
        }
        let related: Vec<String> = t.related.iter().filter_map(|id| index::one(self.db, "SELECT * FROM glossary WHERE id=?", [id.as_str()], read)).filter(|r| !self.term_defs(&r.id).is_empty()).map(|r| format!("{} (`{}`)", r.term, r.id)).collect();
        if !related.is_empty() {
            self.echo(&format!("Related: {}", related.join(", ")));
        }
        Ok(())
    }

    // ---------------------------------------------------------------- topics

    fn cmd_topic(&self, words: &[String]) -> Result<(), Stop> {
        let a = Args::read("topic", words, &[&["--works", "-w"], &["--category", "-c"], &["--tag", "-t"], &["--k", "-k"], &["--threshold"]], &[])?;
        let file = self.data.join("topics.json");
        let Some(doc) = std::fs::read_to_string(&file).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()) else {
            return Err("Error: The topic map is not with this library (topics.json is missing from its folder). Use `st search` with the doctrine's own terms.\n".to_string());
        };
        let loci = doc["loci"].as_array().cloned().unwrap_or_default();
        let Some(name) = a.pos.first() else {
            for locus in &loci {
                self.echo(&format!("\n## {}", locus["name"].as_str().unwrap_or("")));
                for t in locus["topics"].as_array().into_iter().flatten() {
                    self.echo(&format!("- **{}**: {}", t["id"].as_str().unwrap_or(""), t["name"].as_str().unwrap_or("")));
                }
            }
            return Ok(());
        };
        if a.pos.len() > 1 { a.one("topic", "[NAME]")?; }
        let topics: Vec<&serde_json::Value> = loci.iter().flat_map(|l| l["topics"].as_array().into_iter().flatten()).collect();
        let s = |t: &serde_json::Value, key: &str| t[key].as_str().unwrap_or("").to_string();
        let synonyms = |t: &serde_json::Value| -> Vec<String> { t["synonyms"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).map(String::from).collect() };
        let key = name.to_lowercase().trim().to_string();
        let topic = match topics.iter().find(|t| t["id"].as_str() == Some(name.as_str())) {
            Some(t) => *t,
            None => {
                let hits: Vec<&&serde_json::Value> = topics.iter().filter(|t| s(t, "name").to_lowercase().contains(&key) || synonyms(t).iter().any(|x| x.to_lowercase() == key)).collect();
                match hits.as_slice() {
                    [one] => **one,
                    [] => return Err(format!("Error: No topic {}. `uv run st topic` lists them.\n", quoted(name))),
                    several => return Err(format!("Error: {} matches several topics: {}\n", quoted(name), several.iter().map(|t| s(t, "id")).collect::<Vec<_>>().join(", "))),
                }
            }
        };
        let (category, k) = (a.get("--category").unwrap_or("all"), a.number("--k", 3)?);
        let narrow = Narrow { works: a.list("--works"), within: None, apparatus: false, categories: (category != "all").then(|| category.split(',').map(String::from).collect()), tags: a.list("--tag") };
        self.echo(&format!("# {}\n\n{}\n", s(topic, "name"), s(topic, "definition")));
        let phrases: Vec<String> = std::iter::once(s(topic, "name")).chain(synonyms(topic)).map(|x| format!("\"{}\"", x.replace('"', ""))).collect();
        let mut hits = match self.meaning {
            Some(meaning) => {
                self.echo("**Note: these passages were found as the original finds its candidates (by meaning, and by the topic's name and its other names), and none was judged.** The original asks a judging service whether each passage treats the subject itself and lists only those it accepts; this library has no judging service. Read a passage before relying on it.\n");
                // The original's candidates (`topics.find`): the names searched for by words and
                // meaning, and the definition by meaning alone, eight deep in each work.
                let definition = format!("{}. {}", s(topic, "name"), s(topic, "definition"));
                let mut found = self.hybrid(meaning, &phrases.join(" OR "), &narrow, 8, 30)?;
                let seen: BTreeSet<String> = found.iter().map(|h| h.node.clone()).collect();
                found.extend(self.nearest(meaning, &definition, &narrow, 8)?.into_iter().filter(|h| !seen.contains(&h.node)));
                // Unjudged, each work's first k in the order found: the search by names first.
                let mut per: BTreeMap<String, i64> = BTreeMap::new();
                found.retain(|h| {
                    let n = per.entry(h.work.clone()).or_default();
                    *n += 1;
                    *n <= k
                });
                found
            }
            None => {
                self.echo("**Note: these passages were found by the topic's name and its other names as exact words, and none was judged.** The original judges each passage for whether it treats the subject itself; that needs search by meaning and a judging service, which this library does not have. Read a passage before relying on it.\n");
                self.matched(&phrases.join(" OR "), &narrow, k)
            }
        };
        hits.truncate(MOST_TOPIC);
        if hits.is_empty() {
            self.echo("No passage reaches the threshold. Try `st search` with other words.");
            return Ok(());
        }
        let shelf_of: BTreeMap<String, String> = index::works(self.db).into_iter().map(|w| (w.id, w.category)).collect();
        let mut shelves: Vec<(String, Vec<&Hit>)> = Vec::new();
        for h in &hits {
            self.draw(&h.work);
            let shelf = shelf_of.get(&h.work).cloned().unwrap_or_else(|| "?".to_string());
            match shelves.iter_mut().find(|(s, _)| *s == shelf) {
                Some((_, list)) => list.push(h),
                None => shelves.push((shelf, vec![h])),
            }
        }
        shelves.sort_by_key(|(shelf, _)| self.catalog.rank(shelf));
        for (shelf, list) in shelves {
            self.echo(&format!("## {shelf}"));
            for h in list {
                self.echo(&format!("- `{}` ({}, {}) — {} · {}", h.node, h.level, size(h.words), h.cite, if self.meaning.is_some() { "not judged" } else { "found by words, not judged" }));
                self.echo(&format!("  {}", h.path));
            }
            self.echo("");
        }
        Ok(())
    }

    /// Run one command. Its words are what follows `st`.
    pub fn run(&self, words: &[String]) {
        let Some((command, rest)) = words.split_first() else {
            self.echo(&format!("Usage: st COMMAND [ARGS]...\nError: Missing command. The commands are: {COMMANDS}."));
            return;
        };
        let done = match command.as_str() {
            "search" => self.cmd_search(rest),
            "works" => self.cmd_works(),
            "toc" => self.cmd_toc(rest),
            "read" => self.cmd_read(rest),
            "find" => self.cmd_find(rest),
            "near" => self.cmd_near(rest),
            "sources" => self.cmd_sources(rest),
            "cite" => self.cmd_cite(rest),
            "term" => self.cmd_term(rest),
            "topic" => self.cmd_topic(rest),
            "verse" => self.cmd_verse(rest),
            "commentary" => self.cmd_commentary(rest),
            "cited" => self.cmd_cited(rest),
            "proofs" => self.cmd_proofs(rest),
            "intros" => self.cmd_intros(rest),
            "bible-search" => self.cmd_bible_search(rest),
            "bibles" => self.cmd_bibles(),
            "places" => self.cmd_places(rest),
            "place" => self.cmd_place(rest),
            "people" => self.cmd_people(rest),
            "person" => self.cmd_person(rest),
            "events" => self.cmd_events(rest),
            "event" => self.cmd_event(rest),
            "harmony" => Err("This index was built before the confession harmony, so sections cannot be compared word by word here. Read each confession's section (`st read wcf.28.1`, `st read lbcf.29.1`) and compare them yourself, quoting exactly.\n".to_string()),
            "xref" => Err("This index was built before the cross-references, so they are not here. `st cited \"REF\"` shows where the library cites a verse.\n".to_string()),
            other => Err(format!("Usage: st COMMAND [ARGS]...\nError: No such command '{other}'. The commands are: {COMMANDS}.\n")),
        };
        if let Err(stop) = done {
            self.out.borrow_mut().push_str(&stop);
        }
    }
}

/// The commands this library's `st` has.
pub const COMMANDS: &str = "search, topic, works, toc, read, find, near, sources, cite, term, verse, commentary, cited, proofs, intros, bible-search, bibles, places, place, people, person, events, event, log-improvement";

/// The most passages `topic` lists: unjudged, more would bury the good ones.
const MOST_TOPIC: usize = 60;

fn plain_quotes(s: &str) -> String {
    s.chars().map(|c| match c {
        '’' | '‘' => '\'',
        '“' | '”' => '"',
        '—' | '–' => '-',
        other => other,
    }).collect()
}

/// Text as `find` compares it: page markers gone, curly quotes and dashes plain, lower case,
/// single spaces.
pub fn normalise(s: &str) -> String {
    plain_quotes(&strip_markers(s)).to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Does `word` stand in `text` at the start of a word (and, if `whole`, end at the end of one)?
fn begins_a_word(text: &str, word: &str, whole: bool) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back().is_some_and(is_word);
        let after = text[at + word.len()..].chars().next().is_some_and(is_word);
        !before && !(whole && after)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(all: &[&str]) -> Vec<String> {
        all.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn options_may_come_anywhere_and_a_dash_ends_them() {
        let a = Args::read("search", &words(&["-k", "2", "grace alone", "--category=all", "--keyword"]), &[&["--k", "-k"], &["--category", "-c"]], &[&["--keyword"]]).ok().unwrap();
        assert_eq!((a.pos.clone(), a.get("--k"), a.get("--category"), a.flag("--keyword")), (words(&["grace alone"]), Some("2"), Some("all"), true));
        let a = Args::read("events", &words(&["--", "-1050..-580"]), &[], &[]).ok().unwrap();
        assert_eq!(a.pos, words(&["-1050..-580"]));
        assert!(Args::read("search", &words(&["--nonsense"]), &[], &[]).is_err());
    }

    #[test]
    fn plain_words_are_any_of_them_and_syntax_passes_through() {
        assert_eq!(fts_query("justification by faith"), "\"justification\" OR \"by\" OR \"faith\"");
        assert_eq!(fts_query("a \"state of grace\""), "a \"state of grace\"");
        assert_eq!(fts_query("x"), "\"\"");
    }

    #[test]
    fn a_reference_is_searched_as_the_books_write_it() {
        let q = ref_query(&bible::parse("Rom 5:12").unwrap());
        assert!(q.starts_with("text : (") && q.contains("\"rom 5 12\"") && q.contains("\"romans v 12\""), "{q}");
    }

    #[test]
    fn words_are_found_at_the_start_of_a_word() {
        assert!(begins_a_word("the predestinated are called", "predestinat", false));
        assert!(!begins_a_word("the predestinated are called", "predestinat", true));
        assert!(!begins_a_word("a parish church", "arish", false));
        assert_eq!(normalise("“Faith” —  ALONE <!-- p.12 --> saves"), "\"faith\" - alone saves");
    }

    #[test]
    fn numbers_and_messages_are_written_as_the_original_writes_them() {
        assert_eq!((size(1234567), size(58), thousands(1000)), ("1,234,567w".to_string(), "58w".to_string(), "1,000".to_string()));
        assert_eq!((quoted("nosuch"), quoted("Lord's")), ("'nosuch'".to_string(), "\"Lord's\"".to_string()));
    }
}
