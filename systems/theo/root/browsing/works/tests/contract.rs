use c_browsing__works::{step, In, Out, State};
use shared::*;

const T: u64 = 1_800_000_000;

fn line(place: &str, title: &str, detail: &str) -> LibraryLine {
    LibraryLine { place: place.into(), title: title.into(), detail: detail.into() }
}
fn work(place: &str, shelf: &str, title: &str, author: &str, covers: &str, in_copyright: bool) -> Work {
    Work { place: place.into(), shelf: shelf.into(), title: title.into(), author: author.into(), covers: covers.into(), in_copyright }
}

/// Stands in for the library. Grudem is in copyright and the owner's own copy: the real library
/// hides it from others. `leaky` is a library that fails to, so that the part's own rule shows.
struct Shelf { leaky: bool }
impl Shelf {
    fn sees_grudem(&self, sight: Sight) -> bool { sight.owner || self.leaky }
}
impl Library for Shelf {
    fn shelves(&self) -> Vec<LibraryLine> {
        vec![line("confessions", "Confessions", ""), line("systematics", "Systematic theology", ""), line("sermons", "Sermons", "")]
    }
    fn works(&self, sight: Sight) -> Vec<Work> {
        let mut all = vec![
            work("calvin_romans", "commentaries", "Commentary on Romans", "John Calvin", "Romans", false),
            work("hodge", "systematics", "Systematic Theology", "Charles Hodge", "", false),
            work("wcf", "confessions", "Westminster Confession", "", "", false),
        ];
        if self.sees_grudem(sight) {
            all.push(work("grudem", "systematics", "Systematic Theology", "Wayne Grudem", "", true));
        }
        all
    }
    fn outline(&self, work: &str, sight: Sight) -> Vec<LibraryLine> {
        match work {
            "hodge" => vec![line("hodge.vol1", "Volume I", "210,000w"), line("hodge.vol3", "Volume III", "340,000w")],
            "grudem" if self.sees_grudem(sight) => vec![line("grudem.ch36", "Justification", "9,000w")],
            _ => vec![],
        }
    }
    fn passage(&self, place: &str, part: Option<u32>, sight: Sight) -> Option<PassageText> {
        let p = |title: &str, citation: &str, text: String, in_copyright, parts, part| PassageText {
            place: place.into(), title: title.into(), citation: citation.into(), text, in_copyright, parts, part,
        };
        match place {
            "wcf.11.1" => Some(p("Of Justification", "WCF 11.1", "Those whom God effectually calleth".into(), false, 1, 1)),
            "grudem.ch36" if self.sees_grudem(sight) => {
                // The leaky library also forgets to mark the passage; the work still says it.
                Some(p("Justification", "Grudem, ST ch. 36", "Justification is an instantaneous legal act".into(), !self.leaky, 1, 1))
            }
            "hodge.vol3.part3.ch17" => {
                let n = part.unwrap_or(1);
                Some(p("Justification", "Hodge, ST III ch. XVII", format!("words of part {n}"), false, 5, n))
            }
            _ => None,
        }
    }
    fn glossary_terms(&self, sight: Sight) -> Vec<LibraryLine> {
        let mut terms = vec![line("justification", "Justification", "An act of God's free grace")];
        if sight.owner {
            terms.push(line("adoption", "Adoption", "Membership in God's family"));
        }
        terms
    }
    fn glossary_entry(&self, term: &str, sight: Sight) -> Vec<LibraryLine> {
        let mut found = vec![];
        if term == "justification" {
            found.push(line("wcf.11.1", "WCF 11.1", "Those whom God effectually calleth, he also freely justifieth"));
        }
        if (term == "justification" || term == "adoption") && self.sees_grudem(sight) {
            found.push(line("grudem.glossary", "Grudem, ST glossary", "An instantaneous legal act of God"));
        }
        found
    }
}

fn ann() -> Reader { Reader { id: 2, owner: false } }
fn owner() -> Reader { Reader { id: 1, owner: true } }

fn ask_of(library: &Shelf, reader: Reader, op: WorksOp) -> Result<BrowseAnswer, String> {
    let (_, out) = step(State::default(), In::Requests(WorksRequest { id: 7, now: T, reader, op }), library);
    assert_eq!(out.len(), 1, "one reply to one request");
    let Out::RequestsReply(reply) = &out[0];
    assert_eq!(reply.id, 7);
    reply.result.clone().map(|a| match a {
        Answer::Browse(b) => b,
        other => panic!("not a browsing answer: {other:?}"),
    })
}
fn ask(reader: Reader, op: WorksOp) -> Result<BrowseAnswer, String> { ask_of(&Shelf { leaky: false }, reader, op) }
fn text(a: Result<BrowseAnswer, String>) -> String {
    match a { Ok(BrowseAnswer::Text(t)) => t, other => panic!("expected text, got {other:?}") }
}
fn places(a: Result<BrowseAnswer, String>) -> Vec<String> {
    match a { Ok(BrowseAnswer::Lines(l)) => l.into_iter().map(|l| l.place).collect(), other => panic!("expected lines, got {other:?}") }
}
fn passage(place: &str, part: Option<u32>) -> WorksOp { WorksOp::Passage { place: place.into(), part } }
fn entry(term: &str) -> WorksOp { WorksOp::GlossaryEntry { term: term.into() } }

#[test]
fn copyright_text_is_for_the_owner_only() {
    // The owner reads it.
    assert!(text(ask(owner(), passage("grudem.ch36", None))).contains("instantaneous legal act"));
    // Anyone else is refused, in the words used for a passage that is not there.
    assert_eq!(ask(ann(), passage("grudem.ch36", None)), Err("No such passage: grudem.ch36".to_string()));

    // Even a library that hands the text over to everyone, and does not mark the passage,
    // does not get it past this part: the passage refused, the definition dropped.
    let leaky = Shelf { leaky: true };
    assert_eq!(ask_of(&leaky, ann(), passage("grudem.ch36", None)), Err("No such passage: grudem.ch36".to_string()));
    assert_eq!(places(ask_of(&leaky, ann(), entry("justification"))), ["wcf.11.1"]);
    assert_eq!(ask_of(&leaky, ann(), entry("adoption")), Err("No glossary term 'adoption'".to_string()));
    assert!(text(ask_of(&leaky, owner(), passage("grudem.ch36", None))).contains("instantaneous legal act"));

    // Text out of copyright is for everyone.
    let shown = text(ask(ann(), passage("wcf.11.1", None)));
    assert!(shown.contains("Of Justification") && shown.contains("WCF 11.1") && shown.contains("effectually calleth"));
}

#[test]
fn hidden_works_are_left_out() {
    // The shelves, for a reader: Grudem is not on them; for the owner he is.
    let for_ann = places(ask(ann(), WorksOp::Library));
    assert_eq!(for_ann, ["confessions", "wcf", "systematics", "hodge", "commentaries", "calvin_romans"]);
    let for_owner = places(ask(owner(), WorksOp::Library));
    assert_eq!(for_owner, ["confessions", "wcf", "systematics", "hodge", "grudem", "commentaries", "calvin_romans"]);

    // Its outline and its passages are not there for the reader.
    assert_eq!(ask(ann(), WorksOp::Outline { work: "grudem".into() }), Err("No such passage: grudem".to_string()));
    assert_eq!(ask(ann(), passage("grudem", None)), Err("No such passage: grudem".to_string()));
    assert_eq!(places(ask(owner(), WorksOp::Outline { work: "grudem".into() })), ["grudem.ch36"]);

    // No definition is shown from it; a term defined nowhere else is not a term for this reader.
    assert_eq!(places(ask(ann(), entry("justification"))), ["wcf.11.1"]);
    assert_eq!(places(ask(owner(), entry("justification"))), ["wcf.11.1", "grudem.glossary"]);
    assert_eq!(ask(ann(), entry("adoption")), Err("No glossary term 'adoption'".to_string()));
    assert_eq!(places(ask(ann(), WorksOp::GlossaryTerms)), ["justification"]);
    assert_eq!(places(ask(owner(), WorksOp::GlossaryTerms)), ["justification", "adoption"]);
}

#[test]
fn long_passages_open_at_the_place() {
    let found = text(ask(ann(), passage("hodge.vol3.part3.ch17", Some(3))));
    assert!(found.contains("words of part 3"), "{found}");
    assert!(found.contains("Part 3 of 5"), "{found}");
    // Without a place from a search it opens where the library begins it.
    let plain = text(ask(ann(), passage("hodge.vol3.part3.ch17", None)));
    assert!(plain.contains("words of part 1") && plain.contains("Part 1 of 5"), "{plain}");
    // A passage shown whole says nothing of parts.
    assert!(!text(ask(ann(), passage("wcf.11.1", None))).contains("Part"));
}

#[test]
fn the_shelves_and_what_is_on_them() {
    assert_eq!(places(ask(ann(), WorksOp::Shelves)), ["confessions", "systematics", "sermons"]);
    let Ok(BrowseAnswer::Lines(lines)) = ask(ann(), WorksOp::Library) else { panic!() };
    // A shelf, then its works; the empty shelf (sermons) is left out; an unlisted shelf comes last.
    assert_eq!((lines[0].title.as_str(), lines[0].detail.as_str()), ("Confessions", "1 work"));
    assert_eq!((lines[1].title.as_str(), lines[1].detail.as_str()), ("Westminster Confession", ""));
    assert_eq!(lines[3].detail, "Charles Hodge");
    assert_eq!((lines[4].place.as_str(), lines[4].title.as_str()), ("commentaries", "commentaries"));
    assert_eq!(lines[5].detail, "John Calvin — Romans");
}

#[test]
fn a_whole_work_is_its_outline() {
    assert_eq!(places(ask(ann(), passage("hodge", None))), ["hodge.vol1", "hodge.vol3"]);
    assert_eq!(places(ask(ann(), WorksOp::Outline { work: "hodge".into() })), ["hodge.vol1", "hodge.vol3"]);
    // A work with no outline is still a work; a place that is nothing is refused.
    assert_eq!(places(ask(ann(), WorksOp::Outline { work: "wcf".into() })), Vec::<String>::new());
    assert_eq!(ask(ann(), passage("nowhere.1", None)), Err("No such passage: nowhere.1".to_string()));
}
