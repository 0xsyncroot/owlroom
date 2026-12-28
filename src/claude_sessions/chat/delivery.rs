//! What Claude Code says to the person about a message between two sessions:
//! one line in the conversation file. Claude gets longer words for the same,
//! which no person wrote, see [`is_from_a_person`].
//!
//! [`is_from_a_person`]: super::super::history::is_from_a_person

use super::super::clean_identity;
use super::super::history::clean_text;
use super::text::cap;
use super::{Body, DeliveryState};

/// `Cross-session message denied (recipient: @web). The recipient's …`
const SENT: &str = "Cross-session message";
/// `Held peer message — from … (peer claims name: web); preview: «…» — not …`
const CAME: &str = "Held peer message";

/// Longest text, in bytes.
const MAX_WHY: usize = 1024;

fn between<'a>(text: &'a str, from: &str, to: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(from)?;
    rest.split_once(to).map(|(inside, _)| inside)
}

/// The name of a session, not the address that stands there without one.
pub(super) fn name(of: Option<&str>) -> String {
    let name = of.map(|name| name.trim().trim_start_matches('@'));
    let name = name.filter(|name| !name.contains([':', '/', '\\']));
    clean_identity(name.unwrap_or_default())
}

/// `None` when `line` is about something else.
pub(super) fn read(line: &str) -> Option<Body> {
    if line.starts_with(CAME) {
        return Some(Body::Delivery {
            state: DeliveryState::Asks,
            session: name(between(line, "(peer claims name: ", ")")),
            text: cap(
                &clean_text(between(line, "«", "»").unwrap_or_default()),
                MAX_WHY,
            )
            .0,
        });
    }
    let what = line.strip_prefix(SENT)?;
    let (what, why) = what.split_once(" (recipient: ").unwrap_or((what, ""));
    let (to, why) = why.split_once(')').unwrap_or_default();
    let what = what.trim_start();
    let state = if what.starts_with("held") {
        DeliveryState::Held
    } else if what.starts_with("released") {
        DeliveryState::Released
    } else if what.starts_with("denied") {
        DeliveryState::Denied
    } else {
        DeliveryState::Lost
    };
    let why = why.trim_start_matches(['.', ' ']);
    let text = match state {
        DeliveryState::Lost if why.is_empty() => line,
        DeliveryState::Lost => why,
        _ => "",
    };
    Some(Body::Delivery {
        state,
        session: name(Some(to)),
        text: cap(&clean_text(text), MAX_WHY).0,
    })
}
