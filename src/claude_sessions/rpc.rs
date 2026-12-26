//! The JSON form of the session methods, shared by Tauri and remote calls.

use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;

use super::chat::Opening;
use super::manager::ClaudeSessions;
use super::{NOT_FOUND, OpenReply, OutSink, Viewer};

/// Size for a client that sends none.
const DEFAULT_SIZE: (u16, u16) = (80, 24);

impl ClaudeSessions {
    /// Handle one of the Claude session methods. `None` when `method` is not
    /// one of them. `remote`: the caller is another machine, so only shared
    /// sessions exist for it.
    pub async fn rpc(
        self: &Arc<Self>,
        method: &str,
        params: &Value,
        viewer: &Viewer,
        out: &OutSink,
        remote: bool,
    ) -> Option<Result<Value, String>> {
        let viewer = self.colored(viewer.clone());
        let call = Call {
            sessions: self,
            params,
            viewer: &viewer,
            remote,
        };
        let answer = match method {
            "open_claude_session" => call.open(out).await,
            "leave_claude_session" => call.leave(),
            "write_claude_session" => call.write().await,
            "resize_claude_session" => call.resize(),
            "stop_claude_session" => call.stop().await,
            "list_claude_sessions" => call.list(),
            "list_claude_session_prompts" => call.prompts().await,
            "list_claude_session_activity" => call.activity().await,
            "get_claude_session_overview" => call.overview().await,
            "get_claude_instructions" => call.instructions().await,
            "set_claude_session_shared" => call.set_shared(),
            "list_team" => json_of(self.list_team(&viewer)),
            "list_claude_tags" => json_of(self.tags_waiting_for(&viewer)),
            "open_claude_chat" => call.open_chat(out).await,
            "load_claude_chat" => call.load_chat().await,
            "load_claude_chat_file" => call.load_chat_file().await,
            "leave_claude_chat" => call.leave_chat(),
            "answer_claude_ask" => call.answer_ask(),
            "give_claude_answer" => call.give_answer(),
            "set_claude_permission_mode" => call.set_mode().await,
            "answer_claude_question" => call.answer_question().await,
            "take_back_claude_message" => call.take_back().await,
            "get_cowork_identity"
            | "set_cowork_identity"
            | "set_workspace_shared"
            | "set_project_shared"
            | "list_shared_workspaces"
            | "list_shared_projects"
            | "fork_claude_session"
                if remote =>
            {
                Err(local_only())
            }
            "fork_claude_session" => call.fork().await,
            _ => return None,
        };
        Some(answer.map(|mut value| {
            if remote {
                self.hide_names(&mut value);
            }
            value
        }))
    }
}

fn local_only() -> String {
    "Only the machine that runs the session can do this".to_string()
}

fn json_of<T: Serialize>(value: T) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|e| e.to_string())
}

struct Call<'a> {
    sessions: &'a Arc<ClaudeSessions>,
    params: &'a Value,
    viewer: &'a Viewer,
    remote: bool,
}

impl Call<'_> {
    fn id(&self) -> Result<&str, String> {
        self.params["chat_session_id"]
            .as_str()
            .ok_or_else(|| "Missing chat_session_id".to_string())
    }

    /// The session named in the call, if this caller may know about it.
    fn visible_id(&self) -> Result<&str, String> {
        let id = self.id()?;
        if self.remote && !self.sessions.is_shared(id) {
            return Err(NOT_FOUND.to_string());
        }
        Ok(id)
    }

    fn size(&self) -> (u16, u16) {
        let side = |key: &str| {
            let side = self.params[key].as_u64()?;
            Some(side.min(u64::from(u16::MAX)) as u16)
        };
        (
            side("cols").unwrap_or(DEFAULT_SIZE.0),
            side("rows").unwrap_or(DEFAULT_SIZE.1),
        )
    }

    async fn open(&self, out: &OutSink) -> Result<Value, String> {
        let id = self.visible_id()?;
        let (viewer, out) = (self.viewer.clone(), out.clone());
        // Clients from before `output` all show the terminal.
        if self.params["output"] == false {
            let open = self.sessions.open_without_terminal(id, viewer, out);
            return self.opened(open.await?);
        }
        let (cols, rows) = self.size();
        self.opened(self.sessions.open(id, viewer, cols, rows, out).await?)
    }

    fn opened(&self, mut reply: OpenReply) -> Result<Value, String> {
        reply.session = self.sessions.as_seen_by(reply.session, self.viewer);
        json_of(reply)
    }

    fn leave(&self) -> Result<Value, String> {
        self.sessions.leave(self.id()?, &self.viewer.id);
        Ok(Value::Null)
    }

    async fn write(&self) -> Result<Value, String> {
        let id = self.visible_id()?;
        let data = input_bytes(&self.params["data"])?;
        self.sessions.write(id, &self.viewer.id, &data).await?;
        Ok(Value::Null)
    }

    fn resize(&self) -> Result<Value, String> {
        let id = self.visible_id()?;
        let (cols, rows) = self.size();
        self.sessions.resize(id, &self.viewer.id, cols, rows)?;
        Ok(Value::Null)
    }

    async fn stop(&self) -> Result<Value, String> {
        let by = self.viewer.clone();
        let id = self.visible_id()?;
        match self.params["with_children"].as_bool() {
            Some(true) => self.sessions.stop_with_children(id, by).await,
            _ => self.sessions.stop_by(id, by).await,
        }
        Ok(Value::Null)
    }

    fn list(&self) -> Result<Value, String> {
        let mut sessions = self.sessions.list();
        sessions.retain(|session| !self.remote || session.shared);
        let seen = sessions.into_iter();
        let seen = seen.map(|session| self.sessions.as_seen_by(session, self.viewer));
        json_of(seen.collect::<Vec<_>>())
    }

    async fn prompts(&self) -> Result<Value, String> {
        let (before, limit) = (&self.params["before_id"], &self.params["limit"]);
        let (before, limit) = (before.as_i64(), limit.as_u64());
        let list = self
            .sessions
            .list_prompts(self.visible_id()?, before, limit);
        let prompts = list.await?;
        // Sharing may have ended while they were read.
        self.visible_id()?;
        json_of(prompts)
    }

    async fn activity(&self) -> Result<Value, String> {
        let (id, before) = (self.visible_id()?, self.params["before"].as_str());
        let with_children = self.params["with_children"] == true;
        let limit = self.params["limit"].as_u64();
        let list = self
            .sessions
            .list_activity(id, with_children, before, limit, self.remote);
        let page = list.await?;
        // Sharing may have ended while it was read.
        self.visible_id()?;
        json_of(page)
    }

    async fn overview(&self) -> Result<Value, String> {
        let overview = self.sessions.overview(self.visible_id()?).await?;
        // Sharing may have ended while it was read.
        self.visible_id()?;
        json_of(overview)
    }

    async fn instructions(&self) -> Result<Value, String> {
        let instructions = self.sessions.instructions(self.visible_id()?, self.remote);
        let instructions = instructions.await?;
        // Sharing may have ended while they were read.
        self.visible_id()?;
        json_of(instructions)
    }

    async fn fork(&self) -> Result<Value, String> {
        json_of(self.sessions.fork(self.id()?).await?)
    }

    async fn open_chat(&self, out: &OutSink) -> Result<Value, String> {
        let id = self.visible_id()?;
        let opening = Opening {
            limit: self.params["limit"].as_u64(),
            name: self.params["opening"].as_str().map(str::to_string),
            only_added: self.params["only_added"] == true,
        };
        let open = self
            .sessions
            .open_chat(id, self.viewer, opening, out.clone());
        let page = open.await?;
        // Sharing may have ended while it was read.
        self.visible_id()?;
        json_of(page)
    }

    async fn load_chat(&self) -> Result<Value, String> {
        let (id, limit) = (self.visible_id()?, self.params["limit"].as_u64());
        let epoch = self.params["epoch"].as_u64().ok_or("Missing epoch")?;
        let before = self.params["before"].as_str().ok_or("Missing before")?;
        let older = self.sessions.load_chat(id, epoch, before, limit).await?;
        // Sharing may have ended while they were read.
        self.visible_id()?;
        json_of(older)
    }

    async fn load_chat_file(&self) -> Result<Value, String> {
        let id = self.visible_id()?;
        let entry = self.params["entry_id"].as_str().ok_or("Missing entry_id")?;
        let index = self.params["index"].as_u64().ok_or("Missing index")?;
        let file = self.sessions.load_chat_file(id, entry, index).await?;
        // Sharing may have ended while it was read.
        self.visible_id()?;
        json_of(file)
    }

    fn leave_chat(&self) -> Result<Value, String> {
        let opening = self.params["opening"].as_str();
        self.sessions
            .leave_chat(self.id()?, &self.viewer.id, opening)?;
        Ok(Value::Null)
    }

    fn answer_ask(&self) -> Result<Value, String> {
        let id = self.visible_id()?;
        let ask = self.params["ask_id"].as_str().ok_or("Missing ask_id")?;
        let answer = serde_json::from_value(self.params["answer"].clone());
        let answer = answer.map_err(|_| "This is not an answer")?;
        self.sessions.answer_ask(id, self.viewer, ask, answer)?;
        Ok(Value::Null)
    }

    fn give_answer(&self) -> Result<Value, String> {
        let id = self.visible_id()?;
        let ask = self.params["ask_id"].as_str().ok_or("Missing ask_id")?;
        let question = self.params["question"].as_u64();
        let question = question.and_then(|at| usize::try_from(at).ok());
        let question = question.ok_or("Missing question")?;
        let answer = self.params["answer"].as_str().ok_or("Missing answer")?;
        let change = self.params["change"] == true;
        self.sessions
            .give_answer(id, self.viewer, ask, (question, answer), change)?;
        Ok(Value::Null)
    }

    async fn set_mode(&self) -> Result<Value, String> {
        let mode = self.params["mode"].as_str().ok_or("Missing mode")?;
        let id = self.visible_id()?;
        self.sessions.set_mode(id, self.viewer, mode).await?;
        Ok(Value::Null)
    }

    async fn take_back(&self) -> Result<Value, String> {
        let text = self.params["text"].as_str().ok_or("Missing text")?;
        let id = self.visible_id()?;
        json_of(self.sessions.take_back(id, text, self.viewer).await?)
    }

    async fn answer_question(&self) -> Result<Value, String> {
        let text = |key: &str| {
            let text = self.params[key].as_str();
            text.ok_or_else(|| format!("Missing {key}"))
        };
        let (question, option) = (text("question_id")?, text("option")?);
        let id = self.visible_id()?;
        self.sessions
            .answer_question(id, self.viewer, question, option)
            .await?;
        Ok(Value::Null)
    }

    fn set_shared(&self) -> Result<Value, String> {
        if self.remote {
            return Err(local_only());
        }
        let shared = self.params["shared"].as_bool().ok_or("Missing shared")?;
        json_of(self.sessions.share_by(self.id()?, shared, self.viewer))
    }
}

/// Typed input: a string, or an array of byte values.
fn input_bytes(data: &Value) -> Result<Vec<u8>, String> {
    let bytes = match data {
        Value::String(text) => Some(text.as_bytes().to_vec()),
        Value::Array(items) => items
            .iter()
            .map(|item| item.as_u64().and_then(|byte| u8::try_from(byte).ok()))
            .collect(),
        _ => None,
    };
    bytes.ok_or_else(|| "data must be a string or an array of bytes".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn input_is_taken_byte_for_byte() {
        assert_eq!(input_bytes(&json!("ệ\r")).unwrap(), "ệ\r".as_bytes());
        assert_eq!(input_bytes(&json!([0, 255, 27])).unwrap(), [0, 255, 27]);
        for bad in [json!([256]), json!([-1]), json!(null), json!(["a"])] {
            assert!(input_bytes(&bad).is_err(), "{bad}");
        }
    }
}
