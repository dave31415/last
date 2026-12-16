// Excerpts for readers: a passage cut to about forty words round the sentence that best matches
// a search, with the matched words marked by where they are, so that the page does the
// emphasis. Ported from the original's `st/excerpt.py`, rule for rule.
//
// The words of a query match the text loosely, roughly as the index's own stemmer does ("duty"
// finds "duties", "mortify" finds "mortifying"); "quoted phrases" match as phrases.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

/// How many words an excerpt has, unless asked otherwise.
pub const WORDS: usize = 40;

/// Words that carry no meaning in a search: left out of a search by words and never marked.
const STOPWORDS: &str = "a about above after again against all am an and any are as at be because been before being below \
between both but by can could did do does doing down during each few for from further had has \
have having he her here hers herself him himself his how i if in into is it its itself just me \
more most my myself no nor not now of off on once only or other our ours ourselves out over own \
same she should so some such than that the their theirs them themselves then there these they \
this those through to too under until up very was we were what when where which while who whom \
why will with would you your yours yourself yourselves thee thou thy thine ye hath doth unto upon \
shall may might must said say says does also let us";

// A word as the original's pattern has it: letters, numbers and the underscore, with
// apostrophes inside.
static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}_’']+").unwrap());
static SENTENCE_END: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"[.!?;:][”’"')\]]*\s"#).unwrap());
static QUOTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""([^"]*)""#).unwrap());
const CLOSING: &str = ".,;:!?”’\"')]—-";

pub fn is_word(c: char) -> bool {
    c == '_' || WORD_LETTER.is_match(c.encode_utf8(&mut [0; 4]))
}
static WORD_LETTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\p{L}\p{N}]$").unwrap());

fn straight(s: &str) -> String {
    s.chars().map(|c| match c { '’' | '‘' => '\'', '“' | '”' => '"', c => c }).collect()
}

/// What was typed into the search box, taken apart.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Query {
    /// The meaningful words outside quotation marks, in lower case.
    pub words: Vec<String>,
    /// Each quoted phrase, as its words.
    pub phrases: Vec<Vec<String>>,
}

impl Query {
    /// Quoted: a search for those words in that order.
    pub fn exact(&self) -> bool {
        !self.phrases.is_empty()
    }
}

/// The query with straight quotation marks, and one left open closed at the end.
pub fn balanced(q: &str) -> String {
    let mut q = straight(q);
    if q.matches('"').count() % 2 == 1 {
        q.push('"');
    }
    q
}

/// The query's quoted phrases and its other meaningful words.
pub fn parse(q: &str) -> Query {
    let q = balanced(q);
    let phrases: Vec<Vec<String>> = QUOTED.captures_iter(&q).map(|m| WORD.find_iter(&m[1]).map(|w| w.as_str().to_lowercase()).collect::<Vec<_>>()).filter(|p: &Vec<String>| !p.is_empty()).collect();
    let rest = QUOTED.replace_all(&q, " ");
    let stop: BTreeSet<&str> = STOPWORDS.split_whitespace().collect();
    let mut words: Vec<String> = Vec::new();
    for w in WORD.find_iter(&rest) {
        let w = w.as_str().to_lowercase().trim_matches('\'').to_string();
        if w.chars().count() > 1 && !stop.contains(w.as_str()) && !words.contains(&w) {
            words.push(w);
        }
    }
    Query { words, phrases }
}

/// The query for the index: every phrase, and every other word, must appear. Built from words
/// alone, so no punctuation typed into the box can be read as the index's own search words.
pub fn fts(query: &Query) -> String {
    query.phrases.iter().map(|p| format!("\"{}\"", p.join(" "))).chain(query.words.iter().map(|w| format!("\"{w}\""))).collect::<Vec<_>>().join(" AND ")
}

/// The meaningful words alone.
pub fn keywords(query: &Query) -> String {
    query.words.join(" ")
}

/// A rough stem, enough to match a query word to its forms in the text.
pub fn stem(w: &str) -> String {
    let lowered = straight(&w.to_lowercase());
    let mut w: Vec<char> = lowered.trim_matches('\'').chars().collect();
    if w.ends_with(&['\'', 's']) {
        w.truncate(w.len() - 2);
    }
    for suffix in ["ations", "ation", "ingly", "ings", "ing", "edly", "ed", "ies", "es", "s", "ly", "y", "e"] {
        let s: Vec<char> = suffix.chars().collect();
        if w.ends_with(&s) && w.len() - s.len() >= 3 {
            w.truncate(w.len() - s.len());
            break;
        }
    }
    w.into_iter().collect()
}

/// Whether a word of the text (its stem) is one of the query's: the same stem, or one the other
/// begins with when the shorter is long enough to mean something.
fn matches(word: &str, stems: &BTreeSet<String>) -> bool {
    let long = |s: &str| s.chars().count() >= 5;
    stems.contains(word) || stems.iter().any(|s| long(s) && long(word) && (word.starts_with(s.as_str()) || s.starts_with(word)))
}

/// Text as a reader would see it: without footnote marks, emphasis and heading marks, on one line.
pub fn clean(text: &str) -> String {
    static NOTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\^[^\]]*\]").unwrap());
    static HEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s{0,3}(?:#{1,6}|>)\s*").unwrap());
    let text = NOTE.replace_all(text, "");
    let text = HEAD.replace_all(&text, "");
    let chars: Vec<char> = text.chars().collect();
    let word_at = |i: Option<usize>| i.and_then(|i| chars.get(i)).is_some_and(|c| is_word(*c));
    // Stars set between two words without spaces ('be*conformed') become a space.
    let mut spaced: Vec<char> = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '*' {
            let end = (i..chars.len()).find(|&j| chars[j] != '*').unwrap_or(chars.len());
            if word_at(i.checked_sub(1)) && word_at(Some(end)) {
                spaced.push(' ');
            } else {
                spaced.extend(&chars[i..end]);
            }
            i = end;
        } else {
            spaced.push(chars[i]);
            i += 1;
        }
    }
    // Then the other stars go, and underscores that open or close a word.
    let chars = spaced;
    let word_at = |i: Option<usize>| i.and_then(|i| chars.get(i)).is_some_and(|c| is_word(*c));
    let mut out = String::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '*' => i += 1,
            '_' => {
                let end = (i..chars.len()).find(|&j| chars[j] != '_').unwrap_or(chars.len());
                if word_at(i.checked_sub(1)) && word_at(Some(end)) {
                    out.extend(&chars[i..end]);
                }
                i = end;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The words alone, in lower case: to compare passages whatever their punctuation.
pub fn plain(text: &str) -> String {
    WORD.find_iter(&clean(text).to_lowercase()).map(|w| w.as_str().to_string()).collect::<Vec<_>>().join(" ")
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Excerpt {
    pub text: String,
    /// Where each matched word or phrase is in the text: (start, length), in characters.
    pub marks: Vec<(u32, u32)>,
    /// A few words of the best sentence, to find it by on the page.
    pub anchor: String,
}

/// About `words` words of `text` round its best-matching sentence (the one with most of the
/// query's words; the first, when none matches), with the matches marked.
pub fn excerpt(text: &str, query: &Query, words: usize) -> Excerpt {
    let text = clean(text);
    let toks: Vec<(usize, usize)> = WORD.find_iter(&text).map(|m| (m.start(), m.end())).collect();
    if toks.is_empty() {
        return Excerpt { text, marks: Vec::new(), anchor: String::new() };
    }
    let tok = |i: usize| &text[toks[i].0..toks[i].1];
    let stems: Vec<String> = (0..toks.len()).map(|i| stem(tok(i))).collect();
    let want: BTreeSet<String> = query.words.iter().map(|w| stem(w)).collect();
    let hits: Vec<usize> = (0..toks.len()).filter(|&i| matches(&stems[i], &want)).collect();
    let spans = phrase_spans(&stems, &query.phrases);
    let sentences = sentences(&text, &toks);
    let score = |&(a, b): &(usize, usize)| -> usize {
        let found: BTreeSet<String> = hits.iter().filter(|&&i| a <= i && i < b).map(|&i| stems[i].chars().take(5).collect()).collect();
        2 * spans.iter().filter(|p| a <= p.0 && p.0 < b).count() + found.len()
    };
    // The first of the best.
    let mut best = sentences[0];
    for s in &sentences {
        if score(s) > score(&best) {
            best = *s;
        }
    }
    let (a, b) = best;
    let lo = start(&sentences, best, &spans, &hits, words);
    let hi = toks.len().min(lo + words);
    let (begin, mut end) = (toks[lo].0, toks[hi - 1].1);
    if hi < toks.len() || end < text.len() {
        let after = &text[end..];
        end += after.len() - after.trim_start_matches(|c| CLOSING.contains(c)).len(); // keep closing punctuation
    }
    let pre = if lo > 0 { "… " } else { "" };
    let post = if hi < toks.len() { " …" } else { "" };
    let mut marked: Vec<(usize, usize)> = hits.iter().filter(|&&i| lo <= i && i < hi).map(|&i| toks[i]).collect();
    marked.extend(spans.iter().filter(|(p, q)| *p >= lo && *q <= hi).map(|&(p, q)| (toks[p].0, toks[q - 1].1)));
    marked.sort();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (s, e) in marked {
        match merged.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => merged.push((s, e)),
        }
    }
    // Places are counted in characters, from the start of the excerpt as it is shown.
    let chars = |from: usize, to: usize| text[from..to].chars().count();
    let lead = pre.chars().count();
    let marks = merged.into_iter().map(|(s, e)| ((lead + chars(begin, s)) as u32, chars(s, e) as u32)).collect();
    // Numbers are not words a page can be found by.
    let lettered = |upto: usize| -> Vec<&str> { (a.max(lo)..upto).map(tok).filter(|t| t.chars().any(|c| is_word(c) && c != '_' && !DECIMAL.is_match(c.encode_utf8(&mut [0; 4])))).collect() };
    let of_sentence = lettered(b);
    let anchor = if of_sentence.len() >= 3 { of_sentence } else { lettered(hi) }.into_iter().take(8).collect::<Vec<_>>().join(" ");
    Excerpt { text: format!("{pre}{}{post}", &text[begin..end]), marks, anchor }
}
static DECIMAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\p{Nd}$").unwrap());

/// The text's sentences (and clauses ended by ; or :), as ranges of word positions.
fn sentences(text: &str, toks: &[(usize, usize)]) -> Vec<(usize, usize)> {
    // A sentence ends at its mark and any closing quotation marks, when a space follows.
    let mut ends: Vec<usize> = SENTENCE_END.find_iter(text).map(|m| m.end() - text[..m.end()].chars().next_back().map_or(1, char::len_utf8)).collect();
    ends.dedup();
    let mut ends = ends.into_iter().peekable();
    let mut out = Vec::new();
    let mut start = 0;
    for (i, t) in toks.iter().enumerate() {
        if ends.peek().is_some_and(|e| t.0 >= *e) {
            while ends.peek().is_some_and(|e| t.0 >= *e) {
                ends.next();
            }
            if i > start {
                out.push((start, i));
            }
            start = i;
        }
    }
    out.push((start, toks.len()));
    out
}

/// The word an excerpt of `words` words round the best sentence starts at.
fn start(sentences: &[(usize, usize)], best: (usize, usize), spans: &[(usize, usize)], hits: &[usize], words: usize) -> usize {
    let (a, b) = best;
    if b - a >= words {
        // A long sentence: round its first match.
        let first = spans.iter().map(|p| p.0).find(|p| a <= *p && *p < b).or_else(|| hits.iter().copied().find(|i| a <= *i && *i < b)).unwrap_or(a);
        return a.max(first.saturating_sub(words / 3));
    }
    // From its start, with the sentences before it that fit when it ends the text.
    let hi = sentences[sentences.len() - 1].1.min(a + words);
    let mut lo = a;
    for (s, _) in sentences.iter().filter(|s| s.1 <= a).rev() {
        if hi - s >= words {
            break;
        }
        lo = *s;
    }
    lo
}

/// Where each phrase occurs, as ranges of word positions (case and endings ignored).
fn phrase_spans(stems: &[String], phrases: &[Vec<String>]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for p in phrases {
        let want: Vec<String> = p.iter().map(|w| stem(w)).collect();
        let n = want.len();
        if n == 0 || n > stems.len() {
            continue;
        }
        out.extend((0..=stems.len() - n).filter(|&i| stems[i..i + n] == want[..]).map(|i| (i, i + n)));
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_query_is_taken_apart() {
        let q = parse("the \"effectual calling\" of God’s elect");
        assert_eq!(q.words, ["god's", "elect"]);
        assert_eq!(q.phrases, [vec!["effectual".to_string(), "calling".to_string()]]);
        assert!(q.exact());
        assert_eq!(fts(&q), "\"effectual calling\" AND \"god's\" AND \"elect\"");
        assert_eq!(keywords(&parse("What is the chief end of man?")), "chief end man");
        assert_eq!(parse("\"left open").phrases.len(), 1);
    }

    #[test]
    fn words_match_their_forms() {
        assert_eq!(stem("duties"), "dut");
        assert_eq!(stem("duty"), "dut");
        assert_eq!(stem("Mortifying"), "mortify");
        assert_eq!(stem("God's"), "god");
    }

    #[test]
    fn text_is_cleaned_as_a_reader_sees_it() {
        assert_eq!(clean("## Of God\n\nHe is *most* holy,[^1] be*conformed to _him_ and snake_case."), "Of God He is most holy, be conformed to him and snake_case.");
    }

    #[test]
    fn an_excerpt_is_cut_round_the_best_sentence() {
        let text = format!("{} Man's chief end is to glorify God, and to enjoy him for ever. {}", "Some other words stand here. ".repeat(12), "And more words follow after. ".repeat(12));
        let found = excerpt(&text, &parse("chief end of man"), WORDS);
        assert!(found.text.starts_with("… ") && found.text.ends_with(" …"), "{}", found.text);
        assert_eq!(found.anchor, "Man's chief end is to glorify God and");
        let marked: Vec<String> = found.marks.iter().map(|(s, n)| found.text.chars().skip(*s as usize).take(*n as usize).collect()).collect();
        assert_eq!(marked, ["Man's", "chief", "end"]);
    }
}
