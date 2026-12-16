//! The door's addresses for the books and the Bible: the list of the library, a passage for
//! the side panel, the glossary, the reader's search, the Bible reader's chapter and pickers,
//! and what the library has on a passage (commentary, the standards, proof texts).
//!
//! Nothing is decided here. An address becomes a request to Theo; the reply is laid out as the
//! original's pages read it (`web/src/api.ts`). What a reader may be shown is decided inside
//! Theo, by `browsing/books`, `browsing/scripture` and `browsing/search`.

use crate::core::Theo;
use crate::http::{Asked, Out, ok, refused};
use serde_json::{Map, Value, json};
use shared::*;
use std::sync::Arc;
use system::RootIn;

/// The most works a search shows hits from, and the most hits from one work, when the page
/// names neither.
const USUAL_WORKS: u32 = 25;
const USUAL_PER_WORK: u32 = 3;

fn wrong() -> Out {
    refused(500, "Theo gave the wrong kind of reply.")
}

/// A refusal as the pages expect it: "not found" for what is not there (or is not this
/// reader's to see), "slow down" for too many searches, otherwise "cannot be read".
fn not_given(why: String) -> Out {
    let missing = ["No such passage", "No such node", "No glossary term"].iter().any(|start| why.starts_with(start)) || why.ends_with("isn't in this Bible");
    let status = if missing { 404 } else if why.starts_with("That's a lot of searches") { 429 } else { 400 };
    refused(status, why)
}

fn works(theo: &Arc<Theo>, reader: &Reader, op: WorksOp) -> Result<BrowseAnswer, Out> {
    let reader = reader.clone();
    match theo.other(|id, now| RootIn::WorksRequests(WorksRequest { id, now, reader, op })) {
        Ok(Answer::Browse(found)) => Ok(found),
        Ok(_) => Err(wrong()),
        Err(why) => Err(not_given(why)),
    }
}
fn bible(theo: &Arc<Theo>, reader: &Reader, op: BibleOp) -> Result<BrowseAnswer, Out> {
    let reader = reader.clone();
    match theo.other(|id, now| RootIn::BibleRequests(BibleRequest { id, now, reader, op })) {
        Ok(Answer::Browse(found)) => Ok(found),
        Ok(_) => Err(wrong()),
        Err(why) => Err(not_given(why)),
    }
}
fn search(theo: &Arc<Theo>, reader: &Reader, op: LibrarySearchOp) -> Result<BrowseAnswer, Out> {
    let reader = reader.clone();
    match theo.other(|id, now| RootIn::LibrarySearchRequests(LibrarySearchRequest { id, now, reader, op })) {
        Ok(Answer::Browse(found)) => Ok(found),
        Ok(_) => Err(wrong()),
        Err(why) => Err(not_given(why)),
    }
}

fn work_json(w: &WorkListed) -> Value {
    json!({ "id": w.id, "author": w.author, "title": w.title, "year": w.year, "tradition": w.tradition, "words": w.words, "covers": w.covers, "books": w.books, "sermons": w.sermons })
}
fn named_json(n: &PlaceNamed) -> Value {
    json!({ "id": n.id, "heading": n.heading })
}
/// Where the matched words are in an excerpt: [start, end), counted in letters.
fn marks_json(marks: &[(u32, u32)]) -> Value {
    json!(marks.iter().map(|(start, length)| json!([start, start + length])).collect::<Vec<_>>())
}
fn definition_json(d: &Definition) -> Value {
    json!({ "node": d.place, "quote": d.quote, "cite": d.citation, "author": d.author, "work": d.title, "ord": d.number })
}
fn term_json(t: &GlossaryTerm) -> Map<String, Value> {
    let Value::Object(term) = json!({ "id": t.id, "term": t.term, "aka": t.other_names, "group": t.group, "underline": t.underlined }) else { unreachable!() };
    term
}

/// Every work by shelf, as this reader may see it, and the Bibles.
pub fn library(theo: &Arc<Theo>, reader: &Reader) -> Result<Out, Out> {
    let BrowseAnswer::Library(listing) = works(theo, reader, WorksOp::Library)? else { return Err(wrong()) };
    Ok(ok(json!({
        "shelves": listing.shelves.iter().map(|s| json!({
            "id": s.id, "name": s.name, "works": s.works.iter().map(work_json).collect::<Vec<_>>(),
            "groups": s.groups.iter().map(|g| json!({ "author": g.author, "works": g.works.iter().map(work_json).collect::<Vec<_>>(), "words": g.words, "covers": g.covers })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "bibles": listing.bibles.iter().map(|b| json!({ "id": b.id, "label": b.label, "note": b.note })).collect::<Vec<_>>(),
    })))
}

fn passage(theo: &Arc<Theo>, asked: &Asked, reader: &Reader, place: &str) -> Result<Out, Out> {
    let piece = asked.param("chunk").and_then(|c| c.parse().ok());
    let BrowseAnswer::Passage(p) = works(theo, reader, WorksOp::Passage { place: place.to_string(), piece })? else { return Err(wrong()) };
    let mut page = json!({
        "id": p.id, "heading": p.heading, "path": p.path.iter().map(named_json).collect::<Vec<_>>(), "cite": p.citation, "source": p.source, "words": p.words, "markdown": p.markdown,
        "children": p.children.iter().map(|c| json!({ "id": c.id, "heading": c.heading, "words": c.words })).collect::<Vec<_>>(),
    });
    // A whole work is its outline: it has no neighbours, and nothing to be compared with.
    if !p.whole_work {
        // Theo's library has no table of the confessions side by side, so no comparison is offered.
        page["compare"] = json!([]);
        page["prev"] = json!(p.previous.as_ref().map(named_json));
        page["next"] = json!(p.next.as_ref().map(named_json));
    }
    Ok(ok(page))
}

fn glossary(theo: &Arc<Theo>, reader: &Reader) -> Result<Out, Out> {
    let BrowseAnswer::Glossary { terms, groups } = works(theo, reader, WorksOp::GlossaryTerms)? else { return Err(wrong()) };
    let listed = terms.iter().filter_map(|t| {
        let short = t.definitions.iter().find(|d| d.number == t.short)?;
        let mut term = term_json(t);
        term.insert("related".into(), json!(t.related.iter().map(|r| &r.id).collect::<Vec<_>>()));
        term.insert("short".into(), json!({ "node": short.place, "quote": short.quote, "cite": short.citation, "author": short.author }));
        Some(Value::Object(term))
    });
    Ok(ok(json!({ "terms": listed.collect::<Vec<_>>(), "groups": groups.into_iter().map(|(id, name)| (id, json!(name))).collect::<Map<String, Value>>() })))
}

fn glossary_term(theo: &Arc<Theo>, reader: &Reader, id: &str) -> Result<Out, Out> {
    let BrowseAnswer::Term(t) = works(theo, reader, WorksOp::GlossaryEntry { term: id.to_string() })? else { return Err(wrong()) };
    let mut term = term_json(&t);
    term.insert("related".into(), json!(t.related.iter().filter(|r| r.shown).map(|r| json!({ "id": r.id, "term": r.term })).collect::<Vec<_>>()));
    term.insert("group_name".into(), json!(t.group_name));
    term.insert("defs".into(), json!(t.definitions.iter().map(definition_json).collect::<Vec<_>>()));
    Ok(ok(Value::Object(term)))
}

fn find(theo: &Arc<Theo>, asked: &Asked, reader: &Reader, version: String) -> Result<Out, Out> {
    let words = asked.param("q").unwrap_or_default();
    let given = |name: &str| asked.param(name).filter(|v| !v.is_empty());
    let as_words = given("text").is_some_and(|t| ["true", "1", "yes", "on"].contains(&t.to_lowercase().as_str()));
    let number = |name: &str, usual: u32| asked.param(name).and_then(|v| v.parse::<i64>().ok()).map_or(usual, |n| n.clamp(0, u32::MAX as i64) as u32);
    let (shelf, place, work) = (given("shelf"), given("within"), given("work"));
    // The words as Theo searched for them: tidied as the search part tidies them.
    let query: String = words.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect();
    let op = if shelf.as_deref() == Some("bible") {
        // Asked for inside a work as well, the words are searched for as they are.
        LibrarySearchOp::Scripture { words, bible: version.clone(), as_words: as_words || place.is_some() || work.is_some() }
    } else {
        // A work asked for is searched like a place in it; a search inside either is of the words as typed.
        let within = match (place, work, given("author"), shelf) {
            (Some(place), ..) => SearchWithin::Place(place),
            (_, Some(work), ..) => SearchWithin::Work(work),
            (_, _, Some(author), _) => SearchWithin::Author(author),
            (_, _, _, Some(shelf)) => SearchWithin::Shelf(shelf),
            _ => SearchWithin::Everywhere,
        };
        LibrarySearchOp::Search { words, within, per_work: number("k", USUAL_PER_WORK), most_works: number("limit", USUAL_WORKS), as_words }
    };
    Ok(ok(match search(theo, reader, op)? {
        BrowseAnswer::GoTo(reference) => json!({ "kind": "reference", "query": query, "ref": reference }),
        BrowseAnswer::Verses { exact, verses } => json!({
            "kind": "bible", "query": query, "version": version, "exact": exact,
            "verses": verses.iter().map(|v| json!({ "ref": v.reference, "snippet": { "text": v.excerpt, "marks": marks_json(&v.marks) } })).collect::<Vec<_>>(),
        }),
        BrowseAnswer::Hits { exact, hits } => json!({
            "kind": "library", "query": query, "exact": exact,
            "hits": hits.iter().map(|h| json!({
                "work_id": h.work, "author": h.author, "title": h.title, "year": h.year, "node_id": h.place, "path": h.path, "page": h.page, "cite": h.citation,
                "snippet": { "text": h.excerpt, "marks": marks_json(&h.marks) }, "anchor": h.anchor, "chunk_id": h.piece,
            })).collect::<Vec<_>>(),
        }),
        _ => return Err(wrong()),
    }))
}

fn chapter(theo: &Arc<Theo>, asked: &Asked, reader: &Reader, version: String) -> Result<Out, Out> {
    let reference = asked.param("ref").unwrap_or_default();
    let BrowseAnswer::Chapter(c) = bible(theo, reader, BibleOp::Chapter { reference, bible: version.clone() })? else { return Err(wrong()) };
    // A verse this Bible leaves out comes from another, named in `from`.
    let (own, omitted): (Vec<_>, Vec<_>) = c.verses.iter().partition(|v| v.from.is_none());
    Ok(ok(json!({
        "ref": c.reference, "book": c.book, "chapter": c.chapter, "version": version,
        "verses": own.iter().map(|v| json!({ "n": v.number, "text": v.text })).collect::<Vec<_>>(),
        "omitted": omitted.iter().map(|v| json!({ "n": v.number, "kjv": v.text })).collect::<Vec<_>>(),
        "highlight": c.verses.iter().filter(|v| v.named).map(|v| v.number).collect::<Vec<_>>(), "prev": c.previous, "next": c.next,
    })))
}

/// What was typed into the Bible reader's box: a reference, or else a description that a small
/// model is asked about.
fn typed(theo: &Arc<Theo>, asked: &Asked, reader: &Reader, version: String) -> Result<Out, Out> {
    let typed = asked.param("q").unwrap_or_default();
    let reader_then = reader.clone();
    match bible(theo, reader, BibleOp::Understand { typed: typed.clone(), bible: version }) {
        Ok(BrowseAnswer::Understood { reference, guessed }) => return Ok(ok(json!({ "ref": reference, "how": if guessed { "corrected" } else { "exact" } }))),
        Ok(_) => return Err(wrong()),
        Err(refusal) if typed.trim().is_empty() => return Err(refusal),
        Err(_) => {}
    }
    let description: String = typed.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect();
    let shown = description.clone();
    match theo.other(|id, now| RootIn::FinderRequests(FindPassageRequest { id, now, reader: reader_then, op: FindPassageOp::Find { description } })) {
        Ok(Answer::Study(StudyAnswer::Passage(reference))) => Ok(ok(json!({ "ref": reference, "how": "described" }))),
        Ok(_) => Err(wrong()),
        Err(why) if why.contains("today") => Err(refused(429, why)),
        Err(_) => Err(refused(404, format!("Couldn't find a passage for \u{201c}{shown}\u{201d}. Try a reference such as John 3:16."))),
    }
}

fn laid_out(found: BrowseAnswer) -> Option<Value> {
    Some(match found {
        BrowseAnswer::Shelves(shelves) => json!(shelves.iter().map(|s| json!({ "id": s.id, "name": s.name })).collect::<Vec<_>>()),
        BrowseAnswer::BookNames { aliases, full } => json!({ "aliases": aliases, "full": full }),
        BrowseAnswer::BibleOutline(books) => json!(books.iter().map(|b| json!({ "name": b.name, "ord": b.number, "testament": if b.old_testament { "ot" } else { "nt" }, "verses": b.verses })).collect::<Vec<_>>()),
        BrowseAnswer::WrittenOn(on) => json!(on.iter().map(|o| json!({
            "id": o.place, "work_id": o.work, "kind": if o.sermon { "sermon" } else { "commentary" }, "author": o.author, "work": o.title, "span": o.span, "cite": o.citation, "words": o.words,
        })).collect::<Vec<_>>()),
        BrowseAnswer::Standards(sections) => json!(sections.iter().map(|s| json!({ "id": s.place, "work_id": s.work, "group": s.group, "cite": s.citation, "marker": s.marker, "clause": s.clause, "span": s.span })).collect::<Vec<_>>()),
        BrowseAnswer::Proofs(notes) => json!(notes.iter().map(|n| json!({
            "node_id": n.place, "marker": n.marker, "clause": n.clause,
            "refs": n.texts.iter().map(|t| json!({ "ref": t.reference, "verses": t.verses.iter().map(|v| json!({ "chapter": v.chapter, "verse": v.verse, "text": v.text, "omitted": v.omitted })).collect::<Vec<_>>(), "more": t.more })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>()),
        _ => return None,
    })
}

/// Answers the addresses that are this file's; None for any other.
pub fn answer(theo: &Arc<Theo>, asked: &Asked, path: &[&str], reader: &Reader, get: bool) -> Option<Result<Out, Out>> {
    if !get {
        return None;
    }
    let param = |name: &str| asked.param(name).unwrap_or_default();
    let version = || asked.param("version").unwrap_or_else(|| "kjv".into());
    let simple = |found: Result<BrowseAnswer, Out>| found.and_then(|found| laid_out(found).map(ok).ok_or_else(wrong));
    Some(match path {
        ["shelves"] => simple(works(theo, reader, WorksOp::Shelves)),
        ["library"] => library(theo, reader),
        ["node", place] => passage(theo, asked, reader, place),
        ["glossary"] => glossary(theo, reader),
        ["glossary", term] => glossary_term(theo, reader, term),
        ["search"] => find(theo, asked, reader, version()),
        ["bible", "books"] => simple(bible(theo, reader, BibleOp::BookNames)),
        ["bible", "outline"] => simple(bible(theo, reader, BibleOp::Outline { bible: version() })),
        ["bible", "find"] => typed(theo, asked, reader, version()),
        ["bible"] => chapter(theo, asked, reader, version()),
        ["commentary"] => simple(bible(theo, reader, BibleOp::WrittenOn { reference: param("ref") })),
        ["standards"] => simple(bible(theo, reader, BibleOp::Standards { reference: param("ref") })),
        ["proofs", place] => simple(bible(theo, reader, BibleOp::Proofs { place: place.to_string(), bible: version() })),
        _ => return None,
    })
}
