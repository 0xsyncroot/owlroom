//! Commands for native Claude sessions. Thin: the sessions live in
//! `owlroom::claude_sessions`.

use owlroom::claude_sessions::activity::HostActivityPage;
use owlroom::claude_sessions::chat::{
    AskAnswer, CHAT_EVENT, ChatPage, Conversations, OlderEntries, Opening, Picture, Points,
};
use owlroom::claude_sessions::notes::{InstructionFile, Instructions, Notes, Whose};
use owlroom::claude_sessions::overview::Overview;
use owlroom::claude_sessions::rewind::{Restore, WentBack};
use owlroom::claude_sessions::take_back::TakenBack;
use owlroom::claude_sessions::{
    ClaudeSessions, LOCAL_VIEWER, LiveSession, NOT_FOUND, OpenReply, PtyOut, Viewer, clean_emoji,
    clean_identity, out_channel,
};
use owlroom::db::Database;
use owlroom::model::{ChatSession, ClaudeSessionPrompt, Person};
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, State};

use crate::claude_host::CLAUDE_SESSION_CHANGED;
use crate::pty_frame::{OnOutput, sink_for};
use crate::remote::RemoteConnectionManager;
use crate::state::AppState;

const NAME_SETTING: &str = "cowork_name";
const ROLE_SETTING: &str = "cowork_role";
const EMOJI_SETTING: &str = "cowork_emoji";

/// How this person shows up on machines they work with.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CoworkIdentity {
    pub name: String,
    pub role: String,
    /// Empty: their initials stand for them.
    pub emoji: String,
    pub machine_name: String,
}

impl CoworkIdentity {
    pub(crate) fn read(db: &Database) -> Result<Self, String> {
        let setting = |key: &str| {
            db.get_app_setting(key)
                .map(|value| clean_identity(&value.unwrap_or_default()))
                .map_err(|e| e.to_string())
        };
        let emoji = db.get_app_setting(EMOJI_SETTING);
        let emoji = emoji.map_err(|e| e.to_string())?.unwrap_or_default();
        let machine_name = machine_name();
        let name = match setting(NAME_SETTING)? {
            name if name.is_empty() => machine_name.clone(),
            name => name,
        };
        Ok(Self {
            name,
            role: setting(ROLE_SETTING)?,
            emoji: clean_emoji(&emoji),
            machine_name,
        })
    }

    /// An empty name goes back to the machine's name. Without an `emoji` the
    /// one before stays.
    fn save(db: &Database, name: &str, role: &str, emoji: Option<&str>) -> Result<Self, String> {
        let mut values = vec![
            (NAME_SETTING, clean_identity(name)),
            (ROLE_SETTING, clean_identity(role)),
        ];
        values.extend(emoji.map(|emoji| (EMOJI_SETTING, clean_emoji(emoji))));
        for (key, value) in values {
            db.set_app_setting(key, &value).map_err(|e| e.to_string())?;
        }
        Self::read(db)
    }

    pub(crate) fn person(&self) -> Person {
        Person::new(&self.name, &self.role).with_emoji(&self.emoji)
    }
}

pub(crate) fn machine_name() -> String {
    clean_identity(&gethostname::gethostname().to_string_lossy())
}

/// The person at this machine.
pub(crate) fn local_viewer(state: &AppState) -> Viewer {
    let me = open_db(state).and_then(|db| CoworkIdentity::read(&db));
    let me = me.map_or_else(|_| Person::new(machine_name(), ""), |me| me.person());
    let me = Viewer::new(LOCAL_VIEWER, &me.name, &me.role).with_emoji(&me.emoji);
    state.claude_sessions.person_here(me)
}

fn open_db(state: &AppState) -> Result<Database, String> {
    Database::open(&state.db_path).map_err(|e| e.to_string())
}

/// Whether a paired machine may work with the session: it is shared, or it
/// runs something else than Claude, which was never private.
pub(crate) fn open_to_paired(sessions: &ClaudeSessions, db: &Database, id: &str) -> bool {
    sessions.is_shared(id)
        || (sessions.get(id).is_none() && super::agent_backends::session_runs_other_harness(db, id))
}

/// `output: false` for a window that shows the chat only: it takes part in
/// everything, but gets no output and has no size.
#[tauri::command]
pub async fn open_claude_session(
    chat_session_id: String,
    cols: Option<u16>,
    rows: Option<u16>,
    output: Option<bool>,
    on_output: OnOutput,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<OpenReply, String> {
    let (sessions, id) = (&state.claude_sessions, &chat_session_id);
    let (me, out) = (
        local_viewer(&state),
        on_output.0.ok_or("Missing on_output")?,
    );
    let opened = if output == Some(false) {
        let out = sink_for(out);
        sessions.open_without_terminal(id, me, out).await
    } else {
        let (cols, rows) = (cols.ok_or("Missing cols")?, rows.ok_or("Missing rows")?);
        sessions.open(id, me, cols, rows, sink_for(out)).await
    };
    opened.map_err(|e| crate::missing_cli::handle_err(&app, &e).unwrap_or(e))
}

#[tauri::command]
pub fn leave_claude_session(chat_session_id: String, state: State<'_, AppState>) {
    state.claude_sessions.leave(&chat_session_id, LOCAL_VIEWER);
}

#[tauri::command]
pub async fn write_claude_session(
    chat_session_id: String,
    data: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .claude_sessions
        .write(&chat_session_id, LOCAL_VIEWER, data.as_bytes())
        .await
}

#[tauri::command]
pub async fn resize_claude_session(
    chat_session_id: String,
    cols: u16,
    rows: u16,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .claude_sessions
        .resize(&chat_session_id, LOCAL_VIEWER, cols, rows)
}

/// End Claude for everyone who has the session open.
#[tauri::command]
pub async fn stop_claude_session(
    chat_session_id: String,
    with_children: Option<bool>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    // The person ended it; a review it carried out did not finish.
    crate::commands::review_workspace::on_user_stop(&chat_session_id);
    let by = local_viewer(&state);
    let sessions = &state.claude_sessions;
    match with_children {
        Some(true) => sessions.stop_with_children(&chat_session_id, by).await,
        _ => sessions.stop_by(&chat_session_id, by).await,
    }
    Ok(())
}

#[tauri::command]
pub fn list_claude_sessions(state: State<'_, AppState>) -> Vec<LiveSession> {
    state.claude_sessions.list()
}

/// Who sent which prompt: the newest page before `before_id`, oldest first.
#[tauri::command]
pub async fn list_claude_session_prompts(
    chat_session_id: String,
    before_id: Option<i64>,
    limit: Option<u64>,
    state: State<'_, AppState>,
) -> Result<Vec<ClaudeSessionPrompt>, String> {
    state
        .claude_sessions
        .list_prompts(&chat_session_id, before_id, limit)
        .await
}

/// Who decided what and who was here: the newest page before the entry
/// `before`, oldest first. With the pairing, which paired machines don't get.
#[tauri::command]
pub async fn list_claude_session_activity(
    chat_session_id: String,
    with_children: Option<bool>,
    before: Option<String>,
    limit: Option<u64>,
    state: State<'_, AppState>,
) -> Result<HostActivityPage, String> {
    let with_children = with_children.unwrap_or_default();
    let page = state
        .claude_sessions
        .list_activity(
            &chat_session_id,
            with_children,
            before.as_deref(),
            limit,
            false,
        )
        .await?;
    Ok(page.into())
}

/// Its background tasks and the files it changed. From now on every change is
/// a `claude-session-overview` event.
#[tauri::command]
pub async fn get_claude_session_overview(
    chat_session_id: String,
    state: State<'_, AppState>,
) -> Result<Overview, String> {
    state.claude_sessions.overview(&chat_session_id).await
}

/// The files Claude reads when it starts: the project's, and the person's own.
#[tauri::command]
pub async fn get_claude_instructions(
    chat_session_id: String,
    state: State<'_, AppState>,
) -> Result<Instructions, String> {
    let sessions = &state.claude_sessions;
    sessions.instructions(&chat_session_id, false).await
}

/// Fails with `CHANGED_MEANWHILE` when the file is not the one `stamp` names.
#[tauri::command]
pub async fn save_claude_instructions(
    chat_session_id: String,
    whose: Whose,
    text: String,
    stamp: Option<String>,
    state: State<'_, AppState>,
) -> Result<InstructionFile, String> {
    state
        .claude_sessions
        .save_instructions(&chat_session_id, whose, text, stamp)
        .await
}

/// What Claude saved about the project by itself.
#[tauri::command]
pub async fn list_claude_notes(
    chat_session_id: String,
    state: State<'_, AppState>,
) -> Result<Notes, String> {
    state.claude_sessions.notes(&chat_session_id).await
}

/// The conversations that `/resume` can go on with in the folder of a session.
#[tauri::command]
pub async fn list_claude_conversations(
    chat_session_id: String,
    state: State<'_, AppState>,
) -> Result<Conversations, String> {
    state.claude_sessions.conversations(&chat_session_id).await
}

/// The messages that a session can go back to.
#[tauri::command]
pub async fn list_claude_rewind_points(
    chat_session_id: String,
    state: State<'_, AppState>,
) -> Result<Points, String> {
    state.claude_sessions.rewind_points(&chat_session_id).await
}

/// Go back to before the message `point`, with Claude's own `/rewind`.
#[tauri::command]
pub async fn rewind_claude_session(
    chat_session_id: String,
    point: String,
    restore: Restore,
    state: State<'_, AppState>,
) -> Result<WentBack, String> {
    let me = local_viewer(&state);
    state
        .claude_sessions
        .rewind(&chat_session_id, &me, &point, restore)
        .await
}

/// A new session that goes on from the conversation of this one, which goes on
/// as before. Fails with `NOTHING_TO_FORK` while there is none.
#[tauri::command]
pub async fn fork_claude_session(
    chat_session_id: String,
    state: State<'_, AppState>,
) -> Result<ChatSession, String> {
    state.claude_sessions.fork(&chat_session_id).await
}

/// The session as a chat: its end now, and every change from now on as a
/// `claude-session-chat` event.
#[tauri::command]
pub async fn open_claude_chat(
    chat_session_id: String,
    limit: Option<u64>,
    opening: Option<String>,
    only_added: Option<bool>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ChatPage, String> {
    let (out, mut changes) = out_channel();
    let opening = Opening {
        limit,
        name: opening,
        only_added: only_added == Some(true),
    };
    let page = state
        .claude_sessions
        .open_chat(&chat_session_id, &local_viewer(&state), opening, out)
        .await?;
    // Ends when the chat is left, or opened again.
    tauri::async_runtime::spawn(async move {
        while let Some(change) = changes.recv().await {
            if let PtyOut::Chat(chat) = change
                && let Some(event) = chat.event()
            {
                let _ = app.emit(CHAT_EVENT, event);
            }
        }
    });
    Ok(page)
}

/// The entries before the entry `before`, oldest first.
#[tauri::command]
pub async fn load_claude_chat(
    chat_session_id: String,
    epoch: u64,
    before: String,
    limit: Option<u64>,
    state: State<'_, AppState>,
) -> Result<OlderEntries, String> {
    state
        .claude_sessions
        .load_chat(&chat_session_id, epoch, &before, limit)
        .await
}

/// A picture that went with the message `entry_id`.
#[tauri::command]
pub async fn load_claude_chat_file(
    chat_session_id: String,
    entry_id: String,
    index: u64,
    state: State<'_, AppState>,
) -> Result<Picture, String> {
    state
        .claude_sessions
        .load_chat_file(&chat_session_id, &entry_id, index)
        .await
}

#[tauri::command]
pub async fn leave_claude_chat(
    chat_session_id: String,
    opening: Option<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .claude_sessions
        .leave_chat(&chat_session_id, LOCAL_VIEWER, opening.as_deref())
}

/// Answer a question that Claude asks in its terminal only.
#[tauri::command]
pub async fn answer_claude_question(
    chat_session_id: String,
    question_id: String,
    option: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let me = local_viewer(&state);
    state
        .claude_sessions
        .answer_question(&chat_session_id, &me, &question_id, &option)
        .await
}

/// Take a message back that Claude has not read yet.
#[tauri::command]
pub async fn take_back_claude_message(
    chat_session_id: String,
    text: String,
    state: State<'_, AppState>,
) -> Result<TakenBack, String> {
    let me = local_viewer(&state);
    state
        .claude_sessions
        .take_back(&chat_session_id, &text, &me)
        .await
}

#[tauri::command]
pub async fn set_claude_permission_mode(
    chat_session_id: String,
    mode: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let me = local_viewer(&state);
    state
        .claude_sessions
        .set_mode(&chat_session_id, &me, &mode)
        .await
}

#[tauri::command]
pub async fn answer_claude_ask(
    chat_session_id: String,
    ask_id: String,
    answer: AskAnswer,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let me = local_viewer(&state);
    state
        .claude_sessions
        .answer_ask(&chat_session_id, &me, &ask_id, answer)
}

#[tauri::command]
pub async fn give_claude_answer(
    chat_session_id: String,
    ask_id: String,
    question: usize,
    answer: String,
    change: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let me = local_viewer(&state);
    state
        .claude_sessions
        .give_answer(&chat_session_id, &me, &ask_id, (question, &answer), change)
}

#[tauri::command]
pub async fn set_claude_session_shared(
    chat_session_id: String,
    shared: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<LiveSession>, String> {
    let row = open_db(&state)?
        .get_chat_session(&chat_session_id)
        .map_err(|e| e.to_string())?
        .ok_or(NOT_FOUND)?;
    let me = local_viewer(&state);
    let live = state
        .claude_sessions
        .share_by(&chat_session_id, shared, &me);
    if live.is_none() {
        // Nothing runs, so nobody else tells the windows.
        let _ = app.emit(
            CLAUDE_SESSION_CHANGED,
            json!({
                "chat_session_id": chat_session_id,
                "workspace_id": row.workspace_id,
                "shared": shared,
            }),
        );
    }
    Ok(live)
}

#[tauri::command]
pub async fn get_cowork_identity(state: State<'_, AppState>) -> Result<CoworkIdentity, String> {
    CoworkIdentity::read(&open_db(&state)?)
}

#[tauri::command]
pub async fn set_cowork_identity(
    name: String,
    role: String,
    emoji: Option<String>,
    state: State<'_, AppState>,
    remotes: State<'_, RemoteConnectionManager>,
) -> Result<CoworkIdentity, String> {
    let me = CoworkIdentity::save(&open_db(&state)?, &name, &role, emoji.as_deref())?;
    local_viewer(&state); // tells the others
    remotes.introduce(&me.person()).await;
    Ok(me)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_falls_back_to_the_machine() {
        let db = Database::open_in_memory().unwrap();
        let me = CoworkIdentity::read(&db).unwrap();
        assert_eq!((me.name.as_str(), me.role.as_str()), (&*machine_name(), ""));

        let me = CoworkIdentity::save(&db, "  Mai\n Anh ", "QA", Some("🦊")).unwrap();
        assert_eq!((me.name.as_str(), me.role.as_str()), ("Mai  Anh", "QA"));
        assert_eq!(me.emoji, "🦊");

        let me = CoworkIdentity::save(&db, " ", "QA", None).unwrap();
        assert_eq!(me.name, machine_name());
        assert_eq!(me.emoji, "🦊", "the form for a new machine has none");
        let me = CoworkIdentity::save(&db, "Mai", "", Some("Mai")).unwrap();
        assert_eq!(me.emoji, "");
    }
}
