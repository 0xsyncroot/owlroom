use super::*;
use crate::claude_sessions::{InBackground, KeyTrouble, LOCAL_VIEWER, StillRuns, out_channel};
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::mpsc::Receiver;

const ID: &str = "s1";
const PTY: u64 = 7;

fn start(hub: &Hub, now: Moment) {
    start_with(hub, true, now);
}

fn start_with(hub: &Hub, on_saved_key: bool, now: Moment) {
    hub.insert(ID, started(on_saved_key), now);
}

fn started(on_saved_key: bool) -> Started {
    Started {
        workspace_id: "w1".into(),
        pty_id: PTY,
        size: (120, 40),
        asked: None,
        expects_hooks: true,
        signs_in: false,
        on_saved_key,
        permission_mode: PermissionMode::Bypass,
        last_prompt: None,
        first_prompt: None,
        agent: SessionAgent::Claude,
    }
}

fn hub(default_shared: bool) -> (Hub, Moment) {
    let now = Moment::now();
    let hub = Hub::new(default_shared);
    start(&hub, now);
    (hub, now)
}

fn later(now: Moment, ms: u64) -> Moment {
    Moment {
        at: now.at + Duration::from_millis(ms),
        ms: now.ms + ms,
    }
}

fn join(hub: &Hub, viewer: &str, size: (u16, u16)) -> Result<Receiver<PtyOut>, JoinError> {
    join_as(hub, viewer, Some(size))
}

fn join_as(
    hub: &Hub,
    viewer: &str,
    size: Option<(u16, u16)>,
) -> Result<Receiver<PtyOut>, JoinError> {
    let (out, seen) = out_channel();
    let viewer = Viewer::new(viewer, viewer, "Dev");
    let joining = Joining { viewer, size, out };
    let joined = hub.join(ID, joining, Moment::now());
    joined.map(|_| seen).map_err(|(why, _)| why)
}

fn state(hub: &Hub) -> ActivityState {
    hub.get(ID).unwrap().state
}

/// Replay messages as a terminal would and check that offsets fit.
struct Screen {
    bytes: Vec<u8>,
    offset: u64,
    resets: usize,
}

impl Screen {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            offset: 0,
            resets: 0,
        }
    }

    fn show(&mut self, out: PtyOut) {
        match out {
            PtyOut::Snapshot {
                offset,
                bytes,
                reset,
                ..
            } => {
                self.resets += usize::from(reset);
                self.bytes = bytes.to_vec();
                self.offset = offset;
            }
            PtyOut::Data { offset, bytes, .. } => {
                let start = offset - bytes.len() as u64;
                assert_eq!(start, self.offset, "gap or overlap");
                self.bytes.extend_from_slice(&bytes);
                self.offset = offset;
            }
            PtyOut::Exit { .. } | PtyOut::Chat(_) => {}
        }
    }
}

#[test]
fn another_machine_gets_in_only_while_the_session_is_shared() {
    let (hub, now) = hub(false);
    join(&hub, LOCAL_VIEWER, (80, 24)).unwrap();
    assert_eq!(join(&hub, "c1", (80, 24)).err(), Some(JoinError::NotShared));
    hub.set_shared(ID, true, now);
    let mut remote = join(&hub, "c1", (80, 24)).unwrap();
    assert_eq!(hub.get(ID).unwrap().viewers.len(), 2);

    let session = hub.set_shared(ID, false, now).unwrap();
    assert!(!session.shared);
    let left: Vec<_> = session.viewers.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(left, [LOCAL_VIEWER]);
    assert!(hub.input(ID, "c1", b"x", now).is_err());
    assert!(hub.resize(ID, "c1", 10, 10, now).is_err());
    hub.output(ID, PTY, b"secret", now);
    assert!(matches!(remote.try_recv(), Ok(PtyOut::Snapshot { .. })));
    assert!(remote.try_recv().is_err());
}

/// Who only has the chat open takes part in everything but the terminal.
#[test]
fn a_member_without_a_terminal_gets_no_output_and_has_no_size() {
    let (hub, now) = hub(true);
    let mut out = join_as(&hub, "chat", None).unwrap();
    let mut shows = join(&hub, "terminal", (90, 30)).unwrap();
    hub.output(ID, PTY, b"hello", now);
    assert!(out.try_recv().is_err());
    assert!(hub.input(ID, "chat", b"x", now).unwrap());
    assert!(!hub.resize(ID, "chat", 20, 10, now).unwrap());
    let session = hub.get(ID).unwrap();
    assert_eq!((session.cols, session.rows), (90, 30));
    assert_eq!(session.viewers.len(), 2);
    assert_eq!(session.typing, ["chat"]);
    // Nobody shows it any more: the size stays.
    hub.leave(ID, "terminal", now);
    assert!(!hub.resize(ID, "chat", 20, 10, now).unwrap());
    let session = hub.get(ID).unwrap();
    assert_eq!((session.cols, session.rows), (90, 30));
    assert!(matches!(shows.try_recv(), Ok(PtyOut::Snapshot { .. })));

    // Showing it begins with all there is, and goes on with what follows.
    let mut out = join(&hub, "chat", (100, 40)).unwrap();
    let session = hub.get(ID).unwrap();
    assert_eq!((session.cols, session.rows), (100, 40));
    assert_eq!((session.viewers.len(), session.typing.len()), (1, 1));
    hub.output(ID, PTY, b" there", now);
    let mut screen = Screen::new();
    while let Ok(message) = out.try_recv() {
        screen.show(message);
    }
    assert_eq!(screen.bytes, b"hello there");

    let mut out = join_as(&hub, "chat", None).unwrap();
    hub.output(ID, PTY, b"!", now);
    assert!(out.try_recv().is_err());
    // The end is news for everybody.
    assert!(
        hub.end(ID, PTY, Some(0), now)
            .unwrap()
            .undelivered
            .is_empty()
    );
    assert!(matches!(out.try_recv(), Ok(PtyOut::Exit { .. })));
}

#[test]
fn a_terminal_that_nobody_shows_may_wait() {
    let (hub, _) = hub(true);
    let long_ago = Duration::from_secs(9);
    let pace = || hub.pace(ID, long_ago);
    assert_eq!(pace(), UNSEEN_INTERVAL);
    let _chat = join_as(&hub, "chat", None).unwrap();
    assert_eq!(pace(), UNSEEN_INTERVAL);
    let _terminal = join(&hub, "terminal", (90, 30)).unwrap();
    assert_eq!(pace(), STREAM_INTERVAL);
    assert_eq!(hub.pace(ID, Duration::ZERO), FLUSH_INTERVAL);
}

#[test]
fn sharing_can_be_chosen_before_the_session_runs() {
    let hub = Hub::new(false);
    assert!(hub.set_shared(ID, true, Moment::now()).is_none());
    assert!(hub.is_shared(ID));
    assert_eq!(
        join(&hub, "c1", (80, 24)).err(),
        Some(JoinError::NotRunning)
    );
    assert!(Hub::new(true).is_shared("any"));
}

/// Viewers join while output pours in: each sees every byte exactly once.
#[test]
fn joining_during_output_has_no_gap_and_no_overlap() {
    let (hub, _) = hub(true);
    let done = AtomicBool::new(false);
    let total = 40_000usize;
    std::thread::scope(|threads| {
        threads.spawn(|| {
            for i in 0..total {
                hub.output(ID, PTY, format!("{i:07}\n").as_bytes(), Moment::now());
                if i % 64 == 0 {
                    std::thread::yield_now();
                }
            }
            done.store(true, Ordering::Release);
        });
        for viewer in 0..6 {
            let (hub, done) = (&hub, &done);
            threads.spawn(move || {
                std::thread::sleep(Duration::from_millis(viewer * 3));
                let mut out = join(hub, &format!("c{viewer}"), (80, 24)).unwrap();
                let mut screen = Screen::new();
                loop {
                    let finished = done.load(Ordering::Acquire);
                    while let Ok(message) = out.try_recv() {
                        screen.show(message);
                    }
                    if finished {
                        break;
                    }
                }
                while !hub.tick(Moment::now()).is_empty() {}
                while let Ok(message) = out.try_recv() {
                    screen.show(message);
                }
                assert_eq!(screen.offset, total as u64 * 8);
                let text = String::from_utf8(screen.bytes).unwrap();
                let numbers: Vec<usize> = text.lines().map(|l| l.parse().unwrap()).collect();
                assert!(numbers.windows(2).all(|w| w[1] == w[0] + 1));
                assert_eq!(numbers.last(), Some(&(total - 1)));
            });
        }
    });
}

#[test]
fn a_slow_viewer_gets_a_fresh_screen_and_does_not_hold_up_others() {
    let (hub, now) = hub(true);
    let mut slow = join(&hub, "slow", (80, 24)).unwrap();
    let mut fast = join(&hub, "fast", (80, 24)).unwrap();
    let mut screen = Screen::new();
    for i in 0..1000 {
        hub.output(ID, PTY, format!("{i}\n").as_bytes(), now);
        while let Ok(message) = fast.try_recv() {
            screen.show(message);
        }
    }
    assert_eq!(screen.resets, 0);
    assert!(screen.bytes.ends_with(b"\n999\n"));

    let mut screen = Screen::new();
    while let Ok(message) = slow.try_recv() {
        screen.show(message);
    }
    assert!(!screen.bytes.ends_with(b"\n999\n"));
    assert!(hub.next_tick().is_some());
    hub.tick(now);
    hub.output(ID, PTY, b"live\n", now);
    while let Ok(message) = slow.try_recv() {
        screen.show(message);
    }
    assert_eq!(screen.resets, 1);
    assert!(screen.bytes.starts_with(b"0\n1\n"));
    assert!(screen.bytes.ends_with(b"\n999\nlive\n"));
}

#[test]
fn the_smallest_window_decides_the_size() {
    let (hub, now) = hub(true);
    let size = |hub: &Hub| hub.get(ID).map(|s| (s.cols, s.rows)).unwrap();
    let _a = join(&hub, LOCAL_VIEWER, (200, 50)).unwrap();
    assert_eq!(size(&hub), (200, 50));
    let _b = join(&hub, "c1", (100, 60)).unwrap();
    assert_eq!(size(&hub), (100, 50));
    assert_eq!(hub.resize(ID, "c1", 90, 60, now), Ok(true));
    assert_eq!(hub.resize(ID, "c1", 90, 55, now), Ok(false));
    assert!(hub.leave(ID, "c1", now));
    assert_eq!(size(&hub), (200, 50));
    assert_eq!(hub.viewer_left(LOCAL_VIEWER, now), [ID]);
    assert_eq!(size(&hub), (200, 50));
    // The same window opening again replaces its place.
    let _c = join(&hub, "c2", (70, 20)).unwrap();
    let _d = join(&hub, "c2", (75, 21)).unwrap();
    assert_eq!(size(&hub), (75, 21));
    assert_eq!(hub.get(ID).unwrap().viewers.len(), 1);
}

#[test]
fn typing_shows_for_three_seconds_and_ends_with_enter() {
    let (hub, now) = hub(true);
    let _a = join(&hub, LOCAL_VIEWER, (80, 24)).unwrap();
    let _b = join(&hub, "c1", (80, 24)).unwrap();
    let typing = |hub: &Hub| hub.get(ID).unwrap().typing;
    assert_eq!(hub.input(ID, "c1", b"\x1b[A", now), Ok(false));
    assert_eq!(hub.input(ID, "c1", b"h", now), Ok(true));
    assert_eq!(hub.input(ID, "c1", b"i", now), Ok(false));
    assert_eq!(typing(&hub), ["c1"]);
    hub.tick(later(now, 2900));
    assert_eq!(typing(&hub), ["c1"]);
    assert_eq!(hub.tick(later(now, 3000)), [ID]);
    assert!(typing(&hub).is_empty());

    hub.input(ID, "c1", b"x", now).unwrap();
    assert_eq!(hub.input(ID, "c1", b"\r", later(now, 10)), Ok(true));
    assert!(typing(&hub).is_empty());
    let last = hub.get(ID).unwrap().last_send.unwrap();
    assert_eq!((last.viewer.id.as_str(), last.at_ms), ("c1", now.ms + 10));
}

#[test]
fn the_title_says_whether_claude_works() {
    let (hub, now) = hub(true);
    let title = |text: &str| {
        let bytes = format!("\x1b]0;{text}\x07");
        hub.output(ID, PTY, bytes.as_bytes(), now)
    };
    assert!(!title("✳ Claude Code"));
    assert!(title("◐ Reading"));
    assert_eq!(state(&hub), ActivityState::Running);
    assert!(!title("◑ Reading"));
    // A redraw is not work once the title speaks.
    assert!(title("✳ Reading"));
    assert!(!hub.output(ID, PTY, b"redraw", later(now, 5000)));
    assert_eq!(state(&hub), ActivityState::Idle);
}

#[test]
fn without_titles_recent_output_means_work_but_an_echo_does_not() {
    let (hub, now) = hub(true);
    let _a = join(&hub, LOCAL_VIEWER, (120, 40)).unwrap();
    // Nobody asked anything yet: this is the welcome screen.
    assert!(!hub.output(ID, PTY, b"welcome", now));
    hub.input(ID, LOCAL_VIEWER, b"hi\r", now).unwrap();
    assert!(!hub.output(ID, PTY, b"hi", later(now, 100)));
    assert!(hub.output(ID, PTY, b"answer", later(now, 400)));
    assert_eq!(state(&hub), ActivityState::Running);
    assert!(hub.tick(later(now, 1800)).is_empty());
    assert_eq!(hub.tick(later(now, 1900)), [ID]);
    assert_eq!(state(&hub), ActivityState::Idle);
    let session = hub.get(ID).unwrap();
    assert_eq!(session.state_since_ms, now.ms + 1900);
    assert_eq!(session.started_at_ms, now.ms);
}

fn note(event: &str, reason: Option<WaitReason>, detail: &str) -> HookEvent {
    HookEvent {
        event: event.into(),
        reason,
        detail: Some(detail.to_string()).filter(|d| !d.is_empty()),
        ..HookEvent::default()
    }
}

#[test]
fn what_still_runs_after_a_turn_is_told_until_it_is_over() {
    let (hub, now) = hub(true);
    let live = || hub.get(ID).unwrap();
    let send = |event: &HookEvent, at: u64| hub.hook(ID, PTY, event, later(now, at));
    let left = |helpers, commands| Some(InBackground { helpers, commands });
    let stop = |still: &[(&str, bool)]| HookEvent {
        still_runs: still
            .iter()
            .map(|(id, helps)| StillRuns {
                id: id.to_string(),
                helps: *helps,
            })
            .collect(),
        ..note("Stop", None, "")
    };
    let prompt = note("UserPromptSubmit", None, "");
    send(&prompt, 1);
    assert!(send(&stop(&[("a", true), ("b", false), ("c", false)]), 2));
    assert_eq!(live().in_background, left(1, 2));
    assert_eq!(live().waiting.unwrap().reason, WaitReason::Done);
    assert!(live().works());
    // The helper is through: Claude goes on by itself, and tells anew.
    send(&prompt, 3);
    send(&stop(&[("b", false), ("c", false)]), 4);
    assert!(!live().works());
    // A person stopped one, and no turn follows.
    assert!(hub.no_longer_runs(ID, &["b", "x"]));
    assert!(!hub.no_longer_runs(ID, &["b"]));
    assert_eq!(live().in_background, left(0, 1));
    // Two notes with nothing in between.
    assert!(send(&stop(&[]), 5));
    assert!(!send(&stop(&[]), 6));
    assert_eq!(live().in_background, None);
    send(&stop(&[("d", false)]), 7);
    assert!(send(&note("SessionEnd", None, ""), 8));
    assert_eq!(live().in_background, None);
}

#[test]
fn hooks_say_what_claude_waits_for() {
    let (hub, now) = hub(true);
    let send = |event: &HookEvent, at: u64| hub.hook(ID, PTY, event, later(now, at));
    let title = |text: &str| {
        hub.output(ID, PTY, format!("\x1b]0;{text}\x07").as_bytes(), now);
    };
    let waiting = || {
        let waiting = hub.get(ID).unwrap().waiting;
        waiting.map(|w| (w.reason, w.detail.unwrap_or_default()))
    };
    let ask = note(
        "PermissionRequest",
        Some(WaitReason::Confirm),
        "Bash: npm test",
    );
    let asked = Some((WaitReason::Confirm, "Bash: npm test".to_string()));

    // The note may overtake the title; a late working title changes nothing.
    title("◐ a");
    assert!(send(&ask, 5));
    assert_eq!(state(&hub), ActivityState::Idle);
    assert_eq!(hub.get(ID).unwrap().state_since_ms, now.ms + 5);
    title("◑ a");
    assert_eq!(waiting(), asked);
    title("✳ a");
    // A prompt queued by someone, another tool, a subagent: still open.
    assert!(!send(&note("UserPromptSubmit", None, ""), 6));
    let other = note("PostToolUse", Some(WaitReason::Confirm), "Read: /x");
    assert!(!send(&other, 7));
    let mut subagent = note("Stop", None, "");
    subagent.subagent = true;
    assert!(!send(&subagent, 8));
    assert_eq!(waiting(), asked);
    // Approved: Claude goes back to work.
    title("◐ a");
    assert_eq!(waiting(), None);
    assert_eq!(state(&hub), ActivityState::Running);

    send(&ask, 9);
    let ran = note("PostToolUse", Some(WaitReason::Confirm), "Bash: npm test");
    assert!(send(&ran, 10));
    assert_eq!(waiting(), None);
    // An approved plan comes back without its title.
    send(
        &note("PermissionRequest", Some(WaitReason::Plan), "Tax"),
        11,
    );
    let mut approved = note("PostToolUse", Some(WaitReason::Plan), "");
    approved.detail = None;
    assert!(send(&approved, 11));
    assert_eq!(waiting(), None);
    send(&ask, 11);
    assert!(send(&note("Interrupt", None, ""), 12));
    assert_eq!(waiting(), None);

    let mut done = note("Stop", None, "");
    done.gist = Some("All tests pass.".into());
    send(&done, 13);
    assert_eq!(waiting().unwrap().0, WaitReason::Done);
    assert_eq!(hub.get(ID).unwrap().gist, done.gist);
    assert!(send(&note("UserPromptSubmit", None, ""), 14));
    assert_eq!(waiting(), None);
    send(&note("StopFailure", None, ""), 15);
    assert_eq!(waiting().unwrap().0, WaitReason::Failed);
    // Notes of an earlier process do not count.
    assert!(!hub.hook(ID, PTY + 1, &ask, now));
}

/// The key of a project or an account is not ours to talk about.
#[test]
fn trouble_with_the_saved_key_is_told_only_where_it_is_used() {
    let now = Moment::now();
    for on_saved_key in [true, false] {
        let hub = Hub::new(false);
        assert!(!hub.runs_without_key(ID));
        start_with(&hub, on_saved_key, now);
        assert_eq!(hub.runs_without_key(ID), !on_saved_key);
        let send = |event: &str, key: Option<KeyTrouble>, at: u64| {
            let mut event = note(event, None, "");
            event.key = key;
            hub.hook(ID, PTY, &event, later(now, at))
        };
        let trouble = || hub.get(ID).unwrap().waiting.and_then(|w| w.key);
        send("UserPromptSubmit", None, 1);
        assert!(send("StopFailure", Some(KeyTrouble::Refused), 2));
        let expected = on_saved_key.then_some(KeyTrouble::Refused);
        assert_eq!(trouble(), expected);
        let waiting = serde_json::to_value(hub.get(ID).unwrap().waiting).unwrap();
        assert_eq!(waiting.get("key").is_some(), on_saved_key);
        assert!(waiting["detail"].is_null());
        // The next failure can have another reason, or none of the key.
        assert_eq!(send("StopFailure", Some(KeyTrouble::Gone), 3), on_saved_key);
        assert_eq!(send("StopFailure", None, 4), on_saved_key);
        assert_eq!(trouble(), None);
        send("StopFailure", Some(KeyTrouble::Gone), 5);
        send("UserPromptSubmit", None, 6);
        assert_eq!(hub.get(ID).unwrap().waiting, None);
    }
}

#[test]
fn the_end_reaches_everyone() {
    let (hub, now) = hub(true);
    let mut fast = join(&hub, "fast", (80, 24)).unwrap();
    let _slow = join(&hub, "slow", (80, 24)).unwrap();
    for _ in 0..300 {
        hub.output(ID, PTY, b"x", now);
        while fast.try_recv().is_ok() {}
    }
    assert!(hub.end(ID, PTY + 1, None, now).is_none());
    let ended = hub.end(ID, PTY, Some(3), later(now, 9)).unwrap();
    assert_eq!(ended.session.state, ActivityState::Exited);
    assert_eq!(ended.session.state_since_ms, now.ms + 9);
    assert!(matches!(
        fast.try_recv(),
        Ok(PtyOut::Exit { code: Some(3), .. })
    ));
    let [(_, missed)] = ended.undelivered.as_slice() else {
        panic!("one viewer was behind");
    };
    assert!(matches!(
        missed.as_slice(),
        [PtyOut::Snapshot { reset: true, .. }, PtyOut::Exit { .. }]
    ));
    assert!(hub.get(ID).is_none());
    assert!(!hub.output(ID, PTY, b"late", now));
    assert_eq!(
        join(&hub, "fast", (80, 24)).err(),
        Some(JoinError::NotRunning)
    );
}

#[test]
fn a_requested_end_is_no_failure_and_names_who_asked() {
    let mai = Viewer::new("c1", "Mai", "BA");
    for by in [Some(mai), None] {
        let (hub, now) = hub(true);
        let mut seen = join(&hub, LOCAL_VIEWER, (80, 24)).unwrap();
        while seen.try_recv().is_ok() {}
        hub.stopping(ID, PTY + 1, None);
        hub.stopping(ID, PTY, by.clone());
        hub.stopping(ID, PTY, Some(Viewer::new("c2", "late", "")));
        assert_eq!(hub.get(ID).unwrap().stopped_by, None);
        let ended = hub.end(ID, PTY, Some(1), now).unwrap();
        assert_eq!(ended.session.stopped_by, by);
        let Ok(PtyOut::Exit {
            code, stopped_by, ..
        }) = seen.try_recv()
        else {
            panic!("no exit");
        };
        assert_eq!((code, stopped_by), (Some(STOPPED), by));
    }
}

/// Codex may ask whether to trust the folder, in a box that we don't know.
#[test]
fn only_claude_gets_a_message_without_a_box() {
    for (agent, takes) in [(SessionAgent::Claude, true), (SessionAgent::Codex, false)] {
        let (hub, now) = hub(true);
        hub.end(ID, PTY, Some(0), now);
        let started = Started {
            agent,
            ..started(true)
        };
        hub.insert(ID, started, now);
        hub.output(ID, PTY, b"\x1b[?2004h> Trust this folder?", now);
        hub.hook(ID, PTY, &note("SessionStart", None, ""), now);
        assert_eq!(hub.takes_prompt(ID, later(now, 60_000)), takes);
    }
}

#[test]
fn an_agent_that_does_not_open_says_why() {
    let end = |agent, output: &[u8], asked: bool| {
        let (hub, now) = hub(true);
        hub.end(ID, PTY, Some(0), now);
        let started = Started {
            agent,
            ..started(true)
        };
        hub.insert(ID, started, now);
        hub.output(ID, PTY, output, now);
        if asked {
            hub.stopping(ID, PTY, None);
        }
        hub.end(ID, PTY, Some(1), now).unwrap().session.last_lines
    };
    let error = b"Error loading config.toml\r\n\r\nunknown variant `x`\r\n";
    let why = "Error loading config.toml\nunknown variant `x`";
    assert_eq!(end(SessionAgent::Codex, error, false).as_deref(), Some(why));
    assert_eq!(end(SessionAgent::Codex, error, true), None);
    assert_eq!(end(SessionAgent::Claude, error, false), None);
    assert_eq!(end(SessionAgent::Codex, b"", false), None);
}

#[test]
fn without_hooks_the_screen_has_to_do() {
    let (hub, now) = hub(true);
    assert!(!hub.takes_prompt(ID, later(now, 60_000)), "still starting");
    hub.output(ID, PTY, b"\x1b[?2004h", now);
    assert!(!hub.takes_prompt(ID, later(now, 9_000)));
    assert!(hub.takes_prompt(ID, later(now, 10_000)));
    hub.hook(ID, PTY, &note("SessionStart", None, ""), now);
    assert!(hub.takes_prompt(ID, now));
}

const LINE: &str = "────────────────────";

fn draw_list(hub: &Hub, title: &str, now: Moment) {
    let rows = format!(
        "\x1b[H\x1b[J{LINE}\r\n {title}\r\n\r\n ❯ No, exit\r\n   Yes\r\n\r\n Enter to confirm"
    );
    hub.output(ID, PTY, rows.as_bytes(), now);
}

/// Claude may take the answer of a hook and still show its own list.
#[test]
fn a_question_that_stays_after_an_answer_needs_a_person() {
    let (hub, now) = hub(true);
    let input_box = format!("\x1b[H\x1b[J{LINE}\r\n❯ \r\n{LINE}");
    let list = "\x1b[H\x1b[JHere is the plan\r\n\r\n Would you like to proceed?\r\n\r\n \
                ❯ 1. Yes\r\n   2. No, keep planning\r\n";
    hub.output(ID, PTY, input_box.as_bytes(), now);
    let now = later(now, 200);
    hub.tick(now);

    hub.output(ID, PTY, list.as_bytes(), now);
    hub.answered(ID, now);
    let now = later(now, 1000);
    hub.tick(now);
    assert_eq!(hub.get(ID).unwrap().waiting, None, "it gets a moment");
    assert!(hub.next_tick().is_some());
    let now = later(now, 1000);
    assert!(hub.tick(now).contains(&ID.to_string()));
    let waiting = hub.get(ID).unwrap().waiting.unwrap();
    assert_eq!(waiting.reason, WaitReason::Question);
    assert_eq!(
        waiting.detail.as_deref(),
        Some("Would you like to proceed?")
    );

    // The usual case: it goes on, and its box is there.
    let (hub, now) = self::hub(true);
    hub.output(ID, PTY, input_box.as_bytes(), now);
    hub.answered(ID, now);
    hub.tick(later(now, 2000));
    assert_eq!(hub.get(ID).unwrap().waiting, None);
}

/// Its own first steps have no line above and don't say what Enter does.
#[test]
fn a_list_at_the_start_needs_a_person() {
    let (hub, now) = hub(true);
    hub.output(ID, PTY, b"\x1b[H\x1b[JWelcome to Claude Code", now);
    let now = later(now, 200);
    hub.tick(now);
    assert_eq!(hub.get(ID).unwrap().waiting, None);
    let login = "\x1b[H\x1b[JWelcome to Claude Code\r\n\r\n Select login method:\r\n\r\n \
                 ❯ 1. Claude account with subscription\r\n   2. Anthropic Console account\r\n";
    hub.output(ID, PTY, login.as_bytes(), now);
    let now = later(now, 200);
    assert_eq!(hub.tick(now), [ID]);
    let waiting = hub.get(ID).unwrap().waiting.unwrap();
    assert!(waiting.at_start);
    assert_eq!(waiting.detail.as_deref(), Some("Select login method:"));
}

#[test]
fn a_question_at_the_start_needs_a_person() {
    let (hub, now) = hub(true);
    let asks = || {
        let waiting = hub.get(ID).unwrap().waiting?;
        assert_eq!(waiting.reason, WaitReason::Question);
        waiting.detail
    };
    draw_list(&hub, "Trust this folder?", now);
    // Maybe there is more to come.
    assert_eq!(hub.tick(now), Vec::<String>::new());
    assert!(hub.next_tick().is_some());
    let now = later(now, 200);
    assert_eq!(hub.tick(now), [ID]);
    assert_eq!(asks().as_deref(), Some("Trust this folder?"));
    assert_eq!(state(&hub), ActivityState::Idle);
    // Prompts still wait for Claude, they are not refused.
    assert_eq!(hub.waiting(ID), Some((false, None)));
    // Once is enough while it stands there, and after a while nothing runs.
    assert_eq!(hub.tick(later(now, 200)), Vec::<String>::new());
    let now = later(now, 5000);
    assert_eq!(hub.tick(now), Vec::<String>::new());
    assert!(hub.next_tick().is_none());

    draw_list(&hub, "Allow bypassed permissions?", now);
    let now = later(now, 200);
    assert_eq!(hub.tick(now), [ID]);
    assert_eq!(asks().as_deref(), Some("Allow bypassed permissions?"));
    hub.output(ID, PTY, b"\x1b[H\x1b[JWelcome", now);
    let now = later(now, 200);
    assert_eq!(hub.tick(now), [ID]);
    assert_eq!(asks(), None);

    // From the first input box on, a person opened such a list.
    let input_box = format!("\x1b[H\x1b[J{LINE}\r\n❯ \r\n{LINE}");
    hub.output(ID, PTY, input_box.as_bytes(), now);
    let now = later(now, 200);
    hub.tick(now);
    draw_list(&hub, "Select model", now);
    hub.tick(later(now, 200));
    assert_eq!(asks(), None);
}
