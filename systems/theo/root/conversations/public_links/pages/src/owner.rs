//! The owner's list of every public link. Kept apart from the rest of this part: it reads the
//! links and changes nothing.

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use shared::{AllLinksReply, AllLinksRequest, OwnerLink};

use crate::{line, Kept, State, OWNER_ONLY};

fn owner_line(key: &str, kept: &Kept, state: &State) -> OwnerLink {
    let l = line(key, kept, &state.views);
    OwnerLink {
        key: l.key,
        title: l.title,
        questions: l.questions,
        last: l.last,
        made: l.made,
        views: l.views,
        maker: kept.maker,
        // Who made a page is given as a number. This part keeps no names.
        name: None,
        example: l.example,
        deleted: l.deleted,
    }
}

/// Every link, newest first (of two made in the same second, the later one first), for the owner only.
pub fn everyone(state: &State, request: AllLinksRequest) -> AllLinksReply {
    let result = if request.reader.owner {
        let mut all: Vec<(&String, &Kept)> = state.links.iter().collect();
        all.sort_by_key(|(_, k)| core::cmp::Reverse((k.made, k.order)));
        Ok(all.into_iter().map(|(key, k)| owner_line(key, k, state)).collect())
    } else {
        Err(OWNER_ONLY.to_string())
    };
    AllLinksReply { id: request.id, result }
}
