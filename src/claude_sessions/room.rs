//! Who joined stays in the team when the app is closed or the network is gone:
//! Claude and the others can still tag them, and they are told once they are
//! back. They leave by disconnecting, or when nobody has seen them for long.

use std::collections::HashSet;

use serde_json::Value;

use super::manager::ClaudeSessions;
use super::{Moment, Viewer};

const DAY_MS: u64 = 24 * 60 * 60 * 1000;
/// A long weekend is not leaving.
const STAYS_MS: u64 = 7 * DAY_MS;
const MOST_AWAY: usize = 200;
const MOST_TAGS: usize = 500;
/// So many tags are told to somebody who comes back. All of them have a dot.
const TOLD_AT_ONCE: usize = 3;

/// Somebody who joined and isn't connected now.
#[derive(Debug, Clone)]
pub(super) struct Away {
    pub viewer: Viewer,
    since_ms: u64,
    /// The sessions they had open when they were seen last.
    was_in: Vec<String>,
}

struct Tag {
    person: String,
    chat_session_id: String,
    payload: Value,
}

#[derive(Default)]
pub(super) struct Room {
    /// Whoever was seen last comes first.
    away: Vec<Away>,
    /// The latest one of each person in each session, oldest first.
    tags: Vec<Tag>,
}

impl Room {
    pub(super) fn away(&self, now_ms: u64) -> impl Iterator<Item = &Away> {
        let stays = move |one: &&Away| now_ms.saturating_sub(one.since_ms) < STAYS_MS;
        self.away.iter().filter(stays)
    }

    /// Whoever has no name can't be tagged, and without a pairing nobody could
    /// tell that it is them who come back.
    pub(super) fn keep(&mut self, viewer: Viewer, since_ms: u64, was_in: Vec<String>) {
        if viewer.name.is_empty() || viewer.pairing().is_empty() {
            return;
        }
        self.is_back(viewer.pairing());
        let at = self.away.partition_point(|one| one.since_ms > since_ms);
        let one = Away {
            viewer,
            since_ms,
            was_in,
        };
        self.away.insert(at, one);
        self.away.truncate(MOST_AWAY);
    }

    /// One pairing is one person, who may have another name by now.
    pub(super) fn is_back(&mut self, pairing: &str) {
        self.away.retain(|one| one.viewer.pairing() != pairing);
    }

    /// They are called `now`, and were known as `persons`.
    pub(super) fn renamed(&mut self, persons: &[String], now: &Viewer) {
        for one in &mut self.away {
            if one.viewer.is_same_guest(now) {
                one.viewer.look_like(now);
            }
        }
        for tag in &mut self.tags {
            if persons.contains(&tag.person) {
                tag.person = now.person();
            }
        }
    }

    /// Whoever isn't here and came through this pairing.
    pub(super) fn away_as(&self, pairing: &str) -> Option<&Viewer> {
        let mut away = self.away.iter().map(|one| &one.viewer);
        away.find(|viewer| viewer.pairing() == pairing)
    }

    fn forget(&mut self, pairing: &str) {
        self.is_back(pairing);
        let is_theirs = |tag: &Tag| {
            tag.person
                .split_once('\n')
                .is_some_and(|(p, _)| p == pairing)
        };
        self.tags.retain(|tag| !is_theirs(tag));
    }

    fn tagged(&mut self, person: String, chat_session_id: &str, payload: &Value) {
        let is_same = |tag: &Tag| tag.person == person && tag.chat_session_id == chat_session_id;
        self.tags.retain(|tag| !is_same(tag));
        if self.tags.len() >= MOST_TAGS {
            self.tags.remove(0);
        }
        self.tags.push(Tag {
            person,
            chat_session_id: chat_session_id.to_string(),
            payload: payload.clone(),
        });
    }
}

impl ClaudeSessions {
    /// These joined earlier and may be tagged from now on, each with the time
    /// (RFC 3339) they were seen last.
    pub fn expect_people(&self, people: Vec<(Viewer, String)>) {
        let now = Moment::now().ms;
        let mut people: Vec<(Viewer, u64)> = people
            .into_iter()
            .filter_map(|(viewer, seen)| {
                let seen = chrono::DateTime::parse_from_rfc3339(&seen).ok()?;
                Some((viewer, u64::try_from(seen.timestamp_millis()).ok()?))
            })
            .filter(|(_, seen)| now.saturating_sub(*seen) < STAYS_MS)
            .collect();
        people.sort_by_key(|(_, seen)| std::cmp::Reverse(*seen));
        // Who paired anew, on a new computer perhaps, is there under the same
        // name twice.
        let mut names = HashSet::new();
        people.retain(|(viewer, _)| names.insert(viewer.name.to_lowercase()));
        self.team.expect(people);
        self.team_changed();
    }

    /// Nobody can connect any more.
    pub fn room_closed(&self) {
        self.team.room(|room| room.away.clear());
        self.team_changed();
    }

    /// Whoever came through this pairing doesn't want to be tagged any more.
    pub fn left_for_good(&self, pairing: &str) {
        if pairing.is_empty() {
            return;
        }
        self.team.room(|room| room.forget(pairing));
        self.team.drop_connections(pairing);
        self.team_changed();
    }

    pub(super) fn keep_tag(&self, who: &Viewer, chat_session_id: &str, payload: &Value) {
        let person = who.person();
        self.team
            .room(|room| room.tagged(person, chat_session_id, payload));
    }

    /// The latest tags that this person hasn't looked at, oldest first: they
    /// may have been away, or their network was gone without a word.
    pub(super) fn tags_waiting_for(&self, viewer: &Viewer) -> Vec<Value> {
        let person = viewer.person();
        let tags: Vec<(String, Value)> = self.team.room(|room| {
            let of = room.tags.iter().filter(|tag| tag.person == person);
            of.map(|tag| (tag.chat_session_id.clone(), tag.payload.clone()))
                .collect()
        });
        let mut waiting: Vec<Value> = tags
            .into_iter()
            .filter(|(id, _)| self.hub.is_tagged(id, viewer))
            .filter(|(id, _)| viewer.is_local() || self.is_shared(id))
            .map(|(_, payload)| payload)
            .collect();
        waiting.drain(..waiting.len().saturating_sub(TOLD_AT_ONCE));
        waiting
    }

    /// Those away whom everybody may know, by the id of their last connection:
    /// they were in a session that is shared.
    pub(super) fn known_away(&self) -> HashSet<String> {
        // Not while the team is locked: this asks about sessions.
        let away: Vec<Away> = self.team.room(|room| room.away.clone());
        away.into_iter()
            .filter(|one| one.was_in.iter().any(|id| self.is_shared(id)))
            .map(|one| one.viewer.id)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guest(id: &str, pairing: &str, name: &str) -> Viewer {
        Viewer::new(id, name, "").paired_as(pairing.to_string())
    }

    fn names(room: &Room, now: u64) -> Vec<&str> {
        room.away(now).map(|one| one.viewer.name.as_str()).collect()
    }

    #[test]
    fn who_left_stays_for_a_week() {
        let mut room = Room::default();
        room.keep(guest("1", "a", "Mai"), DAY_MS, Vec::new());
        room.keep(guest("2", "b", "Hieu"), 3 * DAY_MS, Vec::new());
        room.keep(guest("3", "c", ""), DAY_MS, Vec::new());
        room.keep(guest("4", "", "Phone"), DAY_MS, Vec::new());
        assert_eq!(names(&room, 4 * DAY_MS), ["Hieu", "Mai"]);
        assert_eq!(names(&room, 8 * DAY_MS), ["Hieu"]);
        // Under another name: still one person.
        room.keep(guest("5", "b", "Hieu Tran"), 4 * DAY_MS, Vec::new());
        assert_eq!(names(&room, 4 * DAY_MS), ["Hieu Tran", "Mai"]);
        room.is_back("b");
        assert_eq!(names(&room, 4 * DAY_MS), ["Mai"]);
    }

    #[test]
    fn it_never_grows_without_end() {
        let mut room = Room::default();
        for n in 0..MOST_AWAY + 5 {
            let pairing = format!("p{n}");
            room.keep(guest("1", &pairing, "A"), n as u64, Vec::new());
        }
        assert_eq!(room.away.len(), MOST_AWAY);
        assert_eq!(room.away[0].since_ms, MOST_AWAY as u64 + 4, "the latest");
        for n in 0..MOST_TAGS + 5 {
            room.tagged("p\na".into(), &format!("s{n}"), &Value::Null);
        }
        assert_eq!(room.tags.len(), MOST_TAGS);
        room.tagged("p\na".into(), "s100", &Value::Null);
        assert_eq!(room.tags.len(), MOST_TAGS, "one for each session");
        room.tagged("pp\na".into(), "s1", &Value::Null);
        room.forget("p");
        assert_eq!(room.tags.len(), 1, "of nobody else");
    }
}
