//! The door's addresses for the pictures on a public page: what a map, a family tree or a
//! timeline that a visitor is looking at asks for. No sign-in.
//!
//! Nothing is decided here. An address becomes a request to Theo naming the page and what is
//! asked for; whether the page names it, and what a visitor is given of it, is decided inside
//! Theo (the parts `public_links/pages` and `public_links/lookups`). The reply is laid out by
//! the same code that lays out a signed-in reader's people, places and events (`door_names`).

use crate::core::Theo;
use crate::door_names::{laid_out, not_given};
use crate::http::{Asked, Out, ok, refused};
use shared::*;
use std::sync::Arc;
use system::RootIn;

/// Answers `/api/public/{key}/…` for a picture; None for any other address. `path` begins at the key.
pub fn answer(theo: &Arc<Theo>, asked: &Asked, path: &[&str]) -> Option<Result<Out, Out>> {
    let param = |name: &str| asked.param(name).unwrap_or_default();
    let list = |name: &str| param(name).split(',').map(str::to_string).collect::<Vec<_>>();
    let (key, wanted) = match path {
        [key, "places"] => (key, PictureData::Places { names: list("ids"), passage: param("ref") }),
        [key, "place", place] => (key, PictureData::Place(place.to_string())),
        [key, "person", who] => (key, PictureData::Family(who.to_string())),
        [key, "events"] => (key, PictureData::Events { names: list("ids"), periods: list("periods"), passage: param("ref") }),
        [key, "event", event] => (key, PictureData::Event(event.to_string())),
        _ => return None,
    };
    let op = LinkOp::Look { key: key.to_string(), wanted };
    Some(match theo.other(|id, now| RootIn::LinkRequests(LinkRequest { id, now, reader: None, op })) {
        Ok(Answer::Browse(found)) => laid_out(found, false).map(ok).ok_or_else(|| refused(500, "Theo gave the wrong kind of reply.")),
        Ok(_) => Err(refused(500, "Theo gave the wrong kind of reply.")),
        // Theo's own sentence says why; the pages tell the three apart by number.
        Err(why) if why == "No such page." => Err(refused(404, why)),
        Err(why) if why == "Not shown on this page." => Err(refused(403, why)),
        Err(why) => Err(not_given(why)),
    })
}
