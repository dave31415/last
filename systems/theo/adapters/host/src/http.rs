//! The plumbing between a browser and the door: reading a request, sending back JSON, a file from
//! the built front end, or a stream of lines that stays open while an answer is written.

use crate::core::Theo;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tiny_http::{Header, Method, Request, Response, Server};

/// The browser's cookie that holds its sign-in token.
pub const COOKIE: &str = "theo_session";
/// Largest request body read.
const MOST_BODY: u64 = 256 * 1024;

/// A request, as the door sees it.
pub struct Asked {
    pub method: Method,
    /// The path's pieces, with `%xx` undone: `/api/node/wcf.1` is `["api", "node", "wcf.1"]`.
    pub path: Vec<String>,
    pub query: String,
    /// The body as JSON; `Null` when there is none or it is not JSON.
    pub body: Value,
    /// The sign-in token from the cookie.
    pub token: Option<String>,
    /// The address the request came from.
    pub address: String,
    /// The name the browser called this server by (its `Host` header), or "".
    pub host: String,
    /// `http` or `https`: as a proxy in front says it was asked (`X-Forwarded-Proto`), else `http`.
    pub scheme: String,
}

impl Asked {
    /// One value of the query string.
    pub fn param(&self, name: &str) -> Option<String> {
        self.query.split('&').filter_map(|p| p.split_once('=')).find(|(n, _)| *n == name).map(|(_, v)| unescape(v, true))
    }
    /// A text field of the body, or "".
    pub fn text(&self, name: &str) -> String {
        self.body[name].as_str().unwrap_or("").to_string()
    }
}

/// What the door gives back.
pub enum Out {
    Json { status: u16, body: Value, cookie: Option<String> },
    /// A document to download or show, with its type.
    Text { body: String, kind: &'static str },
    /// A Markdown file to save, under this name.
    Download { body: String, filename: String },
    /// A page of HTML made here (a public page), with its own status and headers.
    Html { status: u16, body: String, headers: Vec<(&'static str, &'static str)> },
    /// Lines sent as they are made: the function is called again and again; `Some("")` means
    /// nothing yet, `None` means the end.
    Lines(Box<dyn FnMut() -> Option<String> + Send>),
    /// Not one of the door's addresses: the front end's files answer.
    Page,
}

pub fn ok(body: Value) -> Out {
    Out::Json { status: 200, body, cookie: None }
}
/// A refusal the door makes itself, worded for the reader, with its status as given. The
/// original's pages read the reason from `detail`.
pub fn refused(status: u16, why: impl Into<String>) -> Out {
    Out::Json { status, body: json!({ "detail": why.into() }), cookie: None }
}

/// An address under `/api/` the original has no route for: as the original's server answers it,
/// 404 to a GET (its pages' catch-all refuses `/api/` paths) and 405 to anything else.
pub fn no_such_address(get: bool) -> Out {
    if get { refused(404, "Not Found") } else { refused(405, "Method Not Allowed") }
}

/// A refusal passed on from one of Theo's parts, with the status the original gives that
/// sentence (see `status.rs`). Only these are looked up: a sentence the door words itself keeps
/// the status it is given, whatever it begins with.
pub fn theo_refused(why: impl Into<String>) -> Out {
    let why = why.into();
    refused(crate::status::of(&why), why)
}

fn unescape(raw: &str, plus: bool) -> String {
    let (bytes, mut out, mut i) = (raw.as_bytes(), Vec::new(), 0);
    while i < bytes.len() {
        match bytes[i] {
            b'+' if plus => out.push(b' '),
            b'%' if i + 3 <= bytes.len() => match raw.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                Some(b) => { out.push(b); i += 2; }
                None => out.push(b'%'),
            },
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A file name as a URL's path writes it (Python's `urllib.parse.quote`).
fn quote(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"_.-~/".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("a header")
}

fn kind_of(file: &Path) -> &'static str {
    match file.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" | "webmanifest" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Where the built front end is, if there is one; without it the host's own small page is shown.
pub struct Site {
    pub web: Option<PathBuf>,
}

pub fn serve(theo: Arc<Theo>, site: Site, address: &str, threads: usize, door: fn(&Arc<Theo>, &Asked) -> Out) -> Result<(), String> {
    let server = Arc::new(Server::http(address).map_err(|e| format!("could not listen on {address}: {e}"))?);
    println!("theo: listening on http://{address}");
    let site = Arc::new(site);
    let workers: Vec<_> = (0..threads).map(|_| {
        let (server, theo, site) = (server.clone(), theo.clone(), site.clone());
        std::thread::spawn(move || {
            while let Ok(request) = server.recv() {
                handle(&theo, &site, request, door);
            }
        })
    }).collect();
    for w in workers {
        let _ = w.join();
    }
    Ok(())
}

/// The proxies whose word is taken for where a request came from, as the original's server
/// (uvicorn) takes it: `FORWARDED_ALLOW_IPS`, a list of addresses or `*`; by default only this
/// machine. The original runs behind Caddy with `*`.
fn trusted(peer: &str) -> bool {
    let allowed = std::env::var("FORWARDED_ALLOW_IPS").unwrap_or_else(|_| "127.0.0.1".into());
    allowed.split(',').map(str::trim).any(|a| a == "*" || a == peer)
}

/// Where a request came from: the address that connected, or, when that is a trusted proxy, the
/// one it says it was asked by (`X-Forwarded-For`, read as uvicorn reads it); and the scheme.
fn client(peer: &str, request: &Request) -> (String, String) {
    let headers = |name: &'static str| request.headers().iter().filter(|h| h.field.equiv(name)).map(|h| h.value.as_str().to_string()).collect::<Vec<_>>();
    if !trusted(peer) {
        return (peer.to_string(), "http".into());
    }
    let scheme = headers("X-Forwarded-Proto").first().map(|p| p.trim().to_string()).filter(|p| p == "http" || p == "https").unwrap_or_else(|| "http".into());
    let forwarded = headers("X-Forwarded-For").join(", ");
    if forwarded.is_empty() {
        return (peer.to_string(), scheme);
    }
    let hosts: Vec<String> = forwarded.split(',').map(|h| host_of(h.trim())).collect();
    let always = std::env::var("FORWARDED_ALLOW_IPS").is_ok_and(|a| a.split(',').any(|x| x.trim() == "*"));
    let chosen = if always { hosts[0].clone() } else { hosts.iter().rev().find(|h| !trusted(h)).unwrap_or(&hosts[0]).clone() };
    (if chosen.is_empty() { peer.to_string() } else { chosen }, scheme)
}

/// An address without its port: `1.2.3.4:56` and `[2001:db8::1]:56` as uvicorn reads them.
fn host_of(value: &str) -> String {
    if let Some(rest) = value.strip_prefix('[') {
        return rest.split(']').next().unwrap_or(rest).to_string();
    }
    match value.split_once(':') {
        Some((host, port)) if !port.contains(':') && port.parse::<u16>().is_ok() => host.to_string(),
        _ => value.to_string(),
    }
}

fn handle(theo: &Arc<Theo>, site: &Site, mut request: Request, door: fn(&Arc<Theo>, &Asked) -> Out) {
    let (path, query) = request.url().split_once('?').map(|(p, q)| (p.to_string(), q.to_string())).unwrap_or((request.url().to_string(), String::new()));
    let token = request.headers().iter().find(|h| h.field.equiv("Cookie")).and_then(|h| {
        h.value.as_str().split(';').filter_map(|c| c.trim().split_once('=')).find(|(name, _)| *name == COOKIE).map(|(_, v)| v.to_string())
    });
    let peer = request.remote_addr().map(|a| a.ip().to_string()).unwrap_or_else(|| "?".into());
    let (address, scheme) = client(&peer, &request);
    let mut body = String::new();
    let read = request.as_reader().take(MOST_BODY).read_to_string(&mut body);
    let asked = Asked {
        method: request.method().clone(),
        path: path.split('/').filter(|p| !p.is_empty()).map(|p| unescape(p, false)).collect(),
        query,
        body: if read.is_ok() { serde_json::from_str(&body).unwrap_or(Value::Null) } else { Value::Null },
        token,
        address,
        host: request.headers().iter().find(|h| h.field.equiv("Host")).map(|h| h.value.as_str().to_string()).unwrap_or_default(),
        scheme,
    };
    match door(theo, &asked) {
        Out::Json { status, body, cookie } => {
            let mut response = Response::from_string(body.to_string()).with_status_code(status).with_header(header("Content-Type", "application/json")).with_header(header("Cache-Control", "no-store"));
            if let Some(cookie) = cookie {
                response = response.with_header(header("Set-Cookie", &cookie));
            }
            let _ = request.respond(response);
        }
        Out::Text { body, kind } => {
            let _ = request.respond(Response::from_string(body).with_header(header("Content-Type", kind)).with_header(header("Cache-Control", "no-store")));
        }
        Out::Download { body, filename } => {
            // As the original: a plain name for old browsers, and the whole name in UTF-8.
            let plain: String = filename.chars().map(|c| if c.is_ascii() && c != '"' { c } else { '_' }).collect();
            let disposition = format!("attachment; filename=\"{plain}\"; filename*=UTF-8''{}", quote(&filename));
            let response = Response::from_string(body).with_header(header("Content-Type", "text/markdown; charset=utf-8")).with_header(header("Content-Disposition", &disposition)).with_header(header("Cache-Control", "no-store"));
            let _ = request.respond(response);
        }
        Out::Html { status, body, headers } => {
            let response = headers.iter().fold(Response::from_string(body).with_status_code(status).with_header(header("Content-Type", "text/html; charset=utf-8")), |r, (name, value)| r.with_header(header(name, value)));
            let _ = request.respond(response);
        }
        Out::Lines(mut next) => {
            // Written straight to the connection and pushed out line by line, so that the browser
            // sees each piece as it is made. Each write is one chunk, and an empty chunk marks the
            // end, so the browser knows the answer is over without the connection having to close.
            let mut to = request.into_writer();
            if to.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nCache-Control: no-store\r\nX-Accel-Buffering: no\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n").and_then(|_| to.flush()).is_err() {
                return;
            }
            while let Some(lines) = next() {
                if lines.is_empty() {
                    std::thread::sleep(std::time::Duration::from_millis(120));
                    continue;
                }
                // A browser that has gone away ends the stream here; the answer carries on in Theo.
                if write!(to, "{:x}\r\n{lines}\r\n", lines.len()).and_then(|_| to.flush()).is_err() {
                    return;
                }
            }
            let _ = to.write_all(b"0\r\n\r\n").and_then(|_| to.flush());
        }
        Out::Page => page(site, &asked, request),
    }
}

/// A file of the built front end, or its first page for any other address (the pages find their
/// own way from the address). Without a front end, the host's own page.
fn page(site: &Site, asked: &Asked, request: Request) {
    if asked.method != Method::Get {
        // As the original: these addresses are only for reading.
        let _ = request.respond(Response::from_string(json!({ "detail": "Method Not Allowed" }).to_string()).with_status_code(405).with_header(header("Content-Type", "application/json")).with_header(header("Allow", "GET")));
        return;
    }
    let Some(web) = &site.web else {
        let _ = request.respond(Response::from_string(crate::own_page::PAGE).with_header(header("Content-Type", "text/html; charset=utf-8")));
        return;
    };
    let wanted = asked.path.iter().filter(|p| *p != ".." && !p.contains('/') && !p.contains('\\')).fold(web.clone(), |at, piece| at.join(piece));
    let safe = asked.path.iter().all(|p| p != ".." && !p.contains('/') && !p.contains('\\'));
    // A file of assets/ that is not there is not found, as in the original; any other address
    // that is not a file is the first page, which finds its own way from the address.
    if asked.path.first().is_some_and(|p| p == "assets") && !(safe && wanted.is_file()) {
        let _ = request.respond(Response::from_string(json!({ "detail": "Not Found" }).to_string()).with_status_code(404).with_header(header("Content-Type", "application/json")));
        return;
    }
    let (file, hashed) = if safe && !asked.path.is_empty() && wanted.is_file() { (wanted, asked.path[0] == "assets") } else { (web.join("index.html"), false) };
    match std::fs::read(&file) {
        Ok(bytes) => {
            // Files under assets/ carry a hash of their content in their names, so they never change.
            let cache = if hashed { "public, max-age=31536000, immutable" } else { "no-cache" };
            let _ = request.respond(Response::from_data(bytes).with_header(header("Content-Type", kind_of(&file))).with_header(header("Cache-Control", cache)));
        }
        Err(_) => {
            let _ = request.respond(Response::from_string("Not found").with_status_code(404));
        }
    }
}
