//! Requests about the same thing keep their order: at the server, which runs
//! all others at once, and on the way to it, where a small one would overtake
//! a large one that goes in parts.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::Value;
use tokio::sync::OwnedMutexGuard;

use crate::rpc::chat_session_id;

/// Calls that run one after the other, in the order they arrived.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Lane {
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

pub fn lane_of(method: &str, params: &Value) -> Option<Lane> {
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

/// The requests that are leaving.
#[derive(Default)]
pub(super) struct Leaving(Mutex<HashMap<Lane, Arc<tokio::sync::Mutex<()>>>>);

impl Leaving {
    /// Waits until those before it in its lane have left. This one has when
    /// the guard is dropped.
    pub(super) async fn turn(&self, method: &str, params: &Value) -> Option<OwnedMutexGuard<()>> {
        let lane = lane_of(method, params)?;
        let turn = {
            let mut lanes = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            lanes.retain(|_, turn| Arc::strong_count(turn) > 1);
            lanes.entry(lane).or_default().clone()
        };
        Some(turn.lock_owned().await)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::json;

    use super::*;

    #[tokio::test]
    async fn only_the_same_lane_waits() {
        let leaving = Leaving::default();
        let turn = async |method: &str, id: &str| {
            let params = json!({ "chat_session_id": id });
            let turn = leaving.turn(method, &params);
            tokio::time::timeout(Duration::from_millis(20), turn).await
        };
        let first = turn("send_chat_message", "a").await.unwrap();
        assert!(turn("send_chat_message", "a").await.is_err());
        assert!(turn("send_chat_message", "b").await.is_ok());
        assert!(turn("write_claude_session", "a").await.is_ok());
        assert!(turn("load_initial_data", "a").await.unwrap().is_none());
        drop(first);
        assert!(turn("send_chat_message", "a").await.is_ok());
        assert!(leaving.0.lock().unwrap().len() <= 1);
    }
}
