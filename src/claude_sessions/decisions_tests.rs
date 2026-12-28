use std::time::{Duration, Instant};

use super::*;
use crate::claude_sessions::LOCAL_VIEWER;

/// A clock that only goes on when it is told to.
struct Room {
    known: Decisions,
    begin: Instant,
    seconds: u64,
}

fn person(name: &str) -> Viewer {
    match name {
        "host" => Viewer::new(LOCAL_VIEWER, "An", "PM"),
        _ => Viewer::new(format!("conn-{name}"), name, "BA"),
    }
}

impl Room {
    fn new() -> Self {
        let mut room = Self {
            known: Decisions::default(),
            begin: Instant::now(),
            seconds: 0,
        };
        assert_eq!(
            room.hook("UserPromptSubmit", |e| e.permission_mode =
                Some("default".into())),
            ""
        );
        room
    }

    fn now(&mut self) -> Moment {
        self.seconds += 1;
        Moment {
            at: self.begin + Duration::from_secs(self.seconds),
            ms: self.seconds,
        }
    }

    fn wait(&mut self, seconds: u64) {
        self.seconds += seconds;
    }

    fn press(&mut self, name: &str, key: Key) {
        let now = self.now();
        self.known.key(key, &person(name), now);
    }

    fn hook_all(&mut self, event: &str, change: impl FnOnce(&mut HookEvent)) -> Vec<Decided> {
        let mut event = HookEvent {
            event: event.to_string(),
            prompt_id: Some("p1".to_string()),
            ..HookEvent::default()
        };
        change(&mut event);
        let now = self.now();
        self.known.hook(&event, now)
    }

    /// Each as `who: kind text (detail)`.
    fn hook(&mut self, event: &str, change: impl FnOnce(&mut HookEvent)) -> String {
        let decided = self.hook_all(event, change);
        let told = decided.iter().map(|decided| {
            assert_eq!(decided.event.prompt_id.as_deref(), Some("p1"));
            told(&decided.event)
        });
        told.collect::<Vec<_>>().join("; ")
    }

    fn asks(&mut self, call: &str, reason: WaitReason, about: &str) {
        let told = self.hook("PermissionRequest", |event| {
            event.call = Some(call.to_string());
            event.reason = Some(reason);
            event.detail = Some(about.to_string());
        });
        assert_eq!(told, "");
    }

    fn done(&mut self, call: &str) -> String {
        self.hook("PostToolUse", |event| event.call = Some(call.to_string()))
    }
}

fn told(event: &ClaudeSessionEvent) -> String {
    let who = event.who_name.as_deref().unwrap_or("?");
    let detail = event.detail.as_deref();
    let detail = detail.map_or(String::new(), |detail| format!(" ({detail})"));
    format!("{who}: {} {}{detail}", event.kind, event.text)
}

#[test]
fn the_one_who_pressed_a_key_is_named() {
    let mut room = Room::new();
    room.press("Binh", Key::Enter);
    room.asks("a", WaitReason::Confirm, "Bash: npm test");
    // Words that go nowhere decide nothing.
    room.press("Hieu", Key::Text(b'x'));
    room.press("Mai", Key::Text(b'1'));
    assert_eq!(room.done("other"), "");
    let decided = room.hook_all("PostToolUse", |e| e.call = Some("a".into()));
    assert_eq!(told(&decided[0].event), "Mai: allowed Bash: npm test");
    let event = &decided[0].event;
    // When the key was pressed, not when the tool was done.
    assert_eq!((event.at_ms, event.from_host), (5, false));
    assert_eq!(event.who_role.as_deref(), Some("BA"));
    assert_eq!(room.done("a"), "");

    room.asks("b", WaitReason::Confirm, "Bash: rm x");
    room.press("host", Key::Enter);
    let failed = room.hook("PostToolUseFailure", |e| e.call = Some("b".into()));
    assert_eq!(failed, "An: allowed Bash: rm x");
}

#[test]
fn of_two_who_pressed_nobody_is_named() {
    let mut room = Room::new();
    room.asks("a", WaitReason::Confirm, "Bash: ls");
    room.press("Mai", Key::Enter);
    room.press("Hieu", Key::Enter);
    assert_eq!(room.done("a"), "?: allowed Bash: ls");
    // Settled without a person, by a rule of the user for example.
    room.asks("b", WaitReason::Confirm, "Bash: ls");
    assert_eq!(room.done("b"), "?: allowed Bash: ls");
    // The same person on two machines is one.
    room.asks("c", WaitReason::Confirm, "Bash: ls");
    room.press("Mai", Key::Enter);
    let now = room.now();
    let again = Viewer::new("conn-9", "Mai", "BA");
    room.known.key(Key::Enter, &again, now);
    assert_eq!(room.done("c"), "Mai: allowed Bash: ls");
}

#[test]
fn answers_and_plans() {
    let mut room = Room::new();
    room.asks("q", WaitReason::Question, "Which colour?");
    room.press("Mai", Key::Enter);
    let answered = room.hook("PostToolUse", |event| {
        event.call = Some("q".into());
        let answer = |q: &str, a: &str| (q.to_string(), a.to_string());
        event.answers = vec![answer("Which colour?", "Red"), answer("Size?", "S, M")];
    });
    assert_eq!(
        answered,
        "Mai: answer Red (Which colour?); Mai: answer S, M (Size?)"
    );
    // The mode that comes with a plan is no decision of its own.
    room.asks("p", WaitReason::Plan, "Fix login");
    room.press("Hieu", Key::NextMode);
    let approved = room.hook("PostToolUse", |event| {
        event.call = Some("p".into());
        event.permission_mode = Some("acceptEdits".into());
    });
    assert_eq!(approved, "Hieu: plan_approved Fix login");
    assert_eq!(
        room.hook("Stop", |e| e.permission_mode = Some("acceptEdits".into())),
        ""
    );
}

#[test]
fn a_refusal_comes_as_an_interrupt_or_not_at_all() {
    let mut room = Room::new();
    let refuse = |event: &mut HookEvent| event.stopped_for = Some("permission_denied".into());
    for (reason, expected) in [
        (WaitReason::Confirm, "Mai: denied about"),
        (WaitReason::Plan, "Mai: plan_sent_back about"),
        (WaitReason::Question, "Mai: turn_stopped  (about)"),
    ] {
        room.asks("a", reason, "about");
        room.press("Mai", Key::Escape);
        assert_eq!(room.hook("Interrupt", refuse), expected);
    }
    // With words Claude goes on. Only the transcript has them.
    room.asks("b", WaitReason::Confirm, "Bash: ls");
    let inner = |event: &mut HookEvent| {
        event.call = Some("inner".into());
        event.reason = Some(WaitReason::Confirm);
        event.subagent = true;
    };
    room.hook("PermissionRequest", inner);
    room.press("Mai", Key::Enter);
    let decided = room.hook_all("Stop", |_| {});
    assert_eq!(decided.len(), 1);
    assert_eq!(told(&decided[0].event), "Mai: denied Bash: ls");
    assert!(decided[0].comment_in_transcript);
    // What a subagent waits for goes on after the turn.
    room.press("Hieu", Key::Text(b'1'));
    let done = room.hook("PostToolUse", |event| {
        event.call = Some("inner".into());
        event.subagent = true;
    });
    assert!(done.starts_with("?: allowed") || done.starts_with("Hieu: allowed"));
    assert_eq!(room.hook("Stop", |_| {}), "");
}

#[test]
fn a_turn_is_stopped_by_who_pressed_just_before() {
    let mut room = Room::new();
    let stop = |event: &mut HookEvent| event.stopped_for = Some("stop".into());
    room.press("Mai", Key::Escape);
    room.wait(60);
    room.press("Hieu", Key::Clear);
    assert_eq!(room.hook("Interrupt", stop), "Hieu: turn_stopped ");
    room.wait(60);
    assert_eq!(room.hook("Interrupt", stop), "?: turn_stopped ");
}

#[test]
fn an_answer_in_the_chat_is_known_exactly() {
    let mut room = Room::new();
    room.asks("a", WaitReason::Confirm, "Bash: ls");
    room.press("Hieu", Key::Enter);
    room.known.answered("a", &person("Mai"));
    assert_eq!(room.done("a"), "Mai: allowed Bash: ls");
    room.asks("p", WaitReason::Plan, "Fix login");
    let now = room.now();
    let mut refuse = |call: &str, why| room.known.refused(call, &person("Mai"), why, now);
    let refused = refuse("p", Some("also tests")).unwrap();
    assert_eq!(told(&refused), "Mai: plan_sent_back Fix login (also tests)");
    assert_eq!(refused.prompt_id.as_deref(), Some("p1"));
    assert_eq!(refuse("p", None), None);
    // Claude goes on after it.
    assert_eq!(room.hook("Stop", |_| {}), "");
}

/// Every plan is the same call: an approved one does not say which it was.
#[test]
fn an_approval_is_about_the_last_plan() {
    let mut room = Room::new();
    room.asks("p", WaitReason::Plan, "First");
    // Refused in the terminal, with a reason: no note comes.
    room.press("Mai", Key::Enter);
    room.asks("p", WaitReason::Plan, "Second");
    room.known.answered("p", &person("host"));
    assert_eq!(room.done("p"), "An: plan_approved Second");
}

#[test]
fn a_mode_counts_when_somebody_changed_it() {
    let mut room = Room::new();
    let plan = |event: &mut HookEvent| event.permission_mode = Some("plan".into());
    room.press("Mai", Key::NextMode);
    room.press("Mai", Key::NextMode);
    assert_eq!(room.hook("PostToolUse", plan), "Mai: mode plan");
    assert_eq!(room.hook("PostToolUse", plan), "");
    // Claude went on by itself.
    let own = |event: &mut HookEvent| event.permission_mode = Some("default".into());
    assert_eq!(room.hook("PostToolUse", own), "");
    room.press("Mai", Key::NextMode);
    room.known.mode_set("plan");
    assert_eq!(room.hook("PostToolUse", plan), "");
}

/// Several questions of one call, answered by different people.
#[test]
fn each_question_names_who_answered_it() {
    let mut room = Room::new();
    room.asks("a", WaitReason::Question, "Wall?");
    room.known.answered("a", &person("Binh"));
    room.known.answered_one("a", "Wall?", &person("Mai"));
    room.known.answered_one("a", "Door?", &person("Binh"));
    let told = room.hook("PostToolUse", |event| {
        event.call = Some("a".into());
        event.answers = vec![
            ("Wall?".into(), "Red".into()),
            ("Door?".into(), "Blue".into()),
        ];
    });
    assert_eq!(told, "Mai: answer Red (Wall?); Binh: answer Blue (Door?)");
}
