// The library adapter against the real index, and Theo as a whole with the real library behind
// it. These need the data folder (see tool/library_data.py), which is not in git. Where it is
// absent each test says so and passes, so that a fresh clone still builds and tests cleanly.
//
// The data folder is `data/` at the top of the project, or wherever THEO_DATA points.

use std::path::PathBuf;

use shared::{date_text, certainty, HistoryKind, NameKind, NamesOp, NamesRequest, Answer, BibleOp, BibleRequest, BrowseAnswer, Library, LibraryListing, Reference, LibrarySearchOp, LibrarySearchRequest, Reader, SearchWithin, WorksOp, WorksRequest, WrittenKind};
use system::{RootIn, RootOut, System};
use theo_library::IndexLibrary;

fn library() -> Option<IndexLibrary> {
    let data = std::env::var("THEO_DATA").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../data"));
    if !data.join("theology.db").exists() {
        eprintln!("SKIPPED: no library at {} (run tool/library_data.py)", data.display());
        return None;
    }
    Some(IndexLibrary::open(&data).expect("the library opens"))
}

const READER: Reader = Reader { id: 7, owner: false };
const OWNER: Reader = Reader { id: 1, owner: true };

fn browse(out: Vec<RootOut>) -> Result<BrowseAnswer, String> {
    for o in out {
        if let RootOut::WorksRequestsReply(r) | RootOut::NamesRequestsReply(r) | RootOut::BibleRequestsReply(r) | RootOut::LibrarySearchRequestsReply(r) = o {
            return r.result.map(|a| match a {
                Answer::Browse(b) => b,
                other => panic!("not a browsing answer: {other:?}"),
            });
        }
    }
    panic!("no reply");
}

// ------------------------------------------------------------------ the adapter on its own

#[test]
fn the_shelves_hold_every_work_of_the_index() {
    let Some(lib) = library() else { return };
    let works = lib.works();
    assert!(works.len() > 100, "{} works", works.len());
    let shelves: Vec<String> = lib.shelves().into_iter().flat_map(|s| s.sections).map(|(section, _)| section).collect();
    for w in &works {
        assert!(shelves.contains(&w.shelf), "{} is on no listed shelf ({})", w.place, w.shelf);
    }
    let covers = |place: &str| works.iter().find(|w| w.place == place).map(|w| w.covers.clone()).unwrap_or_default();
    assert_eq!(covers("jfb"), "the whole Bible");
    assert_eq!(covers("henry_v1"), "Genesis to Deuteronomy");
    assert_eq!(covers("calvin_romans"), "Romans");
    // Works kept to the owner come with their stand-ins.
    for w in works.iter().filter(|w| w.marks.others_only) {
        assert!(!w.marks.owner_only, "{} cannot be both", w.place);
    }
    assert_eq!(works.iter().filter(|w| w.marks.owner_only).count(), works.iter().filter(|w| w.marks.others_only).count());
}

#[test]
fn citations_follow_each_works_style() {
    let Some(lib) = library() else { return };
    assert_eq!(lib.citation("calvin_acts1.ch1.x1.v1").as_deref().map(|c| c.starts_with("Calvin on Acts 1:1")), Some(true));
    let all: Vec<String> = ["wsc1647", "hodge", "calvin_inst"].iter().flat_map(|w| lib.outline(w)).map(|l| l.place).collect();
    assert!(!all.is_empty());
    for place in all.iter().take(40) {
        let cited = lib.citation(place).expect("every division can be cited");
        assert!(!cited.is_empty() && !cited.contains("  "), "{place}: {cited:?}");
        assert!(lib.source_line(place).is_some(), "{place} has a Sources line");
    }
    assert_eq!(lib.citation("no.such.place"), None);
}

#[test]
fn a_reference_is_understood_and_its_verses_read() {
    let Some(lib) = library() else { return };
    let r = lib.understand("jn 3 16").expect("understood");
    assert_eq!(r.written, "John 3:16");
    let verses = lib.verses(&r, "KJV");
    assert_eq!(verses.len(), 1);
    assert_eq!(verses[0].reference, "John 3:16");
    assert!(verses[0].text.starts_with("For God so loved the world"), "{}", verses[0].text);
    assert_eq!(lib.understand("John 99"), None, "John has no chapter 99");
    assert_eq!(lib.understand("the doctrine of grace"), None);
    let outline = lib.bible_outline("kjv");
    assert_eq!(outline.len(), 66);
    assert_eq!(outline[0], ("Genesis".to_string(), outline[0].1.clone()));
    assert_eq!(outline[0].1.len(), 50);
    assert_eq!(outline[0].1[0], 31);
}

#[test]
fn what_is_written_on_a_passage_is_the_most_specific_in_each_work() {
    let Some(lib) = library() else { return };
    let r = lib.understand("Romans 8:28").unwrap();
    let on = lib.written_on(&r);
    assert!(on.len() >= 5, "{} found", on.len());
    assert!(on.iter().any(|w| w.kind == WrittenKind::Commentary));
    // No work is listed both for a section and for the larger section that holds it.
    for a in &on {
        for b in &on {
            assert!(!b.place.starts_with(&format!("{}.", a.place)), "{} and {} are both listed", a.place, b.place);
        }
    }
    let calvin = on.iter().find(|w| w.author == "Calvin").expect("Calvin wrote on Romans 8:28");
    assert!(calvin.citation.starts_with("Calvin on Romans 8:28"), "{}", calvin.citation);
    assert!(!calvin.text.is_empty() && !calvin.text.contains("<!-- p."));
}

#[test]
fn a_book_has_introductions_dictionary_entries_and_sections() {
    let Some(lib) = library() else { return };
    let found = lib.introductions_to("Romans");
    for kind in [WrittenKind::Introduction, WrittenKind::Dictionary, WrittenKind::Section] {
        assert!(found.iter().any(|w| w.kind == kind), "no {kind:?} for Romans");
    }
    let first = found.iter().find(|w| w.kind == WrittenKind::Section).unwrap();
    assert!(first.on.starts_with("Romans 1:1"), "{}", first.on);
}

#[test]
fn a_search_finds_the_words_and_says_where_they_are() {
    let Some(lib) = library() else { return };
    let (exact, hits) = lib.search("effectual calling", &SearchWithin::Everywhere, &[], 2, 10);
    assert!(!exact, "plain words are not an exact phrase");
    assert!(!hits.is_empty());
    let mut works: Vec<&str> = hits.iter().map(|h| h.work.as_str()).collect();
    works.sort();
    assert!(works.windows(3).all(|w| w[0] != w[2]), "no more than two from one work");
    works.dedup();
    assert!(works.len() <= 10);
    for h in &hits {
        // A passage found by its heading alone has nothing marked in its excerpt.
        for (start, len) in &h.marks {
            let word: String = h.excerpt.chars().skip(*start as usize).take(*len as usize).collect();
            assert!(word.to_lowercase().starts_with("effectua") || word.to_lowercase().starts_with("call"), "{word:?} marked in {:?}", h.excerpt);
        }
        assert!(!h.title.is_empty() && !h.path.is_empty() && h.year.is_some(), "{h:?}");
        let page = lib.page(&h.place, h.piece).expect("a hit can be opened");
        assert_eq!(page.work, h.work);
    }
    let left_out = vec![hits[0].work.clone()];
    let (_, again) = lib.search("effectual calling", &SearchWithin::Everywhere, &left_out, 2, 10);
    assert!(again.iter().all(|h| h.work != left_out[0]));
    let (_, one) = lib.search("effectual calling", &SearchWithin::Work("hodge".into()), &[], 5, 10);
    assert!(!one.is_empty() && one.iter().all(|h| h.work == "hodge" && h.author == "Charles Hodge"));
    // A quoted phrase is searched for exactly, and inside one work paragraph by paragraph.
    let (exact, phrase) = lib.search("\"chief end of man\"", &SearchWithin::Everywhere, &[], 3, 25);
    assert!(exact && !phrase.is_empty());
    for h in phrase.iter().filter(|h| !h.marks.is_empty()) {
        let (start, len) = h.marks[0];
        let marked: String = h.excerpt.chars().skip(start as usize).take(len as usize).collect();
        assert_eq!(marked.to_lowercase(), "chief end of man", "{h:?}");
    }
    let (exact, inside) = lib.search("\"chief end is to glorify\"", &SearchWithin::Place("wsc1647".into()), &[], 3, 25);
    assert!(exact && inside.iter().any(|h| h.place.starts_with("wsc1647.") && !h.anchor.is_empty()), "{inside:?}");
    // Words that are a reference list what is written on the text first, then what writes it.
    let (_, on) = lib.search("Romans 8:28", &SearchWithin::Everywhere, &[], 3, 25);
    assert!(on[0].excerpt.starts_with("commentary on: ") || on[0].excerpt.starts_with("on this text: "), "{:?}", on[0]);
    // An author's works only: the name as the library has it.
    let (_, his) = lib.search("providence", &SearchWithin::Author("John Calvin".into()), &[], 3, 25);
    assert!(!his.is_empty() && his.iter().all(|h| h.author == "John Calvin"));
    assert!(lib.search("providence", &SearchWithin::Author("Nobody".into()), &[], 3, 25).1.is_empty());
}

#[test]
fn a_search_by_meaning_finds_what_the_words_alone_do_not() {
    let Some(lib) = library() else { return };
    let Some(meaning) = lib.meaning() else {
        eprintln!("SKIPPED: the vectors or the model for search by meaning are not with the library");
        return;
    };
    // The query is read and embedded as the original's model does it (its numbers, from the original's Python).
    assert_eq!(meaning.embedder().tokens("the prodigal son"), [101, 1996, 4013, 4305, 9692, 2365, 102]);
    let v = meaning.embedder().embed("the prodigal son").unwrap();
    assert_eq!(v.len(), 384);
    for (got, want) in v.iter().zip([-0.02705533f32, 0.04618111, 0.01142014, -0.02602792]) {
        assert!((got - want).abs() < 1e-7, "{:?}", &v[..4]);
    }
    // The Heidelberg Catechism's answer on why believers die has none of the words, and is found.
    let (_, hits) = lib.search("what happens when we die", &SearchWithin::Everywhere, &[], 3, 25);
    let found = hits.iter().find(|h| h.place == "hc.ld16.q42").expect("found by meaning");
    assert!(found.marks.is_empty() && found.piece.is_some(), "{found:?}");
    assert_eq!(lib.page(&found.place, found.piece).expect("it can be opened").work, "hc");
    // What narrows a search narrows the search by meaning too.
    let (_, inside) = lib.search("what happens when we die", &SearchWithin::Place("hodge.vol3".into()), &[], 5, 25);
    assert!(!inside.is_empty() && inside.iter().all(|h| h.place.starts_with("hodge.vol3.")), "{inside:?}");
    let (_, without) = lib.search("what happens when we die", &SearchWithin::Everywhere, &["hc".to_string()], 3, 25);
    assert!(without.iter().all(|h| h.work != "hc"));
    let (_, shelf) = lib.search("what happens when we die", &SearchWithin::Shelf("standards".into()), &[], 3, 25);
    assert!(!shelf.is_empty() && shelf.iter().all(|h| lib.works().iter().any(|w| w.place == h.work && w.shelf.starts_with("standards"))), "{shelf:?}");
}

#[test]
fn the_list_of_the_library_has_each_works_year_size_and_cover() {
    let Some(lib) = library() else { return };
    let works = lib.works_in_full();
    assert_eq!(works.len(), lib.works().len());
    let of = |id: &str| works.iter().find(|w| w.listed.id == id).unwrap_or_else(|| panic!("{id} is listed"));
    let calvin = of("calvin_romans");
    assert_eq!((calvin.listed.author.as_str(), calvin.listed.covers.as_deref(), calvin.listed.books.as_slice(), calvin.section.as_str()), ("John Calvin", Some("Romans"), &[45u32][..], "commentaries"));
    assert!(calvin.listed.words > 100_000 && calvin.listed.year.is_some() && !calvin.listed.tradition.is_empty());
    assert_eq!(of("henry_v1").listed.covers.as_deref(), Some("Genesis–Deuteronomy"));
    assert!(of("hodge").listed.covers.is_none() && of("hodge").listed.books.is_empty());
    assert!(works.iter().any(|w| w.listed.sermons.is_some_and(|n| n > 10)), "a collection of sermons says how many");
    // The marks are the same as on the plain list of works.
    for w in lib.works() {
        assert_eq!(of(&w.place).marks, w.marks, "{}", w.place);
    }
    // In the order of the shelves' sections.
    let sections: Vec<String> = lib.shelves().into_iter().flat_map(|s| s.sections).map(|(id, _)| id).collect();
    let order: Vec<usize> = works.iter().filter_map(|w| sections.iter().position(|s| *s == w.section)).collect();
    assert!(order.windows(2).all(|w| w[0] <= w[1]));
    assert_eq!(lib.books_in_words(&[1, 2, 3, 4, 5, 6, 19]), "Genesis–Joshua, Psalms");
    let bibles = lib.bibles();
    assert_eq!(bibles[0].id, "kjv");
    assert!(bibles.len() >= 5 && bibles.iter().all(|b| !b.label.is_empty()));
}

#[test]
fn a_passage_for_the_side_panel_has_its_path_and_neighbours() {
    let Some(lib) = library() else { return };
    let found = lib.page("wsc1647.q2", None).expect("the second question");
    let p = found.page;
    assert_eq!(found.work, "wsc1647");
    assert_eq!(p.path.first().map(|n| n.id.as_str()), Some("wsc1647"));
    assert_eq!(p.path.last().map(|n| n.id.as_str()), Some("wsc1647.q2"));
    assert_eq!((p.previous.map(|n| n.id), p.next.map(|n| n.id)), (Some("wsc1647.q1".to_string()), Some("wsc1647.q3".to_string())));
    assert!(p.markdown.contains("The Word of God") && p.citation.contains("Q. 2") && !p.source.is_empty() && !p.whole_work, "{}", p.markdown);
    // A whole work is its outline, with the size of each division.
    let whole = lib.page("wsc1647", None).expect("the catechism").page;
    assert!(whole.whole_work && whole.children.len() > 100 && whole.words > 3000);
    assert!(whole.markdown.starts_with('*') && whole.markdown.contains("- `wsc1647.q1` "), "{}", &whole.markdown[..200]);
    assert_eq!(whole.words, whole.children.iter().map(|c| c.words).sum::<u32>());
    // A long division is not shown whole: its own text, then the divisions under it.
    let long = lib.page("hodge.vol1", None).expect("Hodge's first volume").page;
    assert!(long.markdown.contains("too long to show whole. Read a child:"), "{}", &long.markdown[..300.min(long.markdown.len())]);
    assert!(lib.page("nothing.here", None).is_none() && lib.page("nothing", None).is_none());
}

#[test]
fn the_glossary_has_each_terms_other_names_group_and_definitions() {
    let Some(lib) = library() else { return };
    let terms = lib.glossary();
    assert!(terms.len() > 100);
    assert!(terms.windows(2).all(|w| w[0].term.to_lowercase() <= w[1].term.to_lowercase()), "A to Z");
    let groups = lib.glossary_groups();
    assert_eq!(groups[0], ("theology".to_string(), "Theology".to_string()));
    for t in &terms {
        assert!(groups.iter().any(|(id, name)| *id == t.group && *name == t.group_name), "{t:?}");
        assert!(t.related.iter().all(|r| !r.shown));
        for d in &t.definitions {
            assert!(!d.quote.is_empty() && !d.citation.is_empty() && d.place.starts_with(&format!("{}.", d.work)), "{d:?}");
        }
    }
    assert!(terms.iter().any(|t| !t.other_names.is_empty()) && terms.iter().any(|t| t.underlined) && terms.iter().any(|t| t.related.iter().any(|r| r.term.is_some())));
    assert!(terms.iter().filter(|t| !t.definitions.is_empty()).all(|t| t.definitions.windows(2).all(|w| w[0].number < w[1].number)));
}

#[test]
fn references_are_read_strictly_or_forgivingly() {
    let Some(lib) = library() else { return };
    let written = |r: Result<Vec<Reference>, String>| r.map(|refs| refs.into_iter().map(|r| r.written).collect::<Vec<_>>());
    assert_eq!(written(lib.references("Rom 8:28; 9:1-3")), Ok(vec!["Romans 8:28".to_string(), "Romans 9:1–3".to_string()]));
    assert_eq!(written(lib.references("Hezekiah 3")), Err("Unknown book: 'Hezekiah'".to_string()));
    assert_eq!(written(lib.references("grace")), Err("Not a Bible reference: 'grace'".to_string()));
    assert_eq!(lib.typed_reference("rom 8 28"), Some(("Romans 8:28".to_string(), false)));
    assert_eq!(lib.typed_reference("Romens 8:28"), Some(("Romans 8:28".to_string(), true)));
    assert_eq!(lib.typed_reference("the good shepherd"), None);
    let (aliases, full) = lib.book_spellings();
    assert!(aliases.contains(&"1 cor".to_string()) && full.contains(&"romans".to_string()) && full.len() < aliases.len());
    assert_eq!((lib.book_number("Genesis"), lib.book_number("Revelation"), lib.book_number("Psalm"), lib.book_number("Hezekiah")), (Some(1), Some(66), Some(19), None));
}

#[test]
fn the_standards_that_cite_a_passage_and_a_sections_proof_texts() {
    let Some(lib) = library() else { return };
    let on = lib.references("Rom 8:28").unwrap();
    let sections = lib.standards_citing(&on);
    assert!(sections.len() > 3);
    assert_eq!(sections[0].group, "Westminster Standards");
    let groups: Vec<&str> = sections.iter().map(|s| s.group.as_str()).collect();
    let mut seen: Vec<&str> = Vec::new();
    for g in &groups {
        if seen.last() != Some(g) {
            assert!(!seen.contains(g), "each group is together: {groups:?}");
            seen.push(g);
        }
    }
    for s in &sections {
        assert!(s.place.starts_with(&format!("{}.", s.work)) && !s.citation.is_empty() && s.span.starts_with("Romans 8"), "{s:?}");
    }
    // A stand-in is listed with the marks that keep it from the owner.
    let stand_ins: Vec<String> = lib.works().into_iter().filter(|w| w.marks.others_only).map(|w| w.place).collect();
    assert!(sections.iter().filter(|s| stand_ins.contains(&s.work)).all(|s| s.marks.others_only));
    // The proof texts of one of them, footnote by footnote.
    let (work, notes) = lib.proofs_under(&sections[0].place).expect("the section is there");
    assert_eq!(work, sections[0].work);
    assert!(notes.iter().any(|n| n.texts.iter().any(|t| t.written.starts_with("Romans 8"))), "{notes:?}");
    assert!(notes.iter().all(|n| !n.texts.is_empty()));
    assert_eq!(lib.proofs_under("hodge.vol1").map(|(work, notes)| (work, notes.len())), Some(("hodge".to_string(), 0)));
    assert!(lib.proofs_under("nothing.1").is_none());
    // What is written on a passage, listed with author and kind.
    let listed = lib.listed_on(&on);
    assert!(listed.iter().any(|o| o.sermon) && listed.iter().any(|o| !o.sermon && o.author == "John Calvin"));
    assert!(listed.iter().all(|o| o.words > 0 && !o.title.is_empty() && !o.span.is_empty()));
}

#[test]
fn verses_are_found_by_their_words() {
    let Some(lib) = library() else { return };
    let (exact, verses) = lib.find_verses("\"the LORD is my shepherd\"", "kjv");
    assert!(exact);
    assert_eq!(verses[0].reference, "Psalm 23:1");
    let (start, len) = verses[0].marks[0];
    assert_eq!(verses[0].excerpt.chars().skip(start as usize).take(len as usize).collect::<String>().to_lowercase(), "the lord is my shepherd");
    let (exact, verses) = lib.find_verses("shepherd sheep", "kjv");
    assert!(!exact && verses.len() > 3);
    assert!(lib.find_verses("shepherd", "nope").1.is_empty());
}

#[test]
fn the_glossary_gives_each_definition_in_its_authors_words() {
    let Some(lib) = library() else { return };
    assert!(lib.glossary_terms().len() > 50);
    let defs = lib.glossary_entry("self-existence");
    assert!(!defs.is_empty(), "found by another form of the term");
    assert_eq!(defs, lib.glossary_entry("Aseity"));
    assert!(defs[0].detail.len() > 20 && !defs[0].title.is_empty());
}

#[test]
fn people_places_and_events_are_found_with_what_ties_them_together() {
    let Some(lib) = library() else { return };
    let abraham = lib.person("Abraham", "kjv").expect("Abraham is named");
    assert_eq!(abraham.kind, NameKind::Person);
    assert!(abraham.text.contains("Abram"), "{}", abraham.text);
    assert!(abraham.text.contains("- Genesis 11:26"), "his first verse is quoted: {}", abraham.text);
    let family = lib.family(&abraham.name).unwrap();
    let kin: Vec<String> = family.related.iter().filter_map(|id| lib.family(id)).map(|r| r.title).collect();
    for name in ["Terah", "Sarah", "Isaac", "Ishmael"] {
        assert!(kin.iter().any(|k| k.starts_with(name)), "{name} is not among {kin:?}");
    }
    assert!(!abraham.entries.is_empty(), "the Bible dictionaries have an entry on him");

    let philippi = lib.place("philippi", "kjv").expect("Philippi is named");
    assert!(philippi.text.contains("(41.") && philippi.text.contains("- Acts 16:12"), "{}", philippi.text);

    let acts16 = lib.understand("Acts 16").unwrap();
    let named = lib.names_in(&acts16);
    assert!(named.iter().any(|n| n.kind == NameKind::Person && n.title.starts_with("Lydia")));
    assert!(lib.places_for(&[], Some(&acts16)).iter().any(|p| p.name == "philippi"));
    assert!(lib.find_names("philip").iter().any(|n| n.name == "philippi"));

    let exodus = lib.event("exodus-from-egypt").expect("the Exodus is an event");
    assert!(exodus.text.contains("BC"), "{}", exodus.text);
    let timeline = lib.events_for(&[], &[], Some(&lib.understand("Exodus 12").unwrap()), "");
    assert!(!timeline.is_empty());
    let nicaea = lib.events_for(&[], &[], None, "nicaea");
    assert!(nicaea.iter().any(|e| e.text.contains("AD 325")), "{:?}", nicaea.iter().map(|e| &e.text).collect::<Vec<_>>());
    assert_eq!(lib.person("Zzyzx", "kjv"), None);
}

// ------------------------------------------------------------------ Theo with the real library

// The expectations below were read from the original's answers on this same index (its Python
// run from a scratch copy), so each is the original's behaviour, not only this adapter's.

#[test]
fn a_name_means_the_person_the_bible_names_most_and_a_family_has_its_evidence() {
    let Some(lib) = library() else { return };
    // 'Jacob' is the patriarch, whom the data calls Israel.
    let jacob = lib.family_of("Jacob").expect("Jacob is a person");
    assert_eq!((jacob.person.id.as_str(), jacob.person.title.as_str()), ("israel_682", "Jacob (Israel)"));
    // His children by their mothers, the most named first.
    let children: Vec<(&str, Option<&str>)> = jacob.children.iter().map(|c| (c.person.title.as_str(), c.with.as_deref())).collect();
    assert_eq!(&children[..3], [("Judah (patriarch)", Some("leah_1813")), ("Joseph (son of Jacob)", Some("rachel_2386")), ("Benjamin (patriarch)", Some("rachel_2386"))]);
    assert_eq!((jacob.children.len(), jacob.siblings.len()), (13, 1));
    assert!(jacob.names.iter().any(|(id, title)| id == "leah_1813" && title == "Leah"), "{:?}", jacob.names);

    let isaac = lib.family_of("Isaac").unwrap();
    assert_eq!((isaac.person.id.as_str(), isaac.ancestors, isaac.descendants), ("isaac_616", 23, 700));
    assert_eq!(isaac.parents.iter().map(|p| p.person.title.as_str()).collect::<Vec<_>>(), ["Abraham", "Sarah"]);
    // The tie to Abraham rests on where both are named; nothing states it outright in the data.
    assert_eq!((isaac.parents[0].references[0].as_str(), isaac.parents[0].stated), ("Genesis 17:18–19", false));
    // Ishmael is a half-brother: found through the one parent they share.
    let ishmael = isaac.siblings.iter().find(|s| s.person.title == "Ishmael (Son of Hagar)").expect("Ishmael");
    assert_eq!((ishmael.half, ishmael.via.as_slice()), (Some(true), ["abraham_58".to_string()].as_slice()));
    assert_eq!(lib.family_of("Zzyzx"), None);

    // A search: exact names first, then the most named.
    let josephs: Vec<String> = lib.people_like("joseph", 12).into_iter().map(|p| p.id).collect();
    assert_eq!(&josephs[..3], ["joseph_1710", "joseph_1715", "joseph_1716"]);
    assert_eq!(josephs.len(), 12);
    assert_eq!(lib.places_like("jeru", 6).iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["jerusalem", "jeruel"]);
}

#[test]
fn a_persons_page_has_their_names_entries_places_verses_and_events() {
    let Some(lib) = library() else { return };
    let paul = lib.person_page("Paul", "bsb").expect("Paul has a page");
    assert_eq!((paul.person.id.as_str(), paul.person.verses, paul.divine, paul.namesakes, paul.family), ("paul_2479", 179, false, 0, false));
    assert_eq!(paul.other_names, ["Saul", "Mercurius"]);
    // The dictionaries in order, the one of what names mean giving the meaning itself.
    let entries: Vec<(&str, &str, Option<&str>)> = paul.entries.iter().map(|e| (e.place.as_str(), e.by.as_str(), e.meaning.as_deref())).collect();
    assert_eq!(entries, [("easton.p.paul", "Easton", None), ("hitchcock.p.paul", "Hitchcock", Some("small; little")), ("smith_dict.p.paul", "Smith", None)]);
    assert_eq!((paul.verse_list.count, paul.verse_list.span.as_str(), paul.verse_list.listed), (179, "Acts 7 – 2 Peter 3", true));
    let acts = &paul.verse_list.groups[0];
    assert_eq!((acts.book.as_str(), acts.count), ("Acts", 150));
    assert!(acts.runs.contains(&"12:25–13:2".to_string()) && acts.runs.contains(&"22:30–23:1".to_string()), "runs cross a chapter: {:?}", acts.runs);
    assert_eq!((paul.verse_list.shown.len(), paul.verse_list.shown[0].reference.as_str()), (30, "Acts 7:58"));
    assert!(paul.verse_list.shown[0].text.contains("a young man named Saul"), "quoted from the Bible asked for");
    assert_eq!(paul.places.iter().take(3).map(|p| p.place.id.as_str()).collect::<Vec<_>>(), ["jerusalem", "macedonia", "ephesus"]);
    assert_eq!(paul.events.iter().take(2).map(|e| e.id.as_str()).collect::<Vec<_>>(), ["stephen-is-stoned", "saul-persecutes-the-church"]);

    // God is named in most of the Bible: counted, not listed, and under several titles.
    let god = lib.person_page("god_1324", "kjv").unwrap();
    assert_eq!((god.person.title.as_str(), god.divine, god.verse_list.listed, god.verse_list.count, god.namesakes), ("God (Yahweh)", true, false, 8587, 0));
    assert!(god.verse_list.groups.is_empty() && god.verse_list.shown.is_empty());
    assert_eq!(god.entries.iter().filter(|e| e.meaning.is_none()).count(), 8);
    // There are ten Josephs; the name alone means Jacob's son.
    let joseph = lib.person_page("Joseph", "kjv").unwrap();
    assert_eq!((joseph.person.id.as_str(), joseph.namesakes), ("joseph_1710", 9));
}

#[test]
fn places_for_a_map_a_passage_and_a_page() {
    let Some(lib) = library() else { return };
    // By id, by name (the most named Antioch), each once; and what is no place.
    let (found, missing) = lib.places_named(&["philippi".into(), "Antioch".into(), "atlantis".into(), "philippi".into()]);
    assert_eq!((found.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), missing), (vec!["philippi", "antioch-1"], vec!["atlantis".to_string()]));
    let at = found[0].at.as_ref().expect("where Philippi was is known");
    assert_eq!((at.longitude, at.latitude, at.score, certainty(Some(at.score)), found[0].precision_m), (24_284_576, 41_012_072, 1000, "certain", Some(5)));

    // The places of a passage in the order it names them, each with its verses there.
    let acts16 = lib.understand("Acts 16:6-12").unwrap();
    let named: Vec<(String, Vec<(u32, u32)>)> = lib.places_in(&acts16).into_iter().map(|p| (p.place.name, p.here)).collect();
    assert_eq!(named.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["Asia", "Galatia", "Phrygia", "Bithynia", "Mysia", "Troas", "Greece", "Macedonia", "Neapolis", "Samothrace", "Philippi"]);
    assert_eq!(named[7].1, [(16, 9), (16, 10), (16, 12)]);
    // And its people.
    let people = lib.people_in(&lib.understand("Acts 16").unwrap());
    assert_eq!(people.iter().take(2).map(|p| (p.person.id.as_str(), p.here.len())).collect::<Vec<_>>(), [("timotheus_2863", 1), ("paul_2479", 11)]);

    let philippi = lib.place_detail("philippi").unwrap();
    assert_eq!(philippi.verses, ["Acts 16:12", "Acts 20:6", "Philippians 1:1", "1 Thessalonians 2:2"]);
    assert_eq!(philippi.entries.iter().map(|e| e.work.as_str()).collect::<Vec<_>>(), ["easton", "hitchcock", "smith_dict"]);
    assert_eq!(lib.place_detail("Philippi"), None, "in brief a place is asked for by its id only");
    let page = lib.place_page("Philippi", "kjv").expect("a page may be asked for by name");
    assert_eq!(page.people.iter().take(3).map(|p| (p.id.as_str(), p.together)).collect::<Vec<_>>(), [("god_1324", 1), ("jesus_905", 1), ("paul_2479", 1)]);
    assert_eq!(page.verse_list.groups.iter().map(|g| (g.book.as_str(), g.count)).collect::<Vec<_>>(), [("Acts", 2), ("Philippians", 1), ("1 Thessalonians", 1)]);
    assert_eq!(page.events.first().map(|e| e.id.as_str()), Some("call-to-macedonia"));
    assert_eq!(page.entries.iter().find_map(|e| e.meaning.as_deref()), Some("same as Philip, in the plural"));
}

#[test]
fn events_are_found_by_name_passage_years_and_words_and_one_is_given_in_full() {
    let Some(lib) = library() else { return };
    // By id or by title, in the order asked.
    let (found, missing) = lib.events_named(&["The Exodus from Egypt".into(), "creation-of-all-things".into(), "ragnarok".into()]);
    assert_eq!((found.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), missing), (vec!["exodus-from-egypt", "creation-of-all-things"], vec!["ragnarok".to_string()]));
    let exodus = &found[0];
    assert_eq!((exodus.year, exodus.about, exodus.lo, exodus.hi, exodus.weight, exodus.seq, date_text(exodus).as_str()), (Some(-1491), true, Some(-1491), Some(-1260), 3, 128, "c. 1491 BC"));
    assert_eq!(exodus.proposals.iter().map(|p| (p.year, p.label.as_str(), p.about)).collect::<Vec<_>>(), [(-1491, "Ussher and Jones", false), (-1446, "early date", true), (-1260, "late date", true)]);
    // A period says which history it belongs to.
    let patriarchs = &lib.events_named(&["patriarchs".into()]).0[0];
    assert_eq!((patriarchs.kind, patriarchs.period_of, date_text(patriarchs).as_str()), (HistoryKind::Period, Some(HistoryKind::Bible), "c. 1921–1635 BC"));

    // By years: events and not periods, unless periods are asked for.
    let church = lib.events_between(300, 500, Some(HistoryKind::Church));
    assert_eq!((church.len(), church[0].id.as_str(), church[4].id.as_str()), (13, "great-persecution", "council-of-nicaea"));
    assert!(lib.events_between(300, 500, None).iter().all(|e| e.kind != HistoryKind::Period));
    assert_eq!(lib.events_between(300, 500, Some(HistoryKind::Period)).iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["early-church", "imperial-church"]);
    // By words: a person's name finds what they took part in; a span of years is read as one.
    let abraham = lib.events_matching("Abraham", None);
    assert_eq!((abraham.len(), abraham[0].id.as_str()), (11, "birth-of-abraham"));
    assert_eq!(lib.events_matching("300..500", Some(HistoryKind::Church)), church);
    assert!(lib.events_matching("nicaea", None).iter().any(|e| e.id == "council-of-nicaea" && date_text(e) == "AD 325"));
    // By passage, in the order of history.
    let told = lib.events_in(&lib.understand("Exodus 12").unwrap(), None);
    assert!(told.iter().any(|e| e.id == "exodus-from-egypt") && told.windows(2).all(|w| w[0].seq < w[1].seq));

    let full = lib.event_full("exodus-from-egypt").unwrap();
    assert_eq!((full.verse_count, full.passage.as_str(), full.note.as_deref(), full.sources.as_ref()), (223, "Exodus 6:7–13:17", None, None));
    assert_eq!(full.verses.iter().map(|b| (b.book.as_str(), b.runs.clone(), b.count)).collect::<Vec<_>>(), [("Exodus", vec!["6:7–13:17".to_string()], 223)]);
    assert_eq!(full.people, [("moses_2108".to_string(), "Moses".to_string()), ("aaron_1".to_string(), "Aaron".to_string())]);
    assert_eq!(full.places.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["egypt"]);
    // Church history is told from the library's own works: each source with its citation.
    let nicaea = lib.event_full("council-of-nicaea").unwrap();
    let sources = nicaea.sources.expect("Nicaea cites its sources");
    assert_eq!(sources.iter().map(|s| s.place.as_str()).collect::<Vec<_>>(), ["npnf2_14.x7.x2", "npnf2_14.x7.x3", "schaff_creeds1.ch2.x3"]);
    assert_eq!(sources[2].citation, "Schaff, Creeds I ch. 2 \"The Nicene Creed\", p. 23");
    assert_eq!(lib.event_full("ragnarok"), None);
}

#[test]
fn the_works_that_cite_a_passage_come_with_their_marks_for_theo_to_withhold() {
    let Some(lib) = library() else { return };
    let romans = lib.understand("Romans 8:28").unwrap();
    // The library hands back every work, the owner's copy and its stand-in alike.
    let proofs = lib.cited_by(&romans, true, false, 3);
    assert_eq!(proofs.iter().map(|w| w.work.as_str()).collect::<Vec<_>>(), ["wcf", "wcf1647", "savoy", "lbcf", "hc", "wlc", "wlc1647"]);
    assert!(proofs[0].marks.owner_only && proofs[1].marks.others_only);
    assert_eq!((proofs[0].more, proofs[0].places.iter().map(|p| p.citation.as_str()).collect::<Vec<_>>()), (2, vec!["WCF 17.1", "WCF 3.6", "WCF 3.5"]));
    let first = &proofs[0].places[0];
    assert_eq!((first.place.as_str(), first.proof, first.marker.as_deref(), first.span.as_str(), first.times, first.cites), ("wcf.17.1", true, Some("17.1a"), "Romans 8:28–30", 1, 8));
    assert!(first.words.starts_with("They, whom God hath accepted in his Beloved"));
    // In prose: the words around the reference.
    let prose = lib.cited_by(&romans, false, true, 1);
    let strong = prose.iter().find(|w| w.work == "strong").expect("Strong cites it");
    assert_eq!((strong.places[0].span.as_str(), strong.places[0].times, strong.places[0].proof), ("Romans 8:27–30", 4, false));
    assert!(strong.places[0].words.starts_with("Rom. 8:27-30—“called according to his purpose.") && strong.places[0].words.ends_with('…'), "{}", strong.places[0].words);

    // Through Theo: the owner has her own copy, a reader its stand-in.
    let mut theo = System::new(Box::new(lib));
    let mut works = |reader: Reader| match browse(theo.deliver(RootIn::BibleRequests(BibleRequest { id: 1, now: 100, reader, op: BibleOp::CitedBy { reference: "Romans 8:28".into(), kind: "proof".into(), shelves: vec![], per_work: 3 } }))) {
        Ok(BrowseAnswer::Cited(works)) => works.into_iter().map(|w| w.work).collect::<Vec<_>>(),
        other => panic!("{other:?}"),
    };
    assert_eq!(works(OWNER), ["wcf", "savoy", "lbcf", "hc", "wlc"]);
    assert_eq!(works(READER), ["wcf1647", "savoy", "lbcf", "hc", "wlc1647"]);
}

#[test]
fn a_map_a_family_tree_and_a_timeline_through_theo() {
    let Some(lib) = library() else { return };
    let mut theo = System::new(Box::new(lib));
    let mut ask = |op: NamesOp| browse(theo.deliver(RootIn::NamesRequests(NamesRequest { id: 1, now: 100, reader: READER, op })));

    // A place asked for by name, then those of Paul's second journey as far as Philippi.
    let Ok(BrowseAnswer::Map { places, missing }) = ask(NamesOp::PlacesFor { places: vec!["Troas".into(), "atlantis".into()], reference: "Acts 16:6-12".into() }) else { panic!("a map") };
    assert_eq!(places.iter().map(|p| p.place.name.as_str()).collect::<Vec<_>>(), ["Troas", "Asia", "Galatia", "Phrygia", "Bithynia", "Mysia", "Greece", "Macedonia", "Neapolis", "Samothrace", "Philippi"]);
    assert_eq!(missing, ["atlantis"]);
    assert!(places[0].here.is_empty() && places[10].here == [(16, 12)]);

    let Ok(BrowseAnswer::Family(isaac)) = ask(NamesOp::Family { who: "Isaac".into() }) else { panic!("a family tree") };
    assert_eq!(isaac.spouses.iter().map(|s| s.person.title.as_str()).collect::<Vec<_>>(), ["Rebekah"]);
    assert_eq!(isaac.children.iter().map(|c| c.person.title.as_str()).collect::<Vec<_>>(), ["Jacob (Israel)", "Esau (Edom)"]);

    // Asked for in any order, a timeline's events come as asked, with the periods they begin in
    // and a credit for each kind of history.
    let Ok(BrowseAnswer::Timeline(t)) = ask(NamesOp::EventsFor { events: vec!["exodus-from-egypt".into(), "creation-of-all-things".into(), "council-of-nicaea".into(), "ragnarok".into()], periods: vec![], reference: String::new(), words: String::new(), kind: String::new(), between: None }) else { panic!("a timeline") };
    assert_eq!(t.events.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["exodus-from-egypt", "creation-of-all-things", "council-of-nicaea"]);
    assert_eq!(t.periods.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["israel-in-egypt", "wilderness", "imperial-church"]);
    assert_eq!((t.missing, t.credits), (vec!["ragnarok".to_string()], vec![shared::EVENTS_CREDIT.to_string(), shared::CHURCH_CREDIT.to_string()]));
    assert_eq!(t.events[1].proposals.len(), 2, "the date of creation is disputed");
    let Ok(BrowseAnswer::NamesIn(names)) = ask(NamesOp::InPassage { reference: "Acts 16".into() }) else { panic!("names") };
    assert_eq!((names.people[1].person.title.as_str(), names.people[1].here.len(), names.places[0].place.id.as_str()), ("Paul", 11, "derbe"));
}

#[test]
fn a_person_through_theo_is_shown_with_what_the_dictionaries_say() {
    let Some(lib) = library() else { return };
    let mut theo = System::new(Box::new(lib));
    let reply = browse(theo.deliver(RootIn::NamesRequests(NamesRequest { id: 1, now: 100, reader: READER, op: NamesOp::PersonPage { who: "Barnabas".into(), bible: "KJV".into() } })));
    let BrowseAnswer::PersonPage(page) = reply.unwrap() else { panic!("a person's page") };
    assert!(page.person.verses > 20 && page.entries.iter().any(|e| e.by == "Easton") && page.verse_list.shown[0].reference == "Acts 4:36", "{page:?}");
    let unknown = browse(theo.deliver(RootIn::NamesRequests(NamesRequest { id: 2, now: 101, reader: READER, op: NamesOp::PersonPage { who: "Zzyzx".into(), bible: "KJV".into() } })));
    assert_eq!(unknown, Err("No person 'Zzyzx'".to_string()));
    let which = browse(theo.deliver(RootIn::NamesRequests(NamesRequest { id: 3, now: 102, reader: READER, op: NamesOp::PersonPage { who: "Barnabas".into(), bible: "niv".into() } })));
    assert_eq!(which, Err("Unknown Bible: niv".to_string()));
}

/// The step agreed with David: a browser's request goes into Theo at its outer border, and a
/// real passage comes out.
#[test]
fn a_browser_request_goes_in_and_a_real_passage_comes_out() {
    let Some(lib) = library() else { return };
    let mut theo = System::new(Box::new(lib));

    // The reader looks along the shelves, opens a work, then a passage of it.
    let shelves = browse(theo.deliver(RootIn::WorksRequests(WorksRequest { id: 1, now: 100, reader: READER, op: WorksOp::Library })));
    let BrowseAnswer::Library(listing) = shelves.unwrap() else { panic!("the library is a listing") };
    let all = |l: &LibraryListing| l.shelves.iter().flat_map(|s| s.works.iter().chain(s.groups.iter().flat_map(|g| g.works.iter()))).cloned().collect::<Vec<_>>();
    assert!(all(&listing).iter().any(|w| w.title == "Institutes of the Christian Religion"), "Calvin's Institutes is on the shelves");
    // Calvin's commentaries are one entry, and say what they cover between them.
    let calvin = listing.shelves.iter().flat_map(|s| &s.groups).find(|g| g.author == "John Calvin").expect("Calvin's works are gathered");
    assert!(calvin.works.len() > 20 && calvin.covers.as_deref().is_some_and(|c| c.starts_with("Genesis")), "{:?}", calvin.covers);

    let outline = browse(theo.deliver(RootIn::WorksRequests(WorksRequest { id: 2, now: 101, reader: READER, op: WorksOp::Passage { place: "wsc1647".into(), piece: None } })));
    let BrowseAnswer::Passage(work) = outline.unwrap() else { panic!("a work is its outline") };
    let first = work.children.iter().find(|q| q.heading.contains("chief end")).expect("the first question of the Shorter Catechism");

    let passage = browse(theo.deliver(RootIn::WorksRequests(WorksRequest { id: 3, now: 102, reader: READER, op: WorksOp::Passage { place: first.id.clone(), piece: None } })));
    let BrowseAnswer::Passage(page) = passage.unwrap() else { panic!("a passage is a page") };
    assert!(page.markdown.contains("glorify God, and to enjoy him for ever"), "{}", page.markdown);
    assert!(page.citation.contains("WSC Q. 1"), "cited in the catechism's own style: {}", page.citation);
}

#[test]
fn a_work_kept_to_the_owner_is_withheld_by_theo_not_by_the_library() {
    let Some(lib) = library() else { return };
    let kept: Vec<_> = lib.works().into_iter().filter(|w| w.marks.owner_only).collect();
    let stand_ins: Vec<_> = lib.works().into_iter().filter(|w| w.marks.others_only).collect();
    if kept.is_empty() {
        eprintln!("SKIPPED: this library keeps no work to its owner");
        return;
    }
    // The library itself hands the kept work to whoever asks: it is never told who that is.
    let inside = lib.page(&kept[0].place, None).expect("the kept work is found").page.children[0].id.clone();
    assert!(lib.page(&inside, None).is_some());

    let mut theo = System::new(Box::new(lib));
    let mut ask = |reader: Reader, op: WorksOp| browse(theo.deliver(RootIn::WorksRequests(WorksRequest { id: 9, now: 200, reader, op })));
    assert!(ask(OWNER, WorksOp::Passage { place: inside.clone(), piece: None }).is_ok());
    assert_eq!(ask(READER, WorksOp::Passage { place: inside.clone(), piece: None }), Err(format!("No such passage: {inside}")));
    let on_shelves = |reader: Reader, ask: &mut dyn FnMut(Reader, WorksOp) -> Result<BrowseAnswer, String>| match ask(reader, WorksOp::Library).unwrap() {
        BrowseAnswer::Library(l) => l.shelves.iter().flat_map(|s| s.works.iter().chain(s.groups.iter().flat_map(|g| g.works.iter()))).map(|w| w.id.clone()).collect::<Vec<_>>(),
        _ => panic!("the library is a listing"),
    };
    let (theirs, owners) = (on_shelves(READER, &mut ask), on_shelves(OWNER, &mut ask));
    assert!(!theirs.contains(&kept[0].place) && owners.contains(&kept[0].place));
    assert!(theirs.contains(&stand_ins[0].place) && !owners.contains(&stand_ins[0].place));
    // The glossary shows each of them only the definitions from works they may see.
    let defined_in = |reader: Reader, ask: &mut dyn FnMut(Reader, WorksOp) -> Result<BrowseAnswer, String>| match ask(reader, WorksOp::GlossaryTerms).unwrap() {
        BrowseAnswer::Glossary { terms, .. } => terms.into_iter().flat_map(|t| t.definitions).map(|d| d.work).collect::<Vec<_>>(),
        _ => panic!("the glossary is a list of terms"),
    };
    let (theirs, owners) = (defined_in(READER, &mut ask), defined_in(OWNER, &mut ask));
    assert!(!theirs.is_empty() && theirs.iter().all(|w| !kept.iter().any(|k| k.place == *w)));
    assert!(owners.iter().all(|w| !stand_ins.iter().any(|k| k.place == *w)));
}

#[test]
fn a_chapter_and_a_search_through_theo() {
    let Some(lib) = library() else { return };
    let mut theo = System::new(Box::new(lib));
    let chapter = browse(theo.deliver(RootIn::BibleRequests(BibleRequest { id: 1, now: 100, reader: READER, op: BibleOp::Chapter { reference: "Ps 23:4".into(), bible: "kjv".into() } })));
    let BrowseAnswer::Chapter(psalm) = chapter.unwrap() else { panic!("a chapter comes as a chapter") };
    assert_eq!(psalm.verses.len(), 6);
    assert!(psalm.verses[0].text.contains("is my shepherd"), "{}", psalm.verses[0].text);
    assert_eq!(psalm.verses.iter().filter(|v| v.named).map(|v| v.number).collect::<Vec<_>>(), [4]);
    assert_eq!((psalm.previous.as_deref(), psalm.next.as_deref()), (Some("Psalm 22"), Some("Psalm 24")));

    // Genesis 1 has nothing before it; Malachi 4 is followed by Matthew 1.
    let mut open = |reference: &str, bible: &str| match browse(theo.deliver(RootIn::BibleRequests(BibleRequest { id: 3, now: 100, reader: READER, op: BibleOp::Chapter { reference: reference.into(), bible: bible.into() } }))) {
        Ok(BrowseAnswer::Chapter(c)) => c,
        other => panic!("not a chapter: {other:?}"),
    };
    assert_eq!(open("Gen 1", "kjv").previous, None);
    assert_eq!(open("Malachi 4", "kjv").next.as_deref(), Some("Matthew 1"));
    assert_eq!(open("Rev 22", "kjv").next, None);
    // The ASV leaves out Acts 8:37; it is shown from the KJV, in its place, and says so.
    let acts8 = open("Acts 8:37", "asv");
    let v37 = acts8.verses.iter().find(|v| v.number == 37).expect("verse 37 is shown");
    assert_eq!((v37.from.as_deref(), v37.named), (Some("KJV"), true));
    assert!(acts8.verses.windows(2).all(|w| w[0].number < w[1].number), "in order");
    assert!(open("Acts 8", "kjv").verses.iter().all(|v| v.from.is_none() && !v.named));

    let search = |words: &str| RootIn::LibrarySearchRequests(LibrarySearchRequest { id: 2, now: 101, reader: READER, op: LibrarySearchOp::Search { words: words.into(), within: SearchWithin::Everywhere, per_work: 3, most_works: 20, as_words: false } });
    let BrowseAnswer::Hits { hits, .. } = browse(theo.deliver(search("covenant of works"))).unwrap() else { panic!("a search gives hits") };
    assert!(!hits.is_empty());
    assert_eq!(browse(theo.deliver(search("rom 8 28"))), Ok(BrowseAnswer::GoTo("Romans 8:28".into())), "a reference typed into search is a place to go");
}
