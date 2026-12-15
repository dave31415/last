//! The owner's list of every public link. Kept apart from the rest of this part: it reads the
//! pages and changes nothing.

use alloc::string::ToString;
use alloc::vec::Vec;
use shared::{AllLinksReply, AllLinksRequest, OwnerLink};

use crate::{Kept, State, OWNER_ONLY};

fn line(kept: &Kept) -> OwnerLink {
    let turns = &kept.page.turns;
    OwnerLink {
        key: kept.key.clone(),
        title: kept.page.title.clone(),
        questions: turns.len() as u32,
        last: turns.last().map(|t| t.question.clone()).unwrap_or_default(),
        made: kept.page.made,
        views: kept.views,
        maker: kept.maker,
        // Who made a page is given as a number. This part keeps no names.
        name: None,
        example: kept.example,
        deleted: kept.page.deleted,
    }
}

/// Every link, newest first (of two made at the same moment, the later one first), for the owner only.
pub fn everyone(state: &State, request: AllLinksRequest) -> AllLinksReply {
    let result = if request.reader.owner {
        let mut all: Vec<&Kept> = state.pages.iter().rev().collect();
        all.sort_by_key(|k| core::cmp::Reverse(k.page.made));
        Ok(all.into_iter().map(line).collect())
    } else {
        Err(OWNER_ONLY.to_string())
    };
    AllLinksReply { id: request.id, result }
}
