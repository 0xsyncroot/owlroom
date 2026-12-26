//! Messages that people have sent and Claude has not taken yet. They go in
//! one after the other, so with many senders the last one waits for seconds.
//! Everybody sees them at once, with who wrote them.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::super::attachments::{Prompt, as_typed};
use super::super::history::{clean_prompt, clean_text, without_paste_marks};
use super::super::{Moment, Viewer};
use super::state::{Chat, Chats, lock};
use super::{Body, ChatEntry, Coming, Queued, Sender, files, who};

/// More than these are not told of: every event brings all of them.
const MOST: usize = 20;
/// The rest of a long one comes with the conversation.
const MAX_CHARS: usize = 1000;
/// Claude writes a message down right after it took it. One that is not there
/// by then was something else, such as a command.
const WRITTEN_WITHIN: Duration = Duration::from_secs(5);

#[derive(Default)]
pub(super) struct AllComing {
    list: Vec<One>,
    last_key: u64,
    /// What Claude said it got, and from whom, the newest first. It says so
    /// also of what then waits in its queue.
    heard: VecDeque<Heard>,
    /// The messages of people in Claude's queue, as they were told last.
    queue: Vec<Queued>,
    /// What the app sent, the newest first: Claude's queue has no pictures.
    sent: VecDeque<Sent>,
}

struct Heard {
    text: String,
    by: Viewer,
    sender: Option<Sender>,
}

/// A message as it was sent.
#[derive(Debug, Clone)]
pub(in super::super) struct Sent {
    kept: String,
    pub prompt: Prompt,
    pub sender: Viewer,
}

/// Why a message does not go to Claude yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Held {
    /// Others go first.
    Turn,
    /// Claude asks something.
    Question,
    /// Somebody types in the terminal.
    Typing,
    Starting,
    /// Claude does not react.
    Busy,
}

/// Whether a message may go to Claude now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum Go {
    Now,
    /// Claude has got it already.
    IsIn,
    /// Somebody took it back.
    IsOut,
}

struct One {
    key: u64,
    at_ms: i64,
    prompt: Prompt,
    /// It went to Claude at least once, and may be anywhere.
    tried: bool,
    /// It goes there just now.
    goes: bool,
    /// Somebody took it back.
    is_out: bool,
    /// The text as the history and Claude's queue have it.
    kept: String,
    shown: Coming,
    /// Since when Claude has it.
    taken: Option<Instant>,
    /// It is in Claude's own queue.
    is_queued: bool,
}

impl AllComing {
    fn add(&mut self, prompt: &Prompt, sender: &Viewer) -> Option<u64> {
        self.forget_old();
        if !self.has_room() {
            return None;
        }
        self.last_key += 1;
        let marks = "[Image #1] ".repeat(prompt.pictures.len());
        let kept = clean_prompt(&(marks + &prompt.text));
        self.sent.truncate(MOST - 1);
        self.sent.push_front(Sent {
            kept: kept.clone(),
            prompt: prompt.clone(),
            sender: sender.clone(),
        });
        self.list.push(One {
            key: self.last_key,
            at_ms: Moment::now().ms as i64,
            kept,
            prompt: prompt.clone(),
            tried: false,
            goes: false,
            is_out: false,
            shown: Coming::of(prompt, sender),
            taken: None,
            is_queued: false,
        });
        Some(self.last_key)
    }

    /// What Claude has in its own queue takes none.
    fn has_room(&self) -> bool {
        let waits = |one: &&One| !one.is_queued && one.taken.is_none();
        self.list.iter().filter(waits).count() < MOST
    }

    fn forget_old(&mut self) {
        self.list.retain(|one| {
            one.is_queued || one.taken.is_none_or(|at| at.elapsed() < WRITTEN_WITHIN)
        });
    }

    /// These are new in the conversation.
    pub(super) fn written(&mut self, entries: &[ChatEntry]) {
        for entry in entries {
            let Body::Prompt { text, files, .. } = &entry.body else {
                continue;
            };
            let text = files::as_kept(text, files);
            let is_it =
                |one: &One| one.tried && one.at_ms <= entry.at_ms && who::is_same(&text, &one.kept);
            if let Some(at) = self.list.iter().position(is_it) {
                self.list.remove(at);
            }
        }
    }

    /// Those that Claude has nowhere yet. The ones in its own queue get their
    /// senders there.
    pub(super) fn apart_from(&mut self, queued: &mut [Queued]) -> Vec<Coming> {
        self.forget_old();
        let was_queued: Vec<_> = (self.list.iter_mut())
            .map(|one| std::mem::take(&mut one.is_queued))
            .collect();
        for waits in queued.iter_mut().filter(|one| one.from.is_none()) {
            let is_it = |one: &&mut One| {
                one.tried && !one.is_queued && who::is_same(&waits.text, &one.kept)
            };
            if let Some(one) = self.list.iter_mut().find(is_it) {
                one.is_queued = true;
                waits.by = Some(one.shown.by.clone());
                waits.sender = one.shown.sender.clone();
            }
        }
        // Typed in the terminal.
        for waits in queued.iter_mut().filter(|one| one.from.is_none()) {
            if waits.by.is_none()
                && let Some(one) =
                    (self.heard.iter()).find(|one| who::is_same(&waits.text, &one.text))
            {
                waits.by = Some(one.by.id.clone());
                waits.sender = one.sender.clone();
            }
        }
        self.queue.clear();
        let of_people = queued.iter().filter(|one| one.from.is_none());
        self.queue.extend(of_people.cloned());
        // Claude took it out of its queue.
        let mut was_queued = was_queued.into_iter();
        self.list.retain(|one| {
            let was_queued = was_queued.next().unwrap_or_default();
            one.is_queued || !was_queued
        });
        let coming = (self.list.iter()).filter(|one| !one.is_queued && !one.is_out);
        coming.map(|one| one.shown.clone()).collect()
    }
}

impl Coming {
    fn of(prompt: &Prompt, sender: &Viewer) -> Self {
        let typed = as_typed(&prompt.text);
        let mut text = clean_text(typed.text);
        if let Some((end, _)) = text.char_indices().nth(MAX_CHARS) {
            text.truncate(end);
            text.push('…');
        }
        Self {
            by: sender.id.clone(),
            text,
            images: prompt.pictures.len() as u32,
            files: typed.files.into_iter().map(clean_text).collect(),
            sender: shown_sender(sender),
            held: None,
        }
    }
}

/// The host has no name in the conversation.
fn shown_sender(viewer: &Viewer) -> Option<Sender> {
    (!viewer.is_local()).then(|| Sender {
        name: viewer.name.clone(),
        role: Some(viewer.role.clone()).filter(|role| !role.is_empty()),
        color: viewer.color,
    })
}

/// A command of Claude's own, like `/model`, or of the shell. None of them is
/// a part of the conversation.
fn is_command(text: &str) -> bool {
    let text = text.trim_start();
    let Some(name) = text.strip_prefix('/') else {
        return text.starts_with('!');
    };
    let is_name = |c: char| c.is_alphanumeric() || matches!(c, '_' | ':' | '.' | '-');
    let after = name.trim_start_matches(is_name);
    after.len() < name.len() && after.chars().next().is_none_or(char::is_whitespace)
}

/// As long as this is there, everybody sees the message on its way.
pub(in super::super) struct Announced {
    chat: Arc<Chat>,
    key: Option<u64>,
}

impl Chats {
    pub(in super::super) fn announce(
        &self,
        id: &str,
        prompt: &Prompt,
        sender: &Viewer,
    ) -> Announced {
        let mut announced = Announced {
            chat: self.of(id),
            key: None,
        };
        // Sessions send without anybody who waits for it.
        if !sender.is_session() && !is_command(&prompt.text) {
            announced.shown(prompt, sender);
        }
        announced
    }

    /// Those who send to a session stand here one after the other.
    pub(in super::super) fn line(&self, id: &str) -> Line {
        Line(self.of(id))
    }

    /// Whether another message can wait where everybody sees it.
    pub(in super::super) fn has_room(&self, id: &str) -> bool {
        let chat = self.of(id);
        lock(&chat.state).coming.has_room()
    }

    /// Take the last message back that says `text` and has not gone to Claude.
    /// `may`: whether the viewer who sent it is one whose messages may go.
    pub(in super::super) fn take_out_of_line(
        &self,
        id: &str,
        text: &str,
        may: impl Fn(&str) -> bool,
    ) -> Result<Option<Prompt>, ()> {
        let chat = self.of(id);
        let list = &mut lock(&chat.state).coming.list;
        let is_it = |one: &&mut One| {
            let waits = !one.goes && !one.is_out && !one.is_queued && one.taken.is_none();
            waits && one.shown.held.is_some() && one.shown.text == text
        };
        let mut all: Vec<_> = list.iter_mut().rev().filter(is_it).collect();
        let Some(at) = all.iter().position(|one| may(&one.shown.by)) else {
            return if all.is_empty() { Ok(None) } else { Err(()) };
        };
        all[at].is_out = true;
        chat.wake.notify_one();
        Ok(Some(all[at].prompt.clone()))
    }
}

pub(in super::super) struct Line(Arc<Chat>);

impl Line {
    pub(in super::super) async fn lock(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.0.line.lock().await
    }
}

impl Chats {
    /// Claude got `text`, as it has it, from `sender`.
    pub(in super::super) fn came_from(&self, id: &str, text: &str, sender: &Viewer) {
        let chat = self.of(id);
        let heard = &mut lock(&chat.state).coming.heard;
        heard.truncate(MOST - 1);
        heard.push_front(Heard {
            text: text.to_string(),
            by: sender.clone(),
            sender: shown_sender(sender),
        });
        chat.wake.notify_one();
    }

    /// What is on its way or waits, as everybody sees it.
    #[cfg(test)]
    pub(in super::super) fn coming(&self, id: &str) -> Vec<Coming> {
        let chat = self.of(id);
        let list = &lock(&chat.state).coming.list;
        let shown = list.iter().filter(|one| !one.is_queued && !one.is_out);
        shown.map(|one| one.shown.clone()).collect()
    }

    /// The messages of people that wait in Claude's queue, the oldest first.
    pub(in super::super) fn queue(&self, id: &str) -> Vec<Queued> {
        lock(&self.of(id).state).coming.queue.clone()
    }

    /// How a message that Claude's queue has as `raw` was sent. One that was
    /// typed in the terminal has no pictures that the app knows of.
    pub(in super::super) fn sent_as(&self, id: &str, raw: &str) -> Option<Sent> {
        let chat = self.of(id);
        let coming = &lock(&chat.state).coming;
        let kept = clean_prompt(raw);
        let sent = (coming.sent.iter()).find(|one| is_same_message(&kept, &one.kept));
        sent.cloned().or_else(|| {
            let heard = coming
                .heard
                .iter()
                .find(|one| who::is_same(&kept, &one.text));
            heard.map(|one| Sent {
                prompt: without_paste_marks(raw).trim().into(),
                kept,
                sender: one.by.clone(),
            })
        })
    }
}

const PICTURE: &str = "[Image #";

/// Whether something of it can't be told from its text.
pub(in super::super) fn has_pictures(text: &str) -> bool {
    text.contains(PICTURE)
}

impl Sent {
    pub(in super::super) fn new(raw: &str, prompt: Prompt, sender: Viewer) -> Self {
        Self {
            kept: clean_prompt(raw),
            prompt,
            sender,
        }
    }
}

/// Claude counts the pictures of the whole session.
fn is_same_message(kept: &str, sent: &str) -> bool {
    let without_numbers = |text: &str| {
        let mut parts = text.split(PICTURE);
        let mut all = parts.next().unwrap_or_default().to_string();
        for part in parts {
            all += PICTURE;
            all += part.trim_start_matches(|c: char| c.is_ascii_digit());
        }
        all
    };
    who::is_same(&without_numbers(kept), &without_numbers(sent))
}

impl Announced {
    /// Everybody sees it from now on.
    pub(in super::super) fn shown(&mut self, prompt: &Prompt, sender: &Viewer) {
        if self.key.is_none() {
            self.key = lock(&self.chat.state).coming.add(prompt, sender);
            self.chat.wake.notify_one();
        }
    }

    fn with<T>(&self, change: impl FnOnce(&mut One) -> T) -> Option<T> {
        let mut state = lock(&self.chat.state);
        let mut list = state.coming.list.iter_mut();
        list.find(|one| Some(one.key) == self.key).map(change)
    }

    /// It has to wait.
    pub(in super::super) fn held(&self, why: Held) {
        let is_new = self.with(|one| {
            one.goes = false;
            one.shown.held.replace(why) != Some(why)
        });
        if is_new == Some(true) {
            self.chat.wake.notify_one();
        }
    }

    /// It takes longer than usual, and has not gone to Claude yet.
    pub(in super::super) fn waits(&self) {
        if self.with(|one| one.goes) == Some(false) {
            self.held(Held::Turn);
        }
    }

    /// Claude's queue or the conversation has it.
    pub(in super::super) fn is_in(&self) -> bool {
        let is_there = self.with(|one| one.is_queued || one.taken.is_some());
        is_there.unwrap_or(self.key.is_some())
    }

    /// It goes to Claude now, unless that would be wrong.
    pub(in super::super) fn goes(&self) -> Go {
        let go = self.with(|one| {
            if one.is_out {
                return Go::IsOut;
            }
            if one.is_queued || one.taken.is_some() {
                return Go::IsIn;
            }
            (one.tried, one.goes, one.shown.held) = (true, true, None);
            Go::Now
        });
        // The conversation has it when it isn't on the list any more.
        go.unwrap_or(match self.key {
            Some(_) => Go::IsIn,
            None => Go::Now,
        })
    }

    /// Claude has it. It stays until the conversation shows it.
    pub(in super::super) fn taken(mut self) {
        let is_over = self.with(|one| {
            one.taken = Some(Instant::now());
            (one.goes, one.shown.held) = (false, None);
            is_command(&one.prompt.text)
        });
        if is_over != Some(true) {
            self.key = None;
        }
    }
}

impl Drop for Announced {
    fn drop(&mut self) {
        if let Some(key) = self.key.take() {
            lock(&self.chat.state)
                .coming
                .list
                .retain(|one| one.key != key);
            self.chat.wake.notify_one();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(all: &mut AllComing, text: &str, name: &str) {
        let prompt = Prompt::from(text);
        all.add(&prompt, &Viewer::new(name, name, "BA")).unwrap();
        all.list.last_mut().unwrap().tried = true;
    }

    fn texts(coming: &[Coming]) -> Vec<(&str, &str)> {
        let both = |one: &Coming| (one.by.clone(), one.text.clone());
        coming
            .iter()
            .for_each(|one| assert!(!both(one).0.is_empty()));
        coming.iter().map(|one| (&*one.by, &*one.text)).collect()
    }

    fn prompt(text: &str, at_ms: i64) -> ChatEntry {
        ChatEntry {
            id: "e".into(),
            at_ms,
            prompt_id: None,
            body: Body::Prompt {
                text: text.into(),
                images: 0,
                files: Vec::new(),
                sender: None,
                unknown_sender: false,
            },
        }
    }

    fn waits(text: &str) -> Queued {
        Queued {
            text: text.into(),
            from: None,
            agent: false,
            by: None,
            sender: None,
        }
    }

    #[test]
    fn it_goes_when_the_conversation_has_it() {
        let mut all = AllComing::default();
        sent(&mut all, "go", "Mai");
        sent(&mut all, "go", "Binh");
        sent(&mut all, "+Mai look", "Binh");
        // An older one with the same words is another one.
        all.written(&[prompt("go", 5)]);
        assert_eq!(all.apart_from(&mut []).len(), 3);
        let now = Moment::now().ms as i64;
        all.written(&[prompt("go", now)]);
        let left = all.apart_from(&mut []);
        assert_eq!(texts(&left), [("Binh", "go"), ("Binh", "+Mai look")]);
        assert_eq!(left[0].sender.as_ref().unwrap().name, "Binh");
        all.written(&[prompt("+Mai look", now), prompt("go", now)]);
        assert!(all.apart_from(&mut []).is_empty());
    }

    #[test]
    fn in_the_queue_of_claude_it_keeps_its_sender() {
        let mut all = AllComing::default();
        sent(&mut all, "first", "Mai");
        sent(&mut all, "go", "Mai");
        sent(&mut all, "go", "Binh");
        let mut queue = [waits("typed in the terminal"), waits("go")];
        let left = all.apart_from(&mut queue);
        assert_eq!(texts(&left), [("Mai", "first"), ("Binh", "go")]);
        assert_eq!(queue[0], waits("typed in the terminal"));
        assert_eq!(queue[1].by.as_deref(), Some("Mai"));
        assert_eq!(queue[1].sender.as_ref().unwrap().name, "Mai");
        // Claude took it, and the next one waits there now.
        let mut queue = [waits("go"), waits("go")];
        assert_eq!(texts(&all.apart_from(&mut queue)), [("Mai", "first")]);
        assert_eq!(queue[1].by.as_deref(), Some("Binh"));
        let left = all.apart_from(&mut []);
        assert_eq!(texts(&left), [("Mai", "first")]);
    }

    #[test]
    fn what_was_typed_in_the_terminal_has_a_sender_in_the_queue() {
        let chats = Chats::default();
        let chat = chats.of("a");
        let host = Viewer::new(super::super::super::LOCAL_VIEWER, "An", "Lead");
        chats.came_from("a", "ask +Mai", &Viewer::new("c1", "Binh", "Dev"));
        chats.came_from("a", "go", &host);
        let mut state = lock(&chat.state);
        sent(&mut state.coming, "go", "Mai");
        let mut queue = [waits("go"), waits("go"), waits("ask @Mai"), waits("else")];
        assert!(state.coming.apart_from(&mut queue).is_empty());
        let who = |one: &Queued| Some((one.by.clone()?, one.sender.clone().map(|s| s.name)));
        let named = |by: &str, name: Option<&str>| Some((by.into(), name.map(String::from)));
        assert_eq!(who(&queue[0]), named("Mai", Some("Mai")));
        assert_eq!(who(&queue[1]), named("local", None));
        assert_eq!(who(&queue[2]), named("c1", Some("Binh")));
        assert_eq!(who(&queue[3]), None);
        drop(state);
        for _ in 0..100 {
            chats.came_from("a", "go", &Viewer::new("c1", "Binh", "Dev"));
        }
        assert_eq!(lock(&chat.state).coming.heard.len(), MOST);
    }

    #[test]
    fn pictures_files_and_the_host_are_told_apart() {
        let mut all = AllComing::default();
        let prompt = Prompt {
            text: "x".repeat(MAX_CHARS + 5),
            pictures: vec!["/p/a.png".into(), "/p/b.png".into()],
        };
        let host = Viewer::new(super::super::super::LOCAL_VIEWER, "Host", "");
        all.add(&prompt, &host).unwrap();
        let left = all.apart_from(&mut []);
        assert_eq!((left[0].images, &left[0].sender), (2, &None));
        assert_eq!(left[0].text.chars().count(), MAX_CHARS + 1);

        let named = r#"look @"/d/attachments/s/0123abcd-plan.md""#;
        all.add(&Prompt::from(named), &host).unwrap();
        let left = all.apart_from(&mut []);
        assert_eq!(
            (&*left[1].text, &*left[1].files),
            ("look", &["plan.md".to_string()][..])
        );

        for _ in 0..2 * MOST {
            all.add(&prompt, &host);
        }
        assert_eq!(all.apart_from(&mut []).len(), MOST);
    }

    #[test]
    fn commands_are_no_part_of_a_conversation() {
        for command in [
            "/model",
            " /add-dir ../x",
            "/mcp__a:b c",
            "!ls",
            "/clear\nx",
        ] {
            assert!(is_command(command), "{command}");
        }
        for text in ["/etc/hosts is wrong", "/", "fix /model", "a!", ""] {
            assert!(!is_command(text), "{text}");
        }
    }
}
