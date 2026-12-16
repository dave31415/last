use c_conversations__saved__export::{step, In, Out, State};
use shared::*;

const ANSWER: &str = "Justification is a judicial act of God, as [Hodge argues](#node:hodge.s2) at length. Paul says so in\n[Rom. 8:30](#bible:Rom.%208:30); read it in the [Bible reader](read:Rom.8). See also\n[the Westminster Standards](https://www.pcaac.org/resources/wcf/).\n\n### The ground of it\n\nChrist's righteousness alone, imputed.\n\n```map\ntitle: Paul's second journey\nroute: antioch-1, derbe\n```\n\n**Sources**\n- Charles Hodge, *Systematic Theology* (p. 118)\n- Matthew Henry on Romans 8:26–28\n\n**Beyond your library** (from memory): Luther called it the article on which the church stands.\n";
const SECOND: &str = "Once for all (WCF 11.5).\n\n**Sources**\n- Matthew Henry on Romans 8:26–28\n";
const DEEPER: &str = "The thorough version, read more widely.\n\n**Sources**\n- Calvin on Romans 8:28–30\n- Matthew Henry on Romans 8:26–28\n";
const DEC_2: u64 = 1_796_241_600; // 2 December 2026, 20:00 UTC
const DEC_10: u64 = 1_796_860_800 + 3_600;

fn passage(place: &str, citation: &str) -> PassageRead {
    PassageRead { place: place.into(), citation: citation.into() }
}

fn turn(question: &str, asked_at: u64, answer: &str, extended: Option<&str>, read: Vec<PassageRead>) -> Turn {
    let settings = Settings(vec![("About you".into(), "A pastor".into()), ("Church background".into(), "Presbyterian".into()), ("Answers centre on".into(), "Reformed theology".into()), ("Bible".into(), "King James Version".into())]);
    Turn { question: question.into(), asked_at, answer: answer.into(), extended: extended.map(Into::into), short: None, lookups: vec![], read, settings, timing: None, cost_micros: None, outcome: Outcome::Finished, reused: None, short_unknown: vec![] }
}

fn conversation() -> Conversation {
    let hodge = passage("hodge.s2", "Hodge, ST III, p. 118");
    let henry = passage("henry.v26", "Henry on Rom. 8:26–28");
    let calvin = passage("calvin.v28", "Calvin on Rom. 8:28");
    Conversation {
        id: "c1".into(),
        title: "Justification".into(),
        started: DEC_2,
        turns: vec![
            turn("What is justification?", DEC_2, ANSWER, None, vec![hodge.clone(), henry.clone()]),
            turn("And is it ever finished?", DEC_2 + DAY, SECOND, Some(DEEPER), vec![henry, hodge, calvin]),
        ],
    }
}

/// Question `turn` (from 0), or the whole conversation (named by its last answer).
fn request(id: u64, turn: Option<u32>, extended: bool, form: DocumentForm) -> ExportRequest {
    let question = turn.map(|n| conversation().turns.get(n as usize).map_or("A question never asked".to_string(), |t| t.question.clone()));
    ExportRequest { id, now: DEC_10, reader: Reader { id: 4242, owner: false }, conversation: "c1".into(), question, whole: turn.is_none(), extended, form, site: String::new() }
}

/// Sends the request, answers for the record, and gives back the reply.
fn export_with(req: ExportRequest, record: Result<Vec<Conversation>, String>) -> Reply {
    let (state, out) = step(State::default(), In::Requests(req));
    let [Out::Turns(ask)] = &out[..] else { panic!("expected one question to the record, got {out:?}") };
    let (state, out) = step(state, In::TurnsReply(TurnsReply { id: ask.id, result: record }));
    assert_eq!(state.waiting(), 0);
    let [Out::RequestsReply(reply)] = &out[..] else { panic!("expected one reply, got {out:?}") };
    reply.clone()
}

fn document(turn: Option<u32>, extended: bool, form: DocumentForm) -> (String, String) {
    match export_with(request(7, turn, extended, form), Ok(vec![conversation()])).result {
        Ok(Answer::Saved(SavedAnswer::Document { filename, text })) => (filename, text),
        other => panic!("expected a document, got {other:?}"),
    }
}

#[test]
fn export_is_anonymous() {
    for turn in [None, Some(0)] {
        for form in [DocumentForm::Markdown, DocumentForm::Print] {
            let (filename, text) = document(turn, true, form);
            for personal in ["A pastor", "Presbyterian", "About you", "Church background", "4242"] {
                assert!(!text.contains(personal) && !filename.contains(personal), "{personal} in {filename}:\n{text}");
            }
            // Only the fixed choices the answers were shaped by are named.
            assert!(text.contains("Answers centre on: Reformed theology. Bible: King James Version.*"));
        }
    }
}

#[test]
fn documents_come_only_from_the_record() {
    // Nothing is said until the record has answered, and the record is asked as the requesting reader.
    let (state, out) = step(State::default(), In::Requests(request(7, None, false, DocumentForm::Markdown)));
    let [Out::Turns(ask)] = &out[..] else { panic!("expected only a question to the record, got {out:?}") };
    assert_eq!(ask.reader, Reader { id: 4242, owner: false });
    assert_eq!(ask.wanted, TurnsWanted::One { conversation: "c1".into(), up_to: None });
    assert_eq!(state.waiting(), 1);
    // A reply nobody is waiting for makes nothing.
    let (state, out) = step(state, In::TurnsReply(TurnsReply { id: ask.id + 99, result: Ok(vec![conversation()]) }));
    assert!(out.is_empty() && state.waiting() == 1);
    // If the record refuses, its sentence is the reply and there is no document (its "no such
    // conversation" in the original export's words, with a full stop).
    let refused = export_with(request(8, None, false, DocumentForm::Markdown), Err("No such conversation".into()));
    assert_eq!(refused, Reply { id: 8, result: Err("No such conversation.".into()) });
    assert_eq!(export_with(request(8, None, false, DocumentForm::Markdown), Err("Not yours".into())).result, Err("Not yours".into()));
    // A conversation other than the one asked for is not laid out.
    let other = Conversation { id: "c2".into(), ..conversation() };
    assert_eq!(export_with(request(9, None, false, DocumentForm::Markdown), Ok(vec![other])).result, Err("No such conversation.".into()));
    assert!(export_with(request(9, Some(5), false, DocumentForm::Markdown), Ok(vec![conversation()])).result.is_err());
    // Apart from the fixed frame, every line of the document is in what the record gave.
    let (_, text) = document(None, false, DocumentForm::Print);
    let c = conversation();
    let given: String = c.turns.iter().flat_map(|t| [t.question.clone(), t.answer.clone()].into_iter().chain(t.read.iter().map(|p| p.citation.clone()))).collect::<Vec<_>>().join("\n") + &c.title;
    for line in text.lines() {
        let words = line.trim_start_matches(|ch: char| ch.is_ascii_digit() || "#.- ".contains(ch));
        let frame = words.is_empty() || words.starts_with("*From Theo ") || words.starts_with("Written by Theo") || ["Sources", "Other passages read"].contains(&words);
        let from_record = given.contains(words) || words.contains("Hodge argues [Hodge, ST III, p. 118]") || words.starts_with("Rom. 8:30; read it in the Bible reader.");
        assert!(frame || from_record, "not from the record: {line}");
    }
}

#[test]
fn sources_are_listed_once() {
    let (filename, text) = document(None, true, DocumentForm::Markdown);
    assert_eq!(filename, "Theo - Justification - 2026-12-10.md");
    for once in ["Matthew Henry on Romans 8:26–28", "Charles Hodge, *Systematic Theology* (p. 118)", "Calvin on Romans 8:28–30", "Henry on Rom. 8:26–28", "Calvin on Rom. 8:28", "\n1. Hodge, ST III, p. 118\n"] {
        assert_eq!(text.matches(once).count() - text.matches(&format!("Matthew {once}")).count() * usize::from(once.starts_with("Henry")), 1, "{once}\n{text}");
    }
    let end = "## Sources\n\n1. Charles Hodge, *Systematic Theology* (p. 118)\n2. Matthew Henry on Romans 8:26–28\n3. Calvin on Romans 8:28–30\n\n## Other passages read\n\n1. Hodge, ST III, p. 118\n2. Henry on Rom. 8:26–28\n3. Calvin on Rom. 8:28\n\n---\n";
    assert!(text.contains(end), "{text}");
    assert_eq!(text.matches("**Sources**").count(), 0);
    // The version shown is the go-deeper one where there is one.
    assert!(text.contains("The thorough version") && !text.contains("Once for all"));
    assert!(document(None, false, DocumentForm::Markdown).1.contains("Once for all"));
}

#[test]
fn one_answer_is_laid_out_as_the_original_did() {
    let (filename, text) = document(Some(0), false, DocumentForm::Markdown);
    assert_eq!(filename, "Theo - What is justification - 2026-12-10.md");
    let expected = "# What is justification?\n\n*From Theo 2 December 2026. Answers centre on: Reformed theology. Bible: King James Version.*\n\nJustification is a judicial act of God, as Hodge argues [Hodge, ST III, p. 118] at length. Paul says so in\nRom. 8:30; read it in the Bible reader. See also\n[the Westminster Standards](https://www.pcaac.org/resources/wcf/).\n\n### The ground of it\n\nChrist's righteousness alone, imputed.\n\n*Map: Paul's second journey. Shown as a map in Theo.*\n\n**Beyond your library** (from memory): Luther called it the article on which the church stands.\n\n## Sources\n\n- Charles Hodge, *Systematic Theology* (p. 118)\n- Matthew Henry on Romans 8:26–28\n\n## Other passages read\n\n- Hodge, ST III, p. 118\n- Henry on Rom. 8:26–28\n\n---\n\nWritten by Theo, an AI study tool, from its library: check the sources before relying on it. Quotations of Scripture are from the King James Version unless marked otherwise. Maps: OpenBible.info (CC BY 4.0).\n";
    assert_eq!(text, expected);
}

#[test]
fn the_print_form_keeps_the_pictures() {
    let (filename, text) = document(Some(0), false, DocumentForm::Print);
    assert_eq!(filename, "Theo - What is justification - 2026-12-10", "the print page's name has no ending, as the original's");
    assert!(text.contains("```map\ntitle: Paul's second journey") && !text.contains("Shown as a map"));
}

#[test]
fn headings_and_file_names_are_cleaned() {
    let mut c = conversation();
    c.title = "What is \"faith\"? <A/B>: a\\b|c*".into();
    c.turns[0].answer = "# Top\n\n```\n# not a heading\n```\n\n## Under\n".into();
    c.turns[0].question = "first line\nsecond line".into();
    c.turns.truncate(1);
    let Ok(Answer::Saved(SavedAnswer::Document { filename, text })) = export_with(request(1, None, false, DocumentForm::Markdown), Ok(vec![c.clone()])).result else { panic!() };
    assert_eq!(filename, "Theo - What is faith AB abc - 2026-12-10.md");
    assert!(text.contains("## First line second line\n\n> first line\n> second line\n\n### Top\n\n```\n# not a heading\n```\n\n#### Under\n"), "{text}");
    c.title = "word ".repeat(30);
    let Ok(Answer::Saved(SavedAnswer::Document { filename, .. })) = export_with(request(1, None, false, DocumentForm::Markdown), Ok(vec![c.clone()])).result else { panic!() };
    assert!(filename.len() <= "Theo -  - 2026-12-10.md".len() + 60 && filename.contains("word word"));
    c.title = "...".into();
    c.turns[0].question = "...".into();
    let mut req = request(1, Some(0), false, DocumentForm::Markdown);
    req.question = Some("...".into());
    let Ok(Answer::Saved(SavedAnswer::Document { filename, .. })) = export_with(req, Ok(vec![c])).result else { panic!() };
    assert_eq!(filename, "Theo - Conversation - 2026-12-10.md");
}

#[test]
fn the_answer_is_found_by_its_question_as_the_original_finds_it() {
    let mut c = conversation();
    // Asked twice: the latest asking is the one.
    c.turns.push(turn("What is justification?", DEC_2 + 2 * DAY, "Asked again: a verdict.", Some("Deeper again."), vec![]));
    let ask = |question: Option<&str>, whole: bool, extended: bool| {
        let req = ExportRequest { question: question.map(Into::into), whole, extended, ..request(3, None, false, DocumentForm::Markdown) };
        export_with(req, Ok(vec![c.clone()])).result
    };
    let text = |r: Result<Answer, String>| match r { Ok(Answer::Saved(SavedAnswer::Document { text, .. })) => text, other => panic!("{other:?}") };
    assert!(text(ask(Some(" What is justification? "), false, false)).contains("Asked again: a verdict."));
    // No question named: the last answer.
    assert!(text(ask(None, false, false)).contains("Asked again: a verdict."));
    // A question not in the conversation: refused, even for the whole of it.
    assert_eq!(ask(Some("Never asked?"), true, false), Err("This answer can't be found in the conversation.".into()));
    // The whole conversation, extended: only the answer asked for (each asking of its question) is the deeper version.
    let whole = text(ask(Some("And is it ever finished?"), true, true));
    assert!(whole.contains("The thorough version, read more widely.") && whole.contains("Asked again: a verdict.") && !whole.contains("Deeper again."), "{whole}");
}

#[test]
fn the_byline_names_the_site_as_the_original_does() {
    let byline = |site: &str| {
        let req = ExportRequest { site: site.into(), ..request(3, Some(0), false, DocumentForm::Markdown) };
        let text = match export_with(req, Ok(vec![conversation()])).result { Ok(Answer::Saved(SavedAnswer::Document { text, .. })) => text, other => panic!("{other:?}") };
        text.lines().find(|l| l.starts_with("*From Theo")).unwrap().to_string()
    };
    let plain = byline("");
    assert!(plain.starts_with("*From Theo ") && !plain.contains('('), "{plain}");
    let with = |host: &str| plain.replacen("*From Theo ", &format!("*From Theo ({host}), "), 1);
    assert_eq!(byline("https://theo.example/"), with("theo.example"));
    assert_eq!(byline("http://localhost:8088"), with("localhost:8088"));
}
