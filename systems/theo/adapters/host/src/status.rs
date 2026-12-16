//! Which HTTP status goes with a refusal. Theo's parts refuse in a sentence, worded as the
//! original words it; the original also gives each a status, and its pages act on some of them
//! (404: the chat is gone, begin another; 409: it is still there; 401: sign in). The parts know
//! nothing of HTTP, so the status is found here from the sentence. The table is the original's:
//! each line is one `HTTPException` of its routes. A sentence not listed is a plain 400.
//!
//! Only a refusal passed on from a part is looked up (`http::theo_refused`); one the door words
//! itself keeps the status it is given (`http::refused`), so a door sentence that happens to begin
//! like a line here is not renumbered. The tests below hold the two sides together: every line
//! must still begin a sentence some part says, and no door file may pass a part's refusal on as
//! a plain 400 without looking it up.

const TABLE: &[(&str, u16)] = &[
    // Not there (any more).
    ("No such chat session", 404),
    ("That conversation can't be continued", 404),
    ("This chat has no answer to continue.", 404),
    ("No such conversation", 404),
    ("No such feedback.", 404),
    ("No such public link.", 404),
    ("No introduction to ", 404),
    ("Couldn't find a passage for ", 404),
    // There, but not now.
    ("This answer can't be found in the conversation yet.", 409),
    ("This answer can't be found in the conversation.", 404),
    ("Still answering the last question", 409),
    ("This conversation is being answered on another device.", 409),
    ("Answers in a continued conversation can't be refreshed yet.", 409),
    ("This chat has changed on the server", 409),
    ("Theo is answering in this conversation right now.", 409),
    // Too many.
    ("You've used your ", 429),
    ("You've reached today's limit of ", 429),
    ("You've asked for ", 429),
    ("You've had ", 429),
    ("That's as many passages as can be looked up by description today.", 429),
    ("That's a lot of searches in a minute.", 429),
    ("Too many failed attempts.", 429),
    ("Too many people have signed up today.", 429),
    ("Theo is busy answering other questions.", 503),
    // Not for this reader.
    ("The summary of this chapter has been withdrawn.", 403),
    ("Only the owner can do that.", 403),
];

/// The status the original gives a refusal worded like this one.
pub fn of(why: &str) -> u16 {
    TABLE.iter().find(|(begins, _)| why.starts_with(begins)).map_or(400, |(_, status)| *status)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    /// Every `.rs` file under a folder, with its text.
    fn sources(dir: &Path, out: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                sources(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push((path.display().to_string(), std::fs::read_to_string(&path).unwrap()));
            }
        }
    }

    #[test]
    fn every_line_begins_a_sentence_a_part_says() {
        // A part that rewords a refusal would otherwise lose its status without anyone seeing.
        let mut parts = Vec::new();
        sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../root"), &mut parts);
        let said = |begins: &str| parts.iter().any(|(_, text)| text.contains(&format!("\"{begins}")) || text.contains(&format!("\"{}", begins.replace('\'', "\\'"))));
        // The original's sentences no part says yet, each for a known reason (see ADDRESSES.md).
        let not_yet = [
            "This chat has no answer to continue.", // events of a chat with nothing asked: the new one says there is no such chat
            "Too many people have signed up today.", // no daily limit on sign-ups yet
        ];
        let missing: Vec<&str> = super::TABLE.iter().map(|(begins, _)| *begins).filter(|b| !said(b) && !not_yet.contains(b)).collect();
        assert!(missing.is_empty(), "no part says a sentence beginning: {missing:?}");
        let now_said: Vec<&&str> = not_yet.iter().filter(|b| said(b)).collect();
        assert!(now_said.is_empty(), "now said by a part; take it off the list: {now_said:?}");
    }

    #[test]
    fn no_door_file_passes_a_part_s_refusal_on_unlooked() {
        // `refused(400, why)` with a sentence from Theo would skip the table; `theo_refused` is for that.
        let mut door = Vec::new();
        sources(Path::new(env!("CARGO_MANIFEST_DIR")).join("src").as_path(), &mut door);
        for (file, text) in door {
            for (n, line) in text.lines().enumerate() {
                let plain = line.split("refused(400, ").nth(1).filter(|_| !line.trim_start().starts_with("//")).map(|rest| rest.trim_start());
                let passed_on = plain.is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_lowercase()) && !rest.starts_with("format!"));
                assert!(!passed_on, "{file}:{}: a refusal from Theo passed on as a plain 400; use theo_refused: {line}", n + 1);
            }
        }
    }

    #[test]
    fn a_refusal_has_the_originals_status() {
        assert_eq!(super::of("No such chat session (it may have expired). Start a new chat."), 404);
        assert_eq!(super::of("Still answering the last question"), 409);
        assert_eq!(super::of("This answer can't be found in the conversation yet. Try again in a moment."), 409);
        assert_eq!(super::of("This answer can't be found in the conversation."), 404);
        assert_eq!(super::of("You've reached today's limit of 20 questions. It resets 24 hours after your earlier questions."), 429);
        assert_eq!(super::of("Theo is busy answering other questions. Please try again in a minute."), 503);
        assert_eq!(super::of("Empty message"), 400);
    }
}
