//! Which sessions paired machines may see. The choice for one session counts
//! more than the one for its workspace, and that more than the one for the
//! whole project. All of it is kept for the next start of the app.

use std::collections::HashMap;

use serde::Serialize;
use serde_json::json;

use super::manager::ClaudeSessions;
use super::{ClaudeHost, Moment, Viewer};
use crate::model::{ClaudeSessionHome, RemoteChoices};

/// More than one session at once, those that come later too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    Workspace(String),
    Project(String),
}

#[derive(Default)]
pub(super) struct Sharing {
    /// For a session nobody made a choice about.
    default: bool,
    choices: RemoteChoices,
    /// The choices as they are in the database.
    saved: RemoteChoices,
    /// Where a session belongs, as far as it was needed.
    homes: HashMap<String, ClaudeSessionHome>,
    /// Sessions with a name for each other, also archived ones, by that name
    /// in lower case.
    names: HashMap<String, (String, ClaudeSessionHome)>,
    pub(super) knows_names: bool,
}

/// A session that paired machines see now and did not before, or the other
/// way round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Changed {
    pub chat_session_id: String,
    pub workspace_id: String,
    pub shared: bool,
}

impl Sharing {
    pub(super) fn new(default: bool) -> Self {
        Self {
            default,
            ..Self::default()
        }
    }

    pub(super) fn is_shared(&self, id: &str) -> bool {
        self.is_shared_at(id, self.homes.get(id))
    }

    fn is_shared_at(&self, id: &str, home: Option<&ClaudeSessionHome>) -> bool {
        if let Some(shared) = self.choices.sessions.get(id) {
            return *shared;
        }
        let Some(home) = home else {
            return self.default;
        };
        let lead = home.parent_session_id.as_ref();
        if lead.is_some_and(|lead| self.choices.sessions.get(lead) == Some(&false)) {
            return false;
        }
        let workspace = self.choices.workspaces.get(&home.workspace_id);
        let project = || self.choices.projects.get(&home.repository_id);
        *workspace.or_else(project).unwrap_or(&self.default)
    }

    /// Whether nobody can tell without knowing where the session belongs.
    pub(super) fn needs_home(&self, id: &str) -> bool {
        let choices = &self.choices;
        let is_wide = !choices.workspaces.is_empty() || !choices.projects.is_empty();
        // Its lead may be private, which counts where all others are not.
        let may_follow = self.default && choices.sessions.values().any(|shared| !shared);
        (is_wide || may_follow)
            && !choices.sessions.contains_key(id)
            && !self.homes.contains_key(id)
    }

    /// Go on with what was chosen before the app ended. A choice that was made
    /// since then counts more.
    fn restore(&mut self, saved: RemoteChoices, homes: Vec<(String, ClaudeSessionHome)>) {
        for (id, home) in homes {
            self.learn(&id, home);
        }
        let new = std::mem::replace(&mut self.choices, saved.clone());
        self.choices.sessions.extend(new.sessions);
        self.choices.workspaces.extend(new.workspaces);
        self.choices.projects.extend(new.projects);
        self.saved = saved;
    }

    /// The choices in the database, and as they are now when that is different.
    fn unsaved(&self) -> Option<(RemoteChoices, RemoteChoices)> {
        (self.choices != self.saved).then(|| (self.saved.clone(), self.choices.clone()))
    }

    /// The session that others call `name`, and whether it is shared.
    pub(super) fn session_called(&self, name: &str) -> Option<(String, bool)> {
        let (id, home) = self.names.get(&name.to_lowercase())?;
        let home = self.homes.get(id).unwrap_or(home);
        Some((id.clone(), self.is_shared_at(id, Some(home))))
    }

    pub(super) fn learn_name(&mut self, id: &str, home: &ClaudeSessionHome) {
        if let Some(name) = &home.claude_name {
            let known = (id.to_string(), home.clone());
            self.names.insert(name.to_lowercase(), known);
        }
    }

    pub(super) fn learn(&mut self, id: &str, home: ClaudeSessionHome) {
        self.learn_name(id, &home);
        self.homes.insert(id.to_string(), home);
    }

    pub(super) fn home(&self, id: &str) -> Option<&ClaudeSessionHome> {
        self.homes.get(id)
    }

    /// `new` is private when somebody made `id` private, or its lead.
    pub(super) fn stay_private(&mut self, new: &str, id: &str) {
        let lead = self
            .homes
            .get(id)
            .and_then(|h| h.parent_session_id.as_ref());
        let choice = |id: &String| self.choices.sessions.get(id).copied();
        let own = self.choices.sessions.get(id).copied();
        if own.or(lead.and_then(choice)) == Some(false) {
            self.choices.sessions.insert(new.to_string(), false);
        }
    }

    /// The lead `id` is gone and what it opened stands alone. What was private
    /// because of it stays private. `id` keeps its own choice, since it may be
    /// restored.
    pub(super) fn release(&mut self, id: &str) {
        let is_private = self.choices.sessions.get(id) == Some(&false);
        for child in self.opened_by(id) {
            if is_private {
                self.choices.sessions.entry(child).or_insert(false);
            }
        }
        let named = self.names.values_mut().map(|(_, home)| home);
        for home in self.homes.values_mut().chain(named) {
            home.parent_session_id.take_if(|lead| lead == id);
        }
    }

    /// These workspaces are let in with their project, also where they were
    /// switched off before.
    fn let_in(&mut self, workspaces: &[String]) {
        self.choices
            .workspaces
            .retain(|id, on| *on || !workspaces.contains(id));
    }

    pub(super) fn opened_by(&self, lead: &str) -> Vec<String> {
        let homes = self.homes.iter();
        homes
            .filter(|(_, home)| home.parent_session_id.as_deref() == Some(lead))
            .map(|(id, _)| id.clone())
            .collect()
    }

    pub(super) fn set(&mut self, id: &str, shared: bool) -> Vec<Changed> {
        let mut ids = self.opened_by(id);
        ids.insert(0, id.to_string());
        self.change(ids, |all| {
            all.choices.sessions.insert(id.to_string(), shared);
        })
    }

    pub(super) fn set_scope(&mut self, scope: &Scope, shared: bool) -> Vec<Changed> {
        let is_in = |home: &ClaudeSessionHome| match scope {
            Scope::Workspace(id) => home.workspace_id == *id,
            Scope::Project(id) => home.repository_id == *id,
        };
        let homes = self.homes.iter().filter(|(_, home)| is_in(home));
        let (ids, workspaces): (Vec<_>, Vec<_>) = homes
            .map(|(id, home)| (id.clone(), home.workspace_id.clone()))
            .unzip();
        self.change(ids, |all| match scope {
            Scope::Workspace(id) => {
                all.choices.workspaces.insert(id.clone(), shared);
            }
            Scope::Project(id) => {
                all.choices.projects.insert(id.clone(), shared);
                if shared {
                    // It was switched off before all of them were let in.
                    let is_off = |id: &String, on: &mut bool| !*on && workspaces.contains(id);
                    all.choices.workspaces.extract_if(is_off).for_each(drop);
                }
            }
        })
    }

    fn change(&mut self, ids: Vec<String>, change: impl FnOnce(&mut Self)) -> Vec<Changed> {
        let before: Vec<bool> = ids.iter().map(|id| self.is_shared(id)).collect();
        change(self);
        let mut changed = Vec::new();
        for (id, before) in ids.into_iter().zip(before) {
            let shared = self.is_shared(&id);
            if shared != before {
                let home = self.homes.get(&id);
                changed.push(Changed {
                    workspace_id: home.map(|h| h.workspace_id.clone()).unwrap_or_default(),
                    chat_session_id: id,
                    shared,
                });
            }
        }
        changed
    }

    pub(super) fn scopes(&self, of: fn(String) -> Scope) -> Vec<String> {
        let choices = match of(String::new()) {
            Scope::Workspace(_) => &self.choices.workspaces,
            Scope::Project(_) => &self.choices.projects,
        };
        let on = choices.iter().filter(|(_, shared)| **shared);
        let mut ids: Vec<_> = on.map(|(id, _)| id.clone()).collect();
        ids.sort();
        ids
    }
}

impl ClaudeSessions {
    /// What was open to paired machines when the app ended is so again. For
    /// the start. May block.
    pub(super) fn restore_choices(&self) {
        let Some(host) = self.host() else { return };
        // A host without a database has nothing to go on with.
        let Ok(db) = host.open_db() else { return };
        let read = db.remote_choices().and_then(|choices| {
            let homes = match choices.is_empty() {
                true => Vec::new(),
                // At once, not one by one when somebody connects.
                false => db.claude_session_homes(None, None)?,
            };
            Ok((choices, homes))
        });
        match read {
            Ok((choices, homes)) => self.hub.sharing(|sharing| sharing.restore(choices, homes)),
            Err(e) => {
                tracing::warn!(target: "owlroom::pty", "what is shared could not be read: {e}");
            }
        }
        self.keep_choices();
    }

    /// Write down what was chosen, for the next start. What can't be written
    /// is tried again with the next choice, and when the app ends. May block.
    pub(super) fn keep_choices(&self) {
        // One at a time, or an older choice could be written last.
        let _writing = self.keeping_choices();
        let Some((before, now)) = self.hub.sharing(|sharing| sharing.unsaved()) else {
            return;
        };
        let Some(host) = self.host() else { return };
        let Ok(db) = host.open_db() else { return };
        match db.save_remote_choices(&before, &now) {
            Ok(()) => self.hub.sharing(|sharing| sharing.saved = now),
            Err(e) => {
                tracing::warn!(target: "owlroom::pty", "what is shared could not be kept: {e}");
            }
        }
    }

    pub fn is_shared(&self, id: &str) -> bool {
        self.know_home(id);
        self.hub.is_shared(id)
    }

    /// Look up where a session belongs that is about to start. May block.
    pub(super) fn learn_home(&self, host: &dyn ClaudeHost, id: &str) {
        let home = host.open_db().ok();
        if let Some(home) = home.and_then(|db| db.claude_session_home(id).ok().flatten()) {
            self.hub.sharing(|sharing| sharing.learn(id, home));
        }
    }

    /// Look up where a session belongs, if that is the only way to tell who
    /// may see it.
    pub(super) fn know_home(&self, id: &str) {
        if !self.hub.sharing(|sharing| sharing.needs_home(id)) {
            return;
        }
        if let Some(host) = self.host() {
            self.learn_home(&*host, id);
        }
    }

    /// Let other machines in, or send them all out. Works before the session
    /// runs; returns `None` then.
    pub fn set_shared(&self, id: &str, shared: bool) -> Option<super::LiveSession> {
        self.share(id, shared, None)
    }

    /// The same, chosen by `who`, which the history of the session tells.
    pub fn share_by(&self, id: &str, shared: bool, who: &Viewer) -> Option<super::LiveSession> {
        self.share(id, shared, Some(who))
    }

    fn share(&self, id: &str, shared: bool, who: Option<&Viewer>) -> Option<super::LiveSession> {
        self.know_home(id);
        let children = self.hub.sharing(|sharing| sharing.opened_by(id));
        let changed = self
            .hub
            .share(|sharing| sharing.set(id, shared), Moment::now());
        self.keep_choices();
        for session in changed {
            // The caller tells about this one when it doesn't run.
            let is_told = session.chat_session_id == id;
            self.sharing_changed(&session, who, is_told);
        }
        // They name the session that opened them only to those who see it.
        for child in children {
            self.touched(&child);
        }
        let session = self.hub.get(id)?;
        self.touched(id);
        Some(session)
    }

    fn sharing_changed(&self, session: &Changed, who: Option<&Viewer>, is_told: bool) {
        let id = &session.chat_session_id;
        if !session.shared {
            self.chats.unshared(id);
        }
        if let Some(who) = who {
            let kind = if session.shared {
                "remote_on"
            } else {
                "remote_off"
            };
            self.did(id, kind, "", Some(who));
        }
        if self.hub.get(id).is_some() {
            self.touched(id);
        } else if !is_told && let Some(host) = self.host() {
            let payload = json!({
                "chat_session_id": id,
                "workspace_id": session.workspace_id,
                "shared": session.shared,
            });
            host.emit(super::team::CHANGED_EVENT, payload);
        }
        self.team_changed();
    }

    /// Open all sessions of a workspace or project to paired machines, those
    /// that come later too, or none of them any more. A choice that was made
    /// for one session stays. Returns the sessions this changed.
    pub async fn share_all(
        &self,
        scope: Scope,
        shared: bool,
        who: &Viewer,
    ) -> Result<Vec<Changed>, String> {
        let host = self.host().ok_or("Claude sessions are not ready yet")?;
        let (of, reading) = (scope.clone(), host.clone());
        let read = move || {
            let db = reading.open_db()?;
            let (homes, all) = match &of {
                Scope::Workspace(id) => (db.claude_session_homes(Some(id), None), Vec::new()),
                Scope::Project(id) => (
                    db.claude_session_homes(None, Some(id)),
                    db.workspace_ids(id).map_err(|e| e.to_string())?,
                ),
            };
            Ok::<_, String>((homes.map_err(|e| e.to_string())?, all))
        };
        let read = tokio::task::spawn_blocking(read).await;
        let (homes, all) = read.map_err(|e| e.to_string())??;
        let now = Moment::now();
        let changed = self.hub.share(
            |sharing| {
                homes
                    .into_iter()
                    .for_each(|(id, home)| sharing.learn(&id, home));
                let changed = sharing.set_scope(&scope, shared);
                if shared {
                    // Also those without a session.
                    sharing.let_in(&all);
                }
                changed
            },
            now,
        );
        self.keep_choices();
        for session in &changed {
            self.sharing_changed(session, Some(who), false);
        }
        let (event, payload) = match scope {
            Scope::Workspace(id) => (
                "claude-workspace-shared",
                json!({ "workspace_id": id, "shared": shared }),
            ),
            Scope::Project(id) => (
                "claude-project-shared",
                json!({ "repository_id": id, "shared": shared }),
            ),
        };
        host.emit(event, payload);
        Ok(changed)
    }

    pub fn shared_workspaces(&self) -> Vec<String> {
        self.hub.sharing(|sharing| sharing.scopes(Scope::Workspace))
    }

    pub fn shared_projects(&self) -> Vec<String> {
        self.hub.sharing(|sharing| sharing.scopes(Scope::Project))
    }

    /// The session was archived or deleted: those that it opened stand alone
    /// from now on.
    pub async fn removed(&self, id: &str) {
        let Some(host) = self.host() else { return };
        let lead = id.to_string();
        let release = move || {
            let children = host.open_db().ok()?.release_sessions_opened_by(&lead);
            children
                .inspect_err(|e| {
                    tracing::warn!(target: "owlroom::pty", chat_session_id = %lead, "not released: {e}");
                })
                .ok()
        };
        let children = tokio::task::spawn_blocking(release).await;
        let children = children.ok().flatten().unwrap_or_default();
        self.hub.sharing(|sharing| {
            for (child, home) in &children {
                // As it was, or nothing tells that it was private with `id`.
                sharing.learn(child, home.clone());
            }
            sharing.release(id);
        });
        self.keep_choices();
        for (child, _) in children {
            self.touched(&child);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(workspace: &str, project: &str, lead: Option<&str>) -> ClaudeSessionHome {
        ClaudeSessionHome {
            workspace_id: workspace.into(),
            repository_id: project.into(),
            parent_session_id: lead.map(str::to_string),
            is_lead: false,
            claude_name: None,
        }
    }

    /// Two workspaces of one project: a lead with a child and a session of
    /// its own in the first, one session in the second.
    fn sharing() -> Sharing {
        let mut sharing = Sharing::new(false);
        for (id, home) in [
            ("lead", home("w1", "p", None)),
            ("child", home("w1", "p", Some("lead"))),
            ("other", home("w1", "p", None)),
            ("far", home("w2", "p", None)),
        ] {
            sharing.learn(id, home);
        }
        sharing
    }

    fn open(sharing: &Sharing) -> Vec<&'static str> {
        let all = ["lead", "child", "other", "far"].into_iter();
        all.filter(|id| sharing.is_shared(id)).collect()
    }

    fn workspace(id: &str) -> Scope {
        Scope::Workspace(id.into())
    }

    #[test]
    fn a_session_counts_more_than_its_workspace_and_that_more_than_the_project() {
        let project = Scope::Project("p".into());
        let mut all = sharing();
        assert!(open(&all).is_empty());
        assert_eq!(all.set_scope(&workspace("w1"), true).len(), 3);
        assert_eq!(open(&all), ["lead", "child", "other"]);
        all.set("other", false);
        assert_eq!(all.set_scope(&project, true).len(), 1);
        assert_eq!(open(&all), ["lead", "child", "far"], "its own choice stays");
        // Off for one workspace, then on again for everything.
        all.set_scope(&workspace("w1"), false);
        assert_eq!(open(&all), ["far"]);
        all.set_scope(&project, true);
        assert_eq!(open(&all), ["lead", "child", "far"]);
        all.set_scope(&workspace("w2"), true);
        all.set_scope(&project, false);
        assert_eq!(open(&all), ["far"], "its workspace is still open");
        assert_eq!(all.scopes(Scope::Workspace), ["w2"]);
        assert!(all.scopes(Scope::Project).is_empty());
    }

    #[test]
    fn a_child_follows_a_lead_that_is_switched_off_but_not_one_that_is_on() {
        let mut all = sharing();
        all.set("lead", true);
        assert_eq!(open(&all), ["lead"]);
        all.set_scope(&workspace("w1"), true);
        let changed = all.set("lead", false);
        let ids: Vec<_> = changed.iter().map(|c| &*c.chat_session_id).collect();
        assert_eq!(ids, ["lead", "child"]);
        assert_eq!(open(&all), ["other"]);
        all.set("child", true);
        assert_eq!(open(&all), ["child", "other"]);

        let mut all = sharing();
        all.set_scope(&workspace("w1"), true);
        all.set("lead", false);
        all.release("lead");
        assert!(
            !all.is_shared("child"),
            "nothing shows by deleting something"
        );
        assert!(!all.is_shared("lead"), "it may be restored");
        all.set("child", true);
        assert_eq!(open(&all), ["child", "other"]);

        // One that follows its workspace goes on with that.
        let mut all = sharing();
        all.release("lead");
        all.set("lead", false);
        all.set_scope(&workspace("w1"), true);
        assert!(all.is_shared("child"), "it stands alone now");
    }

    #[test]
    fn a_new_session_has_to_be_looked_up() {
        let mut all = sharing();
        assert!(!all.needs_home("new"));
        all.set_scope(&workspace("w1"), true);
        assert!(all.needs_home("new") && !all.is_shared("new"));
        all.learn("new", home("w1", "p", None));
        assert!(!all.needs_home("new") && all.is_shared("new"));
    }
}
