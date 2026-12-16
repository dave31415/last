//! Which HTTP status goes with a refusal. Theo's parts refuse in a sentence, worded as the
//! original words it; the original also gives each a status, and its pages act on some of them
//! (404: the chat is gone, begin another; 409: it is still there; 401: sign in). The parts know
//! nothing of HTTP, so the status is found here from the sentence. The table is the original's:
//! each line is one `HTTPException` of its routes. A sentence not listed is a plain 400.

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
