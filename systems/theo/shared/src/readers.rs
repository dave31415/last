// readers: placeholders.
//
// Readers is built separately in systems/readers, with its own shared crate. These stand in for
// its border here until the two are joined; the real types are there.

use alloc::string::String;

use crate::Reader;

/// A request about getting in: sign in, sign out, sign up, accept an invitation, whose is this token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInRequest {
    pub id: u64,
    pub now: u64,
    pub what: String,
}

/// A request about the people and their limits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeopleRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
    pub what: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeopleAnswer {
    Reader(Reader),
    Text(String),
}
