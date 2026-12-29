//! Looks at what the sessions do, once a second and only while there is
//! something to see: the step of each one that works, and the overview of
//! those somebody asked about.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::json;
use tokio::sync::Notify;

use super::chat::{Background, Steps};
use super::manager::{ClaudeSessions, lock};
use super::overview::{OVERVIEW_EVENT, Overview, TaskStatus};
use super::{ClaudeHost, Moment, retry};

const PAUSE: Duration = Duration::from_secs(1);
/// A hook may come a moment before the line that belongs to it.
const LOOKS: u8 = 2;

#[derive(Default)]
pub(super) struct Looks {
    all: Mutex<HashMap<String, Arc<One>>>,
    wake: Notify,
    begun: AtomicBool,
}

/// One session.
#[derive(Default)]
struct One {
    /// Somebody wants to know when its overview changes.
    asked: AtomicBool,
    /// So many more looks, whatever it does.
    due: AtomicU8,
    /// Tasks run, also while Claude does nothing.
    busy: AtomicBool,
    /// When its last process here ended.
    ended_ms: AtomicI64,
    steps: Mutex<Option<Steps>>,
    seen: Mutex<Seen>,
}

#[derive(Default)]
struct Seen {
    /// While it runs.
    background: Option<Background>,
    last: Overview,
}

impl Looks {
    fn of(&self, id: &str) -> Arc<One> {
        lock(&self.all).entry(id.to_string()).or_default().clone()
    }

    /// Something about a session that runs is different now.
    pub(super) fn touched(&self, id: &str) {
        if let Some(one) = lock(&self.all).get(id) {
            one.due.store(LOOKS, SeqCst);
        }
        self.wake.notify_one();
    }

    /// Its process is gone, and everything in it.
    pub(super) fn ended(&self, id: &str) {
        let one = self.of(id);
        one.ended_ms.store(Moment::now().ms as i64, SeqCst);
        one.due.store(LOOKS, SeqCst);
        self.wake.notify_one();
    }

    pub(super) fn over(&self) {
        self.wake.notify_one();
    }

    /// Whose overview may have changed.
    fn due(&self, working: &[(String, u64)]) -> Vec<(String, Arc<One>)> {
        let is_due = |id: &String, one: &One| {
            let due = one.due.load(SeqCst);
            // More may have been asked for meanwhile.
            let _ = one.due.try_update(SeqCst, SeqCst, |n| n.checked_sub(1));
            let works = || working.iter().any(|(working, _)| working == id);
            one.asked.load(SeqCst) && (due > 0 || one.busy.load(SeqCst) || works())
        };
        let all = lock(&self.all);
        let due = all.iter().filter(|(id, one)| is_due(id, one));
        due.map(|(id, one)| (id.clone(), one.clone())).collect()
    }
}

impl ClaudeSessions {
    /// What a session has going on besides the conversation. From now on
    /// every change is an [`OVERVIEW_EVENT`].
    pub async fn overview(self: &Arc<Self>, id: &str) -> Result<Overview, String> {
        self.know_home(id);
        let host = self.host().ok_or("Claude sessions are not ready yet")?;
        let (sessions, id) = (self.clone(), id.to_string());
        let look = move || {
            let one = sessions.looks.of(&id);
            let mut seen = lock(&one.seen);
            sessions.look_at(&*host, &id, &one, &mut seen)?;
            one.asked.store(true, SeqCst);
            Ok(seen.last.clone())
        };
        let done = tokio::task::spawn_blocking(look).await;
        // What it panicked with may hold words of the conversation.
        done.map_err(|_| "The overview failed".to_string())?
    }

    /// Tells those who asked before, if it is different now.
    fn look_at(
        &self,
        host: &dyn ClaudeHost,
        id: &str,
        one: &One,
        seen: &mut Seen,
    ) -> Result<(), String> {
        let known = &mut seen.background;
        let now = self
            .chats
            .overview(host, id, one.ended_ms.load(SeqCst), known);
        let runs = self.running(id).is_some();
        if !runs {
            *known = None;
        }
        if let Some(now) = now?.filter(|now| *now != seen.last) {
            if one.asked.load(SeqCst) {
                let mut payload = json!(now);
                payload["chat_session_id"] = json!(id);
                host.emit(OVERVIEW_EVENT, payload);
            }
            seen.last = now;
        }
        let is_running = |status| status == TaskStatus::Running;
        let busy = seen.last.tasks.iter().any(|task| is_running(task.status));
        one.busy.store(runs && busy, SeqCst);
        let over = seen
            .last
            .tasks
            .iter()
            .filter(|task| !is_running(task.status));
        let over: Vec<_> = over.map(|task| task.id.as_str()).collect();
        if self.hub.no_longer_runs(id, &over) {
            self.touched(id);
        }
        Ok(())
    }

    /// One task looks after all sessions.
    pub(super) fn start_looks(self: &Arc<Self>) {
        if self.looks.begun.swap(true, SeqCst) {
            return;
        }
        let (sessions, looks) = (Arc::downgrade(self), self.looks.clone());
        tokio::spawn(async move {
            while let Some(sessions) = sessions.upgrade() {
                let looked = sessions.look_around().await;
                drop(sessions);
                match looked {
                    true => tokio::time::sleep(PAUSE).await,
                    false => looks.wake.notified().await,
                }
            }
        });
    }

    /// False when there was nothing to look at.
    async fn look_around(self: &Arc<Self>) -> bool {
        let working = self.hub.working();
        let due = self.looks.due(&working);
        let Some(host) = self.host() else {
            return false;
        };
        if working.is_empty() && due.is_empty() {
            return false;
        }
        let sessions = self.clone();
        let look = move || {
            for (id, pty_id) in working {
                let one = sessions.looks.of(&id);
                let mut steps = lock(&one.steps);
                let step = sessions.chats.step(&*host, &id, pty_id, &mut steps);
                drop(steps);
                let screen = sessions.hub.screen(&id).unwrap_or_default();
                if sessions
                    .hub
                    .set_step(&id, pty_id, step, retry::shown_in(&screen))
                {
                    sessions.touched(&id);
                }
            }
            for (id, one) in due {
                // Else somebody asks right now, and it may take a while.
                if let Ok(mut seen) = one.seen.try_lock()
                    && let Err(e) = sessions.look_at(&*host, &id, &one, &mut seen)
                {
                    tracing::debug!(target: "owlroom::pty", chat_session_id = %id, "overview: {e}");
                }
                if sessions.running(&id).is_none() {
                    *lock(&one.steps) = None;
                }
            }
        };
        // A panic is about one session: the others go on.
        let _ = tokio::task::spawn_blocking(look).await;
        true
    }
}

#[cfg(all(test, unix))]
#[path = "looks_tests.rs"]
mod tests;
