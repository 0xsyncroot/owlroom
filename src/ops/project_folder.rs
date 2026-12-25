//! Workspaces that work right in the project's own folder.
//!
//! Opening one is like opening a folder in an editor: the app makes no copy,
//! no branch and starts no `git`, so any folder will do. What is in there is
//! the user's. Archiving or deleting such a workspace only takes it off the
//! list.

use std::collections::HashSet;
use std::path::Path;

use crate::db::Database;
use crate::git;
use crate::model::{AgentStatus, CodeTrust, Repository, Workspace, WorkspaceStatus};

use super::OpsError;
use super::workspace::now_iso;

const ATTEMPTS: usize = 5;

/// Where a new workspace works.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// In the project's own folder, next to whatever else works there.
    Project,
    /// In a git worktree of its own, on a branch of its own.
    OwnCopy,
}

/// Write down a new workspace in `repo`'s folder, called `name`, or `name-2`
/// and so on when that is taken.
pub(super) fn insert(db: &Database, repo: &Repository, name: &str) -> Result<Workspace, OpsError> {
    if !Path::new(&repo.path).is_dir() {
        return Err(OpsError::Validation(format!(
            "The folder {} is not there",
            repo.path
        )));
    }
    let mut ws = Workspace {
        id: uuid::Uuid::new_v4().to_string(),
        repository_id: repo.id.clone(),
        name: String::new(),
        branch_name: String::new(),
        worktree_path: Some(repo.path.clone()),
        status: WorkspaceStatus::Active,
        agent_status: AgentStatus::Idle,
        status_line: String::new(),
        created_at: now_iso(),
        sort_order: 0,
        input_values: None,
        sleeping: false,
        in_project: true,
        code_trust: CodeTrust::Trusted,
    };
    let mut attempt = 0;
    loop {
        attempt += 1;
        ws.name = free_name(db, &repo.id, name)?;
        match db.insert_workspace(&ws) {
            Ok(()) => return Ok(ws),
            // Somebody else took the name in between.
            Err(e) if attempt < ATTEMPTS && is_taken(&e) => {}
            Err(e) => return Err(OpsError::Db(e)),
        }
    }
}

fn is_taken(e: &rusqlite::Error) -> bool {
    e.to_string().contains("UNIQUE constraint failed")
}

pub(super) fn free_name(db: &Database, repo_id: &str, name: &str) -> Result<String, OpsError> {
    let taken: HashSet<String> = (db.list_workspaces()?.into_iter())
        .filter(|w| w.repository_id == repo_id)
        .map(|w| w.name)
        .collect();
    let mut free = name.to_string();
    let mut number = 1;
    while taken.contains(&free) {
        number += 1;
        free = format!("{name}-{number}");
    }
    Ok(free)
}

/// The folder for a workspace that comes back from the archive: the project's
/// own, or its worktree, made again.
pub async fn folder_to_restore(
    repo: &Repository,
    ws: &Workspace,
    worktree_base: &Path,
) -> Result<String, git::GitError> {
    if ws.in_project {
        return Ok(repo.path.clone());
    }
    let worktree = worktree_base.join(&repo.path_slug).join(&ws.name);
    let worktree = worktree.to_string_lossy();
    git::restore_worktree(&repo.path, &ws.branch_name, &worktree, ws.code_trust).await
}

/// What a project in `folder` is called: like the folder, with as many of the
/// folders above it as it takes to tell it from those in `taken`.
pub fn project_name(folder: &str, taken: &[&str]) -> String {
    let is_separator = |c: char| c == '/' || (cfg!(windows) && c == '\\');
    let parts: Vec<&str> = folder
        .split(is_separator)
        .filter(|part| !part.is_empty())
        .collect();
    (1..=parts.len())
        .map(|count| parts[parts.len() - count..].join("/"))
        .find(|name| !taken.iter().any(|t| t.eq_ignore_ascii_case(name)))
        .unwrap_or_else(|| folder.to_string())
}

/// Refuse what would put back the files of a whole folder when that folder is
/// the user's own.
pub fn check_files_can_go_back(ws: &Workspace) -> Result<(), String> {
    if ws.in_project {
        return Err(
            "This session works in the project's own folder, so Coclaude does not reset its files. \
             Use /rewind in Claude, or git."
                .to_string(),
        );
    }
    Ok(())
}

/// Refuse to take over or delete `folder` as a worktree when it is the
/// repository itself, or has one of `kept` in it: the folders of the projects
/// and sessions.
pub fn check_is_only_a_copy(folder: &Path, kept: &[String]) -> Result<(), String> {
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let here = real(folder);
    if git::is_main_checkout(&here) {
        return Err(format!(
            "'{}' is the repository itself, not a worktree of it",
            folder.display()
        ));
    }
    let is_inside = |path: &Path| path.starts_with(folder) || real(path).starts_with(&here);
    match kept.iter().find(|path| is_inside(Path::new(path))) {
        Some(path) => Err(format!(
            "'{}' has the folder of a project or a session in it: {path}",
            folder.display()
        )),
        None => Ok(()),
    }
}

/// What [`check_is_only_a_copy`] keeps: where all projects and sessions are.
pub fn folders_in_use(db: &Database) -> Result<Vec<String>, rusqlite::Error> {
    let projects = db.list_repositories()?.into_iter().map(|r| r.path);
    let sessions = db.list_workspaces()?.into_iter();
    Ok(projects
        .chain(sessions.filter_map(|w| w.worktree_path))
        .collect())
}

#[cfg(test)]
#[path = "project_folder_tests.rs"]
mod tests;
