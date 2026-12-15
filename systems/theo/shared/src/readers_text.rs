// Pure helpers on text: hashing tokens, making codes from random bytes, the rules for usernames,
// passwords and sign-up answers.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

// ---------------------------------------------------------------- SHA-256

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74,
    0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d,
    0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e,
    0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5,
    0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// The SHA-256 hash of a text, as 64 hex digits. Used for sign-in tokens and invitation codes,
/// so that only the hash is kept. (Passwords are hashed outside, by a slower method.)
pub fn sha256_hex(text: &str) -> String {
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut data: Vec<u8> = text.as_bytes().to_vec();
    let bits = (data.len() as u64) * 8;
    data.push(0x80);
    while data.len() % 64 != 56 {
        data.push(0);
    }
    data.extend_from_slice(&bits.to_be_bytes());
    for block in data.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([block[4 * i], block[4 * i + 1], block[4 * i + 2], block[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

// ---------------------------------------------------------------- codes from random bytes

/// Invitation codes and reset passwords use 31 characters without look-alikes (no 0/O, 1/I/L).
pub const CODE_ALPHABET: &str = "23456789ABCDEFGHJKMNPQRSTUVWXYZ";

fn pick(random: &[u8], count: usize, alphabet: &[u8]) -> Option<String> {
    if random.len() < count {
        return None;
    }
    Some(random[..count].iter().map(|b| alphabet[*b as usize % alphabet.len()] as char).collect())
}

/// A sign-in token: 43 characters from 32 random bytes.
pub fn token_from(random: &[u8]) -> Option<String> {
    const URL: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    if random.len() < 32 {
        return None;
    }
    let mut out = String::new();
    let mut acc: u32 = 0;
    let mut bits = 0;
    for b in &random[..32] {
        acc = (acc << 8) | *b as u32;
        bits += 8;
        while bits >= 6 {
            bits -= 6;
            out.push(URL[((acc >> bits) & 63) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(URL[((acc << (6 - bits)) & 63) as usize] as char);
    }
    Some(out)
}

/// An invitation code such as 7KQM-X4TP, from 8 random bytes.
pub fn invite_code_from(random: &[u8]) -> Option<String> {
    let raw = pick(random, 8, CODE_ALPHABET.as_bytes())?;
    Some(format!("{}-{}", &raw[..4], &raw[4..]))
}

/// A password to give someone: four groups of four, from 16 random bytes.
pub fn password_from(random: &[u8]) -> Option<String> {
    let raw = pick(random, 16, CODE_ALPHABET.to_lowercase().as_bytes())?;
    Some(format!("{}-{}-{}-{}", &raw[..4], &raw[4..8], &raw[8..12], &raw[12..]))
}

/// An invitation code as typed (any case, with or without the dash or spaces) in its stored form.
pub fn plain_code(code: &str) -> String {
    code.chars().filter(|c| !c.is_whitespace() && *c != '-').collect::<String>().to_uppercase()
}

// ---------------------------------------------------------------- usernames and names

/// A new account's username and name, tidied, or what to tell the person.
pub fn check_username_and_name(username: &str, name: &str) -> Result<(String, String), String> {
    let username = username.trim().to_string();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let length = username.chars().count();
    if !(2..=80).contains(&length) || username.chars().any(char::is_whitespace) {
        return Err("Choose a username (or your email address) without spaces.".to_string());
    }
    if name.is_empty() {
        return Err("Please give your name.".to_string());
    }
    Ok((username, name))
}

/// Whether a text looks like an email address: something@something.something, no spaces.
pub fn is_email(text: &str) -> bool {
    if text.chars().any(char::is_whitespace) || text.matches('@').count() != 1 {
        return false;
    }
    let (local, domain) = text.split_once('@').unwrap_or(("", ""));
    match domain.rfind('.') {
        Some(dot) => !local.is_empty() && dot > 0 && dot + 1 < domain.len(),
        None => false,
    }
}

// ---------------------------------------------------------------- passwords

pub const SHORTEST_PASSWORD: usize = 10;
pub const TOO_EASY: &str = "That password is too easy to guess. Avoid common words, your own name and runs like 12345; a few unrelated words work well.";
/// What the commonest passwords are made of. A password may hold them, but they don't count towards it.
const COMMON: [&str; 62] = [
    "password", "passw0rd", "p@ssword", "p@ssw0rd", "passwort", "qwerty", "letmein", "welcome", "iloveyou", "trustno1", "changeme", "whatever", "computer",
    "internet", "administrator", "admin", "login", "master", "default", "secret", "monkey", "dragon", "shadow", "sunshine", "princess", "superman", "batman",
    "pokemon", "starwars", "football", "baseball", "basketball", "soccer", "hockey", "michael", "jennifer", "jordan", "summer", "winter", "spring", "autumn",
    "flower", "freedom", "america", "jesus", "christ", "church", "bible", "theology", "theo", "1q2w3e4r5t", "1q2w3e4r", "q1w2e3r4t5", "q1w2e3r4", "1qaz", "2wsx",
    "3edc", "zaq1", "xsw2", "qazwsx", "edcrfv", "",
];
const ROWS: [&str; 3] = ["abcdefghijklmnopqrstuvwxyz", "01234567890", "qwertyuiopasdfghjklzxcvbnm"];
const RUN: usize = 4;

fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The text with its runs taken out: characters in the order of the alphabet, of the digits or of
/// the keyboard, either way.
fn without_runs(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let rows: Vec<String> = ROWS.iter().map(|r| r.to_string()).chain(ROWS.iter().map(|r| r.chars().rev().collect())).collect();
    let in_a_row = |piece: &[char]| {
        let piece: String = piece.iter().collect();
        rows.iter().any(|r| r.contains(&piece))
    };
    let (mut out, mut at) = (String::new(), 0);
    while at < chars.len() {
        let mut end = at + 1;
        while end < chars.len() && in_a_row(&chars[at..=end]) {
            end += 1;
        }
        if end - at >= RUN {
            at = end;
        } else {
            out.push(chars[at]);
            at += 1;
        }
    }
    out
}

/// Refuses a password that is short, or that has little in it besides common words, the person's
/// own username and name, and runs.
pub fn check_password(password: &str, username: &str, name: &str) -> Result<(), String> {
    if password.chars().count() < SHORTEST_PASSWORD {
        return Err(format!("Choose a password of at least {SHORTEST_PASSWORD} characters."));
    }
    let own_text = format!("{username} {name}").to_lowercase();
    let mut words: Vec<String> = own_text.split(|c: char| !word_char(c) || c == '_').filter(|w| w.chars().count() >= 4).map(str::to_string).collect();
    words.extend(COMMON.iter().filter(|w| !w.is_empty()).map(|w| w.to_string()));
    words.sort_by(|a, b| b.chars().count().cmp(&a.chars().count()).then(a.cmp(b)));
    words.dedup();
    let mut left = password.to_lowercase();
    for word in &words {
        left = left.replace(word.as_str(), " ");
    }
    let left: Vec<char> = without_runs(&left).chars().filter(|c| c.is_alphanumeric()).collect();
    let mut distinct = left.clone();
    distinct.sort_unstable();
    distinct.dedup();
    if left.len() < 5 || distinct.len() < 4 {
        return Err(TOO_EASY.to_string());
    }
    Ok(())
}

// ---------------------------------------------------------------- the sign-up answer

pub const DEFAULT_QUESTION: &str = "What street is the church on?";
/// The most words in an answer: room for a full address, not a list of guesses.
pub const ANSWER_WORDS: usize = 10;
/// Words that name a kind of street, ignored when checking an answer.
const STREET_WORDS: [&str; 22] = [
    "street", "st", "str", "avenue", "ave", "av", "road", "rd", "lane", "ln", "drive", "dr", "boulevard", "blvd", "way", "place", "pl", "court", "ct", "terrace",
    "ter", "",
];

fn is_street_word(word: &str) -> bool {
    !word.is_empty() && STREET_WORDS.contains(&word)
}

/// How many words a text has.
pub fn word_count(text: &str) -> usize {
    text.split(|c: char| !word_char(c)).filter(|w| !w.is_empty()).count()
}

fn plain(answer: &str) -> String {
    let lowered: String = answer.to_lowercase().chars().map(|c| if word_char(c) || c.is_whitespace() { c } else { ' ' }).collect();
    let mut words: Vec<&str> = lowered.split_whitespace().collect();
    while words.len() > 1 && is_street_word(words[words.len() - 1]) {
        words.pop();
    }
    words.join(" ")
}

/// Whether what was given contains the answer, as whole words: any case, punctuation and spacing,
/// with or without "Street", "St." and the like, so a full address is right too. Never right in
/// more than ANSWER_WORDS words.
pub fn answer_matches(given: &str, expected: &str) -> bool {
    let (want, said) = (plain(expected), plain(given));
    if want.is_empty() || word_count(given) > ANSWER_WORDS {
        return false;
    }
    let boundary = |c: Option<char>| c.is_none_or(|c| !word_char(c));
    let mut from = 0;
    while let Some(found) = said[from..].find(&want) {
        let start = from + found;
        let end = start + want.len();
        if boundary(said[..start].chars().next_back()) {
            let rest = &said[end..];
            if boundary(rest.chars().next()) {
                return true;
            }
            // "mainstreet" is Main Street too
            let glued: String = rest.chars().take_while(|c| word_char(*c)).collect();
            if is_street_word(&glued) {
                return true;
            }
        }
        from = start + said[start..].chars().next().map_or(1, char::len_utf8);
    }
    false
}
