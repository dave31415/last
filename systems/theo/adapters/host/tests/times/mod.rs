//! Every time the door gives is in the original's form, `2026-12-15T16:17:51+00:00` (Python's
//! `datetime.now(timezone.utc).isoformat()`, with or without its microseconds): a browser reads a
//! time with no zone as its own local time, which puts "how long ago" and the day beside a
//! reader's feedback off by the browser's distance from UTC.
//!
//! Each test file of the host checks every reply it is given with `check`, so every address those
//! tests call is held to it. One copy, used by all, because it is one promise of the door's.

use serde_json::Value;

/// The fields that hold a time in the original's replies. Each, when it is a text and not empty,
/// must be a time in the original's form. (`seen` holds one for each thing the owner looks at.)
const TIME_FIELDS: [&str; 5] = ["at", "created", "last_seen", "deleted", "seen"];

/// `2026-12-15T16:17:51+00:00`, or the same with `.123456` before the offset.
pub fn in_the_originals_form(s: &str) -> bool {
    let b = s.as_bytes();
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    let stem = b.len() >= 25 && digits(0..4) && b[4] == b'-' && digits(5..7) && b[7] == b'-' && digits(8..10) && b[10] == b'T'
        && digits(11..13) && b[13] == b':' && digits(14..16) && b[16] == b':' && digits(17..19);
    stem && match &s[19..] {
        "+00:00" => true,
        rest => rest.len() == 13 && rest.starts_with('.') && rest[1..7].bytes().all(|c| c.is_ascii_digit()) && &rest[7..] == "+00:00",
    }
}

/// Something that begins as a date and a time does.
fn looks_like_a_time(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 13 && b[..4].iter().all(u8::is_ascii_digit) && b[4] == b'-' && b[7] == b'-' && b[10] == b'T'
}

/// Panics, naming the time and the address, if any time in `reply` is not in the original's form.
pub fn check(path: &str, reply: &Value) {
    walk(path, reply, false);
}

fn walk(path: &str, v: &Value, a_time_field: bool) {
    match v {
        Value::String(s) => {
            if (a_time_field && !s.is_empty()) || looks_like_a_time(s) {
                assert!(in_the_originals_form(s), "{path} gave the time {s:?}, not in the original's form (2026-12-15T16:17:51+00:00)");
            }
        }
        Value::Array(items) => items.iter().for_each(|i| walk(path, i, a_time_field)),
        Value::Object(fields) => fields.iter().for_each(|(k, f)| walk(path, f, a_time_field || TIME_FIELDS.contains(&k.as_str()))),
        _ => {}
    }
}

#[test]
fn the_form_itself() {
    assert!(in_the_originals_form("2026-12-15T16:17:51+00:00"));
    assert!(in_the_originals_form("2026-12-15T16:17:51.123456+00:00"));
    assert!(!in_the_originals_form("2026-12-15T16:17:51"));
    assert!(!in_the_originals_form("2026-12-15T16:17:51Z"));
    assert!(!in_the_originals_form("2026-12-15 16:17:51+00:00"));
    assert!(std::panic::catch_unwind(|| check("/x", &serde_json::json!({ "people": [{ "created": "2026-12-15T16:17:51" }] }))).is_err());
    assert!(std::panic::catch_unwind(|| check("/x", &serde_json::json!({ "at": "yesterday" }))).is_err());
    check("/x", &serde_json::json!({ "seen": { "answers": "" }, "deleted": null, "date": "2026-12-15", "at": "2026-12-15T16:17:51+00:00" }));
}
