//! A session that nobody needs gives its process back, and the servers and
//! helpers below it with it. It stays in every list as it was, and goes on
//! with its conversation as soon as somebody opens it, writes to it, or
//! another Claude session sends it a message.
//!
//! Claude Code must not lose anything by this. So a session only rests when
//! everything its process has comes back with `--resume`. Whatever is not
//! known to come back keeps it running.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::oneshot;
use tokio::time::Instant;

use super::agents::SessionAgent;
use super::chat::Kept;
use super::manager::{ClaudeSessions, Running, lock};
use super::own_name::{address, has_bridge};
use super::{ActivityState, LiveSession, Moment, NOT_FOUND, NativeCommand, PermissionMode};
use crate::claude_sign_in::SIGNED_OUT;
use crate::process_tree;

/// Minutes. `0`: never.
pub const REST_SETTING: &str = "claude_rest_after_minutes";
const DEFAULT_MINUTES: u64 = 15;
const LOOK_EVERY: Duration = Duration::from_secs(60);
/// How long a message to a session that rests waits for it.
const WAKE_WAIT: Duration = Duration::from_secs(if cfg!(test) { 10 } else { 30 });
const POLL: Duration = Duration::from_millis(100);
/// Clocks and starts are not that exact.
const AROUND_MS: i64 = 2000;
/// So many that rest are named to Claude.
const NAMED: usize = 40;

/// What [`REST_SETTING`] says. `None`: never.
pub fn rest_after(value: Option<&str>) -> Option<Duration> {
    let minutes = value.and_then(|value| value.trim().parse().ok());
    let minutes: u64 = minutes.unwrap_or(DEFAULT_MINUTES);
    (minutes > 0).then(|| Duration::from_secs(minutes.saturating_mul(60)))
}

/// What a process did that tells whether it may rest.
#[derive(Default)]
pub(super) struct Signs {
    /// Something that would not come back. It stays so.
    only_here: AtomicBool,
    /// When anything about the session last changed.
    used_ms: AtomicU64,
    /// Counts those who are about to use it.
    needed: AtomicU64,
    /// `used_ms` when it last turned out that it has to run on.
    looked_ms: AtomicU64,
    /// The conversation it began with.
    claude_id: Mutex<Option<String>>,
    began: OnceLock<Instant>,
}

/// How others reached sessions before those rested. Claude Code gives a session
/// another address each time it begins, and another name when it has none of
/// its own. The others don't know that.
#[derive(Default)]
pub(super) struct Before {
    /// To the id of the session.
    addresses: HashMap<String, String>,
    names: HashMap<String, String>,
    /// By session, the name it had last.
    last: HashMap<String, String>,
}

enum Known {
    Address(String),
    /// One that Claude Code gave it.
    Name(String),
    /// It has that one again.
    Same,
}

impl Signs {
    pub fn of(command: &NativeCommand, now: Moment) -> Self {
        // Chosen for this one start.
        let is_chosen = |arg: &std::ffi::OsString| {
            let name = arg.to_str().unwrap_or_default();
            let name = name.split_once('=').map_or(name, |(name, _)| name);
            matches!(name, "--model" | "--effort")
        };
        let signs = Self::default();
        // What another agent left running in the background nobody knows.
        if command.other.is_some()
            || command.permission_mode == PermissionMode::Limited
            || command.args.iter().any(is_chosen)
        {
            signs.only_here();
        }
        signs.used(now);
        signs.began.get_or_init(Instant::now);
        signs
    }

    pub fn only_here(&self) {
        self.only_here.store(true, Ordering::Relaxed);
    }

    pub fn may_rest(&self) -> bool {
        !self.only_here.load(Ordering::Relaxed)
    }

    pub fn used(&self, now: Moment) {
        self.used_ms.store(now.ms, Ordering::Relaxed);
    }

    fn is_new(&self) -> bool {
        self.began
            .get()
            .is_some_and(|began| began.elapsed() < WAKE_WAIT)
    }

    /// Keys of a person. Alt with a letter and Shift+Tab switch something, and
    /// Ctrl+S puts text aside.
    pub fn typed(&self, data: &[u8]) {
        let is_switch = |keys: &[u8]| {
            keys[0] == 0x1b && (keys[1].is_ascii_alphanumeric() && keys[1] != b'O')
                || keys.starts_with(b"\x1b[Z")
        };
        if data.contains(&0x13)
            || data
                .windows(2)
                .enumerate()
                .any(|(at, _)| is_switch(&data[at..]))
        {
            self.only_here();
        }
    }

    /// The process is in this conversation now.
    pub fn talks_in(&self, claude_id: &str) {
        let mut known = lock(&self.claude_id);
        match &*known {
            // What it did in the one before is not looked at.
            Some(first) if first != claude_id => self.only_here(),
            _ => *known = Some(claude_id.to_string()),
        }
    }
}

impl ClaudeSessions {
    /// Look now and then who may rest.
    pub(super) fn watch_idle(self: &Arc<Self>) {
        let sessions = Arc::downgrade(self);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(LOOK_EVERY).await;
                let Some(sessions) = sessions.upgrade() else {
                    return;
                };
                sessions.rest_idle().await;
            }
        });
    }

    async fn rest_idle(self: &Arc<Self>) {
        if !self.has_processes() {
            return;
        }
        let Some(host) = self.host() else { return };
        let read = move || {
            let db = host.open_db().ok()?;
            Some(rest_after(
                db.get_app_setting(REST_SETTING).ok()?.as_deref(),
            ))
        };
        let after = tokio::task::spawn_blocking(read).await;
        if let Ok(Some(Some(after))) = after {
            self.rest_unused(after).await;
        }
    }

    /// Send those to rest that nobody has used for `after`. One at a time: it
    /// is no hurry, and others work.
    pub(super) async fn rest_unused(self: &Arc<Self>, after: Duration) {
        let now = Moment::now().ms;
        for live in self.hub.list() {
            let id = &live.chat_session_id;
            let Some(running) = self.running(id) else {
                continue;
            };
            let used_ms = running.signs.used_ms.load(Ordering::Relaxed);
            let is_old = now.saturating_sub(used_ms) >= after.as_millis() as u64;
            let is_known = running.signs.looked_ms.load(Ordering::Relaxed) == used_ms;
            if !is_old || is_known || !self.is_unneeded(&live, &running) {
                continue;
            }
            match self.rest(id, &running).await {
                Ok(true) => {}
                // Ask again once something has changed.
                _ => running.signs.looked_ms.store(used_ms, Ordering::Relaxed),
            }
        }
    }

    /// What can be told without reading anything.
    fn is_unneeded(&self, live: &LiveSession, running: &Running) -> bool {
        let id = &live.chat_session_id;
        let is_idle = live.state == ActivityState::Idle
            && live
                .waiting
                .as_ref()
                .is_none_or(|w| !w.reason.needs_answer());
        let is_alone = live.viewers.is_empty()
            && live.typing.is_empty()
            && !live.tagged
            && live.waiting_for.is_empty()
            && !self.chats.is_watched(id);
        let has_child = || {
            let is_child = |one: &LiveSession| {
                !one.resting && one.parent_session_id.as_deref() == Some(id.as_str())
            };
            self.hub.list().iter().any(is_child)
        };
        // Without its notes nobody knows whether it works.
        let is_heard = || self.hub.waiting(id).is_some_and(|(hooked, _)| hooked);
        let is_clear = || {
            let is_empty = self.hub.input_box(id).is_some_and(|shown| shown.is_empty());
            let screen = self.hub.screen(id).unwrap_or_default();
            let has_stash = |row: &String| row.to_lowercase().contains("stash");
            is_empty && !self.hub.has_draft(id) && !screen.iter().any(has_stash)
        };
        is_idle && is_alone && running.signs.may_rest() && is_heard() && is_clear() && !has_child()
    }

    /// True when it rests now.
    async fn rest(self: &Arc<Self>, id: &str, running: &Arc<Running>) -> Result<bool, String> {
        let needed = running.signs.needed.load(Ordering::SeqCst);
        let written = self.written(id);
        let (sessions, of, process) = (self.clone(), id.to_string(), running.clone());
        let loses = move || sessions.loses(&of, &process);
        let loses = tokio::task::spawn_blocking(loses).await;
        if loses.map_err(|e| e.to_string())?? {
            return Ok(false);
        }
        // Whoever wants to use it from now on waits here until it is gone, and
        // then starts it.
        let _start = self.start_turn(id).await;
        let (Ok(_turn), Ok(_input)) = (running.turn.try_lock(), running.input.try_lock()) else {
            return Ok(false);
        };
        let live = self.get(id).ok_or(NOT_FOUND)?;
        let is_same = running.signs.needed.load(Ordering::SeqCst) == needed
            && self.written(id) == written
            && live.pty_id == running.pty_id;
        if !is_same
            || !self.is_unneeded(&live, running)
            || !self.hub.goes_to_rest(id, running.pty_id)
        {
            return Ok(false);
        }
        self.keep_before(&live, running).await;
        running.end().await;
        // Only does something when the process is still there.
        self.hub.stays(id, running.pty_id);
        Ok(true)
    }

    /// How long the conversation is. Another session may write to this one at
    /// any time.
    fn written(&self, id: &str) -> Option<u64> {
        let path = self.chats.path(id)?;
        Some(path.path().metadata().ok()?.len())
    }

    /// Whether anything of the process would not come back. May block.
    fn loses(&self, id: &str, running: &Running) -> Result<bool, String> {
        let host = self.host().ok_or(NOT_FOUND)?;
        let Kept {
            lost,
            commands,
            senders,
            folder,
            ..
        } = self.chats.kept(&*host, id)?.unwrap_or_default();
        if lost.is_some() || folder.is_some_and(|now| !is_same_folder(&now, &running.folder)) {
            return Ok(true);
        }
        let (config_dir, claude_id) = self.chats.claude_of(id).ok_or(NOT_FOUND)?;
        // Controlled from elsewhere, through Claude Code itself.
        if has_bridge(&config_dir, running.pty.pid, claude_id.as_deref()) {
            return Ok(true);
        }
        if !senders.is_empty() {
            // Nobody would start it for one that this app doesn't run.
            let db = host.open_db()?;
            let mut ours = db.claude_names().map_err(|e| e.to_string())?;
            let all = self.hub.list();
            ours.extend(all.iter().filter_map(|live| self.address_of(live)));
            if senders.iter().any(|name| !ours.contains(name)) {
                return Ok(true);
            }
        }
        let pid = running.pty.pid.ok_or(NOT_FOUND)?;
        let below = process_tree::descendants(pid).map_err(|e| e.to_string())?;
        let alone = process_tree::left_alone().map_err(|e| e.to_string())?;
        // Such as a development server. The servers of Claude Code begin with
        // it, and do so again.
        let is_of_a_command = |began_ms: Option<u64>| {
            let within = |began: i64, (from, to): &(i64, i64)| {
                (from - AROUND_MS..=to + AROUND_MS).contains(&began)
            };
            let span = |began: u64| commands.iter().any(|span| within(began as i64, span));
            began_ms.is_none_or(span)
        };
        let mut all = below.iter().chain(&alone);
        Ok(!commands.is_empty() && all.any(|process| is_of_a_command(process.started_at_ms)))
    }

    /// Call it before using a process: it does not go to rest then. One that
    /// is on its way is gone when this returns.
    pub(super) async fn needs(&self, id: &str) {
        if let Some(running) = self.running(id) {
            running.signs.used(Moment::now());
            running.signs.needed.fetch_add(1, Ordering::SeqCst);
            drop(self.start_turn(id).await);
        }
    }

    /// Others may still write to where it takes messages now.
    pub(super) async fn keep_before(self: &Arc<Self>, live: &LiveSession, running: &Running) {
        let id = live.chat_session_id.clone();
        let Some((dir, claude_id)) = self.chats.claude_of(&id) else {
            return;
        };
        let (sessions, live, pid) = (self.clone(), live.clone(), running.pty.pid);
        let read = {
            let claude_id = claude_id.clone();
            move || {
                let address = address(&dir, pid, claude_id.as_deref());
                (address, sessions.address_of(&live))
            }
        };
        let read = tokio::task::spawn_blocking(read).await;
        let (address, name) = read.unwrap_or_default();
        let mut before = lock(&self.before);
        for address in [address, claude_id].into_iter().flatten() {
            before.addresses.insert(address, id.clone());
        }
        if let Some(name) = name {
            before.names.insert(name.clone(), id.clone());
            before.last.insert(id, name);
        }
    }

    /// Claude is about to use its tool `SendMessage` with `input`. The answer
    /// comes when the one it writes to can take it. `None` when that is none
    /// of ours.
    pub(super) fn wakes(self: &Arc<Self>, input: &Value) -> Option<oneshot::Receiver<Value>> {
        let to = input["to"].as_str()?.trim();
        // One may have to be told apart from another: `name [ref]`.
        let name = to.split_once(" [").map_or(to, |(name, _)| name);
        let named = || {
            let mut all = self.hub.list();
            all.retain(|live| live.claude_name.as_deref() == Some(name));
            let live = all.iter().find(|live| live.resting).or(all.first())?;
            Some((Known::Same, live.chat_session_id.clone()))
        };
        let before = lock(&self.before);
        let known = before.addresses.iter().find_map(|(known, id)| {
            // Such as `uds:/run/x.sock`.
            let is_it = to.strip_suffix(known.as_str()).is_some_and(is_scheme);
            is_it.then(|| (Known::Address(known.clone()), id.clone()))
        });
        let was_named = || {
            let id = before.names.get(name)?;
            Some((Known::Name(name.to_string()), id.clone()))
        };
        let (known, id) = known.or_else(named).or_else(was_named)?;
        drop(before);
        let input = input.clone();
        let (answer, answered) = oneshot::channel();
        let sessions = self.clone();
        self.runtime()?.spawn(async move {
            let moved = sessions.moved(input, known, &id).await;
            let _ = answer.send(moved.unwrap_or_else(|| json!({})));
        });
        Some(answered)
    }

    /// The same message, to where the session `id` is now. `None` when it
    /// needs no change.
    async fn moved(self: &Arc<Self>, mut input: Value, known: Known, id: &str) -> Option<Value> {
        let names = |of: Vec<LiveSession>| {
            let sessions = self.clone();
            let read = move || {
                of.iter()
                    .filter_map(|live| sessions.address_of(live))
                    .collect()
            };
            tokio::task::spawn_blocking(read)
        };
        if let Known::Name(name) = &known {
            // Another one may be called so by now.
            let mut others = self.hub.list();
            others.retain(|live| !live.resting);
            let taken: Vec<String> = names(others).await.ok()?;
            if taken.contains(name) {
                return None;
            }
        }
        // Nobody would read it, and Claude can tell its person why.
        let deny = |why: String| {
            Some(json!({"hookSpecificOutput": {
                "hookEventName": "PreToolUse", "permissionDecision": "deny",
                "permissionDecisionReason": why}}))
        };
        if let Some(other) = self.held_by_another(id).await {
            let name = other.name();
            return deny(format!(
                "{name} works in the other session now, and {name} gets no messages from other \
                 sessions. The person can write there, or hand that session back to Claude."
            ));
        }
        let now = match self.wake(id).await {
            Ok(now) => now?,
            Err(why) => return deny(format!("The other session can't start. {why}")),
        };
        let to = match known {
            Known::Same => return None,
            Known::Address(known) if known == now || !Path::new(&known).is_absolute() => {
                return None;
            }
            Known::Address(known) => input["to"].as_str()?.trim().replacen(&known, &now, 1),
            Known::Name(name) => {
                let now: Vec<String> = names(vec![self.get(id)?]).await.ok()?;
                now.into_iter().next().filter(|now| *now != name)?
            }
        };
        input["to"] = json!(to);
        Some(json!({"hookSpecificOutput": {
            "hookEventName": "PreToolUse", "updatedInput": input}}))
    }

    /// The agent that has the session, when it is not Claude.
    async fn held_by_another(&self, id: &str) -> Option<SessionAgent> {
        let (host, id) = (self.host()?, id.to_string());
        let read = move || SessionAgent::of(&host.open_db()?, &id);
        let holder = tokio::task::spawn_blocking(read).await.ok()?.ok()?;
        (!holder.is_claude()).then_some(holder)
    }

    /// Start a session that rests. Returns where it takes messages, once it
    /// does. Fails when nobody is signed in there.
    async fn wake(self: &Arc<Self>, id: &str) -> Result<Option<String>, String> {
        self.needs(id).await;
        let mut began = false;
        if self.running(id).is_none() {
            let turn = self.start_turn(id).await;
            if self.running(id).is_none() {
                // One that was stopped stays so.
                if !self.get(id).is_some_and(|live| live.resting) {
                    return Ok(None);
                }
                match self.start(turn, id, None, None).await {
                    Ok(_) => began = true,
                    Err(why) if why == SIGNED_OUT => return Err(why),
                    Err(_) => return Ok(None),
                }
            }
        }
        Ok(self.takes_messages_at(id, began).await)
    }

    async fn takes_messages_at(&self, id: &str, began: bool) -> Option<String> {
        let deadline = Instant::now() + WAKE_WAIT;
        loop {
            let running = self.running(id)?;
            let (dir, claude_id) = self.chats.claude_of(id)?;
            let pid = running.pty.pid;
            let read = move || address(&dir, pid, claude_id.as_deref());
            let now = tokio::task::spawn_blocking(read).await.ok()?;
            // An older Claude Code never does.
            if now.is_some() || !(began || running.signs.is_new()) || Instant::now() > deadline {
                return now;
            }
            tokio::time::sleep(POLL).await;
        }
    }

    /// For Claude, which asked who is there: those that rest are not in Claude
    /// Code's own list.
    pub(super) fn who_rests(&self, asks: &str) -> Option<Value> {
        let mut resting = self.hub.resting();
        resting.retain(|live| live.chat_session_id != asks);
        resting.sort_by_key(|live| std::cmp::Reverse(live.state_since_ms));
        let before = lock(&self.before);
        let name = |live: &LiveSession| {
            let given = live.claude_name.as_ref();
            let name = given.or_else(|| before.last.get(&live.chat_session_id))?;
            Some(format!("\"{name}\""))
        };
        let names: Vec<_> = resting.iter().filter_map(name).take(NAMED).collect();
        (!names.is_empty()).then(|| {
            let text = format!(
                "These sessions are idle and rest, so they are missing in the list. SendMessage \
                 to their name starts them again: {}",
                names.join(", ")
            );
            json!({"hookSpecificOutput": {
                "hookEventName": "PostToolUse", "additionalContext": text}})
        })
    }
}

fn is_scheme(before: &str) -> bool {
    let name = before.strip_suffix(':').unwrap_or(before);
    (name.is_empty() == before.is_empty()) && name.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Whether two ways to write a folder mean the same one. May block.
fn is_same_folder(one: &str, other: &str) -> bool {
    let plain = |path: &str| crate::path::plain(Path::new(path));
    let real = |path: &str| Path::new(path).canonicalize().ok();
    let (a, b) = (plain(one), plain(other));
    a == b || real(one).is_some_and(|one| Some(one) == real(other))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setting_is_minutes_and_nought_is_never() {
        let minutes = |value| rest_after(value).map(|after| after.as_secs() / 60);
        assert_eq!(minutes(None), Some(DEFAULT_MINUTES));
        assert_eq!(minutes(Some("60")), Some(60));
        assert_eq!(minutes(Some("0")), None);
        assert_eq!(minutes(Some("soon")), Some(DEFAULT_MINUTES));
    }

    #[test]
    fn keys_that_switch_something_are_known() {
        let is_switch = |keys: &[u8]| {
            let signs = Signs::default();
            signs.typed(keys);
            !signs.may_rest()
        };
        for keys in [&b"\x1bt"[..], b"a\x1b[Z", b"\x13"] {
            assert!(is_switch(keys), "{keys:?}");
        }
        // Text, arrows, a paste, Escape alone, F1.
        for keys in [
            &b"hello\r"[..],
            b"\x1b[A",
            b"\x1b[200~x\x1b[201~",
            b"\x1b",
            b"\x1bOP",
        ] {
            assert!(!is_switch(keys), "{keys:?}");
        }
    }

    #[test]
    fn another_conversation_in_the_same_process_counts() {
        let signs = Signs::default();
        signs.talks_in("one");
        signs.talks_in("one");
        assert!(signs.may_rest());
        signs.talks_in("two");
        assert!(!signs.may_rest());
    }
}
