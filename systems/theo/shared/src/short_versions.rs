// short_versions.

use alloc::string::String;
use alloc::vec::Vec;

use crate::{ConversationId, Reader};

/// An answer to be shortened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
    pub answer: String,
    /// A word about who it is for, from the reader's settings.
    pub audience: String,
    /// Which saved answer it is, so the short version can be kept with it.
    pub kept_with: Option<(ConversationId, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryAnswer {
    pub text: String,
    /// Citations in the short version that the original did not have.
    pub unknown_citations: Vec<String>,
}
crate::stored!(struct SummaryAnswer { text, unknown_citations });
