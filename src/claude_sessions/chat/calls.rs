//! The calls of the clients, and the task that keeps them up to date.

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use super::super::by_whom;
use super::super::hook::HookEvent;
use super::super::manager::ClaudeSessions;
use super::super::prompt::shown_text;
use super::super::{ActivityState, ClaudeHost, Moment, NOT_FOUND, OutSink, PtyOut, Viewer};
use super::ask::Open;
use super::chosen::newest;
use super::follow::{Follower, News};
use super::live::may_wait;
use super::place::Shown;
use super::state::{Chat, ChatOut, Run, State, Sub, View, lock};
use super::transcript::{Page, give_up_before};
use super::{
    ASK_OVER, AskAnswer, CHAT_CHANGED, ChatEntry, ChatEvent, ChatPage, ContextUse, Current,
    OlderEntries, Opening, Picture, ask, files, follow, place, ready, who,
};

/// Events of one session are at least this far apart.
const EVENT_GAP: Duration = Duration::from_millis(50);
/// Between two looks at the transcript. Hooks bring the next one forward.
const LOOK_WORKING: Duration = Duration::from_millis(100);
const LOOK_IDLE: Duration = Duration::from_millis(500);
const LOOK_ENDED: Duration = Duration::from_secs(2);
/// How long the history may take to know who sent a prompt.
const SENDER_WAIT: Duration = Duration::from_secs(5);
/// Of another conversation: a message on its way may be there already.
const FIRST_LOOK: usize = 20;
const DEFAULT_PAGE: u64 = 80;
const LONGEST_PAGE: u64 = 500;

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let done = tokio::task::spawn_blocking(work).await;
    // What it panicked with may hold words of the conversation.
    done.map_err(|_| "The chat failed".to_string())?
}

fn page_size(limit: Option<u64>) -> usize {
    limit.unwrap_or(DEFAULT_PAGE).clamp(1, LONGEST_PAGE) as usize
}

/// Names of openings are made by the clients.
fn check_opening(opening: &str) -> Result<String, String> {
    match opening.len() {
        1..=100 => Ok(opening.to_string()),
        _ => Err("This is no name for an opening".to_string()),
    }
}

/// Neither the path nor a word of the file belongs into a message.
fn unreadable(e: std::io::Error) -> String {
    format!("The conversation can't be read: {}", e.kind())
}

impl ClaudeSessions {
    /// The end of the conversation. From now on every change goes to `out`;
    /// opening again replaces an earlier `out` of the same viewer.
    /// [`Self::leave_chat`] can use the name of the opening.
    pub async fn open_chat(
        self: &Arc<Self>,
        id: &str,
        viewer: &Viewer,
        opening: Opening,
        out: OutSink,
    ) -> Result<ChatPage, String> {
        let name = opening.name.as_deref().map(check_opening).transpose()?;
        self.know_home(id);
        let chat = self.chats.of(id);
        let (sessions, limit) = (self.clone(), page_size(opening.limit));
        let sub = Sub {
            viewer_id: viewer.id.clone(),
            is_local: viewer.is_local(),
            opening: name,
            only_added: opening.only_added,
            out,
            open: Arc::new(AtomicBool::new(true)),
            behind: false,
        };
        let opened = chat.clone();
        let (page, pump) = blocking(move || opened.open(&sessions, sub, limit)).await?;
        if pump {
            tokio::spawn(run_pump(Arc::downgrade(self), chat));
        }
        self.team_changed();
        if self.hub.has_looked(id, viewer) {
            self.touched(id);
        }
        Ok(page)
    }

    /// The `limit` entries before the entry `before`. Fails with
    /// [`CHAT_CHANGED`] when `epoch` is over.
    pub async fn load_chat(
        self: &Arc<Self>,
        id: &str,
        epoch: u64,
        before: &str,
        limit: Option<u64>,
    ) -> Result<OlderEntries, String> {
        let chat = self.chats.get(id).ok_or(CHAT_CHANGED)?;
        let (sessions, limit, before) = (self.clone(), page_size(limit), before.to_string());
        blocking(move || {
            let path = {
                let view = lock(&chat.view);
                let view = view.as_ref().filter(|view| view.epoch == epoch);
                let follower = view.and_then(|view| view.follower.as_ref());
                follower.ok_or(CHAT_CHANGED)?.path().clone()
            };
            // Without the lock: this may read a lot.
            let page = follow::before(&path, &before, limit).map_err(unreadable)?;
            let Page {
                mut entries,
                has_more,
                ..
            } = page.ok_or(CHAT_CHANGED)?;
            if let Some(host) = sessions.host() {
                let _ = who::fill_in(&*host, &sessions.team, &chat.id, &mut entries);
            }
            sessions.name_peers(&mut entries);
            give_up_before(&mut entries, chat.alive_since_ms(Some(&path)));
            Ok(OlderEntries { entries, has_more })
        })
        .await
    }

    /// A picture out of the message `entry_id`, by the index it has there.
    pub async fn load_chat_file(
        self: &Arc<Self>,
        id: &str,
        entry_id: &str,
        index: u64,
    ) -> Result<Picture, String> {
        let chat = self.chats.get(id).ok_or(CHAT_CHANGED)?;
        let entry_id = entry_id.to_string();
        blocking(move || {
            let path = {
                let view = lock(&chat.view);
                let follower = view.as_ref().and_then(|view| view.follower.as_ref());
                follower.ok_or(CHAT_CHANGED)?.path().clone()
            };
            let found = files::load(&path, &entry_id, index).map_err(unreadable)?;
            found.ok_or_else(|| files::GONE.to_string())
        })
        .await
    }

    /// With `opening` only what that one opened, also when it is still on its
    /// way: a leave may arrive after the next open.
    pub fn leave_chat(
        &self,
        id: &str,
        viewer_id: &str,
        opening: Option<&str>,
    ) -> Result<(), String> {
        let Some(opening) = opening.map(check_opening).transpose()? else {
            if let Some(chat) = self.chats.get(id) {
                chat.drop_subs(|sub| sub.viewer_id == viewer_id);
            }
            self.team_changed();
            return Ok(());
        };
        // Whoever opens looks there last, so one of the two sees the other.
        self.chats.left_early(id, viewer_id, &opening);
        if let Some(chat) = self.chats.get(id) {
            chat.drop_subs(|sub| {
                sub.viewer_id == viewer_id && sub.opening.as_ref() == Some(&opening)
            });
        }
        self.team_changed();
        Ok(())
    }

    /// Answer what Claude asks. Fails with [`ASK_OVER`] when somebody else
    /// was first.
    pub fn answer_ask(
        &self,
        id: &str,
        viewer: &Viewer,
        ask_id: &str,
        answer: AskAnswer,
    ) -> Result<(), String> {
        let chat = self.chats.get(id).ok_or(ASK_OVER)?;
        let (pty_id, ask) = {
            let mut state = lock(&chat.state);
            if !self.may_send(id, viewer) {
                return Err(NOT_FOUND.to_string());
            }
            let run = state.run.as_mut().ok_or(ASK_OVER)?;
            let refused = match &answer {
                AskAnswer::Deny { message } => Some(message.clone()),
                _ => None,
            };
            let answer = match answer {
                AskAnswer::Deny { message } if self.is_shared(id) => {
                    let why = message.filter(|why| !why.trim().is_empty());
                    let why = why.as_deref().unwrap_or(ask::NO);
                    let message = Some(by_whom::refused(why, viewer, Moment::now()));
                    AskAnswer::Deny { message }
                }
                answer => answer,
            };
            let ask = run.asks.answer(ask_id, answer)?;
            // Before Claude can report it.
            self.answered(id, viewer, &ask, refused);
            (run.pty_id, ask)
        };
        self.ask_over(&chat, pty_id, &ask);
        self.hub.answered(id, Moment::now());
        Ok(())
    }

    /// Answer one of several questions. The others see that it has an answer,
    /// and Claude gets all of them with the last one.
    pub fn give_answer(
        &self,
        id: &str,
        viewer: &Viewer,
        ask_id: &str,
        (question, answer): (usize, &str),
        change: bool,
    ) -> Result<(), String> {
        let chat = self.chats.get(id).ok_or(ASK_OVER)?;
        let (pty_id, ask) = {
            let mut state = lock(&chat.state);
            if !self.may_send(id, viewer) {
                return Err(NOT_FOUND.to_string());
            }
            let run = state.run.as_mut().ok_or(ASK_OVER)?;
            let all = run.asks.give(ask_id, question, answer, change, viewer)?;
            let Some(all) = all else {
                drop(state);
                chat.wake.notify_one();
                return Ok(());
            };
            let ask = run.asks.answer(ask_id, all)?;
            // Before Claude can report it.
            self.answered(id, viewer, &ask, None);
            self.hub.decisions(id, |known| {
                for (question, by) in ask.given() {
                    known.answered_one(ask.call(), question, by);
                }
            });
            (run.pty_id, ask)
        };
        self.ask_over(&chat, pty_id, &ask);
        self.hub.answered(id, Moment::now());
        Ok(())
    }

    /// Remember who it was, and tell the history what Claude won't.
    fn answered(&self, id: &str, by: &Viewer, ask: &Open, refused: Option<Option<String>>) {
        let call = ask.call();
        let refused = self.hub.decisions(id, |known| match refused {
            Some(why) => known.refused(call, by, why.as_deref(), Moment::now()),
            None => {
                known.answered(call, by);
                None
            }
        });
        let refused = refused.flatten().into_iter();
        self.decided(id, refused.map(Into::into).collect());
    }

    /// Claude hung up: it was answered in the terminal.
    pub(super) fn ask_gone(&self, chat: &Chat, pty_id: u64, ask_id: &str) {
        let ask = {
            let mut state = lock(&chat.state);
            let run = state.run.as_mut().filter(|run| run.pty_id == pty_id);
            run.and_then(|run| run.asks.end(|ask| ask.is(ask_id)))
        };
        if let Some(ask) = ask {
            self.ask_over(chat, pty_id, &ask);
        }
    }

    /// Claude says nothing when it goes on, so the session would still seem
    /// to wait.
    fn ask_over(&self, chat: &Chat, pty_id: u64, ask: &Open) {
        let about = |event: &str, tool: &str, input| HookEvent::about(event, tool, input);
        let mut notes = vec![about("PostToolUse", &ask.tool, &ask.input)];
        if let Some(run) = &lock(&chat.state).run
            && let Some(next) = run.asks.first()
        {
            notes.push(about("PermissionRequest", &next.tool, &next.input));
        }
        let mut changed = false;
        for note in notes {
            let now = Moment::now();
            changed |= self.hub.hook(&chat.id, pty_id, &note, now);
            // Nobody has to answer it any more, also when it was skipped.
            changed |= self.heard(&chat.id, pty_id, &note, now);
        }
        if changed {
            self.touched(&chat.id);
        }
        chat.wake.notify_one();
    }
}

/// Runs while somebody watches.
async fn run_pump(sessions: Weak<ClaudeSessions>, chat: Arc<Chat>) {
    let mut more = false;
    loop {
        let sent = Instant::now();
        let state = match sessions.upgrade() {
            Some(sessions) => sessions.hub.get(&chat.id).map(|session| session.state),
            None => return,
        };
        let pause = match state {
            _ if more => EVENT_GAP,
            Some(ActivityState::Running) => LOOK_WORKING,
            Some(_) => LOOK_IDLE,
            None => LOOK_ENDED,
        };
        tokio::select! {
            () = chat.wake.notified() => {}
            () = tokio::time::sleep(pause) => {}
        }
        tokio::time::sleep(EVENT_GAP.saturating_sub(sent.elapsed())).await;
        let Some(sessions) = sessions.upgrade() else {
            return;
        };
        let pumped = chat.clone();
        let step = move || Ok(pumped.step(&sessions));
        match blocking(step).await {
            Ok(Some(rest)) => more = rest,
            Ok(None) => return,
            Err(e) => {
                tracing::warn!(target: "owlroom::pty", chat_session_id = %chat.id, "chat: {e}");
                more = false;
            }
        }
    }
}

impl Chat {
    /// Send what is new. `Some(true)` when there is more, `None` when nobody
    /// watches any more.
    fn step(&self, sessions: &ClaudeSessions) -> Option<bool> {
        let mut view = lock(&self.view);
        {
            let mut state = lock(&self.state);
            if state.subs.is_empty() {
                state.pumping = false;
                *view = None;
                return None;
            }
        }
        let host = sessions.host()?;
        let more = view
            .as_mut()
            .is_some_and(|view| self.update(sessions, &*host, view));
        sessions.chats.save_limits(&*host);
        Some(more)
    }

    fn open(
        &self,
        sessions: &ClaudeSessions,
        sub: Sub,
        limit: usize,
    ) -> Result<(ChatPage, bool), String> {
        let host = sessions.host().ok_or("Claude sessions are not ready yet")?;
        sessions.chats.load_limits(&*host);
        let mut slot = lock(&self.view);
        let new_page = match &mut *slot {
            Some(view) => {
                self.update(sessions, &*host, view);
                None
            }
            None => {
                let (view, page) = self.new_view(&*host, limit)?;
                *slot = Some(view);
                Some(page)
            }
        };
        let view = slot.as_mut().ok_or("No view")?;
        let is_new = new_page.is_some();
        let page = match (new_page, &view.follower) {
            (Some(page), _) => page,
            (None, Some(follower)) => follower.page(limit).map_err(unreadable)?,
            (None, None) => Page::default(),
        };
        let mut entries = page.entries;
        self.name(sessions, &*host, view, &mut entries);
        let alive_since_ms = self.alive_since_ms(view.follower.as_ref().map(Follower::path));

        let mut state = lock(&self.state);
        // Sharing may have ended while the file was read.
        if !sub.is_local && !sessions.is_shared(&self.id) {
            if state.subs.is_empty() && !state.pumping {
                *slot = None;
            }
            return Err(NOT_FOUND.to_string());
        }
        let left = sub.opening.as_deref();
        let left = left.is_some_and(|it| sessions.chats.has_left(&self.id, &sub.viewer_id, it));
        give_up_before(&mut entries, alive_since_ms);
        if is_new {
            if let Some(run) = &mut state.run {
                run.live.written(&entries);
            }
            state.coming.written(&entries);
        }
        let mut current = self.current(sessions, &mut state, view);
        if is_new {
            view.sent = Some(current.clone());
            view.sent_at = Instant::now();
        } else if let Some(sent) = &view.sent {
            // The next event may say only what was added to that.
            current.live.clone_from(&sent.live);
        }
        let mut pump = false;
        if !left {
            state.subs.retain(|known| known.viewer_id != sub.viewer_id);
            state.subs.push(sub);
            pump = !std::mem::replace(&mut state.pumping, true);
        }
        let page = ChatPage {
            epoch: view.epoch,
            seq: view.seq,
            entries,
            has_more: page.has_more,
            current,
        };
        if state.subs.is_empty() && !state.pumping {
            *slot = None;
        }
        Ok((page, pump))
    }

    fn new_epoch(&self) -> u64 {
        let mut state = lock(&self.state);
        state.last_epoch = Moment::now().ms.max(state.last_epoch + 1);
        state.last_epoch
    }

    fn new_view(&self, host: &dyn ClaudeHost, limit: usize) -> Result<(View, Page), String> {
        let shown = self.shown(host)?;
        let started = shown.map(|of| Follower::start(of, limit)).transpose();
        let (follower, page) = started.map_err(unreadable)?.unzip();
        let view = View {
            follower,
            epoch: self.new_epoch(),
            seq: 0,
            sent: None,
            sent_at: Instant::now(),
            unnamed: Vec::new(),
            looked_up: Instant::now(),
        };
        Ok((view, page.unwrap_or_default()))
    }

    /// The transcript to follow, when it is not the one of `view`.
    fn other_path(&self, host: &dyn ClaudeHost, view: &mut View) -> Option<Shown> {
        if let Some(of) = self.named() {
            let known = view.follower.as_ref().map(Follower::of);
            return (known != Some(&of)).then_some(of);
        }
        let config_dir = lock(&self.state).run.as_ref()?.config_dir.clone();
        // Its hooks are off, and it had no conversation before.
        if view.follower.is_some() || view.looked_up.elapsed() < LOOK_ENDED {
            return None;
        }
        view.looked_up = Instant::now();
        Some(place::saved(host, &self.id, config_dir).ok()??.into())
    }

    /// Read on, and tell everyone. True when there is more to read.
    fn update(&self, sessions: &ClaudeSessions, host: &dyn ClaudeHost, view: &mut View) -> bool {
        // Asked first: what it wrote before it ended is there now.
        let alive_since_ms = self.alive_since_ms(view.follower.as_ref().map(Follower::path));
        let mut restart = self.other_path(host, view);
        let mut upserts = Vec::new();
        let mut more = false;
        if restart.is_none()
            && let Some(follower) = &mut view.follower
        {
            match follower.look() {
                Ok(News::Entries { entries, more: m }) => (upserts, more) = (entries, m),
                Ok(News::Other) => restart = Some(follower.of().clone()),
                // Such as a virus scanner that holds the file: try again.
                Err(e) => {
                    tracing::debug!(target: "owlroom::pty", chat_session_id = %self.id, "transcript: {}", e.kind());
                }
            }
        }
        let mut first = Vec::new();
        if let Some(path) = restart {
            match Follower::start(path, FIRST_LOOK) {
                Ok((follower, page)) => {
                    first = page.entries;
                    view.follower = Some(follower);
                    view.epoch = self.new_epoch();
                    view.seq = 0;
                    view.sent = None;
                    view.unnamed.clear();
                }
                Err(e) => {
                    tracing::debug!(target: "owlroom::pty", chat_session_id = %self.id, "transcript: {}", e.kind());
                }
            }
        }
        if let Some(follower) = view.follower.as_mut().filter(|_| !more) {
            upserts.extend(follower.give_up_before(alive_since_ms));
        }
        self.name(sessions, host, view, &mut upserts);
        let new = upserts.len();
        upserts.extend(self.named_late(sessions, host, view));

        let mut state = lock(&self.state);
        if let Some(run) = &mut state.run {
            run.live.written(&upserts[..new]);
        }
        state.coming.written(&first);
        state.coming.written(&upserts[..new]);
        let current = self.current(sessions, &mut state, view);
        let missed = state.subs.iter().any(|sub| sub.behind);
        if upserts.is_empty() && !missed && view.sent.as_ref() == Some(&current) {
            return more;
        }
        // The next look sends it, with what came in between.
        let to_older = state.subs.iter().any(|sub| !sub.only_added);
        if upserts.is_empty() && !missed && to_older && may_wait(view, &current) {
            return more;
        }
        let sent = view.sent.replace(current.clone());
        let context = current
            .context
            .since(sent.as_ref().map(|sent| &sent.context));
        let current = Current { context, ..current };
        let before = sent.and_then(|sent| sent.live);
        let added = current.live.as_ref().zip(before.as_ref());
        let added = added.and_then(|(live, before)| live.added_to(before));
        view.sent_at = Instant::now();
        view.seq += 1;
        let hides = sessions.names_hidden(&upserts, &current);
        let whole = ChatEvent {
            chat_session_id: self.id.clone(),
            epoch: view.epoch,
            seq: view.seq,
            upserts,
            current,
            message: Default::default(),
        };
        let packed = |event: ChatEvent| {
            if hides {
                event.pack_without_names(sessions);
            }
            Arc::new(event)
        };
        let short = added.filter(|_| state.subs.iter().any(|sub| sub.only_added));
        let short = short.map(|live| {
            let mut event = whole.clone();
            event.current.live = Some(live);
            packed(event)
        });
        let whole = packed(whole);
        state.subs.retain_mut(|sub| {
            let event = short.as_ref().filter(|_| sub.only_added);
            let (event, open) = (event.unwrap_or(&whole).clone(), sub.open.clone());
            let sent = sub.out.try_send(PtyOut::Chat(ChatOut { event, open }));
            // Whoever is behind sees a gap in `seq` with the next one.
            sub.behind = matches!(sent, Err(tokio::sync::mpsc::error::TrySendError::Full(_)));
            sent.is_ok() || sub.behind
        });
        more
    }

    fn current(&self, sessions: &ClaudeSessions, state: &mut State, view: &View) -> Current {
        let follower = view.follower.as_ref();
        let named = |hook: fn(&Run) -> &Option<(i64, String)>| {
            let (at_ms, name) = hook(state.run.as_ref()?).as_ref()?;
            Some((*at_ms, name))
        };
        let model = newest(
            follower.and_then(|f| f.chosen.model.as_ref()),
            named(|run| &run.model),
            follower.and_then(|f| f.model.as_ref()),
        );
        let effort = newest(
            follower.and_then(|f| f.chosen.effort.as_ref()),
            named(|run| &run.effort),
            follower.and_then(|f| f.effort.as_ref()),
        );
        let context = follower.map_or_else(ContextUse::default, |follower| {
            sessions.chats.context(follower, model.as_deref())
        });
        let since_ms = state.run.as_ref().map(|run| run.since_ms);
        let queue = follower.zip(since_ms);
        let mut queued = queue.map_or_else(Vec::new, |(f, since)| f.queue.shown(since));
        let coming = state.coming.apart_from(&mut queued);
        let limit = follower.and_then(|follower| follower.limit);
        let Some(run) = &mut state.run else {
            return Current {
                limit,
                coming,
                model,
                effort,
                context,
                ..Current::default()
            };
        };
        run.started = run.started || self.takes_input(sessions);
        // The screen always has the current one, when it shows any.
        run.mode = sessions.hub.mode(&self.id).or(run.mode);
        let ask = run.asks.shown().cloned();
        // Later such a list is mostly one that a person opened, like
        // `/model`.
        let question = sessions
            .question(&self.id)
            .filter(|question| ask.is_none() && (!run.started || question.comes_by_itself()));
        let place = follower.and_then(|follower| follower.place.as_ref());
        let moved_to = place
            .filter(|(place, at_ms)| *at_ms >= run.since_ms && !run.folder.holds(&place.folder))
            .map(|(place, _)| place.clone());
        Current {
            limit,
            moved_to,
            live: run.live.shown(),
            ask,
            question,
            side: sessions.hub.side(&self.id, |side| side.now()).flatten(),
            queued,
            coming,
            started: run.started,
            model,
            effort,
            permission_mode: run.mode.map(str::to_string),
            context,
        }
    }

    /// Whether its input box is there, and nothing else is open. What was
    /// printed last says less than the screen: an old message that is drawn
    /// after the box can read like a question.
    pub(super) fn takes_input(&self, sessions: &ClaudeSessions) -> bool {
        let (hub, id) = (&sessions.hub, self.id.as_str());
        let waits = hub.waiting(id).and_then(|(_, reason)| reason);
        // Notes when it is there, as for a message.
        let has_box = hub.input_box(id).is_some();
        let says_so =
            || shown_text(hub, id, ready::SCREEN_BYTES).is_some_and(|t| ready::shows_input_box(&t));
        hub.takes_prompt(id, Moment::now())
            && !waits.is_some_and(|reason| reason.needs_answer())
            && (has_box || says_so())
    }

    /// Add the senders, and remember who is missing.
    fn name(
        &self,
        sessions: &ClaudeSessions,
        host: &dyn ClaudeHost,
        view: &mut View,
        entries: &mut [ChatEntry],
    ) {
        if entries.is_empty() {
            return;
        }
        sessions.name_peers(entries);
        let Ok(unknown) = who::fill_in(host, &sessions.team, &self.id, entries) else {
            return;
        };
        let recent = Moment::now().ms as i64 - SENDER_WAIT.as_millis() as i64;
        for entry in entries.iter() {
            if entry.at_ms >= recent
                && unknown.contains(&entry.id)
                && !view.unnamed.iter().any(|(known, _)| known.id == entry.id)
            {
                view.unnamed.push((entry.clone(), Instant::now()));
            }
        }
    }

    /// Prompts whose sender is known by now.
    fn named_late(
        &self,
        sessions: &ClaudeSessions,
        host: &dyn ClaudeHost,
        view: &mut View,
    ) -> Vec<ChatEntry> {
        view.unnamed
            .retain(|(_, since)| since.elapsed() < SENDER_WAIT);
        if view.unnamed.is_empty() {
            return Vec::new();
        }
        let mut entries: Vec<_> = view.unnamed.iter().map(|(e, _)| e.clone()).collect();
        let Ok(unknown) = who::fill_in(host, &sessions.team, &self.id, &mut entries) else {
            return Vec::new();
        };
        view.unnamed.retain(|(e, _)| unknown.contains(&e.id));
        entries.retain(|e| !unknown.contains(&e.id));
        entries
    }
}
