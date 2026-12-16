//! The agent's lookups in Scripture and around it: verse, commentary, cited, proofs, intros,
//! bible-search, bibles. Ported from the original's `st/cli/scripture.py`.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;
use rusqlite::types::Value as Sql;

use crate::bible::{self, Ref};
use crate::index::{self, number, text};
use crate::scripture;
use crate::st::{quoted, size, thousands, Args, St, Stop};

/// The Bibles in the order they are offered, and those a verse is given in when none is named.
pub(crate) const BIBLES: [&str; 12] = ["kjv", "asv", "bsb", "svv", "tr", "wlc", "rv", "geneva", "web", "sblgnt", "lxx", "lxx_en"];
const USUAL: [&str; 3] = ["kjv", "asv", "bsb"];
/// Translated from the modern critical text and numbered like the KJV: a KJV verse one lacks is
/// one the earliest manuscripts do not have, and is shown from the KJV with a note.
const OMITS: [&str; 3] = ["asv", "rv", "bsb"];
/// Of one proof reference: a long one is cut short.
const MOST_PROOF_VERSES: usize = 30;

static REF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\s*((?:[123]|i{1,3})?\s*\.?\s*[A-Za-z][A-Za-z .]*?)\s*\.?\s*(\d.*)$").unwrap());
static NEW_BOOK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:[123]|i{1,3})?\s*\.?\s*[A-Za-z]{2}").unwrap());
static FF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^ff?\.?$").unwrap());
static PIECE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d+)(?::(\d+))?(?:\s*-\s*(\d+)(?::(\d+))?)?(?:\s*ff?:?)?$").unwrap());
static BREAK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*[;,]\s*").unwrap());
static PAGE_MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<!-- p\.\S+? -->").unwrap());
static FOOTNOTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\^[^\]\s]+\]").unwrap());

/// Why a text could not be read as a reference, in the original's words.
fn why_not(reference: &str) -> String {
    let Some(m) = REF.captures(reference) else { return format!("Not a Bible reference: {}", quoted(reference)) };
    if bible::book_name(&m[1]).is_none() {
        return format!("Unknown book: {}", quoted(&m[1]));
    }
    for part in BREAK.split(&m[2].replace(['–', '—'], "-")) {
        if part.is_empty() { continue; }
        if NEW_BOOK.is_match(part) && !FF.is_match(part) {
            if bible::parse(part).is_none() { return why_not(part); }
            continue;
        }
        let piece = part.replace('.', ":");
        let piece = piece.trim_end_matches(['a', 'b']);
        if !PIECE.is_match(piece) {
            return format!("Can't read {} in {}", quoted(piece), quoted(reference));
        }
    }
    format!("Not a Bible reference: {}", quoted(reference))
}

pub fn parse(reference: &str) -> Result<Vec<Ref>, Stop> {
    bible::parse(reference).ok_or_else(|| format!("{}\n", why_not(reference)))
}

pub(crate) struct V {
    pub(crate) chapter: i64,
    pub(crate) verse: i64,
    pub(crate) text: String,
}

/// English (Hebrew) Psalm number to the Septuagint's.
fn lxx_psalm(ch: u32, v: Option<u32>) -> u32 {
    match ch {
        0..=8 | 148.. => ch,
        9 | 10 => 9,
        114 | 115 => 113,
        116 => if v.unwrap_or(1) <= 9 { 114 } else { 115 },
        147 => if v.unwrap_or(1) <= 11 { 146 } else { 147 },
        _ => ch - 1,
    }
}

/// A row of the citation index, with its division's place in its work and the work.
struct Cited {
    node: String,
    work: String,
    kind: String,
    book_ord: i64,
    start: i64,
    stop: i64,
    marker: String,
    clause: String,
    pos: i64,
    seq: i64,
    author: String,
    title: String,
    year: i64,
    category: String,
}

fn verse_ref(book_ord: i64, start: i64, stop: i64) -> Ref {
    Ref { book: bible::book_at(book_ord as u32).unwrap_or(""), ch1: (start / 1000) as u32, v1: Some((start % 1000) as u32), ch2: (stop / 1000) as u32, v2: Some((stop % 1000) as u32) }
}

/// The words around a place in a division's text, within its paragraph, as plain text. `pos`
/// counts characters.
fn around(full: &str, pos: usize, width: usize) -> String {
    let chars: Vec<char> = full.chars().collect();
    let pos = pos.min(chars.len());
    let breaks = |i: usize| chars.get(i) == Some(&'\n') && chars.get(i + 1) == Some(&'\n');
    let start = (0..pos.saturating_sub(1)).rev().find(|i| breaks(*i)).unwrap_or(0);
    let end = (pos..chars.len()).find(|i| breaks(*i)).unwrap_or(chars.len());
    let (a, b) = (start.max(pos.saturating_sub(width)), end.min(pos + width));
    let mut words: String = chars[a..b.max(a)].iter().collect();
    if a > start {
        words = format!("…{}", words.split_once(' ').map_or(words.as_str(), |(_, rest)| rest));
    }
    if b < end {
        words = format!("{}…", words.rsplit_once(' ').map_or(words.as_str(), |(first, _)| first));
    }
    // Only a whole page marker goes; one the cut fell inside stays, as in the original.
    let stripped = PAGE_MARK.replace_all(&words, "").to_string();
    // A footnote's mark goes; its definition's label ("[^1]:") stays, as in the original.
    let mut plain = String::new();
    let mut last = 0;
    for m in FOOTNOTE.find_iter(&stripped) {
        if stripped[m.end()..].starts_with(':') { continue; }
        plain.push_str(&stripped[last..m.start()]);
        last = m.end();
    }
    plain.push_str(&stripped[last..]);
    plain.replace('*', "").split_whitespace().collect::<Vec<_>>().join(" ")
}

impl<'a> St<'a> {
    fn bible_label(&self, id: &str) -> String {
        self.catalog.bibles.iter().find(|(b, _)| b == id).map(|(_, label)| label.clone()).unwrap_or_else(|| id.to_string())
    }

    /// The Bibles named by `-v`: the usual three, `all`, or a list. Unknown ones stop the command.
    pub(crate) fn bibles_named(&self, named: Option<&str>) -> Result<Vec<String>, Stop> {
        match named {
            None => Ok(USUAL.iter().map(|b| b.to_string()).collect()),
            Some("all") => Ok(BIBLES.iter().map(|b| b.to_string()).collect()),
            Some(list) => {
                let out: Vec<String> = list.split(',').map(|x| x.trim().to_lowercase()).collect();
                let bad: Vec<String> = out.iter().filter(|x| !BIBLES.contains(&x.as_str())).map(|x| quoted(x)).collect();
                if bad.is_empty() { Ok(out) } else { Err(format!("Unknown version(s) [{}]; choose from {}\n", bad.join(", "), BIBLES.join(", "))) }
            }
        }
    }

    pub(crate) fn verses_of(&self, r: &Ref, bible: &str) -> Vec<V> {
        let Some(ord) = bible::ord(r.book) else { return Vec::new() };
        // A verse 0 counts as none, as in the original.
        let (lo, hi) = (r.ch1 * 1000 + r.v1.unwrap_or(0), r.ch2 * 1000 + r.v2.filter(|v| *v != 0).unwrap_or(999));
        index::all(self.db, "SELECT chapter, verse, text FROM verses WHERE version=?1 AND book_ord=?2 AND chapter*1000+verse BETWEEN ?3 AND ?4 ORDER BY chapter, verse", rusqlite::params![bible, ord, lo, hi], |row| Ok(V { chapter: number(row, "chapter")?, verse: number(row, "verse")?, text: text(row, "text")? }))
    }

    /// KJV verses in a reference that this Bible leaves out.
    fn left_out(&self, r: &Ref, bible: &str) -> Vec<V> {
        if !OMITS.contains(&bible) { return Vec::new(); }
        let have: Vec<(i64, i64)> = self.verses_of(r, bible).iter().map(|v| (v.chapter, v.verse)).collect();
        self.verses_of(r, "kjv").into_iter().filter(|v| !have.contains(&(v.chapter, v.verse))).collect()
    }

    pub(crate) fn cmd_verse(&self, words: &[String]) -> Result<(), Stop> {
        let a = Args::read("verse", words, &[&["--version", "-v"], &["--max-verses", "-m"]], &[])?;
        let (reference, most) = (a.one("verse", "REF")?, a.number("--max-verses", 40)?.max(0) as usize);
        for r in parse(reference)? {
            self.echo(&format!("**{r}**"));
            for v in self.bibles_named(a.get("--version"))? {
                let (label, mut note, mut rr) = (self.bible_label(&v), String::new(), r.clone());
                if (v == "lxx" || v == "lxx_en") && r.book == "Psalms" {
                    let (c1, c2) = (lxx_psalm(r.ch1, r.v1), lxx_psalm(r.ch2, r.v2));
                    rr = Ref { ch1: c1, ch2: c2, ..r.clone() };
                    if c1 != r.ch1 { note = format!(" *(LXX Ps {c1}; verse numbers may be offset by the title)*"); }
                }
                let mut rows = self.verses_of(&rr, &v);
                let gaps = self.left_out(&rr, &v);
                let left_out: String = gaps.iter().map(|g| format!("\n  - *The {label} leaves out {}:{} (the earliest manuscripts lack it). KJV: {}*", g.chapter, g.verse, g.text)).collect();
                if rows.is_empty() {
                    self.echo(&if gaps.is_empty() { format!("- {label}: (not in this version)") } else { format!("- {label}:{left_out}") });
                    continue;
                }
                let more = rows.len() > most;
                rows.truncate(most);
                if rows.len() == 1 {
                    self.echo(&format!("- {label}{note}: {}{left_out}", rows[0].text));
                } else {
                    let multi = rows.first().map(|x| x.chapter) != rows.last().map(|x| x.chapter);
                    let body: Vec<String> = rows.iter().map(|x| if multi { format!("[{}:{}] {}", x.chapter, x.verse, x.text) } else { format!("[{}] {}", x.verse, x.text) }).collect();
                    self.echo(&format!("- {label}{note}: {}{}{left_out}", body.join(" "), if more { " … [more verses; use -m]" } else { "" }));
                }
            }
            self.echo("");
        }
        Ok(())
    }

    pub(crate) fn cmd_commentary(&self, words: &[String]) -> Result<(), Stop> {
        let a = Args::read("commentary", words, &[&["--k", "-k"]], &[&["--sermons"], &["--no-sermons"]])?;
        let (reference, k) = (a.one("commentary", "REF")?, a.number("--k", 3)?);
        let refs = parse(reference)?;
        let kinds: &[&str] = if a.flag("--no-sermons") { &["commentary"] } else { &["commentary", "sermon"] };
        let rows = self.on(&refs, kinds);
        if rows.is_empty() {
            self.echo(&format!("No commentary or sermon in the library is on {reference}. Try `st search \"{reference}\" -c all` for passages that cite it."));
            return Ok(());
        }
        let (mut per, mut kind, mut shown): (BTreeMap<String, i64>, String, usize) = (BTreeMap::new(), String::new(), 0);
        for r in &rows {
            let n = per.entry(r.work.clone()).or_default();
            if *n >= k { continue; }
            *n += 1;
            shown += 1;
            if r.kind != kind {
                kind = r.kind.clone();
                self.echo(&format!("\n## {}", if kind == "commentary" { "Commentaries" } else { "Sermons on the text" }));
            }
            let total = self.node(&r.node).map(|n| n.total_words).unwrap_or(0);
            self.echo(&format!("- `{}` ({}) — {} · on {}", r.node, size(total), self.cite(&r.node, None), r.span));
        }
        if rows.len() > shown {
            self.echo(&format!("\n[{} more; use -k to show more per work]", rows.len() - shown));
        }
        Ok(())
    }

    fn citations(&self, refs: &[Ref], kinds: &[&str]) -> Vec<Cited> {
        let mut out = Vec::new();
        for r in refs {
            let Some(ord) = bible::ord(r.book) else { continue };
            let (lo, hi) = (r.ch1 * 1000 + r.v1.unwrap_or(0), r.ch2 * 1000 + r.v2.unwrap_or(999));
            let sql = format!("SELECT c.*, n.seq, w.author, w.title, w.year, w.category FROM citations c JOIN nodes n ON n.id = c.node_id JOIN works w ON w.id = c.work_id \
                               WHERE c.book_ord=? AND c.start<=? AND c.stop>=? AND c.kind IN ({}) ORDER BY c.work_id, n.seq, c.pos", vec!["?"; kinds.len()].join(","));
            let mut args = vec![Sql::Integer(ord as i64), Sql::Integer(hi as i64), Sql::Integer(lo as i64)];
            args.extend(kinds.iter().map(|k| Sql::Text(k.to_string())));
            out.extend(self.rows(&sql, args, |row| Ok(Cited {
                node: text(row, "node_id")?, work: text(row, "work_id")?, kind: text(row, "kind")?, book_ord: number(row, "book_ord")?, start: number(row, "start")?, stop: number(row, "stop")?,
                marker: text(row, "marker")?, clause: text(row, "clause")?, pos: number(row, "pos")?, seq: number(row, "seq")?, author: text(row, "author")?, title: text(row, "title")?, year: number(row, "year")?, category: text(row, "category")?,
            })));
        }
        out
    }

    pub(crate) fn cmd_cited(&self, words: &[String]) -> Result<(), Stop> {
        let a = Args::read("cited", words, &[&["--category", "-c"], &["--kind"], &["--k", "-k"]], &[])?;
        let (reference, kind, k) = (a.one("cited", "REF")?, a.get("--kind").unwrap_or("all"), a.number("--k", 3)?.max(0) as usize);
        if !["proof", "text", "all"].contains(&kind) {
            return Err("--kind is proof, text or all\n".to_string());
        }
        let refs = parse(reference)?;
        let categories: Option<Vec<String>> = a.get("--category").filter(|c| *c != "all").map(|c| c.split(',').map(|x| x.trim().to_string()).collect());
        let kinds: &[&str] = match kind { "proof" => &["proof"], "text" => &["text"], _ => &["proof", "text"] };
        let mut rows = self.citations(&refs, kinds);
        if let Some(categories) = &categories {
            rows.retain(|r| categories.iter().any(|c| r.category == *c || r.category.starts_with(&format!("{c}/"))));
        }
        // Each division once, with how often it cites the passage; divisions gathered by work.
        let mut times: BTreeMap<String, usize> = BTreeMap::new();
        let mut works: Vec<(String, Vec<Cited>)> = Vec::new();
        for r in rows {
            let n = times.entry(r.node.clone()).or_default();
            *n += 1;
            if *n > 1 { continue; }
            match works.iter_mut().find(|(w, _)| *w == r.work) {
                Some((_, nodes)) => nodes.push(r),
                None => works.push((r.work.clone(), vec![r])),
            }
        }
        if works.is_empty() {
            self.echo(&format!("Nothing in the library cites {reference}. Try `st commentary \"{reference}\"` for commentary on it."));
            return Ok(());
        }
        // How many verses each division cites in all: one that cites forty is citing in passing.
        let ids: Vec<String> = works.iter().flat_map(|(_, nodes)| nodes.iter().map(|n| n.node.clone())).collect();
        let mut total: BTreeMap<String, i64> = BTreeMap::new();
        for some in ids.chunks(500) {
            let sql = format!("SELECT node_id, count(*) AS n FROM citations WHERE node_id IN ({}) GROUP BY node_id", vec!["?"; some.len()].join(","));
            total.extend(self.rows(&sql, some.iter().map(|id| Sql::Text(id.clone())).collect(), |row| Ok((text(row, "node_id")?, number(row, "n")?))));
        }
        works.sort_by_key(|(_, nodes)| (self.catalog.rank(&nodes[0].category), std::cmp::Reverse(nodes.len()), nodes[0].year));
        let places: usize = works.iter().map(|(_, nodes)| nodes.len()).sum();
        self.echo(&format!("# {}: cited in {} place{} in {} work{}", refs.iter().map(Ref::to_string).collect::<Vec<_>>().join("; "), thousands(places as i64), if places == 1 { "" } else { "s" }, works.len(), if works.len() == 1 { "" } else { "s" }));
        let mut shelf = String::new();
        for (work, mut nodes) in works {
            self.draw_work(&work);
            let first = &nodes[0];
            if first.category != shelf {
                shelf = first.category.clone();
                let name = self.catalog.categories.iter().find(|(id, _, _)| *id == shelf).map(|(_, name, _)| name.clone()).unwrap_or_else(|| shelf.clone());
                self.echo(&format!("\n## {name}"));
            }
            let by = if first.author.is_empty() { String::new() } else { format!("{}, ", first.author) };
            self.echo(&format!("\n### {by}{} (`{work}`): {}", first.title, nodes.len()));
            nodes.sort_by_key(|r| (std::cmp::Reverse(times[&r.node]), total.get(&r.node).copied().unwrap_or(0), r.seq));
            let more = nodes.len().saturating_sub(k);
            for n in nodes.iter().take(k) {
                let said = if n.kind == "proof" { n.clause.clone() } else { around(&self.node(&n.node).map(|x| x.text).unwrap_or_default(), n.pos.max(0) as usize, 110) };
                let how = if n.kind == "proof" { format!("proof {}", n.marker) } else if times[&n.node] > 1 { format!("{}×", times[&n.node]) } else { String::new() };
                let cites = total.get(&n.node).copied().unwrap_or(0);
                let note: Vec<String> = [verse_ref(n.book_ord, n.start, n.stop).to_string(), how, format!("cites {cites} verse{}", if cites == 1 { "" } else { "s" })].into_iter().filter(|x| !x.is_empty()).collect();
                self.echo(&format!("- `{}` ({}) — {}: “{said}”", n.node, note.join(", "), self.cite(&n.node, None)));
            }
            if more > 0 {
                self.echo(&format!("  [{more} more; use -k]"));
            }
        }
        Ok(())
    }

    fn draw_work(&self, work: &str) {
        self.work(work);
    }

    pub(crate) fn cmd_proofs(&self, words: &[String]) -> Result<(), Stop> {
        let a = Args::read("proofs", words, &[&["--version", "-v"]], &[&["--text"], &["--refs-only"]])?;
        let (node, bible, with_text) = (a.one("proofs", "NODE")?, a.get("--version").unwrap_or("kjv").to_lowercase(), !a.flag("--refs-only"));
        if !BIBLES.contains(&bible.as_str()) {
            return Err(format!("Unknown version: {bible}\n"));
        }
        self.get(node).map_err(|stop| stop.trim_start_matches("Error: ").to_string())?;
        let sql = "SELECT c.node_id, c.marker, c.clause, c.book_ord, c.start, c.stop FROM citations c JOIN nodes n ON n.id = c.node_id \
                   WHERE c.kind = 'proof' AND (c.node_id = ?1 OR substr(c.node_id, 1, ?2) = ?3) ORDER BY n.seq, c.pos";
        let rows = index::all(self.db, sql, rusqlite::params![node, node.chars().count() as i64 + 1, format!("{node}.")], |row| Ok((text(row, "node_id")?, text(row, "marker")?, text(row, "clause")?, number(row, "book_ord")?, number(row, "start")?, number(row, "stop")?)));
        // Footnote by footnote, in the order they come.
        let mut notes: Vec<(String, String, String, Vec<Ref>)> = Vec::new();
        for (section, marker, clause, ord, start, stop) in rows {
            let r = verse_ref(ord, start, stop);
            match notes.iter_mut().find(|(s, m, _, _)| *s == section && *m == marker) {
                Some((_, _, _, refs)) => refs.push(r),
                None => notes.push((section, marker, clause, vec![r])),
            }
        }
        if notes.is_empty() {
            self.echo(&format!("{} has no proof texts in the library.", self.cite(node, None)));
            return Ok(());
        }
        self.echo(&format!("# {}: proof texts{}", self.cite(node, None), if with_text { format!(" ({})", self.bible_label(&bible)) } else { String::new() }));
        let mut at = String::new();
        for (section, marker, clause, refs) in notes {
            if section != at && section != node {
                self.echo(&format!("\n## {} (`{section}`)", self.cite(&section, None)));
                self.node(&section);
            }
            at = section;
            self.echo(&format!("\n[{marker}] “{clause}”"));
            for r in refs {
                if !with_text {
                    self.echo(&format!("- {r}"));
                    continue;
                }
                let mut have: Vec<(V, bool)> = self.verses_of(&r, &bible).into_iter().map(|v| (v, false)).chain(self.left_out(&r, &bible).into_iter().map(|v| (v, true))).collect();
                have.sort_by_key(|(v, _)| (v.chapter, v.verse));
                let more = have.len().saturating_sub(MOST_PROOF_VERSES);
                have.truncate(MOST_PROOF_VERSES);
                let multi = have.iter().map(|(v, _)| v.chapter).collect::<std::collections::BTreeSet<_>>().len() > 1;
                let body: Vec<String> = have.iter().map(|(v, omitted)| format!("{} {}{}", if multi { format!("[{}:{}]", v.chapter, v.verse) } else { format!("[{}]", v.verse) }, v.text, if *omitted { " *(from the KJV: this Bible leaves it out)*" } else { "" })).collect();
                let body = if body.is_empty() { "(not in this Bible)".to_string() } else { body.join(" ") };
                self.echo(&format!("- {r}: {body}{}", if more > 0 { format!(" … [{more} more verses]") } else { String::new() }));
            }
        }
        Ok(())
    }

    pub(crate) fn cmd_intros(&self, words: &[String]) -> Result<(), Stop> {
        let a = Args::read("intros", words, &[], &[])?;
        let book = a.one("intros", "BOOK")?;
        let Some(name) = bible::book_name(book) else { return Err(format!("Not a book of the Bible: {}\n", quoted(book))) };
        self.echo(&format!("# Introductions to {}", if name == "Psalms" { name.to_string() } else { bible::display(name) }));
        let lists = [("Commentaries", scripture::book_intros(self.db, self.catalog, name)), ("Bible dictionaries", scripture::dictionary_entries(self.db, name))];
        for (label, found) in lists {
            self.echo(&format!("\n## {label}"));
            for id in &found {
                let total = self.node(id).map(|n| n.total_words).unwrap_or(0);
                self.echo(&format!("- `{id}` ({}) — {}", size(total), self.cite(id, None)));
            }
            if found.is_empty() {
                self.echo("(none in the library)");
            }
        }
        let (sections, _) = scripture::sections(self.db, name, "jfb");
        if !sections.is_empty() {
            self.draw_work("jfb");
            self.echo(&format!("\n## JFB's sections ({})", sections.len()));
            for (span, title) in sections {
                self.echo(&format!("- {span} · {title}"));
            }
        }
        Ok(())
    }

    pub(crate) fn cmd_bible_search(&self, words: &[String]) -> Result<(), Stop> {
        let a = Args::read("bible-search", words, &[&["--version", "-v"], &["--k", "-k"]], &[])?;
        let (query, k) = (a.one("bible-search", "QUERY")?, a.number("--k", 10)?);
        let bibles = self.bibles_named(Some(a.get("--version").unwrap_or("kjv")))?;
        let sql = format!("SELECT v.version, v.book_ord, v.chapter, v.verse, v.text, bm25(verses_fts) AS score FROM verses_fts JOIN verses v ON v.id = verses_fts.rowid \
                           WHERE verses_fts MATCH ? AND v.version IN ({}) ORDER BY score LIMIT ?", vec!["?"; bibles.len()].join(","));
        let mut args = vec![Sql::Text(crate::st::fts_query(query))];
        args.extend(bibles.iter().map(|b| Sql::Text(b.clone())));
        args.push(Sql::Integer(k));
        let rows = self.rows(&sql, args, |row| Ok((text(row, "version")?, number(row, "book_ord")?, number(row, "chapter")?, number(row, "verse")?, text(row, "text")?)));
        if rows.is_empty() {
            self.echo("No matches.");
        }
        for (bible, ord, chapter, verse, said) in rows {
            self.echo(&format!("- {} {chapter}:{verse} ({}): {said}", bible::book_at(ord as u32).map(bible::display).unwrap_or_default(), self.bible_label(&bible)));
        }
        Ok(())
    }

    /// Each Bible with the catalog's note on what it is (a catalog written before the notes
    /// were brought across gives only the names).
    pub(crate) fn cmd_bibles(&self) -> Result<(), Stop> {
        for b in BIBLES {
            let note = self.catalog.bible_notes.get(b).map(|note| format!(": {note}")).unwrap_or_default();
            self.echo(&format!("- **{b}** — {}{}{note}", self.bible_label(b), if USUAL.contains(&b) { " (default)" } else { "" }));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reference_that_cannot_be_read_says_why_in_the_originals_words() {
        assert_eq!(why_not("what is grace"), "Not a Bible reference: 'what is grace'");
        assert_eq!(why_not("Foo 3"), "Unknown book: 'Foo'");
        assert_eq!(why_not("John 3:x"), "Can't read '3:x' in 'John 3:x'");
    }

    #[test]
    fn the_words_around_a_reference_stay_in_its_paragraph_and_lose_their_marks() {
        let text = "First paragraph.\n\nAll things *work together* for good (Rom. 8:28),[^1] to them that love God.\n\nLast.";
        let at = text.chars().position(|c| c == '(').unwrap();
        assert_eq!(around(text, at, 110), "All things work together for good (Rom. 8:28), to them that love God.");
        assert_eq!(around(text, at, 12), "…for good (Rom.…");
    }

    #[test]
    fn psalms_are_numbered_as_the_septuagint_numbers_them() {
        assert_eq!((lxx_psalm(23, None), lxx_psalm(8, None), lxx_psalm(116, Some(12)), lxx_psalm(150, None)), (22, 8, 115, 150));
    }
}
