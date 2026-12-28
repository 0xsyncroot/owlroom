//! Which files count for a session of the app.

use std::path::{Path, PathBuf};

use super::claude::{ListedCommand, Place, claude_commands};
use crate::db::Database;

/// The commands of a Claude session. `project` is the folder of its project,
/// for one that has no folder of its own yet.
///
/// A workspace that this machine doesn't know is one of another machine: what
/// this one has isn't there, so only Claude Code's own ones are named.
pub fn claude_commands_of(
    db: &Database,
    workspace_id: Option<&str>,
    session_id: &str,
    project: Option<&Path>,
) -> Result<Vec<ListedCommand>, String> {
    let to_text = |e: rusqlite::Error| e.to_string();
    let Some(workspace_id) = workspace_id else {
        let folder = project;
        return Ok(claude_commands(Place {
            folder,
            ..Place::default()
        }));
    };
    let known = db.workspace_code_trust(workspace_id).map_err(to_text)?;
    let Some((_, folder)) = known else {
        return Ok(super::claude::own_commands());
    };
    let folder = folder.map(PathBuf::from).or(project.map(PathBuf::from));
    let more = crate::session_dirs::list_session_dirs(db, session_id)?;
    let more: Vec<_> = more.into_iter().map(PathBuf::from).collect();
    let account = crate::claude_accounts::resolve_workspace_account(db, workspace_id);
    let account = account.map_err(to_text)?.map(|account| account.id);
    let account_dir = account.and_then(|id| crate::claude_accounts::account_config_dir(&id).ok());
    let mut commands = claude_commands(Place {
        folder: folder.as_deref(),
        more: &more,
        account_dir: account_dir.as_deref(),
    });
    let usage = db.get_slash_command_usage(workspace_id).map_err(to_text)?;
    super::claude::most_used_first(&mut commands, &usage);
    Ok(commands)
}

/// Where a session of Codex works. Codex itself is asked for its skills there.
/// None when another agent holds the session, or when it is on another machine.
pub fn folder_of_codex(
    db: &Database,
    workspace_id: Option<&str>,
    session_id: &str,
) -> Result<Option<PathBuf>, String> {
    let to_text = |e: rusqlite::Error| e.to_string();
    let holder = db.session_agent(session_id).map_err(to_text)?;
    let Some(workspace_id) = workspace_id.filter(|_| holder.as_deref() == Some("codex")) else {
        return Ok(None);
    };
    let known = db.workspace_code_trust(workspace_id).map_err(to_text)?;
    Ok(known.and_then(|(_, folder)| folder).map(PathBuf::from))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(db: &Database, workspace: Option<&str>, project: &Path) -> Vec<String> {
        let all = claude_commands_of(db, workspace, "s1", Some(project)).unwrap();
        let ours = all
            .into_iter()
            .filter(|one| one.command.source == "project");
        ours.map(|one| one.command.name).collect()
    }

    fn command(folder: &Path, name: &str) {
        let dir = folder.join(".claude/commands");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(name), "Do it").unwrap();
    }

    #[test]
    fn a_session_has_the_commands_of_the_folder_it_works_in() {
        let dir = tempfile::tempdir().unwrap();
        let (project, tree) = (dir.path().join("project"), dir.path().join("tree"));
        let extra = dir.path().join("extra");
        command(&project, "at-project.md");
        command(&tree, "at-tree.md");
        command(&extra, "at-extra.md");
        let db = Database::open_in_memory().unwrap();
        db.insert_repository(&crate::db::test_support::make_repo("r1", "/repo", "repo"))
            .unwrap();
        let mut workspace = crate::db::test_support::make_workspace("w1", "r1", "one");
        workspace.worktree_path = Some(tree.to_string_lossy().into_owned());
        db.insert_workspace(&workspace).unwrap();
        assert_eq!(names(&db, Some("w1"), &project), ["at-tree"]);
        let more = serde_json::json!([extra]).to_string();
        db.set_app_setting(&crate::session_dirs::setting_key("s1"), &more)
            .unwrap();
        assert_eq!(names(&db, Some("w1"), &project), ["at-extra", "at-tree"]);
        // Before there is a session, the project is all there is.
        assert_eq!(names(&db, None, &project), ["at-project"]);
    }

    #[test]
    fn codex_is_asked_where_its_session_works() {
        let db = Database::open_in_memory().unwrap();
        db.insert_repository(&crate::db::test_support::make_repo("r1", "/repo", "repo"))
            .unwrap();
        let mut workspace = crate::db::test_support::make_workspace("w1", "r1", "one");
        workspace.worktree_path = Some("/tree".into());
        db.insert_workspace(&workspace).unwrap();
        let id = db.create_chat_session("w1").unwrap().id;
        let folder = |workspace| folder_of_codex(&db, workspace, &id).unwrap();
        assert_eq!(folder(Some("w1")), None);
        db.set_session_agent(&id, "codex").unwrap();
        assert_eq!(folder(Some("w1")), Some("/tree".into()));
        assert_eq!(folder(Some("far away")), None);
    }

    #[test]
    fn a_session_on_another_machine_has_none_of_this_one() {
        let dir = tempfile::tempdir().unwrap();
        command(dir.path(), "mine.md");
        let db = Database::open_in_memory().unwrap();
        let project = Some(dir.path());
        let all = claude_commands_of(&db, Some("far away"), "s1", project).unwrap();
        assert!(!all.is_empty());
        assert!(all.iter().all(|one| one.command.source == "builtin"));
    }
}
