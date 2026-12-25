//! Tells people that somebody, or Claude, mentions them in a session.
//!
//! Whoever is connected at that moment is told at once, the others when they
//! are back, see [`super::room`]. As long as this app runs: what is kept for
//! longer is the entry in the history.

use serde_json::json;

use super::activity::by_claude;
use super::decisions::entry;
use super::hook::HookEvent;
use super::manager::ClaudeSessions;
use super::team::TAGGED_EVENT;
use super::{Asked, Moment, Viewer, WaitReason, team_tags};

const MAX_LINE: usize = 200;

/// Who wrote something.
#[derive(Clone, Copy)]
pub(super) enum By<'a> {
    Claude,
    /// `None`: nobody can tell who.
    Person(Option<&'a Viewer>),
}

impl ClaudeSessions {
    /// `text` as Claude gets it: see [`team_tags`].
    pub(super) fn tags_for_claude(&self, text: String) -> String {
        self.with_names(text, team_tags::for_claude)
    }

    pub(super) fn tags_for_people(&self, text: String) -> String {
        self.with_names(text, team_tags::for_people)
    }

    fn with_names(&self, text: String, change: fn(&str, &[&str]) -> String) -> String {
        if !text.contains([team_tags::FOR_PEOPLE, team_tags::FOR_CLAUDE]) {
            return text;
        }
        let people = self.team.people();
        let names: Vec<&str> = people.iter().map(|one| one.name.as_str()).collect();
        change(&text, &names)
    }

    /// What Claude said or asked, and whether a question was answered. True
    /// when the session has to be told again.
    pub(super) fn heard(&self, id: &str, pty_id: u64, event: &HookEvent, now: Moment) -> bool {
        if event.subagent {
            return false;
        }
        let is_answered = event.event == "PostToolUse"
            && matches!(event.reason, Some(WaitReason::Question | WaitReason::Plan));
        // Whoever stops Claude has seen what it asked.
        if is_answered || event.event == "Interrupt" {
            return self.hub.waits_for(id, pty_id, Vec::new(), Vec::clear);
        }
        let Some(said) = &event.said else {
            return false;
        };
        self.mentions(id, pty_id, said, By::Claude, event.prompt_id.clone(), now)
    }

    /// Tell those whom `text` mentions. True when the session has to be told
    /// again.
    pub(super) fn mentions(
        &self,
        id: &str,
        pty_id: u64,
        text: &str,
        by: By<'_>,
        prompt_id: Option<String>,
        now: Moment,
    ) -> bool {
        if matches!(by, By::Person(Some(writer)) if writer.is_session()) {
            return false;
        }
        // One of several people who were asked answers for themself only.
        // Anybody else's message goes on without them all.
        let keep = |asked: &mut Vec<Asked>| {
            let By::Person(writer) = by else { return };
            let is_writer =
                |one: &Asked| writer.is_some_and(|w| (&w.name, &w.role) == (&one.name, &one.role));
            match asked.iter().position(is_writer) {
                Some(at) => drop(asked.remove(at)),
                None => asked.clear(),
            }
        };
        let shared = self.is_shared(id);
        let people = self.team.people();
        let writer = match by {
            By::Person(Some(writer)) => writer.person(),
            _ => String::new(),
        };
        let names: Vec<&str> = people.iter().map(|one| one.name.as_str()).collect();
        // Among all of them: `@Mai Anh` is not Mai, also when nobody tells
        // Mai Anh.
        let mut tags = team_tags::find_tags(text, &names);
        tags.retain(|(_, who)| {
            let one = &people[*who];
            one.person() != writer && (shared || one.is_local())
        });
        let Some((first, _)) = tags.first() else {
            return self.hub.waits_for(id, pty_id, Vec::new(), keep);
        };
        let line = line_at(text, first.start);
        let line = team_tags::for_people(line, &names);
        let mut tagged: Vec<&Viewer> = Vec::new();
        for (_, who) in &tags {
            if !tagged
                .iter()
                .any(|one| one.person() == people[*who].person())
            {
                tagged.push(&people[*who]);
            }
        }

        let asked = tagged.iter().map(|one| Asked {
            name: one.name.clone(),
            role: one.role.clone(),
            color: one.color,
        });
        let mut changed = self.hub.waits_for(id, pty_id, asked.collect(), keep);
        let away = tagged.iter().filter(|one| !self.is_looking(id, one));
        changed |= self.hub.tag(id, away.map(|one| one.person()).collect());

        let mut kept = match by {
            By::Person(who) => entry("tag", &line, who, now),
            By::Claude => by_claude(entry("tag", &line, None, now)),
        };
        let named: Vec<&str> = tagged.iter().map(|one| one.name.as_str()).collect();
        kept.detail = Some(named.join(", "));
        kept.prompt_id = prompt_id;
        self.decided(id, vec![kept.into()]);

        let by = match by {
            By::Claude => serde_json::Value::Null,
            By::Person(who) => json!({
                "name": who.map_or("", |who| &who.name),
                "color": who.and_then(|who| who.color),
            }),
        };
        let payload = json!({
            "chat_session_id": id,
            "workspace_id": self.hub.get(id).map(|session| session.workspace_id),
            "connection_id": null,
            "by": by,
            "text": line,
            // Which one it is, for whoever is told twice.
            "at_ms": now.ms,
        });
        let (local, remote): (Vec<&Viewer>, Vec<&Viewer>) =
            tagged.into_iter().partition(|one| one.is_local());
        if !remote.is_empty() {
            for one in &remote {
                self.keep_tag(one, id, &payload);
            }
            let to: Vec<String> = remote.iter().map(|one| one.person()).collect();
            self.team
                .send(json!({ "event": TAGGED_EVENT, "to": to, "payload": payload }));
        }
        if let (false, Some(host)) = (local.is_empty(), self.host()) {
            host.emit(TAGGED_EVENT, payload);
        }
        changed
    }

    /// On any of their connections.
    fn is_looking(&self, id: &str, who: &Viewer) -> bool {
        self.team
            .connections_of(who)
            .iter()
            .any(|viewer| self.is_in(viewer, id))
    }
}

/// The line of `text` around `at`, cut around it when it is long.
fn line_at(text: &str, at: usize) -> &str {
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let line = text[start..].lines().next().unwrap_or_default();
    let before = line[..at - start].chars().count();
    let skip = before.saturating_sub(MAX_LINE / 2);
    let from = match line.chars().count() > MAX_LINE {
        true => line.char_indices().nth(skip).map_or(0, |(i, _)| i),
        false => 0,
    };
    let line = &line[from..];
    let end = line.char_indices().nth(MAX_LINE).map(|(i, _)| i);
    line[..end.unwrap_or(line.len())].trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_the_line_with_the_tag() {
        assert_eq!(line_at("Tasks\n- @Mai: ask\n- done", 8), "- @Mai: ask");
        assert_eq!(line_at("@Mai", 0), "@Mai");
        let long = format!("{}@Mai {}", "é".repeat(500), "x".repeat(500));
        let line = line_at(&long, 1000);
        assert!(line.contains("@Mai x"), "{line}");
        assert_eq!(line.chars().count(), MAX_LINE);
    }
}
