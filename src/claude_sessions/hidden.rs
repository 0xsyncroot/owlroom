//! Names of Claude sessions that paired machines may not see. Such a session
//! may have written to a shared one, or opened it. There it is "another
//! session": its name is left empty.
//!
//! This covers who is named as a sender. What is said in a shared session is
//! shared, whatever it names.

use serde_json::{Value, json};

use super::chat::{Body, ChatEntry, Current};
use super::manager::ClaudeSessions;

/// Whose name an object of this key has.
const HAS_A_NAME: [&str; 5] = ["sender", "viewer", "who", "last_prompt", "first_prompt"];

impl ClaudeSessions {
    /// Every session with a name of its own, also one that is archived: the
    /// history goes on naming it. May block, the first time.
    pub(super) fn learn_names(&self) {
        if self.hub.sharing(|sharing| sharing.knows_names) {
            return;
        }
        let db = self.host().and_then(|host| host.open_db().ok());
        if let Some(homes) = db.and_then(|db| db.named_session_homes().ok()) {
            self.hub.sharing(|sharing| {
                for (id, home) in homes {
                    sharing.learn_name(&id, &home);
                }
                sharing.knows_names = true;
            });
        }
    }

    /// The session that is called `name`, and whether paired machines see it.
    fn session_called(&self, name: &str) -> Option<(String, bool)> {
        self.hub.sharing(|sharing| sharing.session_called(name))
    }

    fn is_hidden(&self, name: &str) -> bool {
        let private = |(_, shared): (String, bool)| !shared;
        let is_person = || {
            let people = self.team.people();
            let name = name.to_lowercase();
            people.iter().any(|one| one.name.to_lowercase() == name)
        };
        self.session_called(name).is_some_and(private) && !is_person()
    }

    /// Say which session wrote the messages from others.
    pub(super) fn name_peers(&self, entries: &mut [ChatEntry]) {
        for entry in entries {
            if let Body::Peer {
                from,
                session_id,
                agent: false,
                ..
            } = &mut entry.body
            {
                *session_id = self.session_called(from).map(|(id, _)| id);
            }
        }
    }

    /// Whether paired machines must not get it as it is.
    pub(super) fn names_hidden(&self, entries: &[ChatEntry], current: &Current) -> bool {
        let is_peer_hidden =
            |from: &str| !from.is_empty() && !matches!(self.session_called(from), Some((_, true)));
        let by_agent = |body: &Body| matches!(body, Body::Peer { agent: true, .. });
        let queued = current.queued.iter().filter(|one| !one.agent);
        let mut queued = queued.filter_map(|one| one.from.as_deref());
        queued.any(is_peer_hidden)
            || entries.iter().any(|entry| match &entry.body {
                Body::Peer { from, .. } => !by_agent(&entry.body) && is_peer_hidden(from),
                Body::Delivery { session, .. } | Body::Idle { session, .. } => {
                    is_peer_hidden(session)
                }
                Body::Prompt {
                    sender: Some(sender),
                    ..
                } => self.is_hidden(&sender.name),
                _ => false,
            })
    }

    /// `value` for a paired machine. True when something was left out.
    pub(super) fn hide_names(&self, value: &mut Value) -> bool {
        match value {
            Value::Array(all) => {
                let mut hid = false;
                for one in all {
                    hid |= self.hide_names(one);
                }
                hid
            }
            Value::Object(fields) => {
                let mut hid = false;
                // Only sessions write these, and an unknown name is not known
                // to be shared.
                let is_message = fields.get("kind") == Some(&json!("peer"))
                    || (fields.contains_key("from") && fields.contains_key("text"));
                // Its own subagents belong to it.
                let by_agent = fields.get("agent") == Some(&json!(true));
                if is_message
                    && !by_agent
                    && let Some(from) = fields["from"].as_str()
                    && !from.is_empty()
                    && !matches!(self.session_called(from), Some((_, true)))
                {
                    fields.insert("from".into(), json!(""));
                    if fields.contains_key("session_id") {
                        fields.insert("session_id".into(), Value::Null);
                    }
                    hid = true;
                }
                let kind = fields.get("kind").and_then(Value::as_str);
                let is_idle = kind == Some("idle");
                if (is_idle || kind == Some("delivery"))
                    && let Some(name) = fields["session"].as_str()
                    && !name.is_empty()
                    && !matches!(self.session_called(name), Some((_, true)))
                {
                    fields.insert("session".into(), json!(""));
                    if is_idle {
                        // From an answer there, which nobody sent here.
                        fields.insert("text".into(), json!(""));
                    }
                    hid = true;
                }
                // What a lead opened may be private.
                if fields.get("kind") == Some(&json!("opened_session")) {
                    hid |= self.hide(fields.get_mut("text"));
                }
                // An entry of the list of prompts.
                if fields.contains_key("sent_at_ms") {
                    hid |= self.hide(fields.get_mut("name"));
                }
                for (key, field) in fields.iter_mut() {
                    if HAS_A_NAME.contains(&key.as_str()) {
                        hid |= self.hide(field.get_mut("name"));
                    }
                    hid |= self.hide_names(field);
                }
                hid
            }
            _ => false,
        }
    }

    fn hide(&self, name: Option<&mut Value>) -> bool {
        let Some(name) = name else { return false };
        let is_hidden = name.as_str().is_some_and(|name| self.is_hidden(name));
        if is_hidden {
            *name = json!("");
        }
        is_hidden
    }
}
