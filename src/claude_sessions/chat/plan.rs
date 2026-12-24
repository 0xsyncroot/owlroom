//! Plans of Claude for people on other machines.
//!
//! All sessions keep their plans in one folder, so a plan may only be read
//! when it belongs to a session that is shared. Its transcript tells: Claude
//! names the plan after the `slug` of the conversation.

use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;
use tokio::sync::Semaphore;

use super::super::manager::ClaudeSessions;
use super::super::{ClaudeHost, NOT_FOUND};
use super::lines::{Forward, Line, complete_end};
use super::place::{self, Transcript};
use crate::agent_files::{AgentFileKind, classify_agent_file};
use crate::claude_accounts::CLAUDE_CONFIG_DIR_ENV;

/// More than anybody would read.
const MAX_PLAN: u64 = 4 * 1024 * 1024;
/// One after the other: this may read long transcripts.
static ONE: Semaphore = Semaphore::const_new(1);

impl ClaudeSessions {
    /// The plan at `path`, when it is one of a shared session. Fails with
    /// [`NOT_FOUND`] otherwise, whether there is such a file or not.
    pub async fn read_shared_plan(self: &Arc<Self>, path: &str) -> Result<String, String> {
        if !may_be_a_plan(path) {
            return Err(NOT_FOUND.to_string());
        }
        // Who waits holds no thread.
        let one = ONE.acquire().await;
        let (sessions, path) = (self.clone(), path.to_string());
        let read = move || {
            let _one = one;
            sessions.shared_plan(&path)
        };
        let plan = tokio::task::spawn_blocking(read).await;
        plan.ok().flatten().ok_or_else(|| NOT_FOUND.to_string())
    }

    fn shared_plan(&self, path: &str) -> Option<String> {
        let (plan, kind) = classify_agent_file(path.as_ref()).ok()?;
        if kind != AgentFileKind::Plan {
            return None;
        }
        self.text_of_plan(&plan)
    }

    pub(in super::super) fn text_of_plan(&self, plan: &Path) -> Option<String> {
        let name = plan.file_stem()?.to_str()?;
        let host = self.host()?;
        let is_shared = |id: &str| self.is_shared(id);
        let of = |id: &str| place::saved(&*host, id, None).ok().flatten();
        let mut shared = shared_sessions(&*host, &is_shared)?.into_iter();
        let owner = shared.find(|id| of(id).is_some_and(|file| is_plan_of(name, &file)))?;
        let mut text = String::new();
        let file = File::open(plan).ok()?;
        file.take(MAX_PLAN + 1).read_to_string(&mut text).ok()?;
        if text.len() as u64 > MAX_PLAN {
            return None;
        }
        // Sharing may have ended while it was read.
        self.is_shared(&owner).then_some(text)
    }
}

/// Whether `path` is one in Claude's folder of plans, by its words alone:
/// another machine could name a place that never answers.
fn may_be_a_plan(path: &str) -> bool {
    let set = std::env::var_os(CLAUDE_CONFIG_DIR_ENV).map(PathBuf::from);
    let home = || dirs::home_dir().map(|home| home.join(".claude"));
    let Some(config) = set.or_else(home) else {
        return false;
    };
    let plain = Path::new(path).components();
    let mut plain = plain.map(|part| !matches!(part, Component::ParentDir | Component::CurDir));
    (!place::is_on_a_share(path) || place::is_on_a_share(&config.to_string_lossy()))
        && plain.all(|is_plain| is_plain)
        && place::is_inside(Path::new(path), &config.join("plans"))
}

fn shared_sessions(host: &dyn ClaudeHost, is_shared: &dyn Fn(&str) -> bool) -> Option<Vec<String>> {
    let db = host.open_db().ok()?;
    let mut shared = Vec::new();
    for workspace in db.list_workspaces().ok()? {
        let sessions = db
            .list_chat_sessions_for_workspace(&workspace.id, true)
            .ok()?;
        let ids = sessions.into_iter().map(|session| session.id);
        shared.extend(ids.filter(|id| is_shared(id)));
    }
    Some(shared)
}

/// Whether the conversation in `file` made the plan `name`: its own, or one
/// of a subagent (`<slug>-agent-<id>`).
fn is_plan_of(name: &str, file: &Transcript) -> bool {
    #[derive(Deserialize)]
    struct Slug {
        slug: Option<String>,
    }
    let slug = name.split_once("-agent-").map_or(name, |(slug, _)| slug);
    let Ok(Some(file)) = file.open() else {
        return false;
    };
    let Ok(end) = complete_end(&file) else {
        return false;
    };
    let mark = format!("\"slug\":\"{slug}\"");
    let mut lines = Forward::new(&file, 0, end);
    while let Ok(Some(line)) = lines.next() {
        let Line::Text(_, line) = line else { continue };
        // Somebody may have written the same words, so it is read as JSON.
        if String::from_utf8_lossy(&line).contains(&mark)
            && let Ok(line) = serde_json::from_slice::<Slug>(&line)
            && line.slug.as_deref() == Some(slug)
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Those that wait for their turn leave the threads to others.
    #[test]
    fn many_readers_of_plans_hold_nobody_up() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .max_blocking_threads(2)
            .enable_all()
            .build();
        runtime.unwrap().block_on(async {
            let sessions = ClaudeSessions::new(true);
            let busy = ONE.acquire().await.unwrap();
            let path = dirs::home_dir().unwrap().join(".claude/plans/none.md");
            let path = path.to_string_lossy().to_string();
            assert!(may_be_a_plan(&path));
            let read = |_| {
                let (sessions, path) = (sessions.clone(), path.clone());
                tokio::spawn(async move { sessions.read_shared_plan(&path).await })
            };
            let readers: Vec<_> = (0..64).map(read).collect();
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            let other = tokio::task::spawn_blocking(|| 1);
            let wait = std::time::Duration::from_secs(5);
            let done = tokio::time::timeout(wait, other).await;
            assert_eq!(done.expect("a free thread").unwrap(), 1);
            drop(busy);
            for reader in readers {
                assert_eq!(reader.await.unwrap().unwrap_err(), NOT_FOUND);
            }
        });
        for far in [
            "Z:\\x\\a.md",
            "/mnt/gone/a.md",
            "//host/s/.claude/plans/a.md",
            "",
        ] {
            assert!(!may_be_a_plan(far), "{far}");
        }
    }

    #[test]
    fn a_plan_belongs_to_the_conversation_with_its_name() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let lines = [
            r#"{"type":"user","message":"see \"slug\":\"other-plan\"","slug":"warm-red-fox"}"#,
            r#"{"type":"user","message":{"slug":"third-plan"}}"#,
            "not json",
        ];
        std::fs::write(file.path(), lines.join("\n") + "\n").unwrap();
        let is = |name: &str| is_plan_of(name, &Transcript::at(file.path()));
        assert!(is("warm-red-fox") && is("warm-red-fox-agent-a1b2"));
        for other in ["other-plan", "third-plan", "warm-red", "warm-red-fox-2", ""] {
            assert!(!is(other), "{other}");
        }
    }
}
