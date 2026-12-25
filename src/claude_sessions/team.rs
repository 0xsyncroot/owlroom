//! The people at this machine: whoever sits here and everybody who is
//! connected. They all see the same colours and the same list.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::broadcast;

use super::activity::ACTIVITY_EVENT;
use super::manager::{ClaudeSessions, lock};
use super::overview::OVERVIEW_EVENT;
use super::room::Room;
use super::team_names::{free_color, unique_name};
use super::{LiveSession, Moment, Viewer};
use crate::model::Person;

pub const TEAM_EVENT: &str = "claude-team";
pub const TAGGED_EVENT: &str = "claude-session-tagged";
pub(super) const CHANGED_EVENT: &str = "claude-session-changed";

/// The tags this person was told of, on the side of whoever is tagged. The
/// other machine tells one at once, and again after each connection for as long
/// as they haven't looked.
#[derive(Debug, Default)]
pub struct TagsTold(HashMap<String, u64>);

impl TagsTold {
    /// Call it once for each: from then on this one is known.
    pub fn is_new(&mut self, payload: &Value) -> bool {
        // An older machine tells each one once, and doesn't say when it was.
        let Some(at) = payload["at_ms"].as_u64() else {
            return true;
        };
        let id = payload["chat_session_id"].as_str().unwrap_or_default();
        if self.0.get(id).is_some_and(|before| *before >= at) {
            return false;
        }
        self.0.insert(id.to_string(), at);
        true
    }
}

/// Changes within this time are told together. The list goes to everybody, so
/// the more there are the longer it waits.
const TOGETHER: Duration = Duration::from_millis(if cfg!(test) { 20 } else { 250 });
const PER_PERSON: Duration = Duration::from_millis(20);
/// Colours are kept for people who may come back.
const MAX_REMEMBERED: usize = 1000;
const MAX_EVENTS: usize = 1024;

/// One of the people, as clients get it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Member {
    pub id: String,
    pub name: String,
    pub role: String,
    pub color: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
    pub is_host: bool,
    pub is_you: bool,
    /// They joined and aren't connected now. Whoever tags them reaches them
    /// later.
    pub is_away: bool,
    /// Connected, and not at their computer now. Never of a machine with an
    /// older version, which doesn't say.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub is_idle: bool,
    /// Empty for one who is connected and in no session.
    pub sessions: Vec<Place>,
    /// Away, and others than the host may know that.
    #[serde(skip)]
    known_away: bool,
    /// Their connections.
    #[serde(skip)]
    viewers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Place {
    pub chat_session_id: String,
    pub workspace_id: String,
    /// `typing` or `looking`.
    pub state: &'static str,
    #[serde(skip)]
    pub viewer_id: String,
    #[serde(skip)]
    pub shared: bool,
}

/// What a connection gets of an event.
#[derive(Debug, Clone, PartialEq)]
pub enum Personal {
    No,
    AsItIs,
    Changed(Value),
}

#[derive(Default)]
struct State {
    me: Option<Viewer>,
    /// In the order they came.
    here: Vec<Viewer>,
    /// By [`Viewer::person`], of those who left too.
    colors: HashMap<String, u32>,
    /// The numbered names of those whose own was taken, by [`Viewer::person`]
    /// with their own.
    names: HashMap<String, String>,
    room: Room,
    told: Vec<Member>,
    /// The connections of people who left their computer alone.
    idle: HashSet<String>,
}

pub(super) struct Team {
    state: Mutex<State>,
    events: broadcast::Sender<Value>,
    /// The list will be told soon.
    due: AtomicBool,
}

impl Default for Team {
    fn default() -> Self {
        Self {
            state: Mutex::default(),
            events: broadcast::channel(MAX_EVENTS).0,
            due: AtomicBool::new(false),
        }
    }
}

impl State {
    fn color(&mut self, viewer: &Viewer) -> u32 {
        let person = viewer.person();
        if let Some(color) = self.colors.get(&person) {
            return *color;
        }
        let is_here = |person: &String| {
            let here = self.here.iter().chain(&self.me);
            here.map(Viewer::person).any(|other| other == *person)
        };
        let (here, away): (Vec<_>, Vec<_>) =
            self.colors.iter().partition(|(person, _)| is_here(person));
        let colors = |of: Vec<(&String, &u32)>| of.into_iter().map(|(_, c)| *c).collect::<Vec<_>>();
        let color = free_color(&colors(here), &colors(away));
        if self.colors.len() >= MAX_REMEMBERED {
            let here: Vec<_> = self
                .here
                .iter()
                .chain(&self.me)
                .map(Viewer::person)
                .collect();
            self.colors.retain(|person, _| here.contains(person));
        }
        self.colors.insert(person, color);
        color
    }

    fn is_here(&self, pairing: &str) -> bool {
        self.here.iter().any(|viewer| viewer.pairing() == pairing)
    }

    /// A name means one person here: whoever comes later with the same one gets
    /// a number, and keeps it.
    fn named(&mut self, viewer: Viewer) -> Viewer {
        if viewer.name.is_empty() {
            return viewer;
        }
        let person = viewer.person();
        let own = viewer.name.clone();
        let known = self.names.get(&person).cloned();
        let viewer = viewer.called(known.unwrap_or_else(|| own.clone()));
        let others = self.me.iter().chain(&self.here);
        let others = others.filter(|other| other.person() != viewer.person());
        let mut taken: Vec<&str> = others.map(|other| other.name.as_str()).collect();
        // Those who were here may come back, and sessions wrote their name.
        let known = self.colors.keys().filter_map(|one| one.split_once('\n'));
        let known = known.filter(|(pairing, _)| *pairing != viewer.pairing());
        taken.extend(known.map(|(_, name)| name));
        if unique_name(&viewer.name, taken.iter().copied()) == viewer.name {
            return viewer;
        }
        let name = unique_name(&own, taken);
        if self.names.len() >= MAX_REMEMBERED {
            self.names.clear();
        }
        self.names.insert(person, name.clone());
        viewer.called(name)
    }

    /// Whoever came through `pairing` is called so from now on. Returns how
    /// they were known, and how they are now: with a number when somebody else
    /// has that name.
    fn rename(&mut self, pairing: &str, now: &Person) -> Option<(Vec<Viewer>, Viewer)> {
        if pairing.is_empty() {
            return None;
        }
        let here = self.here.iter().filter(|one| one.pairing() == pairing);
        let before: Vec<Viewer> = here.chain(self.room.away_as(pairing)).cloned().collect();
        let given = Viewer::new(&before.first()?.id, &now.name, &now.role)
            .paired_as(pairing.to_string())
            .with_emoji(&now.emoji);
        let others = self.me.iter().chain(&self.here);
        let others = others.filter(|other| other.pairing() != pairing);
        let mut taken: Vec<&str> = others.map(|other| other.name.as_str()).collect();
        // Those who were here may come back.
        let known = self.colors.keys().filter_map(|one| one.split_once('\n'));
        let known = known.filter(|(other, _)| *other != pairing);
        taken.extend(known.map(|(_, name)| name));
        let name = match given.name.is_empty() {
            true => before[0].name.clone(),
            false => unique_name(&given.name, taken),
        };
        self.names.insert(given.person(), name.clone());
        let mut now = given.called(name);
        now.color = before[0].color;
        // The one of the name before stays theirs: the history has it.
        if let Some(color) = now.color {
            self.colors.insert(now.person(), color);
        }
        for one in self.here.iter_mut().filter(|one| one.is_same_guest(&now)) {
            one.look_like(&now);
        }
        let persons: Vec<String> = before.iter().map(Viewer::person).collect();
        self.room.renamed(&persons, &now);
        Some((before, now))
    }

    /// The remembered colour may belong to somebody else by now.
    fn color_for_newcomer(&mut self, viewer: &Viewer) -> u32 {
        let person = viewer.person();
        let others = self.here.iter().chain(&self.me);
        let mut others = others.filter(|other| other.person() != person);
        let kept = self.colors.get(&person).copied();
        if kept.is_some_and(|color| others.any(|other| other.color == Some(color))) {
            self.colors.remove(&person);
        }
        self.color(viewer)
    }

    /// Everybody, whoever sits here first and those who are away last. The same
    /// person on two connections is one.
    fn members(&self, places: Vec<Place>, known_away: &HashSet<String>) -> Vec<Member> {
        let mut members: Vec<Member> = Vec::new();
        let mut at: HashMap<String, usize> = HashMap::new();
        for viewer in self.me.iter().chain(&self.here) {
            let place = *at.entry(viewer.person()).or_insert_with(|| {
                members.push(Member {
                    id: viewer.id.clone(),
                    name: viewer.name.clone(),
                    role: viewer.role.clone(),
                    color: viewer.color,
                    emoji: viewer.emoji.clone(),
                    is_host: viewer.is_local(),
                    is_you: false,
                    is_away: false,
                    is_idle: true,
                    sessions: Vec::new(),
                    known_away: false,
                    viewers: Vec::new(),
                });
                members.len() - 1
            });
            // At one of their computers is enough.
            members[place].is_idle &= self.idle.contains(&viewer.id);
            members[place].viewers.push(viewer.id.clone());
        }
        let mut of_viewer: HashMap<String, usize> = HashMap::new();
        for (at, member) in members.iter().enumerate() {
            of_viewer.extend(member.viewers.iter().map(|id| (id.clone(), at)));
        }
        for place in places {
            let Some(at) = of_viewer.get(&place.viewer_id) else {
                continue;
            };
            let sessions = &mut members[*at].sessions;
            let same = |other: &&mut Place| other.chat_session_id == place.chat_session_id;
            match sessions.iter_mut().find(same) {
                Some(known) if place.state == "typing" => known.state = place.state,
                Some(_) => {}
                None => sessions.push(place),
            }
        }
        let away = self.room.away(Moment::now().ms).map(|one| &one.viewer);
        let away = away.filter(|viewer| !at.contains_key(&viewer.person()));
        members.extend(away.map(|viewer| Member {
            id: viewer.id.clone(),
            name: viewer.name.clone(),
            role: viewer.role.clone(),
            color: viewer.color,
            emoji: viewer.emoji.clone(),
            is_host: false,
            is_you: false,
            is_away: true,
            is_idle: false,
            sessions: Vec::new(),
            known_away: known_away.contains(&viewer.id),
            viewers: Vec::new(),
        }));
        members
    }
}

impl Team {
    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    pub(super) fn send(&self, event: Value) {
        // Nobody may be connected.
        let _ = self.events.send(event);
    }

    /// The colour of somebody the history names, if they are known.
    pub(super) fn color_of(&self, name: &str, from_host: bool) -> Option<u32> {
        let state = self.state();
        if from_host {
            return state.me.as_ref()?.color;
        }
        if name.is_empty() {
            return None;
        }
        let name = name.to_lowercase();
        let here = state.here.iter().rev();
        let here = here.filter(|viewer| viewer.name.to_lowercase() == name);
        let known = || {
            let mut known = state.colors.iter();
            let same = |person: &&String| person.split_once('\n').is_some_and(|(_, n)| n == name);
            known.find(|(person, _)| same(person)).map(|(_, c)| *c)
        };
        here.map(|viewer| viewer.color).next().unwrap_or_else(known)
    }

    pub(super) fn room<R>(&self, with: impl FnOnce(&mut Room) -> R) -> R {
        with(&mut self.state().room)
    }

    /// People who may come back, with the time they were seen last.
    pub(super) fn expect(&self, people: Vec<(Viewer, u64)>) {
        let mut state = self.state();
        for (viewer, seen) in people {
            if state.is_here(viewer.pairing()) {
                continue;
            }
            let viewer = state.named(viewer);
            let color = state.color(&viewer);
            state.room.keep(viewer.with_color(color), seen, Vec::new());
        }
    }

    /// They end soon, and nobody waits for them to come back.
    pub(super) fn drop_connections(&self, pairing: &str) {
        let mut state = self.state();
        state.here.retain(|viewer| viewer.pairing() != pairing);
    }

    /// The people who can be tagged, each once, also those who are away.
    pub(super) fn people(&self) -> Vec<Viewer> {
        let state = self.state();
        let mut people: Vec<Viewer> = Vec::new();
        let away = state.room.away(Moment::now().ms).map(|one| &one.viewer);
        for viewer in state.me.iter().chain(&state.here).chain(away) {
            if !viewer.name.is_empty() && !people.iter().any(|one| one.person() == viewer.person())
            {
                people.push(viewer.clone());
            }
        }
        people
    }

    pub(super) fn connections_of(&self, who: &Viewer) -> Vec<Viewer> {
        let (state, person) = (self.state(), who.person());
        let everybody = state.me.iter().chain(&state.here);
        everybody
            .filter(|viewer| viewer.person() == person)
            .cloned()
            .collect()
    }

    /// `told` as `viewer` may see it: people in sessions that are shared, the
    /// host and themselves.
    fn shown_to(viewer: &Viewer, told: &[Member]) -> Vec<Member> {
        let shown = told.iter().filter_map(|member| {
            let mut member = member.clone();
            member.is_you = member.viewers.contains(&viewer.id);
            if !viewer.is_local() {
                member.sessions.retain(|place| place.shared);
                let is_known = member.is_you || member.is_host || member.known_away;
                if !is_known && member.sessions.is_empty() {
                    return None;
                }
            }
            Some(member)
        });
        shown.collect()
    }
}

impl ClaudeSessions {
    /// Whoever sits at this machine, now or from now on under another name.
    pub fn set_me(&self, me: &Viewer) {
        let mut state = self.team.state();
        let color = state.color(me);
        let guests = state.here.iter().filter(|viewer| !viewer.is_local());
        let name = match me.name.as_str() {
            "" => String::new(),
            name => unique_name(name, guests.map(|guest| guest.name.as_str())),
        };
        let me = me.clone().called(name).with_color(color);
        let before = state.me.replace(me.clone());
        if before.as_ref() == Some(&me) {
            return;
        }
        drop(state);
        for id in self.hub.renamed(before.as_slice(), &me) {
            self.touched(&id);
        }
        self.team_changed();
    }

    /// Whoever came through `pairing` is called so from now on, here or away.
    /// Returns what the others see.
    pub fn person_renamed(&self, pairing: &str, now: &Person) -> Option<Person> {
        let (before, now) = self.team.state().rename(pairing, now)?;
        for id in self.hub.renamed(&before, &now) {
            self.touched(&id);
        }
        self.team_changed();
        let emoji = now.emoji.unwrap_or_default();
        Some(Person::new(now.name, now.role).with_emoji(emoji))
    }

    /// The pairing that the [`Member`] with this id came through.
    pub fn pairing_of(&self, member_id: &str) -> Option<String> {
        let state = self.team.state();
        let away = state.room.away(Moment::now().ms).map(|one| &one.viewer);
        let mut guests = state.here.iter().chain(away);
        let guest = guests.find(|one| one.id == member_id)?;
        Some(guest.pairing().to_string()).filter(|pairing| !pairing.is_empty())
    }

    /// Somebody connected. Returns them with their colour, and the name they
    /// have here.
    pub fn viewer_joined(&self, viewer: Viewer) -> Viewer {
        self.keep_runtime();
        if !viewer.is_local() {
            self.learn_names();
        }
        let mut state = self.team.state();
        let viewer = state.named(viewer);
        let color = state.color_for_newcomer(&viewer);
        let viewer = viewer.with_color(color);
        if !viewer.pairing().is_empty() {
            state.room.is_back(viewer.pairing());
        }
        state.here.push(viewer.clone());
        drop(state);
        self.team_changed();
        viewer
    }

    /// The person of this connection left their computer alone, or is back.
    pub fn person_idle(&self, viewer_id: &str, is_idle: bool) {
        let mut state = self.team.state();
        let changed = match is_idle {
            true => state.idle.insert(viewer_id.to_string()),
            false => state.idle.remove(viewer_id),
        };
        drop(state);
        if changed {
            self.team_changed();
        }
    }

    /// The connection of somebody is gone. They stay in the team as away, who
    /// had the sessions `was_in` open.
    pub(super) fn left_team(&self, viewer_id: &str, was_in: Vec<String>) {
        let mut state = self.team.state();
        let Some(at) = state.here.iter().position(|one| one.id == viewer_id) else {
            return;
        };
        let viewer = state.here.remove(at);
        state.idle.remove(viewer_id);
        if !viewer.is_local() && !state.is_here(viewer.pairing()) {
            state.room.keep(viewer, Moment::now().ms, was_in);
        }
        drop(state);
        self.team_changed();
    }

    /// The sessions this connection has open.
    pub(super) fn sessions_of(&self, viewer_id: &str) -> Vec<String> {
        let places = self.places().into_iter();
        let places = places.filter(|place| place.viewer_id == viewer_id);
        places.map(|place| place.chat_session_id).collect()
    }

    /// Who is in which session may have changed: tell it soon.
    pub(super) fn team_changed(&self) {
        let people = {
            let state = self.team.state();
            let nobody = state.here.is_empty() && state.told.len() < 2;
            (!nobody).then_some(state.here.len())
        };
        let Some(people) = people else { return };
        let Some(runtime) = self.runtime() else {
            return;
        };
        if self.team.due.swap(true, Ordering::SeqCst) {
            return;
        }
        let sessions = self.weak();
        let wait = TOGETHER.max(PER_PERSON * u32::try_from(people).unwrap_or(u32::MAX));
        runtime.spawn(async move {
            tokio::time::sleep(wait).await;
            if let Some(sessions) = sessions.upgrade() {
                sessions.team.due.store(false, Ordering::SeqCst);
                sessions.tell_team();
            }
        });
    }

    fn tell_team(&self) {
        let (places, away) = (self.places(), self.known_away());
        let mut state = self.team.state();
        let members = state.members(places, &away);
        if members == state.told {
            return;
        }
        state.told = members;
        let me = state.me.clone();
        let mine = me.map(|me| Team::shown_to(&me, &state.told));
        drop(state);
        // Each connection gets its own list, see `personal`.
        self.team.send(json!({ "event": TEAM_EVENT }));
        if let (Some(host), Some(members)) = (self.host(), mine) {
            let payload = json!({ "connection_id": null, "members": members });
            host.emit(TEAM_EVENT, payload);
        }
    }

    /// The person at this machine as the others see them, from the name they
    /// gave: a new one counts at once.
    pub fn person_here(&self, given: Viewer) -> Viewer {
        self.set_me(&given);
        self.colored(given)
    }

    /// `viewer` with their colour, if they have one, and with the name they
    /// have by now.
    pub fn colored(&self, viewer: Viewer) -> Viewer {
        let host = self.team.state().me.as_ref().map(|me| me.name.clone());
        let viewer = match host {
            Some(name) if viewer.is_local() && !viewer.name.is_empty() => viewer.called(name),
            _ => self.as_known(viewer),
        };
        let color = || self.team.color_of(&viewer.name, viewer.is_local());
        match viewer.color.or_else(color) {
            Some(color) => viewer.with_color(color),
            None => viewer,
        }
    }

    /// A connection goes on with the name it began with.
    fn as_known(&self, mut viewer: Viewer) -> Viewer {
        if let Some(known) = (self.team.state().here.iter()).find(|one| one.id == viewer.id) {
            viewer.look_like(known);
        }
        viewer
    }

    /// Who is where: in sessions that run, and reading the chat of others.
    fn places(&self) -> Vec<Place> {
        let mut places = self.hub.places();
        for (id, viewers) in self.chats.watchers() {
            let place = |viewer_id: String| Place {
                chat_session_id: id.clone(),
                workspace_id: self.hub.workspace_of(&id).unwrap_or_default(),
                state: "looking",
                viewer_id,
                shared: self.is_shared(&id),
            };
            places.extend(viewers.into_iter().map(place));
        }
        places
    }

    /// Everybody here, as `viewer` may see it.
    pub fn list_team(&self, viewer: &Viewer) -> Vec<Member> {
        let (places, away) = (self.places(), self.known_away());
        let members = self.team.state().members(places, &away);
        Team::shown_to(viewer, &members)
    }

    /// Events for people that no other part of the app has.
    pub fn team_events(&self) -> broadcast::Receiver<Value> {
        self.team.events.subscribe()
    }

    /// What of an event is for this connection.
    pub fn personal(&self, viewer: &Viewer, event: &Value) -> Personal {
        let payload = &event["payload"];
        let id = || payload["chat_session_id"].as_str();
        // Another machine doesn't get the names of private sessions.
        let hide = |event: &mut Value| !viewer.is_local() && self.hide_names(event);
        match event["event"].as_str() {
            Some(ACTIVITY_EVENT | OVERVIEW_EVENT) => {
                if !id().is_some_and(|id| self.hears(viewer, id)) {
                    return Personal::No;
                }
                let mut event = event.clone();
                match hide(&mut event) {
                    true => Personal::Changed(event),
                    false => Personal::AsItIs,
                }
            }
            Some(CHANGED_EVENT) if payload["pty_id"].is_u64() => {
                let person = self.as_known(viewer.clone());
                let is_tagged = id().is_some_and(|id| self.hub.is_tagged(id, &person));
                let was_right = payload["tagged"] == is_tagged;
                let mut event = event.clone();
                event["payload"]["tagged"] = json!(is_tagged);
                match hide(&mut event) || !was_right {
                    true => Personal::Changed(event),
                    false => Personal::AsItIs,
                }
            }
            Some(TEAM_EVENT) => {
                let members = Team::shown_to(viewer, &self.team.state().told);
                let payload = json!({ "connection_id": null, "members": members });
                Personal::Changed(json!({ "event": TEAM_EVENT, "payload": payload }))
            }
            Some(TAGGED_EVENT) => {
                let to = event["to"].as_array().into_iter().flatten();
                let person = self.as_known(viewer.clone()).person();
                let is_tagged = to.into_iter().any(|to| *to == *person);
                let is_shared = id().is_some_and(|id| self.is_shared(id));
                match is_tagged && is_shared {
                    true => Personal::Changed(json!({ "event": TAGGED_EVENT, "payload": payload })),
                    false => Personal::No,
                }
            }
            _ => Personal::AsItIs,
        }
    }

    /// What is said in a session goes only to those who are in it, or in the
    /// one that opened it.
    fn hears(&self, viewer: &Viewer, id: &str) -> bool {
        let lead = || self.hub.parent(id);
        self.is_in(viewer, id) || lead().is_some_and(|lead| self.is_in(viewer, &lead))
    }

    pub(super) fn is_in(&self, viewer: &Viewer, id: &str) -> bool {
        self.hub.has_open(id, &viewer.id) || self.chats.is_watched_by(id, &viewer.id)
    }

    /// A session as `viewer` may see it.
    pub fn as_seen_by(&self, mut session: LiveSession, viewer: &Viewer) -> LiveSession {
        session.tagged = self.hub.is_tagged(&session.chat_session_id, viewer);
        if !viewer.is_local() {
            session.parent_session_id = session.parent_session_id.filter(|id| self.is_shared(id));
        }
        session
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guest(id: &str, pairing: &str, name: &str) -> Viewer {
        Viewer::new(id, name, "").paired_as(pairing.to_string())
    }

    fn join(state: &mut State, viewer: Viewer) -> Viewer {
        let color = state.color_for_newcomer(&viewer);
        state.here.push(viewer.with_color(color));
        state.here.last().unwrap().clone()
    }

    #[test]
    fn a_tag_is_told_once() {
        let tag = |id: &str, at: u64| json!({"chat_session_id": id, "at_ms": at});
        let mut told = TagsTold::default();
        assert!(told.is_new(&tag("s1", 5)));
        assert!(!told.is_new(&tag("s1", 5)), "after a new connection");
        assert!(!told.is_new(&tag("s1", 4)));
        assert!(told.is_new(&tag("s2", 5)));
        assert!(told.is_new(&tag("s1", 6)), "tagged again");
        let old = json!({"chat_session_id": "s1"});
        assert!(told.is_new(&old) && told.is_new(&old));
    }

    #[test]
    fn a_person_keeps_the_colour_and_nobody_shares_one() {
        let mut state = State::default();
        let mai = join(&mut state, guest("1", "a", "Mai"));
        let hieu = join(&mut state, guest("2", "b", "Hieu"));
        let other_mai = join(&mut state, guest("3", "b", "Mai"));
        assert_eq!(
            [&mai, &hieu, &other_mai].map(|v| v.color),
            [Some(0), Some(1), Some(2)]
        );

        state.here.retain(|viewer| viewer.id != "1");
        let phuoc = join(&mut state, guest("4", "c", "Phuoc"));
        assert_eq!(
            phuoc.color,
            Some(3),
            "not one that somebody may come back to"
        );
        assert_eq!(join(&mut state, guest("5", "a", "MAI")).color, Some(0));
        assert_eq!(
            join(&mut state, guest("6", "a", "Mai")).color,
            Some(0),
            "one person"
        );

        // More people than colours: one that is away loses hers.
        state
            .here
            .retain(|viewer| viewer.name.to_lowercase() != "mai");
        for n in 0..20 {
            join(&mut state, guest(&format!("n{n}"), "d", &format!("N{n}")));
        }
        join(&mut state, guest("7", "a", "Mai"));
        let mut colors: Vec<_> = state.here.iter().map(|viewer| viewer.color).collect();
        let people = colors.len();
        colors.sort();
        colors.dedup();
        assert_eq!(colors.len(), people);
    }

    #[test]
    fn a_name_means_one_person() {
        let mut state = State {
            me: Some(Viewer::new(super::super::LOCAL_VIEWER, "Hung", "")),
            ..State::default()
        };
        let mut enter = |id: &str, pairing: &str, name: &str| {
            let viewer = state.named(guest(id, pairing, name));
            state.here.retain(|other| other.id != id);
            join(&mut state, viewer).name
        };
        assert_eq!(enter("1", "a", "Mai"), "Mai");
        assert_eq!(enter("2", "b", "MAI"), "MAI 2");
        assert_eq!(enter("3", "b", "Mai"), "MAI 2", "a second connection");
        assert_eq!(enter("4", "a", "mai"), "mai");
        assert_eq!(enter("5", "c", "Hung"), "Hung 2");
        assert_eq!(enter("6", "c", ""), "");
        // It stays theirs when the first one has left.
        state.here.clear();
        let mut enter = |id: &str, pairing: &str, name: &str| {
            let viewer = state.named(guest(id, pairing, name));
            join(&mut state, viewer).name
        };
        assert_eq!(enter("7", "b", "Mai"), "MAI 2");
        assert_eq!(enter("8", "a", "Mai"), "Mai");
    }

    #[test]
    fn one_person_in_many_sessions_is_one_entry() {
        let mut state = State {
            me: Some(Viewer::new(super::super::LOCAL_VIEWER, "Hung", "Lead")),
            ..State::default()
        };
        for (id, name) in [("1", "Mai"), ("2", "Mai"), ("3", "Hieu"), ("4", "Phuoc")] {
            join(&mut state, guest(id, "a", name));
        }
        let place = |viewer_id: &str, session: &str, state, shared| Place {
            chat_session_id: session.into(),
            workspace_id: "w".into(),
            state,
            viewer_id: viewer_id.into(),
            shared,
        };
        let places = vec![
            place("local", "private", "typing", false),
            place("local", "s1", "looking", true),
            place("1", "s1", "looking", true),
            place("2", "s1", "typing", true),
            place("2", "s2", "looking", true),
            place("3", "s1", "looking", true),
            place("gone", "s1", "looking", true),
        ];
        let members = state.members(places, &HashSet::new());
        let mai = &members[1];
        assert_eq!((mai.name.as_str(), mai.sessions.len()), ("Mai", 2));
        assert_eq!(mai.sessions[0].state, "typing");

        let names = |shown: &[Member]| {
            let name = |m: &Member| format!("{}{}", m.name, if m.is_you { "*" } else { "" });
            shown.iter().map(name).collect::<Vec<_>>()
        };
        let mine = Team::shown_to(state.me.as_ref().unwrap(), &members);
        assert_eq!(names(&mine), ["Hung*", "Mai", "Hieu", "Phuoc"]);
        assert_eq!(mine[0].sessions.len(), 2);
        // Phuoc is in no session: only he and the host know that he is there.
        let hieu = Team::shown_to(&state.here[2], &members);
        assert_eq!(names(&hieu), ["Hung", "Mai", "Hieu*"]);
        assert_eq!(hieu[0].sessions.len(), 1, "nothing private");
        let phuoc = Team::shown_to(&state.here[3], &members);
        assert_eq!(names(&phuoc), ["Hung", "Mai", "Hieu", "Phuoc*"]);
    }
}
