//! Local aliases for terminals running on a paired server.
//!
//! PTY IDs are small per-process counters, so a remote terminal's ID can
//! equal a local one (or one from another remote). The frontend keys
//! terminal panes, `pty-output` and `pty-exit` on the bare ID, so every
//! remote PTY is given a local alias from a range no local counter reaches.
//! Requests are rewritten alias → remote on the way out and events remote →
//! alias on the way in; events for remote PTYs this window didn't open
//! (another client's terminals) are dropped.
//!
//! A new shell can print (or exit) before its `spawn_pty` response arrives,
//! while its ID is still unknown here. So while a spawn is in flight on a
//! connection, events for unknown IDs are held and handed back when the
//! spawn registers its alias.
//!
//! Claude sessions work the same way through `open_claude_session`. A
//! terminal opened with an output channel gets its bytes there (see
//! [`crate::pty_frame`]) instead of as events.

use std::collections::{HashMap, VecDeque};

use serde_json::Value;

use crate::pty_frame::{self, OutputChannel};

/// First alias handed out. Far above any local PTY counter and the ids of
/// local Claude sessions (`claude_sessions::FIRST_PTY_ID`), and well inside
/// JavaScript's 2^53 safe-integer range.
pub const REMOTE_PTY_ALIAS_BASE: u64 = 1 << 41;

pub const OPEN_CLAUDE: &str = "open_claude_session";
const LEAVE_CLAUDE: &str = "leave_claude_session";
const CLAUDE_CHANGED: &str = "claude-session-changed";

/// Whether the response names a terminal whose output may overtake it.
pub fn opens_terminal(method: &str) -> bool {
    matches!(method, "spawn_pty" | OPEN_CLAUDE)
}

const PTY_ID_METHODS: &[&str] = &["write_pty", "resize_pty", "close_pty"];

/// Events held per unknown remote terminal while a spawn is in flight.
/// Startup output is a prompt or a few lines; beyond this, older events go.
const MAX_EARLY_EVENTS_PER_PTY: usize = 256;
/// The same for a terminal that starts with a snapshot, which is drawn
/// wrongly when anything after it is missing. As many as the connection
/// itself keeps for a window that is behind.
const MAX_EARLY_EVENTS_AFTER_SNAPSHOT: usize = 4096;

/// A held event: name and (untranslated) payload.
pub type EarlyEvent = (String, Value);
const PTY_ID_EVENTS: &[&str] = &["pty-output", "pty-exit"];

pub struct PtyAliases {
    next: u64,
    by_alias: HashMap<u64, (String, u64)>,
    by_remote: HashMap<(String, u64), u64>,
    /// `spawn_pty` requests awaiting a response, per connection.
    spawns_in_flight: HashMap<String, usize>,
    /// Events for not-yet-registered remote terminals, oldest first.
    early: HashMap<(String, u64), VecDeque<EarlyEvent>>,
    /// Channels of open terminals, by alias.
    outputs: HashMap<u64, Output>,
    /// Alias of each Claude session open here, by connection and session id.
    claude: HashMap<(String, String), u64>,
}

struct Output {
    channel: OutputChannel,
    /// Bytes so far. Only counted for a peer that sends no offsets.
    seen: u64,
    /// A Claude session starts with a snapshot. What comes before it belongs
    /// to an earlier view of the same session.
    awaits_snapshot: bool,
    claude: bool,
}

impl Default for PtyAliases {
    fn default() -> Self {
        Self {
            next: REMOTE_PTY_ALIAS_BASE,
            by_alias: HashMap::new(),
            by_remote: HashMap::new(),
            spawns_in_flight: HashMap::new(),
            early: HashMap::new(),
            outputs: HashMap::new(),
            claude: HashMap::new(),
        }
    }
}

impl PtyAliases {
    fn register(&mut self, connection_id: &str, remote_id: u64) -> u64 {
        let key = (connection_id.to_string(), remote_id);
        if let Some(&alias) = self.by_remote.get(&key) {
            return alias;
        }
        let alias = self.next;
        self.next += 1;
        self.by_alias.insert(alias, key.clone());
        self.by_remote.insert(key, alias);
        alias
    }

    fn remove_alias(&mut self, alias: u64) {
        if let Some(key) = self.by_alias.remove(&alias) {
            self.by_remote.remove(&key);
        }
        self.claude.retain(|_, a| *a != alias);
    }

    fn close_view(&mut self, connection_id: &str, chat_session_id: &str) {
        let key = (connection_id.to_string(), chat_session_id.to_string());
        if let Some(alias) = self.claude.remove(&key) {
            self.remove_alias(alias);
            self.outputs.remove(&alias);
        }
    }

    /// Forget every alias belonging to a dropped connection.
    pub fn drop_connection(&mut self, connection_id: &str) {
        self.by_alias.retain(|_, (conn, _)| conn != connection_id);
        self.by_remote.retain(|(conn, _), _| conn != connection_id);
        self.spawns_in_flight.remove(connection_id);
        self.early.retain(|(conn, _), _| conn != connection_id);
        self.claude.retain(|(conn, _), _| conn != connection_id);
        let live = &self.by_alias;
        self.outputs.retain(|alias, _| live.contains_key(alias));
    }

    /// A request is about to go out on `connection_id`: rewrite its ids and
    /// get ready for output that overtakes the response.
    pub fn begin_call(
        &mut self,
        connection_id: &str,
        method: &str,
        params: &mut Value,
    ) -> Result<(), String> {
        self.translate_request(connection_id, method, params)?;
        // This window shows a session once, so opening it again replaces the
        // earlier view, also when that one is still being closed.
        if matches!(method, OPEN_CLAUDE | LEAVE_CLAUDE)
            && let Some(id) = params.get("chat_session_id").and_then(Value::as_str)
        {
            self.close_view(connection_id, id);
        }
        if opens_terminal(method) {
            if let Some(params) = params.as_object_mut() {
                params.insert("encoding".into(), "base64".into());
            }
            self.begin_spawn(connection_id);
        }
        Ok(())
    }

    /// The response to [`Self::begin_call`]'s request. Rewrites its ids and
    /// connects `channel`. Returns the events to emit, in order.
    pub fn finish_call(
        &mut self,
        connection_id: &str,
        method: &str,
        alias_in_request: Option<u64>,
        channel: Option<OutputChannel>,
        mut result: Value,
    ) -> (Value, Vec<EarlyEvent>) {
        let held = match method {
            OPEN_CLAUDE => {
                let held = self.register_claude(connection_id, channel, &mut result);
                self.end_spawn(connection_id);
                held
            }
            "list_claude_sessions" => {
                for session in result.as_array_mut().into_iter().flatten() {
                    self.localize_session(connection_id, session);
                }
                Vec::new()
            }
            _ => {
                let (translated, held) =
                    self.translate_response(connection_id, method, alias_in_request, result);
                result = translated;
                let alias = result.get("pty_id").and_then(Value::as_u64);
                if method == "spawn_pty"
                    && let (Some(alias), Some(channel)) = (alias, channel)
                {
                    self.outputs.insert(
                        alias,
                        Output {
                            channel,
                            seen: 0,
                            awaits_snapshot: false,
                            claude: false,
                        },
                    );
                }
                held
            }
        };
        let emit = held
            .into_iter()
            .filter_map(|(event, payload)| Some((event.clone(), self.deliver(&event, payload)?)))
            .collect();
        (result, emit)
    }

    /// An event from `connection_id`: rewrite its ids, and hand terminal
    /// output to its channel. `None` when nothing is left to emit.
    pub fn receive(&mut self, connection_id: &str, event: &str, payload: Value) -> Option<Value> {
        let mut payload = self.translate_event(connection_id, event, payload)?;
        if event == CLAUDE_CHANGED {
            self.localize_session(connection_id, &mut payload);
            // Sharing stopped: the last word on this session.
            if payload.get("shared") == Some(&Value::Bool(false))
                && let Some(id) = payload.get("chat_session_id").and_then(Value::as_str)
            {
                self.close_view(connection_id, id);
            }
        }
        self.deliver(event, payload)
    }

    fn register_claude(
        &mut self,
        connection_id: &str,
        channel: Option<OutputChannel>,
        result: &mut Value,
    ) -> Vec<EarlyEvent> {
        let session = &result["session"];
        let (Some(remote_id), Some(chat_session_id)) = (
            session["pty_id"].as_u64(),
            session["chat_session_id"].as_str().map(str::to_string),
        ) else {
            return Vec::new();
        };
        let alias = self.register(connection_id, remote_id);
        result["session"]["pty_id"] = Value::from(alias);
        let conn = connection_id.to_string();
        self.claude.insert((conn.clone(), chat_session_id), alias);
        if let Some(channel) = channel {
            self.outputs.insert(
                alias,
                Output {
                    channel,
                    seen: 0,
                    awaits_snapshot: true,
                    claude: true,
                },
            );
        }
        let mut held: Vec<EarlyEvent> = self
            .early
            .remove(&(conn, remote_id))
            .unwrap_or_default()
            .into();
        // Everything before the newest snapshot is in it.
        if let Some(newest) = held.iter().rposition(|(_, payload)| is_snapshot(payload)) {
            held.drain(..newest);
        }
        held.into_iter()
            .filter_map(|(event, payload)| {
                let payload = self.translate_event(connection_id, &event, payload)?;
                Some((event, payload))
            })
            .collect()
    }

    /// The `pty_id` of a session as this window knows it: its alias, or 0
    /// while the session is not open here.
    fn localize_session(&self, connection_id: &str, session: &mut Value) {
        if let Some(remote_id) = session.get("pty_id").and_then(Value::as_u64) {
            let key = (connection_id.to_string(), remote_id);
            session["pty_id"] = self.by_remote.get(&key).copied().unwrap_or(0).into();
        }
    }

    /// Hand a translated terminal event to its channel. Returns what is still
    /// to be emitted: events of terminals without one, and a shell's exit,
    /// which the window also listens for.
    fn deliver(&mut self, event: &str, payload: Value) -> Option<Value> {
        if !PTY_ID_EVENTS.contains(&event) {
            return Some(payload);
        }
        let Some(alias) = payload.get("pty_id").and_then(Value::as_u64) else {
            return Some(payload);
        };
        if event == "pty-exit" {
            let Some(output) = self.outputs.remove(&alias) else {
                return Some(payload);
            };
            let code = payload.get("code").and_then(Value::as_i64);
            pty_frame::send(&output.channel, pty_frame::exit(code));
            return (!output.claude).then_some(payload);
        }
        let Some(output) = self.outputs.get_mut(&alias) else {
            return Some(payload);
        };
        let snapshot = is_snapshot(&payload);
        if output.awaits_snapshot && !snapshot {
            return None;
        }
        output.awaits_snapshot = false;
        let Some(bytes) = output_bytes(&payload) else {
            tracing::warn!(target: "claudette::remote", "unreadable terminal output from a peer");
            return None;
        };
        let offset = payload.get("offset").and_then(Value::as_u64);
        output.seen = offset.unwrap_or(output.seen + bytes.len() as u64);
        let frame = if snapshot {
            let reset = payload.get("reset").and_then(Value::as_bool) == Some(true);
            pty_frame::snapshot(output.seen, &bytes, reset)
        } else {
            pty_frame::data(output.seen, &bytes)
        };
        pty_frame::send(&output.channel, frame);
        None
    }

    /// A `spawn_pty` request is about to go out on `connection_id`.
    pub fn begin_spawn(&mut self, connection_id: &str) {
        *self
            .spawns_in_flight
            .entry(connection_id.to_string())
            .or_default() += 1;
    }

    /// A `spawn_pty` request on `connection_id` finished (either way).
    /// Once none are left, held events belong to terminals this window
    /// didn't open, so they're dropped.
    pub fn end_spawn(&mut self, connection_id: &str) {
        let remaining = match self.spawns_in_flight.get_mut(connection_id) {
            Some(count) => {
                *count = count.saturating_sub(1);
                *count
            }
            None => 0,
        };
        if remaining == 0 {
            self.spawns_in_flight.remove(connection_id);
            self.early.retain(|(conn, _), _| conn != connection_id);
        }
    }

    /// Rewrite an outgoing request's `pty_id` from alias to remote ID.
    pub fn translate_request(
        &self,
        connection_id: &str,
        method: &str,
        params: &mut Value,
    ) -> Result<(), String> {
        if !PTY_ID_METHODS.contains(&method) {
            return Ok(());
        }
        let alias = params
            .get("pty_id")
            .and_then(|v| v.as_u64())
            .ok_or("missing pty_id")?;
        let (conn, remote_id) = self
            .by_alias
            .get(&alias)
            .ok_or_else(|| format!("Unknown remote terminal {alias}"))?;
        if conn != connection_id {
            return Err(format!(
                "Terminal {alias} belongs to a different remote connection"
            ));
        }
        params["pty_id"] = Value::from(*remote_id);
        Ok(())
    }

    /// Rewrite a response after it comes back: register the new terminal
    /// from `spawn_pty`, forget a closed one.
    ///
    /// For `spawn_pty`, also returns the terminal's events that arrived
    /// before this response, translated and ready to emit in order. (The
    /// caller must have called [`Self::begin_spawn`].)
    pub fn translate_response(
        &mut self,
        connection_id: &str,
        method: &str,
        alias_in_request: Option<u64>,
        mut result: Value,
    ) -> (Value, Vec<EarlyEvent>) {
        let mut early = Vec::new();
        match method {
            "spawn_pty" => {
                if let Some(remote_id) = result.get("pty_id").and_then(|v| v.as_u64()) {
                    result["pty_id"] = Value::from(self.register(connection_id, remote_id));
                    let held = self
                        .early
                        .remove(&(connection_id.to_string(), remote_id))
                        .unwrap_or_default();
                    early = held
                        .into_iter()
                        .filter_map(|(event, payload)| {
                            let payload = self.translate_event(connection_id, &event, payload)?;
                            Some((event, payload))
                        })
                        .collect();
                }
                self.end_spawn(connection_id);
            }
            "close_pty" => {
                if let Some(alias) = alias_in_request {
                    self.remove_alias(alias);
                }
            }
            _ => {}
        }
        (result, early)
    }

    /// Rewrite an incoming event's `pty_id` from remote ID to alias.
    /// `None` means the event isn't for a terminal this window opened.
    pub fn translate_event(
        &mut self,
        connection_id: &str,
        event: &str,
        mut payload: Value,
    ) -> Option<Value> {
        if !PTY_ID_EVENTS.contains(&event) {
            return Some(payload);
        }
        let remote_id = payload.get("pty_id").and_then(|v| v.as_u64())?;
        let key = (connection_id.to_string(), remote_id);
        let Some(&alias) = self.by_remote.get(&key) else {
            if self.spawns_in_flight.contains_key(connection_id) {
                let held = self.early.entry(key).or_default();
                let drawn = held.front().is_some_and(|(_, first)| is_snapshot(first));
                let limit = match drawn {
                    true => MAX_EARLY_EVENTS_AFTER_SNAPSHOT,
                    false => MAX_EARLY_EVENTS_PER_PTY,
                };
                if held.len() >= limit {
                    held.remove(usize::from(drawn));
                }
                held.push_back((event.to_string(), payload));
            }
            return None;
        };
        payload["pty_id"] = Value::from(alias);
        if event == "pty-exit" {
            self.remove_alias(alias);
        }
        Some(payload)
    }
}

/// A reset is one too: it repeats what is on the screen.
fn is_snapshot(payload: &Value) -> bool {
    ["snapshot", "reset"]
        .iter()
        .any(|key| payload.get(key).and_then(Value::as_bool) == Some(true))
}

/// The bytes of a `pty-output` payload: `b64`, or a number array from a peer
/// that does not know the encoding.
fn output_bytes(payload: &Value) -> Option<Vec<u8>> {
    if let Some(b64) = payload.get("b64").and_then(Value::as_str) {
        return claudette::base64_decode(b64).ok();
    }
    payload
        .get("data")?
        .as_array()?
        .iter()
        .map(|n| n.as_u64().and_then(|n| u8::try_from(n).ok()))
        .collect()
}

#[cfg(test)]
#[path = "remote_pty_channel_tests.rs"]
mod channel_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn spawned(aliases: &mut PtyAliases, conn: &str, remote_id: u64) -> u64 {
        aliases.begin_spawn(conn);
        aliases
            .translate_response(conn, "spawn_pty", None, json!({"pty_id": remote_id}))
            .0["pty_id"]
            .as_u64()
            .unwrap()
    }

    #[test]
    fn spawn_hands_out_aliases_outside_the_local_range() {
        let mut aliases = PtyAliases::default();
        let a = spawned(&mut aliases, "c1", 1);
        let b = spawned(&mut aliases, "c2", 1);
        assert!(a >= REMOTE_PTY_ALIAS_BASE);
        assert_ne!(a, b, "same remote ID on two servers must not collide");
    }

    #[test]
    fn requests_and_events_round_trip_through_the_alias() {
        let mut aliases = PtyAliases::default();
        let alias = spawned(&mut aliases, "c1", 7);

        let mut params = json!({"pty_id": alias, "data": [104]});
        aliases
            .translate_request("c1", "write_pty", &mut params)
            .unwrap();
        assert_eq!(params["pty_id"], 7);

        let event = aliases
            .translate_event("c1", "pty-output", json!({"pty_id": 7, "data": [1]}))
            .unwrap();
        assert_eq!(event["pty_id"], alias);
    }

    #[test]
    fn events_for_terminals_this_window_did_not_open_are_dropped() {
        let mut aliases = PtyAliases::default();
        spawned(&mut aliases, "c1", 7);
        assert!(
            aliases
                .translate_event("c1", "pty-output", json!({"pty_id": 8}))
                .is_none()
        );
        assert!(
            aliases
                .translate_event("c2", "pty-output", json!({"pty_id": 7}))
                .is_none()
        );
    }

    #[test]
    fn exit_and_close_forget_the_alias() {
        let mut aliases = PtyAliases::default();
        let a = spawned(&mut aliases, "c1", 1);
        aliases.translate_event("c1", "pty-exit", json!({"pty_id": 1}));
        assert!(
            aliases
                .translate_request("c1", "write_pty", &mut json!({"pty_id": a}))
                .is_err()
        );

        let b = spawned(&mut aliases, "c1", 2);
        let _ = aliases.translate_response("c1", "close_pty", Some(b), json!(null));
        assert!(
            aliases
                .translate_event("c1", "pty-output", json!({"pty_id": 2}))
                .is_none()
        );
    }

    #[test]
    fn requests_against_another_connections_alias_are_rejected() {
        let mut aliases = PtyAliases::default();
        let a = spawned(&mut aliases, "c1", 1);
        assert!(
            aliases
                .translate_request("c2", "resize_pty", &mut json!({"pty_id": a}))
                .is_err()
        );
    }

    #[test]
    fn non_pty_traffic_passes_through() {
        let mut aliases = PtyAliases::default();
        let mut params = json!({"chat_session_id": "s"});
        aliases
            .translate_request("c1", "send_chat_message", &mut params)
            .unwrap();
        assert_eq!(params, json!({"chat_session_id": "s"}));
        assert_eq!(
            aliases.translate_event("c1", "agent-stream", json!({"a": 1})),
            Some(json!({"a": 1}))
        );
    }

    #[test]
    fn output_before_the_spawn_response_is_held_and_returned() {
        let mut aliases = PtyAliases::default();
        aliases.begin_spawn("c1");
        assert!(
            aliases
                .translate_event("c1", "pty-output", json!({"pty_id": 9, "data": [36]}))
                .is_none()
        );
        let (result, early) =
            aliases.translate_response("c1", "spawn_pty", None, json!({"pty_id": 9}));
        let alias = result["pty_id"].as_u64().unwrap();
        assert_eq!(early.len(), 1);
        assert_eq!(early[0].0, "pty-output");
        assert_eq!(early[0].1["pty_id"], alias);
        assert_eq!(early[0].1["data"], json!([36]));
    }

    #[test]
    fn an_immediate_exit_is_delivered_and_forgets_the_alias() {
        let mut aliases = PtyAliases::default();
        aliases.begin_spawn("c1");
        aliases.translate_event("c1", "pty-exit", json!({"pty_id": 9}));
        let (result, early) =
            aliases.translate_response("c1", "spawn_pty", None, json!({"pty_id": 9}));
        let alias = result["pty_id"].as_u64().unwrap();
        assert_eq!(
            early,
            vec![("pty-exit".to_string(), json!({"pty_id": alias}))]
        );
        assert!(
            aliases
                .translate_request("c1", "write_pty", &mut json!({"pty_id": alias}))
                .is_err()
        );
    }

    #[test]
    fn other_terminals_events_are_not_held_once_no_spawn_is_pending() {
        let mut aliases = PtyAliases::default();
        aliases.begin_spawn("c1");
        aliases.translate_event("c1", "pty-output", json!({"pty_id": 4, "data": []}));
        // A different terminal came back; 4 belongs to someone else.
        let (_, early) = aliases.translate_response("c1", "spawn_pty", None, json!({"pty_id": 9}));
        assert!(early.is_empty());
        assert!(aliases.early.is_empty());
        // And nothing is held while no spawn is in flight.
        aliases.translate_event("c1", "pty-output", json!({"pty_id": 4, "data": []}));
        assert!(aliases.early.is_empty());
    }

    #[test]
    fn held_events_are_bounded() {
        let mut aliases = PtyAliases::default();
        aliases.begin_spawn("c1");
        for i in 0..(MAX_EARLY_EVENTS_PER_PTY + 10) {
            aliases.translate_event("c1", "pty-output", json!({"pty_id": 9, "data": [i]}));
        }
        let (_, early) = aliases.translate_response("c1", "spawn_pty", None, json!({"pty_id": 9}));
        assert_eq!(early.len(), MAX_EARLY_EVENTS_PER_PTY);
        assert_eq!(early[0].1["data"], json!([10]));
    }

    /// The answer that opens a Claude session may take a while on a slow
    /// link, and its screen goes on meanwhile.
    #[test]
    fn nothing_after_a_held_snapshot_is_lost() {
        let mut aliases = PtyAliases::default();
        aliases.begin_spawn("c1");
        let first = json!({"pty_id": 9, "data": [0], "snapshot": true});
        aliases.translate_event("c1", "pty-output", first);
        for i in 1..3000 {
            aliases.translate_event("c1", "pty-output", json!({"pty_id": 9, "data": [i]}));
        }
        let (_, early) = aliases.translate_response("c1", "spawn_pty", None, json!({"pty_id": 9}));
        let seen = early.iter().map(|(_, payload)| payload["data"][0].as_u64());
        assert!(seen.eq((0..3000).map(Some)));
    }
}
