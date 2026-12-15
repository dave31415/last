//! The door's addresses for public links: what a link would hold, making one, a reader's own,
//! taking one down, the front page's examples, and the public page itself with its pictures.
//!
//! What a public page says is decided inside Theo (the part `public_links/showing`): every word
//! on it comes from there. Here it is only laid out: Markdown becomes HTML, and the pieces are
//! put into the page's frame. Nothing is added to the page's words here, and nothing left out.
//! The model's own HTML is shown as text, never run: that one rule of safety is the layout's.
//!
//! Not here yet: what a picture on a public page looks up (`/api/public/{key}/places`, `place`,
//! `person`, `events`, `event`). Theo answers the first, third and fourth (`LinkOp::Look`).

use crate::core::{Theo, random};
use crate::door::moment;
use crate::http::{Asked, Out, ok, refused};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};
use serde_json::{Value, json};
use shared::*;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use system::RootIn;

/// The built front end, if the host was started with one. Its pictures script draws the maps,
/// family trees and timelines of a public page.
pub static WEB: OnceLock<Option<PathBuf>> = OnceLock::new();

const NOT_YET: &str = "This answer can't be found in the conversation yet. Try again in a moment.";
const HEADERS: [(&str, &str); 2] = [("X-Robots-Tag", "noindex"), ("Cache-Control", "public, max-age=300")];

fn wrong() -> Out {
    refused(500, "Theo gave the wrong kind of reply.")
}
fn link(theo: &Arc<Theo>, reader: Option<Reader>, op: LinkOp) -> Result<Answer, String> {
    theo.other(|id, now| RootIn::LinkRequests(LinkRequest { id, now, reader, op }))
}

/// Where this Theo is on the web: the address the owner set, or else the one the browser used.
fn site(theo: &Arc<Theo>, asked: &Asked) -> String {
    let set = match theo.people(|id, now| RootIn::SettingsRequests(SiteRequest { id, now, op: SiteOp::SiteUrl })) { Ok(PeopleAnswer::Text(url)) => url, _ => String::new() };
    let set = set.trim_end_matches('/');
    if !set.is_empty() { set.to_string() } else if asked.host.is_empty() { String::new() } else { format!("http://{}", asked.host) }
}

/// `2026-12-15T14:03:09+00:00`, as the original writes a time.
fn stamp(seconds: u64) -> String {
    format!("{}+00:00", moment(seconds))
}

fn featured_json(lines: &[LinkLine]) -> Value {
    json!({ "pages": lines.iter().map(|l| json!({ "key": l.key, "question": l.title, "questions": l.questions })).collect::<Vec<_>>() })
}

/// A reader's own links, as the pages list them. The name and number are the reader's own, who
/// is the one asking.
fn mine_json(lines: &[LinkLine], account: &Account, site: &str) -> Value {
    json!({ "pages": lines.iter().map(|l| json!({
        "key": l.key, "question": l.title, "created": stamp(l.made), "views": l.views, "user_id": account.id, "conversation": l.conversation,
        "featured": l.example, "deleted": l.deleted.map(stamp), "name": account.name, "questions": l.questions, "last": l.last,
        "url": format!("{site}/pub/{}", l.key),
    })).collect::<Vec<_>>() })
}

/// The front page's addresses, for anyone: the examples the owner chose, and the library as
/// someone who is not the owner sees it.
pub fn front(theo: &Arc<Theo>, path: &[&str]) -> Result<Out, Out> {
    match path {
        ["public", "featured"] => match link(theo, None, LinkOp::Examples).map_err(|why| refused(400, why))? {
            Answer::Link(LinkAnswer::Links(lines)) => Ok(ok(featured_json(&lines))),
            _ => Err(wrong()),
        },
        // A visitor is no reader. They are shown what a reader who is not the owner is shown;
        // the part that lists the library does the withholding.
        _ => crate::door_library::library(theo, &Reader { id: 0, owner: false }),
    }
}

/// The addresses under `/api/public` for a reader who is signed in.
pub fn answer(theo: &Arc<Theo>, asked: &Asked, path: &[&str], account: &Account, reader: Reader, get: bool, post: bool, delete: bool) -> Result<Out, Out> {
    // Theo's own sentence says why; the pages tell "not yet" (try again) from "not there".
    let refuse = |why: String| if why == NOT_YET { refused(409, why) } else { refused(404, why) };
    match path {
        ["preview"] if get => {
            let (conversation, question) = (asked.param("conversation").unwrap_or_default(), asked.param("question").unwrap_or_default());
            match link(theo, Some(reader), LinkOp::Preview { conversation, question }).map_err(refuse)? {
                Answer::Link(LinkAnswer::Preview(questions)) => Ok(ok(json!({ "questions": questions }))),
                _ => Err(wrong()),
            }
        }
        [] if post => {
            let (conversation, question) = (asked.text("conversation"), asked.text("question"));
            if !asked.body["conversation"].is_string() || !asked.body["question"].is_string() || conversation.chars().count() > 100 || question.chars().count() > 5000 {
                return Err(refused(422, "A link needs a conversation and one of its questions."));
            }
            let (earlier, extended) = (asked.body["earlier"].as_bool().unwrap_or(true), asked.body["extended"].as_bool().unwrap_or(false));
            // Enough random bytes for several keys, should the first be in use.
            match link(theo, Some(reader), LinkOp::Make { conversation, question, earlier, extended, random: random(64) }).map_err(refuse)? {
                Answer::Link(LinkAnswer::Made(key)) => Ok(ok(json!({ "key": key, "path": format!("/pub/{key}"), "url": format!("{}/pub/{key}", site(theo, asked)) }))),
                _ => Err(wrong()),
            }
        }
        ["mine"] if get => match link(theo, Some(reader), LinkOp::Mine { conversation: asked.param("conversation").filter(|c| !c.is_empty()) }).map_err(|why| refused(400, why))? {
            Answer::Link(LinkAnswer::Links(lines)) => Ok(ok(mine_json(&lines, account, &site(theo, asked)))),
            _ => Err(wrong()),
        },
        [key] if delete => {
            link(theo, Some(reader), LinkOp::TakeDown { key: key.to_string() }).map_err(|why| refused(404, why))?;
            Ok(ok(json!({ "ok": true })))
        }
        _ => Err(refused(501, "This part of Theo is not in the new version yet.")),
    }
}

// ---------------------------------------------------------------- the page itself

const NOT_FOUND: &str = r#"<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><meta name="robots" content="noindex">
<meta name="viewport" content="width=device-width, initial-scale=1"><title>Not found · Theo</title></head>
<body style="font: 18px/1.6 Georgia, serif; max-width: 40rem; margin: 3rem auto; padding: 0 1.25rem">
<p>This page isn't here: the link may be mistyped, or it was taken down.</p><p><a href="/">Visit Theo</a></p>
</body></html>"#;

/// The frames tell the page how tall they are (the front end's pictures script), so none has a scroll bar.
const FRAME_SCRIPT: &str = r#"<script>
addEventListener("message", (e) => {
  if (e.origin !== location.origin || !e.data || e.data.theoPicture === undefined) return;
  for (const f of document.querySelectorAll("figure.picture iframe"))
    if (f.contentWindow === e.source) f.style.height = Math.ceil(e.data.height) + "px";
});
</script>"#;

const STYLE: &str = r#":root { --bg: #fbfaf7; --text: #22201c; --muted: #6b665d; --accent: #7a2e2e; --border: #e3dfd6; }  /* the app's (web/src/styles.css) */
@media (prefers-color-scheme: dark) {
  :root { --bg: #232427; --text: #e2dfd8; --muted: #aaa59b; --accent: #c2705f; --border: #404146; }
}
* { box-sizing: border-box; }
body { margin: 0; background: var(--bg); color: var(--text);
  font: 18px/1.65 Georgia, "Iowan Old Style", "Times New Roman", serif; }
main { max-width: 44rem; margin: 0 auto; padding: 2rem 1.25rem 3rem; }
header { margin-bottom: 2rem; }
.brand { display: inline-flex; align-items: center; gap: 8px; color: var(--accent); text-decoration: none;
  font-weight: 600; font-size: 1.5rem; line-height: 1; }
.brand-mark { width: 2.27em; height: 1.14em; background: var(--accent);
  -webkit-mask: url("/book-mark.png") center / contain no-repeat; mask: url("/book-mark.png") center / contain no-repeat; }
h1 { font-size: 1.6rem; line-height: 1.3; margin: 0 0 1.5rem; }
h2.q { font-size: 1.4rem; line-height: 1.3; margin: 2.5rem 0 1.25rem; padding-top: 1.75rem;
  border-top: 1px solid var(--border); }
.answer h1, .answer h2, .answer h3 { font-size: 1.15rem; margin: 1.6rem 0 .5rem; }
a { color: var(--accent); }
blockquote { margin: 1rem 0; padding: 0 1rem; border-left: 3px solid var(--border); color: var(--muted); }
table { border-collapse: collapse; font-size: .9rem; } td, th { border: 1px solid var(--border); padding: .3rem .5rem; }
.note { font: 14px/1.5 system-ui, sans-serif; color: var(--muted); }
footer { margin-top: 2.5rem; padding-top: 1rem; border-top: 1px solid var(--border); }
footer p { margin: .4rem 0; }
footer .about { margin-top: 1.5rem; color: var(--accent); font-size: 16px; }
footer .visit { font-size: 19px; margin-top: .9rem; }
figure.picture { margin: 1.25rem 0; }
figure.picture iframe { display: block; width: 100%; border: 0; }"#;

/// Text made safe to stand in HTML, inside a tag or between tags.
fn e(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#x27;")
}

/// Markdown as HTML. HTML written inside the Markdown is shown as text, never run: a block of
/// it becomes a paragraph of plain text.
fn markdown(text: &str) -> String {
    let mut events: Vec<Event> = Parser::new_ext(text, Options::ENABLE_TABLES).map(|event| match event {
        Event::Html(raw) | Event::InlineHtml(raw) => Event::Text(raw),
        Event::Start(Tag::HtmlBlock) => Event::Start(Tag::Paragraph),
        Event::End(TagEnd::HtmlBlock) => Event::End(TagEnd::Paragraph),
        other => other,
    }).collect();
    // A block's last line ends where its paragraph does.
    for i in 1..events.len() {
        if let (Event::Text(raw), Event::End(TagEnd::Paragraph)) = (&events[i - 1], &events[i]) {
            events[i - 1] = Event::Text(raw.trim_end_matches('\n').to_string().into());
        }
    }
    let mut out = String::new();
    html::push_html(&mut out, events.into_iter());
    out
}

fn kind_word(kind: PictureKind) -> (&'static str, &'static str, u32) {
    // What the front end calls it, its label, and how tall its frame is until the frame says its own.
    match kind { PictureKind::Map => ("map", "Map", 460), PictureKind::Family => ("family", "Family tree", 420), PictureKind::Timeline => ("timeline", "Timeline", 380) }
}

/// One answer as HTML: its words, and a frame for each picture, with the picture's line of words
/// kept for a visitor whose browser runs no scripts.
fn answer_html(key: &str, pieces: &[AnswerPiece]) -> String {
    // The pictures stand in the Markdown as paragraphs of their own, so that lists and quotes
    // around them come out as written; each is then put in its paragraph's place.
    let mut text = String::new();
    let mut held: Vec<&ShownPicture> = Vec::new();
    for piece in pieces {
        match piece {
            AnswerPiece::Words(words) => text.push_str(words),
            AnswerPiece::Picture(picture) => {
                text.push_str(&format!("\n\nTHEOPICTURE{}\n\n", held.len()));
                held.push(picture);
            }
        }
    }
    let mut out = markdown(&text);
    for (i, picture) in held.iter().enumerate() {
        let (kind, label, height) = kind_word(picture.kind);
        let frame = format!(
            r#"<figure class="picture {kind}"><iframe src="/pub/{}/picture/{}" title="{label}" loading="lazy" style="height:{height}px"></iframe><noscript>{}</noscript></figure>"#,
            e(key), picture.number, markdown(&picture.instead)
        );
        out = out.replace(&format!("<p>THEOPICTURE{i}</p>"), &frame);
    }
    out
}

/// The public page: standalone HTML, styled to match Theo. Every word of it is in `page`.
fn page_html(page: &PageShown, site: &str) -> String {
    let url = format!("{site}/pub/{}", page.key);
    let home = if site.is_empty() { "/" } else { site };
    let mut parts: Vec<String> = Vec::new();
    if !page.notice.is_empty() {
        parts.push(format!("<p>{}</p>", e(&page.notice)));
    }
    for (i, turn) in page.turns.iter().enumerate() {
        if i > 0 {
            // A follow-up: its question, then its answer. The first question is the page's heading.
            parts.push(format!(r#"<h2 class="q">{}</h2>"#, e(&turn.question)));
        }
        parts.push(format!("<div class=\"answer\">\n{}</div>", answer_html(&page.key, &turn.pieces)));
    }
    let drawn = page.turns.iter().flat_map(|t| &t.pieces).any(|p| matches!(p, AnswerPiece::Picture(_)));
    let body = parts.join("\n") + if drawn { FRAME_SCRIPT } else { "" };
    let (q, description, home) = (e(&page.title), e(&page.description), e(home));
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex">
<meta name="color-scheme" content="light dark">
<title>{q} · Theo</title>
<meta name="description" content="{description}">
<meta property="og:type" content="article">
<meta property="og:site_name" content="Theo">
<meta property="og:title" content="{q}">
<meta property="og:description" content="{description}">
<meta property="og:url" content="{url}">
<meta name="twitter:card" content="summary">
<style>
{STYLE}
</style>
</head>
<body>
<main>
<header><a class="brand" href="{home}" aria-label="Theo"><span class="brand-mark" aria-hidden="true"></span>Theo</a></header>
<h1>{q}</h1>
{body}
<footer class="note">
<p>{when}</p>
<p class="about">{about}</p>
<p class="visit"><a href="{home}">Visit Theo</a></p>
<p>{owner}</p>
</footer>
</main>
</body>
</html>
"#,
        url = e(&url), when = e(&page.when), about = e(&page.about), owner = e(&page.owner_line),
    )
}

/// The built pictures script and its styles, from the front end's list of what it built; None if
/// there is no built front end, and then a public page shows each picture as words.
fn assets() -> Option<(String, Vec<String>)> {
    let web = WEB.get()?.as_ref()?;
    let manifest: Value = serde_json::from_str(&std::fs::read_to_string(web.join(".vite").join("manifest.json")).ok()?).ok()?;
    let script = manifest["src/pictures.tsx"]["file"].as_str()?.to_string();
    // The script's styles, and those of what it brings in.
    fn styles(manifest: &Value, name: &str, seen: &mut Vec<String>, css: &mut Vec<String>) {
        if seen.iter().any(|s| s == name) || manifest[name].is_null() {
            return;
        }
        seen.push(name.to_string());
        for import in manifest[name]["imports"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            styles(manifest, import, seen, css);
        }
        for sheet in manifest[name]["css"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            if !css.iter().any(|c| c[1..] == *sheet) {
                css.push(format!("/{sheet}"));
            }
        }
    }
    let mut css = Vec::new();
    styles(&manifest, "src/pictures.tsx", &mut Vec::new(), &mut css);
    Some((format!("/{script}"), css))
}

/// One picture of a public page, drawn by the front end's own script, to show in a frame.
fn picture_html(key: &str, picture: &PagePicture, script: &str, css: &[String]) -> String {
    let links: String = css.iter().map(|c| format!(r#"<link rel="stylesheet" href="{}">"#, e(c))).collect();
    format!(
        r#"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex"><meta name="color-scheme" content="light dark">{links}
<script type="module" src="{}"></script></head>
<body class="picture-frame"><div id="picture" data-key="{}" data-kind="{}" data-source="{}"></div></body></html>
"#,
        e(script), e(key), kind_word(picture.kind).0, e(&picture.source)
    )
}

/// `/pub/{key}` and `/pub/{key}/picture/{n}`: for anyone, with no sign-in. None for any other address.
pub fn page(theo: &Arc<Theo>, asked: &Asked, path: &[&str]) -> Option<Out> {
    let assets = assets();
    match path {
        [key] => Some(match link(theo, None, LinkOp::Page { key: key.to_string(), draw: assets.is_some() }) {
            Ok(Answer::Link(LinkAnswer::Page(page))) => Out::Html { status: if page.deleted { 410 } else { 200 }, body: page_html(&page, &site(theo, asked)), headers: HEADERS.to_vec() },
            Ok(_) => wrong(),
            Err(_) => Out::Html { status: 404, body: NOT_FOUND.to_string(), headers: HEADERS[..1].to_vec() },
        }),
        [key, "picture", number] => {
            let Some((script, css)) = assets else { return Some(refused(404, "No such picture.")) };
            let Ok(number) = number.parse::<u32>() else { return Some(refused(404, "No such picture.")) };
            Some(match link(theo, None, LinkOp::Picture { key: key.to_string(), number }) {
                Ok(Answer::Link(LinkAnswer::Picture(picture))) => Out::Html { status: 200, body: picture_html(key, &picture, &script, &css), headers: HEADERS.to_vec() },
                Ok(_) => wrong(),
                Err(why) => refused(404, why),
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(turns: Vec<ShownTurn>) -> PageShown {
        PageShown { key: "abcdefgh".into(), title: "What is <grace>?".into(), description: "Grace is \"favour\".".into(), turns, notice: String::new(), when: "Answered by Theo on 15 December 2026.".into(), about: "Theo is a study tool.".into(), owner_line: "Theo © 2026".into(), deleted: false }
    }
    fn words(text: &str) -> AnswerPiece { AnswerPiece::Words(text.into()) }

    #[test]
    fn a_page_is_laid_out_with_every_word_given_and_none_added() {
        let picture = AnswerPiece::Picture(ShownPicture { number: 2, kind: PictureKind::Map, instead: "*Map (Bethel). Shown as a map in Theo.*\n".into() });
        let page = shown(vec![
            ShownTurn { question: "What is <grace>?".into(), pieces: vec![words("Grace is **unmerited** favour.\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n<script>alert(1)</script> and <b>bold</b>\n\n- see:\n"), picture, words("\nAfter the map.")] },
            ShownTurn { question: "And \"mercy\"?".into(), pieces: vec![words("Mercy.")] },
        ]);
        let html = page_html(&page, "https://theo.example");
        assert!(html.starts_with("<!DOCTYPE html>") && html.contains("<meta name=\"robots\" content=\"noindex\">"));
        assert!(html.contains("<title>What is &lt;grace&gt;? · Theo</title>") && html.contains("<h1>What is &lt;grace&gt;?</h1>"));
        assert!(html.contains("<meta name=\"description\" content=\"Grace is &quot;favour&quot;.\">"));
        assert!(html.contains("<meta property=\"og:url\" content=\"https://theo.example/pub/abcdefgh\">") && html.contains("<a href=\"https://theo.example\">Visit Theo</a>"));
        // Markdown is laid out, tables too.
        assert!(html.contains("<div class=\"answer\">\n<p>Grace is <strong>unmerited</strong> favour.</p>") && html.contains("<table>") && html.contains("<td>1</td>"));
        // HTML in an answer is shown as text, never run.
        assert!(html.contains("<p>&lt;script&gt;alert(1)&lt;/script&gt; and &lt;b&gt;bold&lt;/b&gt;</p>") && !html.contains("<script>alert"));
        // The picture is a frame at its own number, with its words for a browser without scripts; the frames' script follows.
        assert!(html.contains("<figure class=\"picture map\"><iframe src=\"/pub/abcdefgh/picture/2\" title=\"Map\" loading=\"lazy\" style=\"height:460px\"></iframe><noscript><p><em>Map (Bethel). Shown as a map in Theo.</em></p>\n</noscript></figure>"));
        assert!(!html.contains("THEOPICTURE") && html.contains("<p>After the map.</p>") && html.contains("theoPicture"));
        // The second question is a heading of its own; the first is not repeated.
        assert!(html.contains("<h2 class=\"q\">And &quot;mercy&quot;?</h2>\n<div class=\"answer\">\n<p>Mercy.</p>\n</div>"));
        assert_eq!(html.matches("What is &lt;grace&gt;?").count(), 3, "title, link preview, heading");
        assert!(html.contains("<p>Answered by Theo on 15 December 2026.</p>\n<p class=\"about\">Theo is a study tool.</p>") && html.contains("<p>Theo © 2026</p>"));

        // With no site address the links are to this server; with no picture there is no script.
        let plain = page_html(&shown(vec![ShownTurn { question: "Q".into(), pieces: vec![words("A.")] }]), "");
        assert!(plain.contains("content=\"/pub/abcdefgh\"") && plain.contains("<a href=\"/\">Visit Theo</a>") && !plain.contains("<script>"));
    }

    #[test]
    fn a_deleted_page_and_a_picture_frame_and_the_lists() {
        let mut gone = shown(vec![]);
        gone.notice = "The person who asked these questions has deleted the conversation.".into();
        gone.deleted = true;
        let html = page_html(&gone, "");
        assert!(html.contains("<h1>What is &lt;grace&gt;?</h1>\n<p>The person who asked these questions has deleted the conversation.</p>\n<footer") && !html.contains("class=\"answer\""));

        let frame = picture_html("abcdefgh", &PagePicture { kind: PictureKind::Timeline, source: "title: \"Kings\" & <more>\nevents: a\n".into() }, "/assets/pictures-1.js", &["/assets/a.css".to_string()]);
        assert!(frame.contains("<link rel=\"stylesheet\" href=\"/assets/a.css\">") && frame.contains("<script type=\"module\" src=\"/assets/pictures-1.js\"></script>"));
        assert!(frame.contains("<div id=\"picture\" data-key=\"abcdefgh\" data-kind=\"timeline\" data-source=\"title: &quot;Kings&quot; &amp; &lt;more&gt;\nevents: a\n\"></div>"));

        let line = LinkLine { key: "abcdefgh".into(), title: "First?".into(), questions: 3, last: "Third?".into(), made: 1_797_351_471, views: 5, conversation: "c1".into(), example: Some(2), deleted: None };
        assert_eq!(featured_json(std::slice::from_ref(&line)), json!({ "pages": [{ "key": "abcdefgh", "question": "First?", "questions": 3 }] }));
        let account = Account { id: 7, username: "ann".into(), name: "Ann".into(), role: Role::Friend, status: Status::Approved, disabled: false, created: 0, last_seen: None, own_limit: None, abroad: false, approved_at: None };
        let mut emptied = line.clone();
        (emptied.title, emptied.last, emptied.questions, emptied.example, emptied.deleted) = (String::new(), String::new(), 1, None, Some(1_797_351_471));
        assert_eq!(mine_json(&[line, emptied], &account, "https://theo.example"), json!({ "pages": [
            { "key": "abcdefgh", "question": "First?", "created": "2026-12-15T16:17:51+00:00", "views": 5, "user_id": 7, "conversation": "c1", "featured": 2, "deleted": null, "name": "Ann", "questions": 3, "last": "Third?", "url": "https://theo.example/pub/abcdefgh" },
            { "key": "abcdefgh", "question": "", "created": "2026-12-15T16:17:51+00:00", "views": 5, "user_id": 7, "conversation": "c1", "featured": null, "deleted": "2026-12-15T16:17:51+00:00", "name": "Ann", "questions": 1, "last": "", "url": "https://theo.example/pub/abcdefgh" },
        ] }));
    }
}
