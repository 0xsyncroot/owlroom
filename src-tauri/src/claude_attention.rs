//! "Claude needs you" and "Claude is done" for native sessions: notice, sound, tray
//! and the review a session carries out. Runs in Rust, because the webview
//! may be asleep while the window is hidden.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};

use owlroom::agent::{AgentEvent, parse_stream_line};
use owlroom::claude_sessions::{ActivityState, LiveSession, WaitReason};
use owlroom::db::Database;
use owlroom::i18n::{Locale, t, t_args};
use owlroom::model::{AgentStatus, ChatSession};

use crate::commands::factory::notifications as factory_notifications;
use crate::commands::review_workspace::ReviewTurn;
use crate::state::{AppState, AttentionKind};
use crate::tray::{self, NotificationEvent};

/// The name of a session that has none yet.
const UNTITLED: &str = "New chat";

/// How long Claude may stand still in the middle of a turn before the turn
/// counts as broken off. Longer than the gap between the last output and the
/// hook that says how the turn ended.
const BROKEN_OFF_AFTER: Duration = Duration::from_secs(5);

/// Windows shows one notice after the other, for some seconds each. When many
/// sessions end their turns together, the list in the app tells about the rest.
const DONE_AT_ONCE: usize = 3;
const AT_ONCE_WITHIN: Duration = Duration::from_secs(15);

static TOLD_DONE: Mutex<Vec<Instant>> = Mutex::new(Vec::new());

/// Notices what is new in each `changed` call.
pub(crate) struct Attention {
    app: AppHandle,
    seen: Arc<Mutex<Seen>>,
}

impl Attention {
    pub(crate) fn new(app: AppHandle) -> Self {
        Self {
            app,
            seen: Arc::default(),
        }
    }

    /// Returns at once; the rest happens in the background.
    pub(crate) fn changed(&self, session: &LiveSession) {
        let step = {
            let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
            seen.step(session)
        };
        if step.went_quiet {
            self.watch_quiet(session);
        }
        if step != Step::default() {
            let app = self.app.clone();
            tauri::async_runtime::spawn(follow_up(app, session.clone(), step));
        }
    }

    /// A person can stop a turn with Escape. Nothing reports its end then, so
    /// it is over when Claude is still quiet a moment later.
    fn watch_quiet(&self, session: &LiveSession) {
        let (app, seen) = (self.app.clone(), Arc::clone(&self.seen));
        let (id, since) = (session.chat_session_id.clone(), session.state_since_ms);
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(BROKEN_OFF_AFTER).await;
            let broken_off = {
                let mut seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
                seen.broken_off(&id, since)
            };
            if broken_off {
                settle_review(&app, &id, false);
            }
        });
    }
}

/// What to do about one change.
#[derive(Debug, Default, PartialEq)]
struct Step {
    /// The tray shows something else now.
    tray: bool,
    /// Claude needs a person. Once per time it asks.
    announce: Option<WaitReason>,
    /// The turn ended, and whether it went well.
    turn_over: Option<bool>,
    /// Claude stands still in the middle of a turn and asks nothing.
    went_quiet: bool,
}

/// What a session was last seen doing.
type Doing = (ActivityState, Option<(WaitReason, u64)>);

/// The state each session was last seen in.
#[derive(Default)]
struct Seen(HashMap<String, Last>);

struct Last {
    doing: Doing,
    since_ms: u64,
    /// A turn began, and nothing said yet how it ended.
    in_turn: bool,
    shown: Shown,
}

impl Seen {
    fn step(&mut self, session: &LiveSession) -> Step {
        let id = &session.chat_session_id;
        let now = (
            session.state,
            session.waiting.as_ref().map(|w| (w.reason, w.since_ms)),
        );
        let last = self.0.remove(id);
        let was_in_turn = last.as_ref().is_some_and(|last| last.in_turn);
        let shown = Shown::of(session);
        let shown_before = last.as_ref().map_or(Shown::Idle, |last| last.shown);
        let before = last.map(|last| last.doing);
        let in_turn = match now {
            (ActivityState::Exited, _) => false,
            (ActivityState::Running, _) => true,
            _ if session.waiting.as_ref().is_some_and(|w| w.at_start) => false,
            (_, Some((reason, _))) => reason.needs_answer(),
            (_, None) => was_in_turn,
        };
        if session.state != ActivityState::Exited {
            let last = Last {
                doing: now,
                since_ms: session.state_since_ms,
                in_turn,
                shown,
            };
            self.0.insert(id.clone(), last);
        }
        let waited = before.and_then(|(_, waiting)| waiting);
        let announce = now.1.filter(|_| now.1 != waited).map(|(reason, _)| reason);
        let turn_over = match announce {
            Some(WaitReason::Done) => Some(true),
            Some(WaitReason::Failed) => Some(false),
            // It ended in the middle of a turn.
            _ if now.0 == ActivityState::Exited && was_in_turn => Some(false),
            _ => None,
        };
        Step {
            tray: shown_before != shown,
            announce: announce.filter(|_| now.0 != ActivityState::Exited),
            turn_over,
            went_quiet: in_turn && now == (ActivityState::Idle, None) && before != Some(now),
        }
    }

    /// Whether the turn is over because the session has been quiet since
    /// `since_ms`. True once per turn.
    fn broken_off(&mut self, id: &str, since_ms: u64) -> bool {
        self.0.get_mut(id).is_some_and(|last| {
            last.doing == (ActivityState::Idle, None)
                && last.since_ms == since_ms
                && std::mem::take(&mut last.in_turn)
        })
    }
}

/// What the tray says about a session.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shown {
    Idle,
    Running,
    NeedsYou(WaitReason),
}

impl Shown {
    fn of(session: &LiveSession) -> Self {
        let asks = session.waiting.as_ref().map(|w| w.reason);
        match asks.filter(|reason| reason.needs_answer()) {
            _ if session.state == ActivityState::Exited => Self::Idle,
            Some(reason) => Self::NeedsYou(reason),
            None if session.works() => Self::Running,
            None => Self::Idle,
        }
    }
}

async fn follow_up(app: AppHandle, session: LiveSession, step: Step) {
    if step.tray {
        tray::rebuild_tray(&app);
    }
    if let Some(succeeded) = step.turn_over {
        settle_review(&app, &session.chat_session_id, succeeded);
    }
    let Some(reason) = step.announce else {
        return;
    };
    let state = app.state::<AppState>();
    let id = session.chat_session_id.as_str();
    let quiet = state.claude_launches.is_quiet(id);
    if !reason.needs_answer() {
        // Keep the pull request polling quick after a turn, as for a chat.
        let mut activity = state.workspace_activity.write().await;
        activity.insert(session.workspace_id.clone(), std::time::Instant::now());
        drop(activity);
        state.claude_launches.set_quiet(id, false);
    }
    if in_front_of_the_user(&app, &session) {
        return;
    }
    // Its lead says when the work is done.
    let was_opened_by_lead = session.parent_session_id.is_some() && session.claude_name.is_some();
    if was_opened_by_lead && !reason.needs_answer() {
        return;
    }
    if let Some(kind) = attention_kind(reason) {
        let db = Database::open(&state.db_path);
        let suppressed = (db.as_ref())
            .is_ok_and(|db| factory_notifications::should_suppress_tray_attention(db, id));
        if !suppressed {
            let says = (db.as_ref().ok()).map(|db| words(tray::locale_from_db(db), &session));
            let row = db
                .ok()
                .and_then(|db| db.get_chat_session(id).ok().flatten());
            let place = tray::Place {
                workspace_id: &session.workspace_id,
                session_id: Some(id),
                name: shown_name(row.as_ref(), &session),
                says: says.as_deref(),
            };
            tray::notify_attention(&app, place, kind);
        }
        return;
    }
    let is_error = reason == WaitReason::Failed;
    if !factory_notifications::should_suppress_completion_notification(
        &state.db_path,
        id,
        is_error,
        quiet,
    ) {
        let event = if is_error {
            NotificationEvent::Error
        } else {
            NotificationEvent::Finished
        };
        crate::commands::chat::fire_completion_notification(
            &state.db_path,
            &state.cesp_playback,
            event,
            &session.workspace_id,
        )
        .await;
        if has_room(&TOLD_DONE, Instant::now()) {
            tell_done(&app, &session);
        }
    }
}

/// The sound is out already.
fn tell_done(app: &AppHandle, session: &LiveSession) {
    let Ok(db) = Database::open(&app.state::<AppState>().db_path) else {
        return;
    };
    let id = session.chat_session_id.as_str();
    let locale = tray::locale_from_db(&db);
    let row = db.get_chat_session(id).ok().flatten();
    let workspaces = || db.list_workspaces().unwrap_or_default().into_iter();
    let title = shown_name(row.as_ref(), session)
        .map(str::to_string)
        .or_else(|| (workspaces().find(|w| w.id == session.workspace_id)).map(|w| w.name))
        .unwrap_or_else(|| t(locale, "notification_unknown_workspace"));
    let place = tray::Place {
        workspace_id: &session.workspace_id,
        session_id: Some(id),
        ..tray::Place::default()
    };
    tray::send_notification(app, place, &title, &words(locale, session), "None", 0.0);
}

/// Whether one more notice about the end of a turn is bearable now.
fn has_room(told: &Mutex<Vec<Instant>>, now: Instant) -> bool {
    let mut told = told.lock().unwrap_or_else(PoisonError::into_inner);
    told.retain(|&at| now.duration_since(at) < AT_ONCE_WITHIN);
    let room = told.len() < DONE_AT_ONCE;
    if room {
        told.push(now);
    }
    room
}

/// What the notice says under the name of the session.
fn words(locale: Locale, session: &LiveSession) -> String {
    let waiting = session.waiting.as_ref();
    let detail = waiting.and_then(|waiting| waiting.detail.as_deref());
    let agent = ("agent", session.agent.name());
    let about = |key: &str| detail.map(|what| t_args(locale, key, &[agent, ("what", what)]));
    let (words, otherwise) = match waiting.map(|waiting| waiting.reason) {
        Some(WaitReason::Confirm) => (about("notification_allow"), "notification_needs_you"),
        Some(WaitReason::Plan) => (about("notification_plan"), "notification_needs_you"),
        Some(WaitReason::Question) => (detail.map(str::to_string), "notification_needs_you"),
        Some(WaitReason::Failed) => (None, "notification_failed"),
        Some(WaitReason::Done) | None => (session.gist.clone(), "notification_done"),
    };
    words.unwrap_or_else(|| t_args(locale, otherwise, &[agent]))
}

/// What the list calls it: its name, or how it began while it has none.
fn shown_name<'a>(row: Option<&'a ChatSession>, session: &'a LiveSession) -> Option<&'a str> {
    let name = row.map(|row| row.name.as_str());
    let begun = || Some(session.first_prompt.as_ref()?.preview.as_str());
    name.filter(|name| *name != UNTITLED).or_else(begun)
}

/// The session is open in our window, and the window has the focus.
fn in_front_of_the_user(app: &AppHandle, session: &LiveSession) -> bool {
    session.viewers.iter().any(|viewer| viewer.is_local())
        && app
            .get_webview_window("main")
            .is_some_and(|window| window.is_focused().unwrap_or(false))
}

/// `None` for a turn that ended.
fn attention_kind(reason: WaitReason) -> Option<AttentionKind> {
    match reason {
        WaitReason::Confirm | WaitReason::Question => Some(AttentionKind::Ask),
        WaitReason::Plan => Some(AttentionKind::Plan),
        WaitReason::Done | WaitReason::Failed => None,
    }
}

/// End the project review this session carries out, if it has one.
fn settle_review(app: &AppHandle, chat_session_id: &str, succeeded: bool) {
    let Some(mut turn) = ReviewTurn::claim(chat_session_id) else {
        return;
    };
    let subtype = if succeeded { "success" } else { "error" };
    let line = format!(r#"{{"type":"result","subtype":"{subtype}"}}"#);
    if let Ok(result) = parse_stream_line(&line) {
        turn.observe(&AgentEvent::Stream(result));
    }
    turn.finish(app);
}

/// Put a native session's state on its row, in the fields every client reads
/// for the other agents.
pub(crate) fn overlay(row: &mut ChatSession, live: Option<&LiveSession>) {
    let Some(live) = live.filter(|live| live.state != ActivityState::Exited) else {
        return;
    };
    row.agent_status = if live.works() {
        AgentStatus::Running
    } else {
        AgentStatus::Idle
    };
    let kind = live.waiting.as_ref().and_then(|w| attention_kind(w.reason));
    row.needs_attention = kind.is_some();
    row.attention_kind = kind.map(|kind| match kind {
        AttentionKind::Ask => owlroom::model::AttentionKind::Ask,
        AttentionKind::Plan => owlroom::model::AttentionKind::Plan,
    });
}

/// Claude or a helper of it works, or it stands still in the middle of a turn
/// until someone answers it.
pub(crate) fn is_busy(session: &LiveSession) -> bool {
    session.works() || session.state == ActivityState::Idle && needs_you(session).is_some()
}

/// The workspaces Claude works in.
pub(crate) fn busy_workspaces(state: &AppState) -> impl Iterator<Item = String> {
    let sessions = state.claude_sessions.list();
    sessions
        .into_iter()
        .filter(is_busy)
        .map(|session| session.workspace_id)
}

/// What the person has to do for this session, if anything.
pub(crate) fn needs_you(session: &LiveSession) -> Option<AttentionKind> {
    if session.state == ActivityState::Exited {
        return None;
    }
    session
        .waiting
        .as_ref()
        .and_then(|waiting| attention_kind(waiting.reason))
}

#[cfg(test)]
pub(crate) mod tests {
    use owlroom::claude_sessions::{FIRST_PTY_ID, InBackground, Waiting};

    use super::*;

    /// A shared, running session, as the manager reports it.
    pub(crate) fn live(id: &str, state: ActivityState, waiting: Option<WaitReason>) -> LiveSession {
        LiveSession {
            agent: Default::default(),
            last_lines: None,
            chat_session_id: id.into(),
            workspace_id: "w1".into(),
            pty_id: FIRST_PTY_ID,
            state,
            shared: true,
            cols: 80,
            rows: 24,
            viewers: Vec::new(),
            typing: Vec::new(),
            last_send: None,
            waiting: waiting.map(|reason| Waiting {
                key: None,
                reason,
                detail: None,
                since_ms: 7,
                at_start: false,
            }),
            state_since_ms: 1,
            started_at_ms: 1,
            permission_mode: Default::default(),
            last_prompt: None,
            first_prompt: None,
            stopped_by: None,
            tagged: false,
            waiting_for: vec![],
            parent_session_id: None,
            is_lead: false,
            claude_name: None,
            step: None,
            retry: None,
            in_background: None,
            resting: false,
            gist: None,
        }
    }

    use ActivityState::{Exited, Idle, Running};

    fn left(helpers: usize, commands: usize) -> Option<InBackground> {
        Some(InBackground { helpers, commands })
    }

    #[test]
    fn a_notice_says_what_claude_said_or_needs() {
        let says = |reason, detail: Option<&str>, gist: Option<&str>| {
            let mut session = live("s", Idle, Some(reason));
            session.waiting.as_mut().unwrap().detail = detail.map(str::to_string);
            session.gist = gist.map(str::to_string);
            words(Locale::En, &session)
        };
        let gist = Some("All tests pass.");
        assert_eq!(says(WaitReason::Done, None, gist), "All tests pass.");
        assert_eq!(says(WaitReason::Done, None, None), "Claude is done");
        let failed = says(WaitReason::Failed, None, gist);
        assert_eq!(failed, "The turn ended with an error");
        // What it said in an earlier turn is not what it needs now.
        assert_eq!(says(WaitReason::Question, Some("Tea?"), gist), "Tea?");
        let allow = says(WaitReason::Confirm, Some("Bash: npm test"), gist);
        assert_eq!(allow, "Claude needs your OK: Bash: npm test");
        let plan = says(WaitReason::Plan, None, gist);
        assert_eq!(plan, "Claude is waiting for your answer");
        let mut codex = live("s", Idle, Some(WaitReason::Done));
        codex.agent = owlroom::claude_sessions::agents::SessionAgent::Codex;
        assert_eq!(words(Locale::En, &codex), "Codex is done");
    }

    #[test]
    fn many_turns_that_end_together_are_not_all_told() {
        let (told, start) = (Mutex::default(), Instant::now());
        let room = |at| has_room(&told, at);
        assert_eq!((0..5).filter(|_| room(start)).count(), DONE_AT_ONCE);
        assert!(room(start + AT_ONCE_WITHIN));
    }

    #[test]
    fn each_question_is_announced_once() {
        let mut seen = Seen::default();
        let started = seen.step(&live("s", Running, None));
        assert_eq!((started.tray, started.announce), (true, None));

        let asks = live("s", Idle, Some(WaitReason::Confirm));
        let step = seen.step(&asks);
        assert_eq!(step.announce, Some(WaitReason::Confirm));
        assert!(step.tray);
        assert_eq!(step.turn_over, None, "a question does not end the turn");
        // Somebody joins, types or resizes: nothing new.
        assert_eq!(seen.step(&asks), Step::default());

        // The same question later is a new one.
        let mut again = asks.clone();
        again.waiting.as_mut().unwrap().since_ms = 9;
        assert_eq!(seen.step(&again).announce, Some(WaitReason::Confirm));
    }

    #[test]
    fn the_end_of_a_turn_is_told_apart_from_the_end_of_the_process() {
        let mut seen = Seen::default();
        seen.step(&live("s", Running, None));
        let done = seen.step(&live("s", Idle, Some(WaitReason::Done)));
        assert_eq!(done.announce, Some(WaitReason::Done));
        assert_eq!(done.turn_over, Some(true));

        // Closing Claude after the turn is not a failed turn.
        let exited = live("s", Exited, None);
        assert_eq!(seen.step(&exited).turn_over, None);

        seen.step(&live("s", Running, None));
        let died = seen.step(&exited);
        assert_eq!((died.turn_over, died.announce), (Some(false), None));
        assert!(died.tray);
    }

    #[test]
    fn a_turn_that_ends_at_a_question_did_not_end_well() {
        let exited = live("s", Exited, None);
        for asked in [WaitReason::Confirm, WaitReason::Question, WaitReason::Plan] {
            let mut seen = Seen::default();
            seen.step(&live("s", Running, None));
            seen.step(&live("s", Idle, Some(asked)));
            assert_eq!(seen.step(&exited).turn_over, Some(false), "{asked:?}");
        }
    }

    #[test]
    fn a_question_before_the_first_turn_is_no_turn() {
        let mut asks = live("s", Idle, Some(WaitReason::Question));
        asks.waiting.as_mut().unwrap().at_start = true;
        let mut seen = Seen::default();
        seen.step(&live("s", Idle, None));
        let step = seen.step(&asks);
        assert_eq!(
            (step.tray, step.announce),
            (true, Some(WaitReason::Question))
        );
        assert!(!seen.step(&live("s", Idle, None)).went_quiet, "answered");
        seen.step(&asks);
        let left = seen.step(&live("s", Exited, None));
        assert_eq!(left.turn_over, None, "\"No, exit\" is no failure");
    }

    #[test]
    fn a_turn_stopped_with_escape_ends_without_a_report() {
        let mut seen = Seen::default();
        // Claude has just opened: no turn yet.
        assert!(!seen.step(&live("s", Idle, None)).went_quiet);
        assert!(!seen.broken_off("s", 1));

        seen.step(&live("s", Running, None));
        let mut quiet = live("s", Idle, None);
        quiet.state_since_ms = 5;
        assert!(seen.step(&quiet).went_quiet);
        // Somebody joins: still the same silence.
        assert!(!seen.step(&quiet).went_quiet);
        assert!(!seen.broken_off("s", 4), "a silence that ended before");
        assert!(seen.broken_off("s", 5));
        assert!(!seen.broken_off("s", 5), "once");
        assert_eq!(seen.step(&live("s", Exited, None)).turn_over, None);

        // It only paused, or the hook came a little later.
        seen.step(&live("s", Running, None));
        seen.step(&quiet);
        let done = seen.step(&live("s", Idle, Some(WaitReason::Done)));
        assert_eq!(done.turn_over, Some(true));
        assert!(!seen.broken_off("s", 5));
    }

    fn row() -> ChatSession {
        let db = Database::open_in_memory().unwrap();
        db.insert_repository(&crate::ipc::tests::make_repo("r1"))
            .unwrap();
        db.insert_workspace(&crate::ipc::tests::make_workspace("w1", "r1"))
            .unwrap();
        db.create_chat_session("w1").unwrap()
    }

    #[test]
    fn a_notice_names_the_session_as_the_list_does() {
        let (mut row, mut session) = (row(), live("s", Idle, None));
        assert_eq!(row.name, UNTITLED);
        assert_eq!(shown_name(Some(&row), &session), None);
        session.first_prompt = Some(owlroom::claude_sessions::LastPrompt {
            id: 1,
            at_ms: 1,
            name: "Mai".into(),
            role: String::new(),
            color: None,
            preview: "Fix the invoice".into(),
        });
        assert_eq!(shown_name(Some(&row), &session), Some("Fix the invoice"));
        assert_eq!(shown_name(None, &session), Some("Fix the invoice"));
        row.name = "Invoices".into();
        assert_eq!(shown_name(Some(&row), &session), Some("Invoices"));
    }

    #[test]
    fn a_row_shows_what_the_session_waits_for() {
        let mut row = row();
        overlay(&mut row, Some(&live("s", Idle, Some(WaitReason::Plan))));
        assert!(row.needs_attention);
        assert_eq!(
            row.attention_kind,
            Some(owlroom::model::AttentionKind::Plan)
        );

        overlay(&mut row, Some(&live("s", Running, None)));
        assert_eq!(row.agent_status, AgentStatus::Running);
        assert!(!row.needs_attention);

        // A finished turn needs nobody.
        overlay(&mut row, Some(&live("s", Idle, Some(WaitReason::Done))));
        assert!(!row.needs_attention && !is_busy(&live("s", Idle, Some(WaitReason::Done))));
        assert!(is_busy(&live("s", Idle, Some(WaitReason::Question))));

        // One that goes on with its helpers is not through.
        let mut helped = live("s", Idle, Some(WaitReason::Done));
        helped.in_background = left(1, 2);
        overlay(&mut row, Some(&helped));
        assert_eq!(row.agent_status, AgentStatus::Running);
        assert!(is_busy(&helped));
        helped.in_background = left(0, 2);
        assert!(!is_busy(&helped), "a server that only waits");
    }

    #[test]
    fn the_tray_counts_a_session_until_its_helpers_are_through() {
        let mut seen = Seen::default();
        seen.step(&live("s", Running, None));
        let mut helped = live("s", Idle, Some(WaitReason::Done));
        helped.in_background = left(1, 0);
        assert!(!seen.step(&helped).tray);
        helped.in_background = None;
        assert!(seen.step(&helped).tray);
    }
}
