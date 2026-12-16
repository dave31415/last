use c_browsing__books::{step, In, Out, State};
use shared::*;

const OWNERS: Marks = Marks { owner_only: true, others_only: false, not_for_models: false };
const STAND_IN: Marks = Marks { owner_only: false, others_only: true, not_for_models: false };
const FREE: Marks = Marks { owner_only: false, others_only: false, not_for_models: false };

/// Stands in for the library. It is never told who is asking, and hands back everything: free
/// works, the owner's own copy of a work in copyright (bavinck), and the free text that stands
/// in for that copy (bavinck-old).
struct Everything;

/// (work, section, author, year, words, books covered, marks), in the library's order.
const WORKS: [(&str, &str, &str, i32, u32, &[u32], Marks); 9] = [
    ("creed", "confessions", "", 325, 200, &[], FREE),
    ("wcf", "confessions", "", 1647, 12_000, &[], FREE),
    ("calvin_gen", "commentaries/whole", "John Calvin", 1554, 500_000, &[1], FREE),
    ("calvin_exod", "commentaries/whole", "John Calvin", 1563, 300_000, &[2, 3], FREE),
    ("calvin_ps", "commentaries/whole", "John Calvin", 1557, 700_000, &[19], FREE),
    ("henry", "commentaries/whole", "Matthew Henry", 1710, 900_000, &[1, 2], FREE),
    ("bavinck", "theology", "Herman Bavinck", 1895, 1_000_000, &[], OWNERS),
    ("bavinck-old", "theology", "Herman Bavinck", 1909, 90_000, &[], STAND_IN),
    ("tract", "", "Anon", 1700, 10, &[], FREE),
];

impl Library for Everything {
    fn shelves(&self) -> Vec<Shelf> {
        let shelf = |id: &str, wording: &str, sections: &[(&str, &str)]| Shelf { id: id.into(), wording: wording.into(), sections: sections.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() };
        vec![shelf("confessions", "the confessions", &[("confessions", "Confessions")]), shelf("commentaries", "the commentaries", &[("commentaries/whole", "Whole-Bible commentaries")]), shelf("theology", "the theologies", &[("theology", "Theology"), ("theology/empty", "Nothing here")])]
    }
    fn works(&self) -> Vec<Work> {
        WORKS.iter().map(|(id, section, author, ..)| Work { place: id.to_string(), shelf: section.to_string(), title: id.to_uppercase(), author: author.to_string(), covers: String::new(), marks: WORKS.iter().find(|w| w.0 == *id).unwrap().6 }).collect()
    }
    fn works_in_full(&self) -> Vec<WorkFound> {
        WORKS.iter().map(|&(id, section, author, year, words, books, marks)| WorkFound {
            listed: WorkListed { id: id.into(), author: author.into(), title: id.to_uppercase(), year: Some(year), tradition: "Reformed".into(), words, covers: (!books.is_empty()).then(|| self.books_in_words(books)), books: books.to_vec(), sermons: None },
            section: section.into(),
            marks,
        }).collect()
    }
    fn bibles(&self) -> Vec<BibleListed> {
        vec![BibleListed { id: "kjv".into(), label: "KJV".into(), note: Some("1769".into()) }]
    }
    fn books_in_words(&self, books: &[u32]) -> String {
        let mut sorted = books.to_vec();
        sorted.sort();
        sorted.dedup();
        format!("books {sorted:?}")
    }
    fn page(&self, place: &str, piece: Option<u32>) -> Option<PageFound> {
        // "careless" is a passage of the owner's copy that the library marked free by mistake.
        let (work, marks) = match place.split('.').next()? { "wcf" => ("wcf", FREE), "bavinck" => ("bavinck", OWNERS), "bavinck-old" => ("bavinck-old", STAND_IN), "careless" => ("bavinck", FREE), _ => return None };
        let named = |id: &str| PlaceNamed { id: id.into(), heading: id.to_uppercase() };
        let whole = !place.contains('.');
        Some(PageFound {
            page: PassagePage {
                id: place.into(), heading: "Of God".into(), path: vec![named(work), named(place)], citation: place.to_uppercase(), source: "A source".into(), words: 120,
                markdown: format!("the words of {place}, from piece {piece:?}"),
                children: vec![Division { id: format!("{place}.1"), heading: "First".into(), words: 60 }],
                previous: (!whole).then(|| named("before")), next: (!whole).then(|| named("after")), whole_work: whole,
            },
            work: work.into(),
            marks,
        })
    }
    fn glossary(&self) -> Vec<GlossaryTerm> {
        let definition = |place: &str, number: u32, marks| Definition { place: place.into(), quote: format!("as {place} has it"), citation: place.to_uppercase(), author: "A".into(), title: "T".into(), number, work: place.split('.').next().unwrap().into(), marks };
        let related = |id: &str, known: bool| RelatedTerm { id: id.into(), term: known.then(|| id.to_uppercase()), shown: false };
        let term = |id: &str, short: u32, related: Vec<RelatedTerm>, definitions: Vec<Definition>| GlossaryTerm { id: id.into(), term: id.to_uppercase(), other_names: vec![format!("{id}ness")], group: "theology".into(), group_name: "Theology".into(), underlined: true, related, definitions, short };
        vec![
            // Its chosen short definition is from the owner's copy.
            term("aseity", 2, vec![related("organic", true), related("simplicity", true), related("gone", false)], vec![definition("wcf.2.1", 1, FREE), definition("bavinck.2.1", 2, OWNERS), definition("bavinck-old.2.1", 3, STAND_IN)]),
            term("organic", 1, vec![related("aseity", true)], vec![definition("bavinck.1.3", 1, OWNERS)]),
            term("simplicity", 1, vec![], vec![definition("wcf.2.1", 1, FREE)]),
        ]
    }
    fn glossary_groups(&self) -> Vec<(String, String)> {
        vec![("theology".into(), "Theology".into())]
    }
}

fn ann() -> Reader { Reader { id: 1, owner: false } }
fn owner() -> Reader { Reader { id: 9, owner: true } }

fn ask(reader: Reader, op: WorksOp) -> Result<BrowseAnswer, String> {
    let (_, out) = step(State::default(), In::Requests(WorksRequest { id: 7, now: 0, reader, op }), &Everything);
    assert_eq!(out.len(), 1);
    let Out::RequestsReply(r) = out.into_iter().next().unwrap();
    assert_eq!(r.id, 7);
    r.result.map(|a| match a { Answer::Browse(b) => b, other => panic!("{other:?}") })
}
fn listing(reader: Reader) -> LibraryListing {
    match ask(reader, WorksOp::Library) { Ok(BrowseAnswer::Library(l)) => l, other => panic!("{other:?}") }
}
/// Every work in a listing, gathered or not.
fn listed(l: &LibraryListing) -> Vec<String> {
    l.shelves.iter().flat_map(|s| s.works.iter().chain(s.groups.iter().flat_map(|g| g.works.iter()))).map(|w| w.id.clone()).collect()
}
fn passage(reader: Reader, place: &str) -> Result<PassagePage, String> {
    match ask(reader, WorksOp::Passage { place: place.into(), piece: None }) { Ok(BrowseAnswer::Passage(p)) => Ok(p), Ok(other) => panic!("{other:?}"), Err(why) => Err(why) }
}
fn terms(reader: Reader) -> Vec<GlossaryTerm> {
    match ask(reader, WorksOp::GlossaryTerms) { Ok(BrowseAnswer::Glossary { terms, .. }) => terms, other => panic!("{other:?}") }
}
fn term(reader: Reader, id: &str) -> Result<GlossaryTerm, String> {
    match ask(reader, WorksOp::GlossaryEntry { term: id.into() }) { Ok(BrowseAnswer::Term(t)) => Ok(t), Ok(other) => panic!("{other:?}"), Err(why) => Err(why) }
}
fn ids(terms: &[GlossaryTerm]) -> Vec<&str> { terms.iter().map(|t| t.id.as_str()).collect() }
fn from(t: &GlossaryTerm) -> Vec<&str> { t.definitions.iter().map(|d| d.place.as_str()).collect() }

#[test]
fn nothing_from_a_work_the_reader_may_not_see() {
    // The list: the owner's copy is not in Ann's.
    assert!(!listed(&listing(ann())).contains(&"bavinck".to_string()));
    // Its passages and its outline are refused in the very words used for something that does not exist.
    let missing = passage(ann(), "nothing.1").unwrap_err().replace("nothing.1", "X");
    assert_eq!(missing, "No such passage: X");
    assert_eq!(passage(ann(), "bavinck.2.1").unwrap_err().replace("bavinck.2.1", "X"), missing);
    assert_eq!(passage(ann(), "bavinck"), Err("No such passage: bavinck".into()));
    // Even a passage the library marked free by mistake is refused, because its work is not hers to see.
    assert!(passage(ann(), "careless.1").is_err());
    // The glossary: no definition from it, and no term that only it defines.
    let hers = terms(ann());
    assert_eq!(ids(&hers), ["aseity", "simplicity"]);
    assert_eq!(from(&hers[0]), ["wcf.2.1", "bavinck-old.2.1"]);
    assert!(!format!("{hers:?}").contains("as bavinck.2.1 has it"));
    assert_eq!(term(ann(), "organic"), Err("No glossary term 'organic'".into()));
    assert_eq!(term(ann(), "nothing"), Err("No glossary term 'nothing'".into()));
    // Nor is she sent to it from a term she can see.
    assert_eq!(hers[0].related.iter().map(|r| (r.id.as_str(), r.shown)).collect::<Vec<_>>(), [("organic", false), ("simplicity", true), ("gone", false)]);
    // What she may see is all still there.
    assert!(passage(ann(), "wcf.2.1").unwrap().markdown.contains("the words of wcf.2.1"));
}

#[test]
fn the_owner_has_the_work_and_others_its_stand_in() {
    let (his, hers) = (listed(&listing(owner())), listed(&listing(ann())));
    assert!(his.contains(&"bavinck".to_string()) && !his.contains(&"bavinck-old".to_string()));
    assert!(hers.contains(&"bavinck-old".to_string()) && !hers.contains(&"bavinck".to_string()));
    assert_eq!(his.len(), hers.len());
    assert!(passage(owner(), "bavinck.2.1").is_ok() && passage(owner(), "bavinck").unwrap().whole_work);
    assert!(passage(owner(), "bavinck-old.2.1").is_err());
    assert!(passage(ann(), "bavinck-old.2.1").is_ok());
    let his = terms(owner());
    assert_eq!(ids(&his), ["aseity", "organic", "simplicity"]);
    assert_eq!(from(&his[0]), ["wcf.2.1", "bavinck.2.1"]);
    assert!(his[0].related[0].shown);
}

#[test]
fn an_authors_many_works_are_one_entry() {
    let l = listing(ann());
    // The sections in the library's order, named as the library names them; one with nothing on it is left out.
    assert_eq!(l.shelves.iter().map(|s| (s.id.as_str(), s.name.as_str())).collect::<Vec<_>>(), [("confessions", "Confessions"), ("commentaries/whole", "Whole-Bible commentaries"), ("theology", "Theology"), ("other", "Other")]);
    // Works with no author are never gathered, however many.
    assert_eq!(l.shelves[0].works.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), ["creed", "wcf"]);
    assert!(l.shelves[0].groups.is_empty());
    // Calvin's three are one entry, and no longer listed singly; Henry's one stays.
    let commentaries = &l.shelves[1];
    assert_eq!(commentaries.works.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), ["henry"]);
    assert_eq!(commentaries.groups.len(), 1);
    let calvin = &commentaries.groups[0];
    assert_eq!((calvin.author.as_str(), calvin.words, calvin.covers.as_deref()), ("John Calvin", 1_500_000, Some("books [1, 2, 3, 19]")));
    assert_eq!(calvin.works.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), ["calvin_gen", "calvin_exod", "calvin_ps"]);
    assert_eq!((calvin.works[0].year, calvin.works[0].tradition.as_str(), calvin.works[0].words), (Some(1554), "Reformed", 500_000));
    // One work of an author is not gathered, and has no cover to speak of.
    assert!(l.shelves[2].groups.is_empty() && l.shelves[2].works[0].covers.is_none());
    assert_eq!(l.bibles, [BibleListed { id: "kjv".into(), label: "KJV".into(), note: Some("1769".into()) }]);
    // The shelves a reader can favour, each as it is put to them.
    assert_eq!(ask(ann(), WorksOp::Shelves), Ok(BrowseAnswer::Shelves(vec![ShelfName { id: "confessions".into(), name: "the confessions".into() }, ShelfName { id: "commentaries".into(), name: "the commentaries".into() }, ShelfName { id: "theology".into(), name: "the theologies".into() }])));
}

#[test]
fn a_passage_comes_with_what_is_around_it() {
    let p = passage(ann(), "wcf.2.1").unwrap();
    assert_eq!(p.path.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), ["wcf", "wcf.2.1"]);
    assert_eq!((p.previous.map(|n| n.id), p.next.map(|n| n.id), p.whole_work), (Some("before".into()), Some("after".into()), false));
    assert_eq!((p.citation.as_str(), p.words, p.children.len()), ("WCF.2.1", 120, 1));
    // Opened from a search, it is shown from the piece that was found.
    let opened = ask(ann(), WorksOp::Passage { place: "wcf.2.1".into(), piece: Some(40) });
    assert!(matches!(opened, Ok(BrowseAnswer::Passage(p)) if p.markdown.ends_with("from piece Some(40)")));
    // A whole work is its outline.
    let w = passage(ann(), "wcf").unwrap();
    assert!(w.whole_work && w.previous.is_none() && w.children[0].id == "wcf.1");
    assert_eq!(passage(ann(), "nowhere"), Err("No such passage: nowhere".into()));
}

#[test]
fn a_term_comes_with_its_definitions() {
    // The owner's short definition is the one chosen; Ann, who may not see that one, has the first she can.
    assert_eq!(term(owner(), "aseity").unwrap().short, 2);
    let hers = term(ann(), "aseity").unwrap();
    assert_eq!((hers.short, hers.term.as_str(), hers.other_names.len(), hers.underlined), (1, "ASEITY", 1, true));
    assert_eq!(hers.definitions.iter().map(|d| d.number).collect::<Vec<_>>(), [1, 3]);
    assert_eq!(ask(ann(), WorksOp::GlossaryTerms).map(|a| matches!(a, BrowseAnswer::Glossary { groups, .. } if groups == [("theology".to_string(), "Theology".to_string())])), Ok(true));
    assert_eq!(term(ann(), "it's"), Err("No glossary term \"it's\"".into()));
}
