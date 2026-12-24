//! Which kind of agent a chat session belongs to, from what is stored.

use claudette::agent_backend::AgentBackendRuntimeHarness;
use claudette::db::Database;
use claudette::model::ChatSession;

use super::config::{backend_request_alias, load_backend_configs};

/// Whether `chat_session_id` is known to run on something other than Claude
/// Code. Everything uncertain (no row, an unknown backend, a read error)
/// answers `false`: callers treat the session as a private Claude session.
pub(crate) fn session_runs_other_harness(db: &Database, chat_session_id: &str) -> bool {
    lookup(db, chat_session_id).unwrap_or(false)
}

fn lookup(db: &Database, chat_session_id: &str) -> Result<bool, String> {
    let Some(session) = db
        .get_chat_session(chat_session_id)
        .map_err(|e| e.to_string())?
    else {
        return Ok(false);
    };
    let setting = |key: &str| -> Result<Option<String>, String> {
        Ok(db
            .get_app_setting(key)
            .map_err(|e| e.to_string())?
            .filter(|value| !value.trim().is_empty()))
    };
    // The model picked for this session decides. Without one, what it has
    // already run as; a session that never ran follows the app's default.
    let backend = match setting(&format!("model_provider:{chat_session_id}"))? {
        Some(backend) => backend,
        None => match ran_as(&session) {
            Some(other) => return Ok(other),
            None => match setting("default_agent_backend")? {
                Some(backend) => backend,
                None => return Ok(false),
            },
        },
    };
    let backends = load_backend_configs(db)?;
    let id = backend_request_alias(&backends, backend.trim());
    Ok(backends
        .iter()
        .find(|b| b.id == id)
        .is_some_and(|b| b.effective_harness() != AgentBackendRuntimeHarness::ClaudeCode))
}

/// What the session's first recorded process was: `Some(true)` for another
/// agent, `Some(false)` for Claude or a turn that recorded nothing, `None`
/// when it never ran.
fn ran_as(session: &ChatSession) -> Option<bool> {
    match session.cli_invocation.as_deref().map(str::trim) {
        Some(line) if !line.is_empty() => {
            let first = line.split_whitespace().next().unwrap_or_default();
            let program = first
                .trim_matches(|c| c == '\'' || c == '"')
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or_default();
            Some(
                ["codex", "agy", "antigravity"]
                    .iter()
                    .any(|p| program.starts_with(p)),
            )
        }
        _ if session.turn_count > 0 => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::tests::{make_repo, make_workspace};

    fn db_with_session() -> (Database, String) {
        let db = Database::open_in_memory().unwrap();
        db.insert_repository(&make_repo("r1")).unwrap();
        db.insert_workspace(&make_workspace("w1", "r1")).unwrap();
        let id = db.create_chat_session("w1").unwrap().id;
        (db, id)
    }

    #[test]
    fn a_session_is_claude_until_something_stored_says_otherwise() {
        let (db, id) = db_with_session();
        assert!(!session_runs_other_harness(&db, &id));
        assert!(!session_runs_other_harness(&db, "no-such-session"));

        let key = format!("model_provider:{id}");
        db.set_app_setting(&key, "codex").unwrap();
        assert!(session_runs_other_harness(&db, &id));
        db.set_app_setting(&key, "antigravity").unwrap();
        assert!(session_runs_other_harness(&db, &id));
        // Ollama and gateways run through Claude Code.
        for claude in ["anthropic", "ollama", "a-backend-that-is-gone"] {
            db.set_app_setting(&key, claude).unwrap();
            assert!(!session_runs_other_harness(&db, &id), "{claude}");
        }
    }

    #[test]
    fn the_default_backend_only_decides_for_a_session_that_never_ran() {
        let (db, id) = db_with_session();
        db.set_app_setting("default_agent_backend", "codex")
            .unwrap();
        assert!(session_runs_other_harness(&db, &id));
        db.set_chat_session_cli_invocation(&id, "/usr/local/bin/claude --resume x")
            .unwrap();
        assert!(!session_runs_other_harness(&db, &id));

        let codex = db.create_chat_session("w1").unwrap().id;
        db.set_app_setting("default_agent_backend", "anthropic")
            .unwrap();
        db.set_chat_session_cli_invocation(&codex, "codex app-server")
            .unwrap();
        assert!(session_runs_other_harness(&db, &codex));
    }
}
