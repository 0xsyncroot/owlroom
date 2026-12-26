//! What one connection keeps track of: the order of its calls, the terminals
//! it may see, and the Claude output on its way to it.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use owlroom::claude_sessions::PtyOut;
use owlroom::rpc::chat_session_id;
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};

use crate::ws::{Writer, send_message, send_text};

/// Methods handled by [`crate::RpcHost::claude_call`].
pub(crate) fn is_claude_method(method: &str) -> bool {
    matches!(
        method,
        "open_claude_session"
            | "leave_claude_session"
            | "write_claude_session"
            | "resize_claude_session"
            | "stop_claude_session"
            | "list_claude_sessions"
            | "list_claude_session_prompts"
            | "list_claude_session_activity"
            | "get_claude_session_overview"
            | "get_claude_instructions"
            | "fork_claude_session"
            | "set_claude_session_shared"
            | "open_claude_chat"
            | "load_claude_chat"
            | "load_claude_chat_file"
            | "leave_claude_chat"
            | "answer_claude_ask"
            | "give_claude_answer"
            | "answer_claude_question"
            | "set_claude_permission_mode"
            | "take_back_claude_message"
            | "get_cowork_identity"
            | "set_cowork_identity"
            | "list_team"
            | "list_claude_tags"
            | "set_workspace_shared"
            | "set_project_shared"
            | "list_shared_workspaces"
            | "list_shared_projects"
    )
}

/// Files of one prompt. The app itself lets a person pick five.
const MAX_ATTACHED: usize = 10;
/// Their size in all, before base64. That makes them a third larger, and
/// they still fit in one request (`owlroom::transport::MAX_REQUEST_BYTES`).
const MAX_ATTACHED_BYTES: usize = 45 << 20;

/// Why a request with these `attachments` is refused.
pub(crate) fn too_much_attached(params: &Value) -> Option<String> {
    let files = params["attachments"].as_array()?;
    let size = |file: &Value| file["data_base64"].as_str().map_or(0, str::len) / 4 * 3;
    let too_much =
        files.len() > MAX_ATTACHED || files.iter().map(size).sum::<usize>() > MAX_ATTACHED_BYTES;
    too_much.then(|| {
        let megabytes = MAX_ATTACHED_BYTES >> 20;
        format!("Attach at most {MAX_ATTACHED} files with {megabytes} MB in all")
    })
}

/// Calls that run one after the other, in the order they arrived.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Lane {
    /// Opening, keys and sizes of a Claude session.
    Session(String),
    /// Prompts of a session. Not with its keys: a prompt may wait until
    /// someone has answered Claude's question with them.
    Prompt(String),
    /// Watching and reading the chat of a session, which may have to read a
    /// large file. Not with its terminal, which may take
    /// a while to start.
    Chat(String),
    Pty(u64),
}

fn lane_of(method: &str, params: &Value) -> Option<Lane> {
    let session = || chat_session_id(params).map(str::to_string);
    match method {
        "open_claude_session"
        | "leave_claude_session"
        | "write_claude_session"
        | "resize_claude_session" => session().map(Lane::Session),
        "open_claude_chat" | "load_claude_chat" | "load_claude_chat_file" | "leave_claude_chat" => {
            session().map(Lane::Chat)
        }
        "send_chat_message" | "steer_queued_chat_message" | "set_claude_permission_mode" => {
            session().map(Lane::Prompt)
        }
        "write_pty" | "resize_pty" | "close_pty" => params["pty_id"].as_u64().map(Lane::Pty),
        _ => None,
    }
}

/// Hands out turns, so that calls about the same thing keep their order
/// while all others run at once.
#[derive(Default)]
pub(crate) struct Lanes {
    last: HashMap<Lane, oneshot::Receiver<()>>,
}

/// A place in a lane. The next call waits until this is dropped.
pub(crate) struct Turn {
    before: Option<oneshot::Receiver<()>>,
    _done: Option<oneshot::Sender<()>>,
}

impl Lanes {
    /// Call this in the order the requests arrived.
    pub(crate) fn enter(&mut self, method: &str, params: &Value) -> Turn {
        let Some(lane) = lane_of(method, params) else {
            return Turn {
                before: None,
                _done: None,
            };
        };
        self.last
            .retain(|_, done| matches!(done.try_recv(), Err(oneshot::error::TryRecvError::Empty)));
        let (done, wait) = oneshot::channel();
        Turn {
            before: self.last.insert(lane, wait),
            _done: Some(done),
        }
    }
}

impl Turn {
    pub(crate) async fn wait(&mut self) {
        if let Some(before) = self.before.take() {
            // An error means that the call before is done.
            let _ = before.await;
        }
    }
}

/// How much output is kept for a terminal that is still opening.
const MAX_HELD_EVENTS: usize = 2048;

/// Lets a connection see and use only the terminals it opened.
#[derive(Default)]
pub(crate) struct PtyGate {
    owned: HashSet<u64>,
    /// `spawn_pty` calls without an answer yet.
    spawning: usize,
    /// Output that may belong to one of them.
    held: Vec<(u64, Value)>,
}

impl PtyGate {
    /// Whether the event may be sent now.
    pub(crate) fn lets(&mut self, envelope: &Value) -> bool {
        let event = envelope["event"].as_str().unwrap_or_default();
        let ended = event == "pty-exit";
        if event != "pty-output" && !ended {
            return true;
        }
        let Some(id) = envelope["payload"]["pty_id"].as_u64() else {
            return false;
        };
        if self.owned.contains(&id) {
            if ended {
                self.owned.remove(&id);
            }
            return true;
        }
        if self.spawning > 0 && self.held.len() < MAX_HELD_EVENTS {
            self.held.push((id, envelope.clone()));
        }
        false
    }

    pub(crate) fn spawning(&mut self) {
        self.spawning += 1;
    }

    /// A `spawn_pty` was answered. Returns the output held for the terminal:
    /// send it after the answer.
    pub(crate) fn spawned(&mut self, pty_id: Option<u64>) -> Vec<Value> {
        self.spawning = self.spawning.saturating_sub(1);
        if let Some(id) = pty_id {
            self.owned.insert(id);
        }
        let mut ours = Vec::new();
        for (id, envelope) in std::mem::take(&mut self.held) {
            if Some(id) == pty_id {
                if self.lets(&envelope) {
                    ours.push(envelope);
                }
            } else if self.spawning > 0 {
                self.held.push((id, envelope));
            }
        }
        ours
    }

    /// The answer to a terminal call that must not reach the host.
    pub(crate) fn refuse(&self, method: &str, params: &Value) -> Option<Result<Value, String>> {
        if !matches!(method, "write_pty" | "resize_pty" | "close_pty") {
            return None;
        }
        // Without an id the host explains what is missing.
        let id = params["pty_id"].as_u64()?;
        if self.owned.contains(&id) {
            return None;
        }
        // Closing one that has ended is fine, as it always was.
        Some(match method {
            "close_pty" => Ok(Value::Null),
            _ => Err("PTY not found".to_string()),
        })
    }

    pub(crate) fn into_owned(self) -> HashSet<u64> {
        self.owned
    }
}

/// A session whose `open_claude_session` was answered.
pub(crate) struct Opened {
    pub pty_id: u64,
    pub base64: bool,
}

impl Opened {
    pub(crate) fn from_call(params: &Value, reply: &Value) -> Option<Self> {
        Some(Self {
            pty_id: reply["session"]["pty_id"].as_u64()?,
            base64: params["encoding"] == "base64",
        })
    }
}

/// Send Claude output to the client. What belongs to a session whose `open`
/// is not answered yet waits, so the client knows every id it receives.
pub(crate) async fn forward_claude_output(
    writer: Arc<Writer>,
    mut output: mpsc::Receiver<PtyOut>,
    mut opened: mpsc::UnboundedReceiver<Opened>,
) {
    let mut encodings: HashMap<u64, bool> = HashMap::new();
    let mut early: Vec<PtyOut> = Vec::new();
    loop {
        let ready = tokio::select! {
            biased;
            session = opened.recv() => {
                let Some(session) = session else { return };
                encodings.insert(session.pty_id, session.base64);
                let of_session = |out: &mut PtyOut| out.pty_id() == Some(session.pty_id);
                early.extract_if(.., of_session).collect()
            }
            out = output.recv() => {
                let Some(out) = out else { return };
                vec![out]
            }
        };
        for out in ready {
            if let PtyOut::Chat(chat) = &out {
                // Nothing goes out once the session is private again.
                if let Some(message) = chat.message() {
                    send_text(&writer, message).await;
                }
                continue;
            }
            let Some(id) = out.pty_id() else { continue };
            let Some(&base64) = encodings.get(&id) else {
                early.push(out);
                continue;
            };
            if matches!(out, PtyOut::Exit { .. }) {
                encodings.remove(&id);
            }
            send_message(&writer, &claude_event(&out, base64)).await;
        }
    }
}

fn claude_event(out: &PtyOut, base64: bool) -> Value {
    let (offset, bytes, snapshot, reset) = match out {
        PtyOut::Exit {
            pty_id,
            code,
            stopped_by,
        } => {
            let payload = json!({ "pty_id": pty_id, "code": code, "stopped_by": stopped_by });
            return json!({ "event": "pty-exit", "payload": payload });
        }
        PtyOut::Data { offset, bytes, .. } => (*offset, bytes, false, false),
        PtyOut::Snapshot {
            offset,
            bytes,
            reset,
            ..
        } => (*offset, bytes, true, *reset),
        PtyOut::Chat(_) => return Value::Null,
    };
    let payload = if base64 {
        use base64::Engine;
        let text = base64::engine::general_purpose::STANDARD.encode(bytes);
        let mut payload = json!({ "pty_id": out.pty_id(), "b64": text, "offset": offset });
        if snapshot {
            payload["snapshot"] = json!(true);
        }
        if reset {
            payload["reset"] = json!(true);
        }
        payload
    } else {
        // A plain terminal can only be told to start over in its own words.
        let clear: &[u8] = if reset { b"\x1bc" } else { b"" };
        let data = [clear, bytes].concat();
        json!({ "pty_id": out.pty_id(), "data": data })
    };
    json!({ "event": "pty-output", "payload": payload })
}

#[cfg(test)]
mod tests {
    use super::*;

    impl PtyGate {
        fn filter(&mut self, envelope: Value) -> Option<Value> {
            self.lets(&envelope).then_some(envelope)
        }
    }

    fn output(id: u64, n: u64) -> Value {
        json!({ "event": "pty-output", "payload": { "pty_id": id, "data": [n] } })
    }

    #[test]
    fn a_connection_sees_only_its_own_terminals() {
        let mut gate = PtyGate::default();
        assert_eq!(gate.filter(output(1, 0)), None);
        let other = json!({ "event": "agent-stream", "payload": { "pty_id": 1 } });
        assert!(gate.filter(other).is_some());

        // Output that comes before the answer waits for it, others' is lost.
        gate.spawning();
        gate.spawning();
        for (id, n) in [(2, 0), (3, 1), (2, 2), (4, 3)] {
            assert_eq!(gate.filter(output(id, n)), None);
        }
        assert_eq!(gate.spawned(Some(2)), [output(2, 0), output(2, 2)]);
        assert_eq!(gate.filter(output(2, 9)), Some(output(2, 9)));
        assert_eq!(gate.spawned(Some(3)), [output(3, 1)]);
        assert!(gate.held.is_empty());

        let id = |id: u64| json!({ "pty_id": id });
        for method in ["write_pty", "resize_pty"] {
            assert_eq!(gate.refuse(method, &id(2)), None);
            let refused = gate.refuse(method, &id(4)).unwrap();
            assert_eq!(refused.unwrap_err(), "PTY not found");
        }
        assert_eq!(gate.refuse("close_pty", &id(4)), Some(Ok(Value::Null)));
        assert_eq!(gate.refuse("close_pty", &id(2)), None);
        // An ended terminal is not closed again when the connection ends.
        let exit = json!({ "event": "pty-exit", "payload": id(3) });
        assert!(gate.filter(exit).is_some());
        assert!(gate.refuse("write_pty", &id(3)).is_some());
        assert_eq!(gate.into_owned(), HashSet::from([2]));
    }

    #[test]
    fn a_failed_spawn_leaves_nothing_behind() {
        let mut gate = PtyGate::default();
        gate.spawning();
        gate.filter(output(2, 0));
        assert!(gate.spawned(None).is_empty());
        assert!(gate.held.is_empty() && gate.into_owned().is_empty());
    }

    #[test]
    fn older_pages_of_a_chat_are_read_one_after_the_other() {
        let lane = |method: &str| lane_of(method, &json!({ "chat_session_id": "a" }));
        for method in [
            "open_claude_chat",
            "load_claude_chat",
            "load_claude_chat_file",
            "leave_claude_chat",
        ] {
            assert_eq!(lane(method), Some(Lane::Chat("a".into())), "{method}");
        }
    }

    #[tokio::test]
    async fn a_slow_call_holds_up_only_its_own_lane() {
        let mut lanes = Lanes::default();
        let session = |id: &str| json!({ "chat_session_id": id });
        let opening = lanes.enter("open_claude_session", &session("a"));
        let mut key = lanes.enter("write_claude_session", &session("a"));
        // Another session, a prompt, a stop and a list go ahead.
        for (method, params) in [
            ("write_claude_session", session("b")),
            ("send_chat_message", session("a")),
            ("stop_claude_session", session("a")),
            ("write_pty", json!({ "pty_id": 1 })),
            ("load_initial_data", json!({})),
        ] {
            lanes.enter(method, &params).wait().await;
        }
        let wait = std::time::Duration::from_millis(50);
        let too_early = tokio::time::timeout(wait, key.wait()).await;
        assert!(too_early.is_err());
        drop(opening);
        // The turn was taken by the cancelled wait above.
        key.wait().await;
        lanes.enter("write_pty", &json!({ "pty_id": 2 }));
        assert!(lanes.last.len() <= 2);
    }

    /// The handlers take both names, so both have an order.
    #[test]
    fn every_name_of_a_session_is_the_same_lane() {
        let old = json!({ "session_id": "a", "content": "x" });
        let new = json!({ "chat_session_id": "a", "content": "x" });
        for method in ["send_chat_message", "steer_queued_chat_message"] {
            let lane = Some(Lane::Prompt("a".into()));
            assert_eq!(
                (lane_of(method, &old), lane_of(method, &new)),
                (lane.clone(), lane)
            );
        }
        let nobody = json!({ "chat_session_id": 7 });
        assert_eq!(lane_of("send_chat_message", &nobody), None);
    }

    #[test]
    fn a_prompt_has_a_limit_for_its_files() {
        let files = |sizes: &[usize]| {
            let file = |size: &usize| json!({ "data_base64": "A".repeat(*size) });
            json!({ "attachments": sizes.iter().map(file).collect::<Vec<_>>() })
        };
        let refused = |sizes: &[usize]| too_much_attached(&files(sizes)).is_some();
        assert!(!refused(&[]) && !refused(&[1; MAX_ATTACHED]));
        assert!(refused(&[1; MAX_ATTACHED + 1]));
        let most = MAX_ATTACHED_BYTES / 3 * 4;
        assert!(!refused(&[most / 2, most / 2]) && refused(&[most / 2, most / 2 + 8]));
        assert!(most < owlroom::transport::MAX_REQUEST_BYTES);
        assert_eq!(too_much_attached(&json!({ "attachments": null })), None);
    }

    #[test]
    fn claude_output_takes_the_encoding_the_client_asked_for() {
        let bytes: Arc<[u8]> = Arc::from(&b"hi"[..]);
        let data = PtyOut::Data {
            pty_id: 5,
            offset: 7,
            bytes: bytes.clone(),
        };
        let expected = json!({ "pty_id": 5, "b64": "aGk=", "offset": 7 });
        assert_eq!(claude_event(&data, true)["payload"], expected);
        let expected = json!({ "pty_id": 5, "data": [104, 105] });
        assert_eq!(claude_event(&data, false)["payload"], expected);
        let snapshot = PtyOut::Snapshot {
            pty_id: 5,
            offset: 7,
            bytes,
            reset: true,
        };
        let shown = &claude_event(&snapshot, true)["payload"];
        assert_eq!(
            (&shown["snapshot"], &shown["reset"]),
            (&json!(true), &json!(true))
        );
        let shown = &claude_event(&snapshot, false)["payload"];
        assert_eq!(shown["data"], json!([27, 99, 104, 105]));
        let exit = claude_event(
            &PtyOut::Exit {
                pty_id: 5,
                code: Some(1),
                stopped_by: None,
            },
            true,
        );
        assert_eq!(
            exit,
            json!({
                "event": "pty-exit",
                "payload": { "pty_id": 5, "code": 1, "stopped_by": null },
            })
        );
    }
}
