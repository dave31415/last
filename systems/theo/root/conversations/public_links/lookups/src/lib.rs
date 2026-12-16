#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

// The pictures on a public page: the maps, family trees and timelines its answers draw, and what
// each lets a visitor look up. Nothing else in the library can be reached from a public page.
// What the page names is worked out in `named`; what is then given, and what is left out of it,
// is decided here. The library is never told that a visitor is asking.

mod named;
mod ports;
pub use ports::{In, Out};

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use shared::{pictures_in, BrowseAnswer, Library, LookReply, Marks, PictureData, Reader, Reference};

const REFUSED: &str = "Not shown on this page.";

/// A visitor is nobody: they are shown what a reader who is not the owner is shown, and no more.
const VISITOR: Reader = Reader { id: 0, owner: false };

pub struct State;
shared::stored!(struct State;);

impl Default for State {
    fn default() -> Self {
        State
    }
}

fn tidy(names: Vec<String>) -> Vec<String> {
    names.into_iter().map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect()
}

/// The passages a request names, read strictly, as an author writes them ("Acts 13; 14:1-7" is
/// two). What cannot be read is refused with the reason.
fn passages(written: &str, library: &dyn Library) -> Result<Vec<Reference>, String> {
    if written.trim().is_empty() { Ok(Vec::new()) } else { library.references(written) }
}

/// What a visitor's picture asked for, if every bit of it is something the page's pictures name.
fn answer(answers: &[String], wanted: PictureData, library: &dyn Library) -> Result<BrowseAnswer, String> {
    let ok = named::named(&pictures_in(answers.iter().map(String::as_str)), library);
    let strangers = |asked: &[String], known: &BTreeSet<String>| asked.iter().any(|n| !known.contains(&n.to_lowercase()));
    let off_page = |asked: &str, known: &BTreeSet<String>| !asked.is_empty() && !known.contains(asked);
    let on_page = |asked: &str, known: &BTreeSet<String>| if known.contains(&asked.to_lowercase()) { Ok(()) } else { Err(REFUSED.to_string()) };
    // The works kept from a visitor, by where they are in the library. Something from a work is
    // given only if both allow it: the marks it came with, and the work's own entry.
    let kept_back: Vec<String> = library.works().into_iter().filter(|w| !w.marks.shown_to(&VISITOR)).map(|w| w.place).collect();
    let may_see = |marks: &Marks, work: &str| marks.shown_to(&VISITOR) && !kept_back.iter().any(|k| k == work);
    match wanted {
        PictureData::Places { names, passage: written } => {
            let (names, on) = (tidy(names), written.trim());
            if strangers(&names, &ok.places) || off_page(on, &ok.place_passages) {
                return Err(REFUSED.to_string());
            }
            if names.is_empty() && on.is_empty() {
                return Err("Give ids or ref".to_string());
            }
            let (places, missing) = shared::gather_places(library, &names, &passages(&written, library)?);
            Ok(BrowseAnswer::Map { places, missing })
        }
        PictureData::Events { names, periods, passage: written } => {
            let (names, periods, on) = (tidy(names), tidy(periods), written.trim());
            if strangers(&names, &ok.events) || strangers(&periods, &ok.events) || off_page(on, &ok.event_passages) {
                return Err(REFUSED.to_string());
            }
            if names.is_empty() && periods.is_empty() && on.is_empty() {
                return Err("Give ids, periods, ref, q, or from and to".to_string());
            }
            // No search by words and no span of years: those would look up anything.
            Ok(BrowseAnswer::Timeline(shared::gather_timeline(library, &names, &periods, &passages(&written, library)?, "", None, None)))
        }
        PictureData::Family(who) => {
            on_page(&who, &ok.people)?;
            library.family_of(who.trim()).map(BrowseAnswer::Family).ok_or_else(|| format!("No person '{who}'"))
        }
        PictureData::Place(place) => {
            on_page(&place, &ok.places)?;
            let mut found = library.place_detail(place.trim()).ok_or_else(|| format!("No place '{place}'"))?;
            found.entries.retain(|e| may_see(&e.marks, &e.work));
            Ok(BrowseAnswer::Place(found))
        }
        PictureData::Event(event) => {
            on_page(&event, &ok.events)?;
            let mut found = library.event_full(event.trim()).ok_or_else(|| format!("No event '{event}'"))?;
            if let Some(sources) = &mut found.sources {
                sources.retain(|s| may_see(&s.marks, &s.work));
            }
            Ok(BrowseAnswer::Event(found))
        }
    }
}

pub fn step(state: State, msg: In, library: &dyn Library) -> (State, Vec<Out>) {
    let In::Requests(request) = msg;
    let result = answer(&request.answers, request.wanted, library);
    (state, vec![Out::RequestsReply(LookReply { id: request.id, result })])
}
