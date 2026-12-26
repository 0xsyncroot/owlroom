use std::collections::HashMap;

/// What somebody chose to show people on other machines, or not to, by the id
/// of the session, workspace or project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoteChoices {
    pub sessions: HashMap<String, bool>,
    pub workspaces: HashMap<String, bool>,
    pub projects: HashMap<String, bool>,
}

impl RemoteChoices {
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty() && self.workspaces.is_empty() && self.projects.is_empty()
    }
}
