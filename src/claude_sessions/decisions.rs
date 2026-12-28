//! What people decided in a session: from what Claude reports, and from who
//! pressed a key that can decide something meanwhile.
//!
//! Claude says that a question was answered, not by whom. One person who
//! pressed such a key since it was asked is named, of several nobody is.

use std::collections::VecDeque;
use std::time::Duration;

use super::hook::HookEvent;
use super::senders::Key;
use super::{Moment, Viewer, WaitReason};
use crate::model::ClaudeSessionEvent;

/// How long after a key Claude may report that it stopped.
const STOP_WINDOW: Duration = Duration::from_secs(5);
/// For a question that is open for long.
const MAX_PRESSES: usize = 64;
/// Claude asks one after the other, but other agents of it may ask as well.
const MAX_OPEN: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Press {
    /// Enter or a number, on a list of answers.
    Pick,
    Stop,
    NextMode,
}

struct Pressed {
    what: Press,
    viewer: Viewer,
    at: Moment,
}

/// Something Claude does only when a person agrees.
struct Open {
    /// See [`super::hook::call_of`].
    call: String,
    reason: WaitReason,
    about: String,
    subagent: bool,
    since: Moment,
    /// Who answered in the chat.
    by: Option<Viewer>,
    /// The same for each of several questions, when they were answered one by
    /// one.
    by_question: Vec<(String, Viewer)>,
}

/// One entry of the history. `comment_in_transcript`: a person may have said
/// why, which only the transcript has.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Decided {
    pub event: ClaudeSessionEvent,
    pub comment_in_transcript: bool,
}

#[derive(Default)]
pub(super) struct Decisions {
    open: Vec<Open>,
    presses: VecDeque<Pressed>,
    mode: Option<String>,
    /// Claude's id for the message it works on.
    prompt_id: Option<String>,
}

impl Open {
    fn refused(&self) -> &'static str {
        match self.reason {
            WaitReason::Plan => "plan_sent_back",
            _ => "denied",
        }
    }
}

/// An entry of the history. Nobody is named when nobody can tell who it was.
pub(super) fn entry(
    kind: &str,
    text: &str,
    who: Option<&Viewer>,
    at: Moment,
) -> ClaudeSessionEvent {
    ClaudeSessionEvent {
        at_ms: i64::try_from(at.ms).unwrap_or(i64::MAX),
        kind: kind.to_string(),
        who_name: who.map(|viewer| viewer.name.clone()),
        who_role: who
            .map(|viewer| viewer.role.clone())
            .filter(|role| !role.is_empty()),
        from_host: who.is_some_and(Viewer::is_local),
        pairing: who.map_or("", Viewer::pairing).to_string(),
        text: text.to_string(),
        ..ClaudeSessionEvent::default()
    }
}

impl Decisions {
    pub(super) fn key(&mut self, key: Key, viewer: &Viewer, now: Moment) {
        let what = match key {
            Key::Enter | Key::Text(b'0'..=b'9') if !self.open.is_empty() => Press::Pick,
            Key::Escape | Key::Clear => Press::Stop,
            Key::NextMode => Press::NextMode,
            _ => return,
        };
        if self.presses.len() == MAX_PRESSES {
            self.presses.pop_front();
        }
        let viewer = viewer.clone();
        self.presses.push_back(Pressed {
            what,
            viewer,
            at: now,
        });
    }

    /// The question about `call` was answered in the chat.
    pub(super) fn answered(&mut self, call: &str, viewer: &Viewer) {
        if let Some(at) = self.newest(call) {
            self.open[at].by = Some(viewer.clone());
        }
    }

    /// One of the questions of `call` was answered in the chat by `viewer`.
    pub(super) fn answered_one(&mut self, call: &str, question: &str, viewer: &Viewer) {
        if let Some(at) = self.newest(call) {
            let by = (question.into(), viewer.clone());
            self.open[at].by_question.push(by);
        }
    }

    /// The last question about `call`. An earlier one was refused in the
    /// terminal, with a reason: Claude says nothing about that and asks again.
    fn newest(&self, call: &str) -> Option<usize> {
        self.open.iter().rposition(|open| open.call == call)
    }

    /// `call` was refused in the chat, for a reason that is known there.
    pub(super) fn refused(
        &mut self,
        call: &str,
        viewer: &Viewer,
        why: Option<&str>,
        now: Moment,
    ) -> Option<ClaudeSessionEvent> {
        let at = self.newest(call)?;
        let open = self.open.remove(at);
        let mut event = entry(open.refused(), &open.about, Some(viewer), now);
        event.detail = why.map(str::to_string);
        event.prompt_id = self.prompt_id.clone();
        Some(event)
    }

    pub(super) fn hook(&mut self, event: &HookEvent, now: Moment) -> Vec<Decided> {
        let mut decided = Vec::new();
        let mut by_plan = false;
        if event.prompt_id.is_some() && !event.subagent {
            self.prompt_id = event.prompt_id.clone();
        }
        match event.event.as_str() {
            "PermissionRequest" => {
                if let (Some(call), Some(reason)) = (&event.call, event.reason)
                    && self.open.len() < MAX_OPEN
                {
                    self.open.push(Open {
                        call: call.clone(),
                        reason,
                        about: event.detail.clone().unwrap_or_default(),
                        subagent: event.subagent,
                        since: now,
                        by: None,
                        by_question: Vec::new(),
                    });
                }
            }
            "PostToolUse" | "PostToolUseFailure" => {
                let call = event.call.as_deref();
                if let Some(at) = call.and_then(|call| self.newest(call)) {
                    let open = self.open.remove(at);
                    by_plan = open.reason == WaitReason::Plan;
                    self.agreed(&open, event, now, &mut decided);
                }
            }
            _ if event.subagent => {}
            "Interrupt" => {
                let refused = event.stopped_for.as_deref() == Some("permission_denied");
                // The others were not shown yet.
                let shown = self.open.drain(..).next().filter(|_| refused);
                match shown {
                    Some(open) if open.reason == WaitReason::Question => {
                        let (who, at) = self.who_answered(&open, true);
                        let mut event = entry("turn_stopped", "", who, at.unwrap_or(now));
                        event.detail = Some(open.about);
                        decided.push(event.into());
                    }
                    Some(open) => decided.push(self.not_agreed(&open, now).into()),
                    None => {
                        let (who, at) = self.who(Press::Stop, before(now, STOP_WINDOW));
                        let event = entry("turn_stopped", "", who, at.unwrap_or(now));
                        decided.push(event.into());
                    }
                }
            }
            // Claude goes on after a refusal with a reason, and says nothing.
            "Stop" | "StopFailure" => {
                for open in std::mem::take(&mut self.open) {
                    match open.subagent {
                        true => self.open.push(open),
                        false => decided.push(Decided {
                            event: self.not_agreed(&open, now),
                            comment_in_transcript: true,
                        }),
                    }
                }
            }
            "SessionStart" | "SessionEnd" => self.open.clear(),
            _ => {}
        }
        if let Some(mode) = &event.permission_mode {
            decided.extend(self.mode_is(mode, by_plan));
        }
        if self.open.is_empty() {
            self.presses.retain(|pressed| pressed.what != Press::Pick);
        }
        for decided in &mut decided {
            decided.event.prompt_id = self.prompt_id.clone();
        }
        decided
    }

    fn agreed(&self, open: &Open, event: &HookEvent, now: Moment, decided: &mut Vec<Decided>) {
        let (who, at) = self.who_answered(open, false);
        let at = at.unwrap_or(now);
        match open.reason {
            WaitReason::Question => {
                decided.extend(event.answers.iter().map(|(question, answer)| {
                    let own = open.by_question.iter().find(|(asked, _)| asked == question);
                    let who = own.map(|(_, by)| by).or(who);
                    let mut event = entry("answer", answer, who, at);
                    event.detail = Some(question.clone());
                    event.into()
                }));
            }
            WaitReason::Plan => {
                decided.push(entry("plan_approved", &open.about, who, at).into());
            }
            _ => decided.push(entry("allowed", &open.about, who, at).into()),
        }
    }

    fn not_agreed(&self, open: &Open, now: Moment) -> ClaudeSessionEvent {
        let (who, at) = self.who_answered(open, true);
        entry(open.refused(), &open.about, who, at.unwrap_or(now))
    }

    fn who_answered<'a>(
        &'a self,
        open: &'a Open,
        may_stop: bool,
    ) -> (Option<&'a Viewer>, Option<Moment>) {
        if let Some(by) = &open.by {
            return (Some(by), None);
        }
        let decides = |pressed: &Pressed| match pressed.what {
            Press::Pick => true,
            Press::Stop => may_stop,
            // It agrees to a plan, and to edits from then on.
            Press::NextMode => open.reason == WaitReason::Plan && !may_stop,
        };
        self.only_one(|pressed| decides(pressed) && pressed.at.at >= open.since.at)
    }

    fn who(&self, what: Press, since: std::time::Instant) -> (Option<&Viewer>, Option<Moment>) {
        self.only_one(|pressed| pressed.what == what && pressed.at.at >= since)
    }

    /// The one person among these keys, and when the last of them came.
    fn only_one(&self, of: impl Fn(&Pressed) -> bool) -> (Option<&Viewer>, Option<Moment>) {
        let mut keys = self.presses.iter().rev().filter(|pressed| of(pressed));
        let Some(last) = keys.next() else {
            return (None, None);
        };
        let who = |viewer: &Viewer| (viewer.is_local(), viewer.name.clone(), viewer.role.clone());
        let same = keys.all(|pressed| who(&pressed.viewer) == who(&last.viewer));
        (same.then_some(&last.viewer), Some(last.at))
    }

    /// Every note of Claude carries its mode. Only a change that somebody
    /// made by hand is a decision of its own, not one that came with a plan.
    fn mode_is(&mut self, mode: &str, by_plan: bool) -> Option<Decided> {
        if self.mode.as_deref() == Some(mode) {
            return None;
        }
        let is_known = self.mode.replace(mode.to_string()).is_some();
        let (who, at) = self.only_one(|pressed| pressed.what == Press::NextMode);
        let changed = at.filter(|_| is_known && !by_plan);
        let changed = changed.map(|at| entry("mode", mode, who, at).into());
        self.presses.retain(|p| p.what != Press::NextMode);
        changed
    }

    /// The mode was changed from the chat.
    pub(super) fn mode_set(&mut self, mode: &str) {
        self.mode = Some(mode.to_string());
        self.presses.retain(|p| p.what != Press::NextMode);
    }
}

fn before(now: Moment, window: Duration) -> std::time::Instant {
    now.at.checked_sub(window).unwrap_or(now.at)
}

impl From<ClaudeSessionEvent> for Decided {
    fn from(event: ClaudeSessionEvent) -> Self {
        Self {
            event,
            comment_in_transcript: false,
        }
    }
}

#[cfg(test)]
#[path = "decisions_tests.rs"]
mod tests;
