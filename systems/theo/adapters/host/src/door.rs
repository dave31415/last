//! The door for browsers: the original Theo's addresses, answered by the new Theo, so that the
//! original's pages work unchanged. Each request is turned into one or more messages for Theo,
//! and what Theo replies is put into the shape those pages expect.
//!
//! Decided here and nowhere inside Theo: the time on each message, the random bytes a message
//! needs, who the reader is (from the sign-in token in the browser's cookie), and, for the few
//! requests whose messages do not carry a reader, that only the owner may make them.
//!
//! Where one request needs several messages in order (signing in: check the password, then begin
//! a session), this is where the order is kept: the next is sent when the one before has replied.
//!
//! `STATUS.md` lists which of the original's addresses are answered here, which only roughly, and
//! which not yet.

use crate::core::{Theo, random};
use crate::http::{Asked, COOKIE, Out, ok, refused};
use serde_json::{Value, json};
use shared::*;
use std::sync::Arc;
use std::time::{Duration, Instant};
use system::RootIn;
use tiny_http::Method;

const WRONG_KIND: &str = "Theo gave the wrong kind of reply.";

// ---------------------------------------------------------------- small helpers

/// `2026-12-15` from seconds since 1970.
pub fn day(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    format!("{:04}-{:02}-{:02}", yoe + era * 400 + i64::from(m <= 2), m, d)
}
/// `2026-12-15T14:03:09` from seconds since 1970.
pub fn moment(seconds: u64) -> String {
    let s = seconds % 86_400;
    format!("{}T{:02}:{:02}:{:02}", day(seconds), s / 3600, s % 3600 / 60, s % 60)
}
fn dollars(micros: u64) -> f64 {
    micros as f64 / 1_000_000.0
}

fn people(theo: &Arc<Theo>, make: impl FnOnce(u64, u64) -> RootIn) -> Result<PeopleAnswer, Out> {
    theo.people(make).map_err(|why| refused(400, why))
}
fn other(theo: &Arc<Theo>, make: impl FnOnce(u64, u64) -> RootIn) -> Result<Answer, Out> {
    theo.other(make).map_err(|why| refused(400, why))
}
fn wrong() -> Out {
    refused(500, WRONG_KIND)
}

/// Who the browser's token stands for, if anyone.
fn who(theo: &Arc<Theo>, token: &Option<String>) -> Option<Account> {
    let token = token.clone().filter(|t| !t.is_empty())?;
    match theo.people(|id, now| RootIn::SessionRequests(SessionRequest { id, now, random: vec![], op: SessionOp::UserFor { token } })) {
        Ok(PeopleAnswer::MaybeAccount(account)) => account,
        _ => None,
    }
}

pub(crate) fn quota_json(a: &Allowance) -> Value {
    json!({ "kind": match a.kind { AllowanceKind::None => "none", AllowanceKind::Trial => "trial", AllowanceKind::Daily => "daily" }, "used": a.used, "limit": a.limit })
}

fn quota(theo: &Arc<Theo>, user: u64) -> Value {
    match theo.people(|id, now| RootIn::UsageRequests(UsageRequest { id, now, op: UsageOp::Allowance { user } })) {
        Ok(PeopleAnswer::Allowance(a)) => quota_json(&a),
        _ => json!({ "kind": "none", "used": 0, "limit": null }),
    }
}

/// The signed-in reader, as the pages want it: who they are, what they may still ask, and the
/// settings kept with their account.
fn me(theo: &Arc<Theo>, account: &Account) -> Value {
    let mut me = json!({ "username": account.username, "name": account.name, "role": if account.is_owner() { "owner" } else { "friend" }, "quota": quota(theo, account.id), "auth": true });
    if account.is_owner() {
        // What is waiting for the owner: the count on the Admin button, and the reminder.
        if let Some(needs) = crate::door_owner::attention_json(theo, &Reader { id: account.id, owner: true }) {
            me["waiting"] = needs["waiting"].clone();
            me["attention"] = needs;
        }
    }
    let user = account.id;
    match theo.people(|id, now| RootIn::PreferenceRequests(PreferenceRequest { id, now, op: PrefOp::Get { user } })) {
        Ok(PeopleAnswer::Prefs(Some(kept))) => {
            // Each kind of setting is kept as the JSON the page sent.
            let mut prefs = serde_json::Map::new();
            for p in kept {
                prefs.insert(p.key, serde_json::from_str(&p.value).unwrap_or(Value::Null));
            }
            me["prefs"] = Value::Object(prefs);
        }
        _ => {
            me["prefs"] = Value::Null;
            if let Ok(PeopleAnswer::Flag(adopts)) = theo.people(|id, now| RootIn::PreferenceRequests(PreferenceRequest { id, now, op: PrefOp::Adopts { user } })) {
                me["adopt_browser"] = json!(adopts);
            }
        }
    }
    me
}

/// Begin a session for an account that has just proved who it is, and hand the browser its token.
fn sign_in(theo: &Arc<Theo>, account: &Account) -> Out {
    match people(theo, |id, now| RootIn::SessionRequests(SessionRequest { id, now, random: random(32), op: SessionOp::SignIn { user: account.id } })) {
        Ok(PeopleAnswer::Text(token)) => Out::Json { status: 200, body: me(theo, account), cookie: Some(format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age=2592000")) },
        Ok(_) => wrong(),
        Err(out) => out,
    }
}

/// A chat's settings, in the words shown under each answer, from what the page sent with a new chat.
pub fn settings_from(prefs: &Value) -> Settings {
    let mut rows = Vec::new();
    for (label, key) in [("About you", "audience"), ("Background", "tradition"), ("Perspective", "lens"), ("Bible", "bible")] {
        if let Some(value) = prefs[key].as_str().filter(|v| !v.is_empty()) {
            rows.push((label.to_string(), value.to_string()));
        }
    }
    let shelves: Vec<&str> = prefs["shelves"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if !shelves.is_empty() {
        rows.push(("More attention to".to_string(), shelves.join("; ")));
    }
    Settings(rows)
}

// ---------------------------------------------------------------- an answer, as the pages read it

fn timing_json(t: &Timing) -> Value {
    let s = |ms: u64| ms as f64 / 1000.0;
    json!({ "total": s(t.total_ms), "start": s(t.start_ms), "model": t.model_ms.map(s), "tools": s(t.lookups_ms), "turns": t.steps, "tool_calls": t.lookups })
}
fn settings_json(s: &Settings) -> Value {
    json!(s.0.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>())
}
fn read_json(read: &[PassageRead]) -> Value {
    json!(read.iter().map(|r| json!({ "id": r.place, "line": r.citation })).collect::<Vec<_>>())
}
fn reused_json(r: &Reused) -> &'static str {
    match r { Reused::None => "none", Reused::Some => "some", Reused::All => "all" }
}
fn failure(outcome: &Outcome) -> Value {
    match outcome { Outcome::Failed(why) => json!(why), _ => Value::Null }
}

/// One piece of an answer as one of the original's stream events.
fn event_json(e: &ChatEvent) -> Value {
    match &e.what {
        PieceKind::Words(words) => json!({ "type": "text", "text": words }),
        PieceKind::StartAgain => json!({ "type": "reset" }),
        PieceKind::Lookup(lookup) => json!({ "type": "activity", "tool": "", "label": lookup.label, "detail": lookup.detail }),
        PieceKind::Found(found) => json!({ "type": "result", "detail": found }),
        PieceKind::Note(note) => json!({ "type": "activity", "tool": "", "label": note, "detail": "" }),
        PieceKind::Closed(c) => json!({
            "type": "done", "answer": c.answer, "read": read_json(&c.read), "cost_usd": c.cost_micros.map(dollars), "error": failure(&c.outcome),
            "cached": reused_json(&c.reused), "conversation": c.conversation, "timing": timing_json(&c.timing), "settings": settings_json(&c.settings), "saved": null,
        }),
    }
}

fn pieces(theo: &Arc<Theo>, reader: &Reader, chat: &str) -> Result<Vec<ChatEvent>, String> {
    let (reader, chat) = (reader.clone(), chat.to_string());
    match theo.other(|id, now| RootIn::MissedRequests(MissedRequest { id, now, reader, chat, after: 0 }))? {
        Answer::Asking(AskAnswer::Pieces(pieces)) => Ok(pieces),
        _ => Err(WRONG_KIND.into()),
    }
}

/// The stream of an answer being written in a chat: each piece as a line, from piece `after` on,
/// until the answer closes. A blank line every 15 seconds says the connection is alive.
///
/// `earlier`: the number of the chat's answer before the question was put (0: none). Until the
/// new answer's first piece is made Theo still gives the earlier answer's pieces; while it does,
/// nothing is sent.
/// `first`: a line to send before any piece (a refreshed answer's new chat).
fn stream(theo: &Arc<Theo>, reader: Reader, chat: String, after: usize, earlier: Option<u32>, first: Option<Value>) -> Out {
    let theo = theo.clone();
    let (mut sent, mut first, mut done, mut quiet) = (after, first, false, Instant::now());
    // A chat that has never had a piece is unknown to the part that keeps them, until the agent
    // has begun. That is waited out, for a while.
    let (began, mut seen) = (Instant::now(), false);
    Out::Lines(Box::new(move || {
        if done {
            return None;
        }
        let mut lines = String::new();
        if let Some(line) = first.take() {
            lines.push_str(&format!("{line}\n"));
        }
        match pieces(&theo, &reader, &chat) {
            Ok(now) => {
                seen = true;
                if earlier.is_some() && now.first().map(|e| e.answer) == earlier {
                    // Still the answer before this one.
                } else {
                    for piece in now.iter().skip(sent) {
                        lines.push_str(&format!("{}\n", event_json(piece)));
                        done |= matches!(piece.what, PieceKind::Closed(_));
                    }
                    sent = sent.max(now.len());
                }
            }
            Err(_) if !seen && began.elapsed() < Duration::from_secs(120) => {}
            Err(why) => {
                lines.push_str(&format!("{}\n", json!({ "type": "done", "answer": "", "read": [], "cost_usd": null, "cached": "none", "error": why })));
                done = true;
            }
        }
        if lines.is_empty() && quiet.elapsed() > Duration::from_secs(15) {
            lines.push('\n');
        }
        if !lines.is_empty() {
            quiet = Instant::now();
        }
        Some(lines)
    }))
}

// ---------------------------------------------------------------- saved conversations

fn turn_json(t: &Turn) -> Value {
    json!({
        "question": t.question, "answer": t.answer, "extended": t.extended,
        "terse": t.short.as_ref().map(|text| json!({ "text": text, "unverified": [] })),
        "read": read_json(&t.read),
        "steps": t.lookups.iter().map(|l| json!({ "label": l.label, "detail": l.detail })).collect::<Vec<_>>(),
        "settings": settings_json(&t.settings), "timing": t.timing.as_ref().map(timing_json), "cost": t.cost_micros.map(dollars), "cached": null, "error": failure(&t.outcome),
    })
}

/// A conversation as plain Markdown: its title, then each question and its answer.
fn markdown(c: &Conversation) -> String {
    let mut text = format!("# {}\n", c.title);
    for t in &c.turns {
        text.push_str(&format!("\n## {}\n\n{}\n", t.question, t.extended.as_deref().unwrap_or(&t.answer)));
    }
    text
}

// ---------------------------------------------------------------- the door

pub fn door(theo: &Arc<Theo>, asked: &Asked) -> Out {
    let path: Vec<&str> = asked.path.iter().map(String::as_str).collect();
    let (get, post, put, delete) = (asked.method == Method::Get, asked.method == Method::Post, asked.method == Method::Put, asked.method == Method::Delete);
    // A public page and its pictures: for anyone, and not under /api.
    if path.first() == Some(&"pub") && get {
        if let Some(out) = crate::door_public::page(theo, asked, &path[1..]) {
            return out;
        }
    }
    if path.first() != Some(&"api") {
        return Out::Page;
    }
    match answer(theo, asked, &path[1..], get, post, put, delete) {
        Ok(out) | Err(out) => out,
    }
}

fn answer(theo: &Arc<Theo>, asked: &Asked, path: &[&str], get: bool, post: bool, put: bool, delete: bool) -> Result<Out, Out> {
    // ---- before anyone is signed in
    match path {
        ["health"] if get => return Ok(ok(json!({ "ok": true }))),
        // The one page that is the host's own: making the owner's account in a new Theo.
        ["setup"] if get => return Ok(Out::Text { body: crate::own_page::PAGE.to_string(), kind: "text/html; charset=utf-8" }),
        ["setup"] if post => {
            // A new Theo has no owner; the first person to arrive becomes it. Never twice.
            match people(theo, |id, now| RootIn::AccountRequests(AccountRequest { id, now, random: vec![], op: AccountOp::Owner }))? {
                PeopleAnswer::MaybeAccount(None) => {}
                _ => return Err(refused(403, "Theo already has an owner.")),
            }
            let op = AccountOp::Create { username: asked.text("username"), name: asked.text("name"), password: asked.text("password"), role: Role::Owner, status: Status::Approved };
            return match people(theo, |id, now| RootIn::AccountRequests(AccountRequest { id, now, random: random(32), op }))? {
                PeopleAnswer::Account(account) => Ok(sign_in(theo, &account)),
                _ => Err(wrong()),
            };
        }
        ["login"] if post => {
            crate::door_guard::attempt(theo, asked, &asked.text("username"), &asked.text("username"))?;
            let op = AccountOp::Authenticate { username: asked.text("username"), password: asked.text("password") };
            return match people(theo, |id, now| RootIn::AccountRequests(AccountRequest { id, now, random: vec![], op }))? {
                PeopleAnswer::MaybeAccount(Some(account)) => {
                    crate::door_guard::not_a_failure(theo, asked, &asked.text("username"));
                    Ok(sign_in(theo, &account))
                }
                _ => {
                    let (address, who) = (asked.address.clone(), asked.text("username"));
                    let _ = theo.people(|id, now| RootIn::LogRequests(LogRequest { id, now, op: LogOp::Record { kind: EventKind::LoginFailed, address, who, detail: String::new() } }));
                    Err(refused(401, "That username and password don't match."))
                }
            };
        }
        ["logout"] if post => {
            if let Some(token) = asked.token.clone() {
                let _ = theo.people(|id, now| RootIn::SessionRequests(SessionRequest { id, now, random: vec![], op: SessionOp::SignOut { token } }));
            }
            return Ok(Out::Json { status: 200, body: json!({ "ok": true }), cookie: Some(format!("{COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0")) });
        }
        ["signup"] if get => {
            let (question, open) = match people(theo, |id, now| RootIn::JoiningRequests(JoinRequest { id, now, random: vec![], op: JoinOp::Question }))? {
                PeopleAnswer::Pair(question, answer) => (question, !answer.is_empty()),
                _ => (String::new(), false),
            };
            let trial = match theo.people(|id, now| RootIn::UsageRequests(UsageRequest { id, now, op: UsageOp::Limit("trial_questions".into()) })) { Ok(PeopleAnswer::Number(n)) => n, _ => 0 };
            return Ok(ok(json!({ "open": open, "question": question, "trial": trial })));
        }
        ["signup"] if post => {
            crate::door_guard::attempt(theo, asked, &asked.text("email"), "")?;
            let op = JoinOp::SignUp { email: asked.text("email"), name: asked.text("name"), password: asked.text("password"), answer: asked.text("answer") };
            // A sign-up, or one that was refused and why, goes into the log the owner reads.
            let note = |kind: EventKind, detail: String| {
                let (address, who) = (asked.address.clone(), asked.text("email"));
                let _ = theo.people(|id, now| RootIn::LogRequests(LogRequest { id, now, op: LogOp::Record { kind, address, who, detail } }));
            };
            return match theo.people(|id, now| RootIn::JoiningRequests(JoinRequest { id, now, random: random(32), op })) {
                Ok(PeopleAnswer::Account(account)) => {
                    crate::door_guard::not_a_failure(theo, asked, "");
                    note(EventKind::SignUp, String::new());
                    Ok(sign_in(theo, &account))
                }
                Ok(_) => Err(wrong()),
                Err(why) => {
                    if !crate::door_guard::a_wrong_guess(&why) {
                        crate::door_guard::not_a_failure(theo, asked, "");
                    }
                    note(EventKind::SignUpFailed, why.clone());
                    Err(refused(400, why))
                }
            };
        }
        ["invitations", code] if get => {
            crate::door_guard::attempt(theo, asked, "", "")?;
            let code = code.to_string();
            return match people(theo, |id, now| RootIn::JoiningRequests(JoinRequest { id, now, random: vec![], op: JoinOp::Invitation { code } }))? {
                PeopleAnswer::Invitation(Some(_)) => {
                    crate::door_guard::not_a_failure(theo, asked, "");
                    Ok(ok(json!({ "ok": true })))
                }
                _ => {
                    crate::door_guard::bad_code(theo, asked);
                    Err(refused(404, "This invitation has expired or has already been used."))
                }
            };
        }
        ["invitations", code] if post => {
            crate::door_guard::attempt(theo, asked, &asked.text("username"), "")?;
            let op = JoinOp::Accept { code: code.to_string(), username: asked.text("username"), name: asked.text("name"), password: asked.text("password") };
            return match theo.people(|id, now| RootIn::JoiningRequests(JoinRequest { id, now, random: random(32), op })) {
                Ok(PeopleAnswer::Account(account)) => {
                    crate::door_guard::not_a_failure(theo, asked, "");
                    Ok(sign_in(theo, &account))
                }
                Ok(_) => Err(wrong()),
                Err(why) => {
                    // A good code with a username or password that will not do is no guess at a code.
                    if !crate::door_guard::a_bad_code(&why) {
                        crate::door_guard::not_a_failure(theo, asked, "");
                    }
                    Err(refused(400, why))
                }
            };
        }
        // The front page, before signing in: the examples the owner chose, and the library as
        // anyone may see it.
        ["public", "featured"] | ["library", "public"] if get => return crate::door_public::front(theo, path),
        // What a picture on a public page asks for: a visitor's, so before any sign-in.
        ["public", rest @ ..] if get && rest.len() > 1 => {
            if let Some(out) = crate::door_pictures::answer(theo, asked, rest) {
                return out;
            }
        }
        _ => {}
    }

    // ---- everything below is for a reader who is signed in
    let Some(account) = who(theo, &asked.token) else { return Err(refused(401, "Please sign in.")) };
    let reader = Reader { id: account.id, owner: account.is_owner() };
    let owner_only = || if reader.owner { Ok(()) } else { Err(refused(403, "Only the owner can do that.")) };

    match path {
        ["me"] if get => Ok(ok(me(theo, &account))),
        ["prefs"] if put => {
            let value: Vec<Pref> = ["answer", "profile"].iter().filter(|k| !asked.body[**k].is_null()).map(|k| Pref { key: k.to_string(), value: asked.body[*k].to_string() }).collect();
            let user = account.id;
            people(theo, |id, now| RootIn::PreferenceRequests(PreferenceRequest { id, now, op: PrefOp::Set { user, value } }))?;
            Ok(ok(json!({ "ok": true })))
        }
        ["invitations"] if post => {
            owner_only()?;
            let note = asked.text("note");
            let code = match people(theo, |id, now| RootIn::JoiningRequests(JoinRequest { id, now, random: random(32), op: JoinOp::Invite { role: Role::Friend, note, days: None } }))? {
                PeopleAnswer::Text(code) => code,
                _ => return Err(wrong()),
            };
            let base = match theo.people(|id, now| RootIn::SettingsRequests(SiteRequest { id, now, op: SiteOp::SiteUrl })) { Ok(PeopleAnswer::Text(url)) => url, _ => String::new() };
            // What a friend may ask in a day, for the owner to pass on with the link.
            let daily = match theo.people(|id, now| RootIn::UsageRequests(UsageRequest { id, now, op: UsageOp::Limit("daily_questions".into()) })) { Ok(PeopleAnswer::Number(n)) => Some(n), _ => None };
            let code_for = code.clone();
            let days = match theo.people(|id, now| RootIn::JoiningRequests(JoinRequest { id, now, random: vec![], op: JoinOp::Invitation { code: code_for } })) {
                Ok(PeopleAnswer::Invitation(Some(info))) => info.expires.saturating_sub(crate::core::now_ms() / 1000).div_ceil(86_400),
                _ => 0,
            };
            Ok(ok(json!({ "link": format!("{}/join/{code}", base.trim_end_matches('/')), "path": format!("/join/{code}"), "days": days, "daily_questions": daily })))
        }

        // ---- chats
        ["sessions"] if post => {
            let settings = settings_from(&asked.body["prefs"]);
            let chat = match asked.body["resume"].as_str().filter(|r| !r.is_empty()) {
                Some(conversation) => {
                    let conversation = conversation.to_string();
                    match other(theo, |id, now| RootIn::SavedRequests(SavedRequest { id, now, reader, op: SavedOp::Continue { conversation, random: random(16), settings } }))? {
                        Answer::Saved(SavedAnswer::Chat(chat)) => chat,
                        _ => return Err(wrong()),
                    }
                }
                None => match other(theo, |id, now| RootIn::ChatRequests(ChatRequest { id, now, reader, op: ChatOp::Open { random: random(16), settings } }))? {
                    Answer::Asking(AskAnswer::Chat(chat)) => chat,
                    _ => return Err(wrong()),
                },
            };
            Ok(ok(json!({ "id": chat })))
        }
        ["sessions", chat, kind @ ("messages" | "deeper")] if post => {
            let earlier = pieces(theo, &reader, chat).ok().and_then(|p| p.first().map(|e| e.answer)).unwrap_or(0);
            let op = if *kind == "messages" { AskOp::Ask { chat: chat.to_string(), question: asked.text("text") } } else { AskOp::Deeper { chat: chat.to_string(), question: asked.text("question") } };
            let asking = reader.clone();
            other(theo, |id, now| RootIn::AskRequests(AskRequest { id, now, reader: asking, op }))?;
            Ok(stream(theo, reader, chat.to_string(), 0, Some(earlier), None))
        }
        ["sessions", chat, "refresh"] if post => {
            let op = AskOp::Fresh { chat: chat.to_string(), turn: asked.body["turn"].as_u64().unwrap_or(0) as u32, question: asked.text("question"), random: random(16) };
            let asking = reader.clone();
            match other(theo, |id, now| RootIn::AskRequests(AskRequest { id, now, reader: asking, op }))? {
                Answer::Asking(AskAnswer::Chat(new)) => Ok(stream(theo, reader, new.clone(), 0, None, Some(json!({ "type": "session", "id": new })))),
                _ => Err(wrong()),
            }
        }
        ["sessions", chat, "events"] if get => {
            let after = asked.param("after").and_then(|a| a.parse().ok()).unwrap_or(0);
            pieces(theo, &reader, chat).map_err(|_| refused(404, "No such chat session (it may have expired). Start a new chat."))?;
            Ok(stream(theo, reader, chat.to_string(), after, None, None))
        }
        ["sessions", chat, "interrupt"] if post => {
            let op = AskOp::Stop { chat: chat.to_string() };
            other(theo, |id, now| RootIn::AskRequests(AskRequest { id, now, reader, op }))?;
            Ok(ok(json!({ "ok": true })))
        }
        ["summarize"] if post => {
            let (answer, audience) = (asked.text("text"), asked.text("audience"));
            let kept_with = match (asked.body["conversation"].as_str(), asked.body["question"].as_str()) { (Some(c), Some(q)) => Some((c.to_string(), q.to_string())), _ => None };
            match other(theo, |id, now| RootIn::SummaryRequests(SummaryRequest { id, now, reader, answer, audience, kept_with }))? {
                Answer::Summary(short) => Ok(ok(json!({ "text": short.text, "unverified": short.unknown_citations }))),
                _ => Err(wrong()),
            }
        }

        // ---- saved conversations
        ["conversations"] if get => match other(theo, |id, now| RootIn::SavedRequests(SavedRequest { id, now, reader, op: SavedOp::List }))? {
            Answer::Saved(SavedAnswer::List(list)) => Ok(ok(json!(list.iter().map(|c| json!({ "name": c.id, "title": c.title, "date": day(c.started), "session": c.id })).collect::<Vec<_>>()))),
            _ => Err(wrong()),
        },
        ["conversations", "search"] if get => {
            let date = |name: &str| asked.param(name).and_then(|d| seconds_of(&d));
            let (words, questions_only, from, to) = (asked.param("q").unwrap_or_default(), asked.param("questions_only").is_some_and(|v| v == "true"), date("from"), date("to").map(|t| t + 86_399));
            let marks: Vec<String> = words.split_whitespace().map(|w| w.trim_matches('"').to_string()).filter(|w| !w.is_empty()).collect();
            match other(theo, |id, now| RootIn::SearchRequests(SearchRequest { id, now, reader, words, questions_only, from, to }))? {
                Answer::Saved(SavedAnswer::Found(found)) => Ok(ok(json!(found.iter().map(|m| json!({
                    "name": m.conversation, "title": m.title, "date": day(m.started), "turn": m.turn, "question": m.question, "snippet": m.snippet, "marks": marks,
                })).collect::<Vec<_>>()))),
                _ => Err(wrong()),
            }
        }
        ["conversations", name] if get => {
            let conversation = name.to_string();
            match theo.other(|id, now| RootIn::SavedRequests(SavedRequest { id, now, reader, op: SavedOp::Open { conversation } })) {
                Ok(Answer::Saved(SavedAnswer::Conversation(c))) => Ok(ok(json!({ "name": c.id, "markdown": markdown(&c), "session": c.id, "turns": c.turns.iter().map(turn_json).collect::<Vec<_>>() }))),
                Ok(_) => Err(wrong()),
                Err(_) => Err(refused(404, "No such conversation")),
            }
        }
        ["conversations", name] if delete => {
            let conversation = name.to_string();
            other(theo, |id, now| RootIn::SavedRequests(SavedRequest { id, now, reader, op: SavedOp::Delete { conversation } }))?;
            Ok(ok(json!({ "ok": true })))
        }
        ["export", name] if get => {
            let print = asked.param("format").is_some_and(|f| f == "print");
            let conversation = name.to_string();
            // The pages name an answer by its question; Theo by its place in the conversation.
            let turn = match (asked.param("question"), asked.param("whole").is_some_and(|w| w == "true")) {
                (Some(question), false) => {
                    let (reader, conversation) = (reader.clone(), conversation.clone());
                    match other(theo, |id, now| RootIn::SavedRequests(SavedRequest { id, now, reader, op: SavedOp::Open { conversation } }))? {
                        Answer::Saved(SavedAnswer::Conversation(c)) => c.turns.iter().position(|t| t.question.trim() == question.trim()).map(|at| at as u32),
                        _ => None,
                    }
                }
                _ => None,
            };
            let (extended, form) = (asked.param("extended").is_some_and(|e| e == "true"), if print { DocumentForm::Print } else { DocumentForm::Markdown });
            match other(theo, |id, now| RootIn::ExportRequests(ExportRequest { id, now, reader, conversation, turn, extended, form }))? {
                Answer::Saved(SavedAnswer::Document { filename, text }) if print => Ok(ok(json!({ "filename": filename, "markdown": text }))),
                Answer::Saved(SavedAnswer::Document { text, .. }) => Ok(Out::Text { body: text, kind: "text/markdown; charset=utf-8" }),
                _ => Err(wrong()),
            }
        }

        ["public", rest @ ..] => crate::door_public::answer(theo, asked, rest, &account, reader, get, post, delete),
        ["admin", rest @ ..] => crate::door_admin::answer(theo, asked, rest, &reader, get, post, put),
        ["costs"] if get => crate::door_owner::my_costs(theo, asked, &reader),
        _ => crate::door_library::answer(theo, asked, path, &account, reader, get, post, put, delete),
    }
}

/// Seconds since 1970 at the start of a `YYYY-MM-DD` day.
fn seconds_of(date: &str) -> Option<u64> {
    let mut parts = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    let y = if m <= 2 { y - 1 } else { y };
    let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    u64::try_from(days * 86_400).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_moments() {
        assert_eq!(day(0), "1970-01-01");
        assert_eq!(day(1_797_351_471), "2026-12-15");
        assert_eq!(moment(1_797_351_471), "2026-12-15T16:17:51");
        assert_eq!(seconds_of("1970-01-01"), Some(0));
        assert_eq!(seconds_of(&day(1_797_351_471)).map(day), Some("2026-12-15".to_string()));
        assert_eq!(seconds_of("2024-02-29").map(day), Some("2024-02-29".to_string()));
        assert_eq!(seconds_of("soon"), None);
    }
}
