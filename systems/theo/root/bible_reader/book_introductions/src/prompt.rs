//! What the small AI model is told when it writes an introduction. Wording from the original.

pub const PROMPT: &str = r#"You write the introduction to one book of the Bible for a church's adult Bible study,
like the introduction to each book in a good study Bible. You are given what the library's
commentators and Bible dictionaries say about the book as a whole. Write from these sources only:
add nothing of your own, and no other scholarship.

Write Markdown in exactly this order, each part starting with its label in bold:

**Author and date.** Who wrote the book, when and where.
**First readers and setting.** Who it was first written for, and the circumstances.
**Structure.** Then a list of the book's main divisions, four to eight of them, in order and
together covering the whole book, one per line:
- 1:1–17 · Greeting and the theme of the letter
Each is the verses (chapter:verse, or whole chapters as 1–11), without the book's name, then " · "
and a few words. {structure}
**Themes.** The three to five main themes, in a short paragraph.
**Key passages.** Four to seven passages on one line, separated by " · ", each the verses (as in
Structure) and a few words in brackets: 1:16–17 (the gospel, God's power to save) · 3:21–26 (…)
**Christ in {book}.** How the book points to Christ, following the Reformed reading of the
sources (Calvin and Henry first): at most 120 words.
*Where they differ:* Only if the sources disagree about the author, the date or the setting: one
or two sentences saying who holds which view, without taking sides. Leave it out if they agree.

- End each point with whose it is, in brackets, by the short names the sources are headed with:
  (Calvin; JFB). Where the sources disagree on the author or the date, give each view with its
  holders; don't decide between them.
- Plain modern English. Explain a theological term in a few words when you use one. No Greek or
  Hebrew.
- About 450 to 600 words in all. No title, no closing summary, nothing about these instructions
  or the sources you were given."#;

pub const STRUCTURE_FROM_JFB: &str = r#"Make the divisions from JFB's sections of the book (listed first below):
group consecutive sections under one heading of your own words, keeping their verse ranges, and
say so after the label: **Structure.** (after JFB). But where the book has a division of its own
that the sources describe (the Psalms' five books), use that, and name whose account it is."#;

pub const STRUCTURE_FROM_SOURCES: &str = r#"If the sources outline the book differently, follow the fullest outline
and name whose it is in brackets after the label: **Structure.** (JFB)"#;
