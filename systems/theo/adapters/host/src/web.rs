//! The door for browsers. Each request is read, turned into one or more messages for Theo, and
//! answered with what Theo replied, as JSON. Three things are decided here and nowhere inside Theo:
//! the time on each message, the random bytes a message needs, and who the reader is (from the
//! sign-in token in the browser's cookie).
//!
//! Where one request needs two messages in order (signing in: check the password, then begin a
//! session), this is where the order is kept: the second is sent when the first has replied.
//!
//! This is a first door, not the whole of the original's: it has what one reader needs to set up,
//! sign in, ask, read the answer as it is written, see saved conversations and read a chapter.

use crate::core::{Theo, random};
use serde_json::{Value, json};
use shared::*;
use std::io::Read;
use std::sync::Arc;
use system::RootIn;
use tiny_http::{Header, Method, Request, Response, Server};

const PAGE: &str = include_str!("page.html");
const COOKIE: &str = "theo_session";
/// Largest request body read.
const MOST_BODY: u64 = 64 * 1024;

/// What a route gives back: a status, JSON, and perhaps a cookie to set.
struct Out {
    status: u16,
    body: Value,
    cookie: Option<String>,
}

fn ok(body: Value) -> Out {
    Out { status: 200, body, cookie: None }
}
fn refused(status: u16, why: impl Into<String>) -> Out {
    Out { status, body: json!({ "error": why.into() }), cookie: None }
}
/// Theo's own refusals are worded for the reader, and are passed on as they are.
fn said_no(why: String) -> Out {
    refused(400, why)
}

pub fn serve(theo: Arc<Theo>, address: &str, threads: usize) -> Result<(), String> {
    let server = Arc::new(Server::http(address).map_err(|e| format!("could not listen on {address}: {e}"))?);
    println!("theo: listening on http://{address}");
    let workers: Vec<_> = (0..threads).map(|_| {
        let (server, theo) = (server.clone(), theo.clone());
        std::thread::spawn(move || {
            while let Ok(request) = server.recv() {
                handle(&theo, request);
            }
        })
    }).collect();
    for w in workers {
        let _ = w.join();
    }
    Ok(())
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("a header")
}

fn handle(theo: &Theo, mut request: Request) {
    let (path, query) = request.url().split_once('?').map(|(p, q)| (p.to_string(), q.to_string())).unwrap_or((request.url().to_string(), String::new()));
    if request.method() == &Method::Get && path == "/" {
        let _ = request.respond(Response::from_string(PAGE).with_header(header("Content-Type", "text/html; charset=utf-8")));
        return;
    }
    let token = request.headers().iter().find(|h| h.field.equiv("Cookie")).and_then(|h| {
        h.value.as_str().split(';').filter_map(|c| c.trim().split_once('=')).find(|(name, _)| *name == COOKIE).map(|(_, v)| v.to_string())
    });
    let mut body = String::new();
    let read = request.as_reader().take(MOST_BODY).read_to_string(&mut body);
    let given: Value = if read.is_ok() { serde_json::from_str(&body).unwrap_or(Value::Null) } else { Value::Null };
    let out = route(theo, request.method(), &path, &query, &given, token);
    let mut response = Response::from_string(out.body.to_string()).with_status_code(out.status).with_header(header("Content-Type", "application/json")).with_header(header("Cache-Control", "no-store"));
    if let Some(cookie) = out.cookie {
        response = response.with_header(header("Set-Cookie", &cookie));
    }
    let _ = request.respond(response);
}

/// One value of a query string, with `%xx` and `+` undone.
fn param(query: &str, name: &str) -> Option<String> {
    let raw = query.split('&').filter_map(|p| p.split_once('=')).find(|(n, _)| *n == name)?.1;
    let (bytes, mut out, mut i) = (raw.as_bytes(), Vec::new(), 0);
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() + 0 && bytes.len() >= i + 3 => match u8::from_str_radix(&raw[i + 1..i + 3], 16) {
                Ok(b) => { out.push(b); i += 2; }
                Err(_) => out.push(b'%'),
            },
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8(out).ok()
}

fn text(given: &Value, name: &str) -> String {
    given[name].as_str().unwrap_or("").to_string()
}

fn account_json(a: &Account) -> Value {
    json!({ "id": a.id, "username": a.username, "name": a.name, "owner": a.is_owner(), "approved": a.status == Status::Approved })
}

/// Who the browser's token stands for, if anyone.
fn who(theo: &Theo, token: &Option<String>) -> Option<Account> {
    let token = token.clone().filter(|t| !t.is_empty())?;
    match theo.people(|id, now| RootIn::SessionRequests(SessionRequest { id, now, random: vec![], op: SessionOp::UserFor { token } })) {
        Ok(PeopleAnswer::MaybeAccount(account)) => account,
        _ => None,
    }
}

/// Begin a session for an account whose password has just been checked, and hand the browser its token.
fn begin_session(theo: &Theo, account: &Account) -> Out {
    match theo.people(|id, now| RootIn::SessionRequests(SessionRequest { id, now, random: random(32), op: SessionOp::SignIn { user: account.id } })) {
        Ok(PeopleAnswer::Text(token)) => Out { status: 200, body: account_json(account), cookie: Some(format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=2592000")) },
        Ok(_) => refused(500, "Theo gave the wrong kind of reply."),
        Err(why) => said_no(why),
    }
}

fn piece_json(e: &ChatEvent) -> Value {
    let (kind, more) = match &e.what {
        PieceKind::Words(words) => ("words", json!({ "text": words })),
        PieceKind::StartAgain => ("start_again", json!({})),
        PieceKind::Lookup(lookup) => ("lookup", json!({ "text": lookup.label })),
        PieceKind::Found(found) => ("found", json!({ "text": found })),
        PieceKind::Note(note) => ("note", json!({ "text": note })),
        PieceKind::Closed(c) => ("closed", json!({
            "conversation": c.conversation,
            "answer": c.answer,
            "outcome": match &c.outcome { Outcome::Finished => "finished".to_string(), Outcome::Stopped => "stopped".into(), Outcome::Empty => "empty".into(), Outcome::Failed(why) => format!("failed: {why}") },
            "read": c.read.iter().map(|r| json!({ "place": r.place, "citation": r.citation })).collect::<Vec<_>>(),
            "cost_micros": c.cost_micros,
            "seconds": c.timing.total_ms / 1000,
            "lookups": c.timing.lookups,
        })),
    };
    let mut v = json!({ "number": e.number, "kind": kind });
    v.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap_or_default());
    v
}

fn route(theo: &Theo, method: &Method, path: &str, query: &str, given: &Value, token: Option<String>) -> Out {
    let (get, post) = (method == &Method::Get, method == &Method::Post);
    match path {
        "/api/health" if get => return ok(json!({ "ok": true })),
        // Is there an owner yet? A new Theo has none, and the first person to arrive becomes it.
        "/api/start" if get => {
            return match theo.people(|id, now| RootIn::AccountRequests(AccountRequest { id, now, random: vec![], op: AccountOp::Owner })) {
                Ok(PeopleAnswer::MaybeAccount(owner)) => ok(json!({ "has_owner": owner.is_some(), "me": who(theo, &token).as_ref().map(account_json) })),
                Ok(_) => refused(500, "Theo gave the wrong kind of reply."),
                Err(why) => said_no(why),
            };
        }
        "/api/setup" if post => {
            match theo.people(|id, now| RootIn::AccountRequests(AccountRequest { id, now, random: vec![], op: AccountOp::Owner })) {
                Ok(PeopleAnswer::MaybeAccount(None)) => {}
                Ok(_) => return refused(403, "Theo already has an owner."),
                Err(why) => return said_no(why),
            }
            let op = AccountOp::Create { username: text(given, "username"), name: text(given, "name"), password: text(given, "password"), role: Role::Owner, status: Status::Approved };
            return match theo.people(|id, now| RootIn::AccountRequests(AccountRequest { id, now, random: random(32), op })) {
                Ok(PeopleAnswer::Account(account)) => begin_session(theo, &account),
                Ok(_) => refused(500, "Theo gave the wrong kind of reply."),
                Err(why) => said_no(why),
            };
        }
        "/api/sign-in" if post => {
            let op = AccountOp::Authenticate { username: text(given, "username"), password: text(given, "password") };
            return match theo.people(|id, now| RootIn::AccountRequests(AccountRequest { id, now, random: vec![], op })) {
                Ok(PeopleAnswer::MaybeAccount(Some(account))) => begin_session(theo, &account),
                Ok(_) => refused(401, "That username and password do not match."),
                Err(why) => said_no(why),
            };
        }
        "/api/sign-out" if post => {
            if let Some(token) = token {
                let _ = theo.people(|id, now| RootIn::SessionRequests(SessionRequest { id, now, random: vec![], op: SessionOp::SignOut { token } }));
            }
            return Out { status: 200, body: json!({}), cookie: Some(format!("{COOKIE}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0")) };
        }
        _ => {}
    }
    // Everything below is for a reader who is signed in.
    let Some(account) = who(theo, &token) else { return refused(401, "Please sign in.") };
    let reader = Reader { id: account.id, owner: account.is_owner() };
    let answered = |result: Result<Answer, String>, shape: &dyn Fn(Answer) -> Option<Value>| match result {
        Ok(answer) => shape(answer).map(ok).unwrap_or_else(|| refused(500, "Theo gave the wrong kind of reply.")),
        Err(why) => said_no(why),
    };
    match path {
        "/api/chat" if post => answered(
            theo.other(|id, now| RootIn::ChatRequests(ChatRequest { id, now, reader, op: ChatOp::Open { random: random(16), settings: Settings::default() } })),
            &|a| match a { Answer::Asking(AskAnswer::Chat(chat)) => Some(json!({ "chat": chat })), _ => None },
        ),
        "/api/ask" if post => {
            let op = AskOp::Ask { chat: text(given, "chat"), question: text(given, "question") };
            answered(theo.other(|id, now| RootIn::AskRequests(AskRequest { id, now, reader, op })), &|a| matches!(a, Answer::Asking(AskAnswer::Asked)).then(|| json!({ "asked": true })))
        }
        "/api/stop" if post => {
            let op = AskOp::Stop { chat: text(given, "chat") };
            answered(theo.other(|id, now| RootIn::AskRequests(AskRequest { id, now, reader, op })), &|a| matches!(a, Answer::Asking(_)).then(|| json!({ "stopping": true })))
        }
        // The pieces of the answer being written in a chat, after the last one the browser has.
        "/api/pieces" if get => {
            let (chat, after) = (param(query, "chat").unwrap_or_default(), param(query, "after").and_then(|a| a.parse().ok()).unwrap_or(0));
            answered(
                theo.other(|id, now| RootIn::MissedRequests(MissedRequest { id, now, reader, chat, after })),
                &|a| match a { Answer::Asking(AskAnswer::Pieces(pieces)) => Some(json!({ "pieces": pieces.iter().map(piece_json).collect::<Vec<_>>() })), _ => None },
            )
        }
        "/api/saved" if get => answered(
            theo.other(|id, now| RootIn::SavedRequests(SavedRequest { id, now, reader, op: SavedOp::List })),
            &|a| match a { Answer::Saved(SavedAnswer::List(list)) => Some(json!({ "conversations": list.iter().map(|c| json!({ "id": c.id, "title": c.title, "started": c.started })).collect::<Vec<_>>() })), _ => None },
        ),
        "/api/conversation" if get => {
            let conversation = param(query, "id").unwrap_or_default();
            answered(
                theo.other(|id, now| RootIn::SavedRequests(SavedRequest { id, now, reader, op: SavedOp::Open { conversation } })),
                &|a| match a {
                    Answer::Saved(SavedAnswer::Conversation(c)) => Some(json!({ "id": c.id, "title": c.title, "turns": c.turns.iter().map(|t| json!({ "question": t.question, "answer": t.answer, "asked_at": t.asked_at })).collect::<Vec<_>>() })),
                    _ => None,
                },
            )
        }
        // A shorter version of an answer, written by the small model. This one waits for the model.
        "/api/shorter" if post => {
            let (answer, audience) = (text(given, "answer"), text(given, "audience"));
            answered(
                theo.other(|id, now| RootIn::SummaryRequests(SummaryRequest { id, now, reader, answer, audience, kept_with: None })),
                &|a| match a { Answer::Summary(short) => Some(json!({ "text": short.text })), _ => None },
            )
        }
        "/api/chapter" if get => {
            let op = BibleOp::Chapter { reference: param(query, "ref").unwrap_or_default(), bible: param(query, "bible").unwrap_or_else(|| "kjv".into()) };
            answered(
                theo.other(|id, now| RootIn::BibleRequests(BibleRequest { id, now, reader, op })),
                &|a| match a {
                    Answer::Browse(BrowseAnswer::Chapter(c)) => Some(json!({
                        "reference": c.reference, "book": c.book, "chapter": c.chapter, "previous": c.previous, "next": c.next,
                        "verses": c.verses.iter().map(|v| json!({ "number": v.number, "text": v.text, "named": v.named, "from": v.from })).collect::<Vec<_>>(),
                    })),
                    _ => None,
                },
            )
        }
        _ => refused(404, "There is nothing at that address."),
    }
}
