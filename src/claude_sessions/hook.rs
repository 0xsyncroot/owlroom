//! How a session tells the app that Claude waits for a person.
//!
//! The terminal alone can't: a finished turn and an open permission question
//! look the same. Claude Code runs a hook command at both moments, so each
//! session starts with hooks that call this program with [`HOOK_FLAG`]. That
//! process passes a short note to the host over a local socket and ends. It
//! never answers for the person and always exits 0. In a shared session it
//! prints who sent a message or decided something, see `by_whom`. Codex and
//! Antigravity call it the same way, and it gives them what
//! happened in a session before they took over, see [`super::agents`].

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::AsyncReadExt;

use super::history::{clean_prompt, clean_text, is_from_a_person};
use super::{KeyTrouble, StillRuns, WaitReason};
use crate::agent_mcp::protocol::{BridgePayload, BridgeRequest};

/// First argument of the hook process.
pub const HOOK_FLAG: &str = "--claude-session-hook";

pub(super) const ENV_ADDR: &str = "OWLROOM_SESSION_HOOK_ADDR";
pub(super) const ENV_AUTH: &str = "OWLROOM_SESSION_HOOK_AUTH";

const EVENTS: &[&str] = &[
    "PermissionRequest",
    "PostToolUse",
    "PostToolUseFailure",
    "Stop",
    "StopFailure",
    "Interrupt",
    "UserPromptSubmit",
    "SessionStart",
    "SessionEnd",
    "Notification",
];
/// These come after every tool, also of helpers. A process for each of them
/// costs more than what Claude did.
const AFTER_A_TOOL: &[&str] = &["PostToolUse", "PostToolUseFailure"];
/// Tools that a person answers.
const ASKING_TOOLS: [&str; 2] = ["AskUserQuestion", "ExitPlanMode"];
const HOOK_TIMEOUT_SECS: u64 = 5;
/// Give up before Claude does, so it never reports a slow hook.
const GIVE_UP_AFTER: Duration = Duration::from_secs(3);
const MAX_DETAIL_CHARS: usize = 120;

/// The part of a hook's input the host needs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct HookEvent {
    pub event: String,
    /// Claude's own session id. It changes on `/clear` and `/resume`.
    #[serde(default)]
    pub claude_session_id: Option<String>,
    #[serde(default)]
    pub subagent: bool,
    /// What this event waits for, or for `PostToolUse` what a question about
    /// this tool call would have waited for.
    #[serde(default)]
    pub reason: Option<WaitReason>,
    #[serde(default)]
    pub detail: Option<String>,
    /// What a person sent, for `UserPromptSubmit`.
    #[serde(default)]
    pub prompt: Option<String>,
    /// Claude's id for the prompt that began this turn.
    #[serde(default)]
    pub prompt_id: Option<String>,
    #[serde(default)]
    pub transcript_path: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub permission_mode: Option<String>,
    /// Which tool call it is about (see [`call_of`]).
    #[serde(default)]
    pub call: Option<String>,
    /// What a person answered to each question of Claude.
    #[serde(default)]
    pub answers: Vec<(String, String)>,
    /// What Claude asks, or said last in its turn.
    #[serde(default)]
    pub said: Option<String>,
    /// How that began, see [`super::gist`].
    #[serde(default)]
    pub gist: Option<String>,
    /// For a `Stop`: the ids of all that runs in the background now.
    #[serde(default)]
    pub running: Option<Vec<String>>,
    /// The same with what each of them is.
    #[serde(default)]
    pub still_runs: Vec<StillRuns>,
    /// Why an `Interrupt` came: `stop` or `permission_denied`.
    #[serde(default)]
    pub stopped_for: Option<String>,
    /// For a `StopFailure`: what it says about the key, if it was ours.
    #[serde(default)]
    pub key: Option<KeyTrouble>,
    /// Why a turn of Antigravity failed, in its words.
    #[serde(default)]
    pub error: Option<String>,
}

impl HookEvent {
    /// What Claude would say about a tool.
    #[cfg(feature = "native-pty")]
    pub(super) fn about(event: &str, tool: &str, input: &Value) -> Self {
        let (reason, detail) = asked_by(tool, input);
        Self {
            event: event.to_string(),
            reason: Some(reason),
            detail: detail.as_deref().and_then(clean_detail),
            ..Self::default()
        }
    }
}

/// The same for a question about a tool call and for the note that this call
/// is done. The answers are a part of the second one only, and a plan of the
/// first one only: Claude Code 2.1.358 ends an approved plan with `{}`.
pub(super) fn call_of(tool: &str, input: &Value) -> String {
    let mut input = match tool {
        "ExitPlanMode" => json!({}),
        _ => input.clone(),
    };
    if let Some(fields) = input.as_object_mut() {
        fields.remove("answers");
        fields.remove("annotations");
    }
    let mut hash = Sha256::new();
    hash.update(tool.as_bytes());
    hash.update([0]);
    hash.update(input.to_string().as_bytes());
    hex::encode(&hash.finalize()[..16])
}

/// Handle a hook call and return true, or return false when this process was
/// not started as one. Call it first thing in `main` and exit 0 on true.
pub fn run_if_requested() -> bool {
    if std::env::args_os()
        .nth(1)
        .is_none_or(|arg| arg != HOOK_FLAG)
    {
        return false;
    }
    if let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        runtime.block_on(async {
            let _ = tokio::time::timeout(GIVE_UP_AFTER, forward()).await;
        });
        // A stdin read that is still going must not keep the process.
        runtime.shutdown_background();
    }
    true
}

async fn forward() -> Option<()> {
    let addr = std::env::var(ENV_ADDR).ok()?;
    let token = std::env::var(ENV_AUTH).ok()?;
    let mut input = Vec::new();
    tokio::io::stdin().read_to_end(&mut input).await.ok()?;
    let event = read_event(&serde_json::from_slice(&input).ok()?)?;
    let payload = BridgePayload::HookEvent {
        input: serde_json::to_value(event).ok()?,
    };
    let request = BridgeRequest { token, payload };
    let answer = crate::agent_mcp::server::send_to_bridge(&addr, &request).await;
    if let Some(told) = answer.ok()?.data {
        use std::io::Write;
        let _ = std::io::stdout().write_all(told.to_string().as_bytes());
    }
    Some(())
}

fn read_event(input: &Value) -> Option<HookEvent> {
    if input["hookEventName"].is_string() {
        return super::agents::antigravity::hook(input);
    }
    let text = |key: &str| input.get(key).and_then(Value::as_str);
    let event = text("hook_event_name")?.to_string();
    let (reason, detail) = match event.as_str() {
        "PermissionRequest" | "PostToolUse" | "PostToolUseFailure" => {
            let (reason, detail) = asked_by(text("tool_name")?, &input["tool_input"]);
            (Some(reason), detail)
        }
        "Notification" => match text("notification_type")? {
            "elicitation_dialog" | "agent_needs_input" => (
                Some(WaitReason::Question),
                text("message").map(str::to_string),
            ),
            _ => return None,
        },
        _ => (None, None),
    };
    let prompt = text("prompt").filter(|_| event == "UserPromptSubmit");
    // Short here already: the note about the state must arrive either way.
    let prompt = prompt.map(clean_prompt).filter(|p| is_from_a_person(p));
    let is_call = reason.is_some() && event != "Notification";
    let call = text("tool_name").filter(|_| is_call);
    let answers = match (event.as_str(), call) {
        ("PostToolUse", Some("AskUserQuestion")) => answers(&input["tool_input"]["answers"]),
        _ => Vec::new(),
    };
    let said = match (event.as_str(), call) {
        ("PermissionRequest", Some("AskUserQuestion")) => {
            questions(&input["tool_input"]["questions"])
        }
        ("Stop", _) => text("last_assistant_message").map(the_end),
        _ => None,
    };
    let gist = text("last_assistant_message").filter(|_| event == "Stop");
    let last = text("last_assistant_message").unwrap_or_default();
    let key = match (event.as_str(), text("error")) {
        ("StopFailure", Some("authentication_failed")) => Some(KeyTrouble::Refused),
        // Our helper did not give the key, see `claude_sign_in::helper`.
        ("StopFailure", Some("invalid_request")) if last.contains("apiKeyHelper") => {
            Some(KeyTrouble::Gone)
        }
        _ => None,
    };
    let running = (event == "Stop").then(|| &input["background_tasks"]);
    Some(HookEvent {
        running: running.and_then(ids_of),
        still_runs: running.map(still_runs).unwrap_or_default(),
        gist: gist.and_then(super::gist::of),
        said: said.map(|said| clean_text(&said)),
        call: call.map(|tool| call_of(tool, &input["tool_input"])),
        prompt_id: text("prompt_id").map(short),
        answers,
        stopped_for: text("reason").filter(|_| event == "Interrupt").map(short),
        transcript_path: text("transcript_path").map(str::to_string),
        model: text("model").map(short),
        effort: input["effort"]["level"].as_str().map(short),
        permission_mode: text("permission_mode").map(short),
        event,
        claude_session_id: text("session_id").map(str::to_string),
        subagent: text("agent_id").is_some_and(|id| !id.is_empty()),
        reason,
        detail: detail.as_deref().and_then(clean_detail),
        prompt,
        key,
        error: None,
    })
}

const MAX_TASKS: usize = 1_000;

/// Nothing when Claude Code is too old to say.
fn still_runs(tasks: &Value) -> Vec<StillRuns> {
    let tasks = tasks.as_array().map(Vec::as_slice).unwrap_or_default();
    let tasks = tasks.iter().take(MAX_TASKS).map(|task| StillRuns {
        id: short(task["id"].as_str().unwrap_or_default()),
        // It names more kinds than these with every version. What only waits,
        // like a server, must not look like work.
        helps: matches!(
            task["type"].as_str(),
            Some("subagent" | "teammate" | "workflow")
        ),
    });
    tasks.collect()
}

/// `None` when the list is not whole: what is missing in it counts as over.
fn ids_of(tasks: &Value) -> Option<Vec<String>> {
    let tasks = tasks.as_array().filter(|all| all.len() <= MAX_TASKS)?;
    let ids = tasks.iter().map(|task| task["id"].as_str().map(short));
    ids.collect()
}

/// More than Claude can ask at once.
const MAX_ANSWERS: usize = 32;
const MAX_SAID: usize = 4_000;

fn answers(given: &Value) -> Vec<(String, String)> {
    let given = given.as_object().into_iter().flatten();
    let texts = given.filter_map(|(question, answer)| Some((question, answer.as_str()?)));
    texts
        .take(MAX_ANSWERS)
        .map(|(question, answer)| (clean_text(question), clean_text(answer)))
        .collect()
}

fn questions(asked: &Value) -> Option<String> {
    let asked = asked.as_array()?.iter().take(MAX_ANSWERS);
    let texts: Vec<&str> = asked.filter_map(|q| q["question"].as_str()).collect();
    Some(texts.join("\n"))
}

/// Of a long text only the end, where questions stand.
fn the_end(text: &str) -> String {
    let skip = text.chars().count().saturating_sub(MAX_SAID);
    let cut = text.char_indices().nth(skip).map_or(0, |(at, _)| at);
    if skip == 0 {
        return text.to_string();
    }
    // Half a block of code would turn the rest into code.
    let code = super::team_tags::code_ranges(text);
    let within = code.into_iter().find(|r| r.start < cut && cut < r.end);
    text[within.map_or(cut, |r| r.end)..].to_string()
}

/// A name or an id: Claude's are short.
fn short(text: &str) -> String {
    text.chars().take(100).collect()
}

/// What Claude asks when `tool` needs a person.
fn asked_by(tool: &str, input: &Value) -> (WaitReason, Option<String>) {
    let text = |key: &str| input.get(key).and_then(Value::as_str);
    match tool {
        "AskUserQuestion" => {
            let question = input["questions"][0]["question"].as_str();
            (WaitReason::Question, question.map(str::to_string))
        }
        "ExitPlanMode" => {
            let title = text("plan").and_then(first_line);
            let title = title.map(|line| line.trim_start_matches(['#', ' ']).to_string());
            (WaitReason::Plan, title)
        }
        _ => {
            let about = [
                "command",
                "file_path",
                "notebook_path",
                "url",
                "path",
                "pattern",
            ]
            .into_iter()
            .find_map(text)
            .and_then(first_line);
            let detail = match about {
                Some(about) => format!("{tool}: {about}"),
                None => tool.to_string(),
            };
            (WaitReason::Confirm, Some(detail))
        }
    }
}

fn first_line(text: &str) -> Option<&str> {
    text.lines().map(str::trim).find(|line| !line.is_empty())
}

/// One line of at most [`MAX_DETAIL_CHARS`], safe to show.
pub(super) fn clean_detail(raw: &str) -> Option<String> {
    let line = super::printable(raw);
    let line = line.trim();
    let mut short: String = line.chars().take(MAX_DETAIL_CHARS).collect();
    if short.len() < line.len() {
        short.pop();
        short.push('…');
    }
    (!short.is_empty()).then_some(short)
}

/// This executable, when it can still be started. After an update on Linux
/// the running file may be gone; a hook that fails shows an error in Claude.
pub(crate) fn own_program() -> Option<PathBuf> {
    std::env::current_exe().ok().filter(|exe| exe.is_file())
}

/// Whether [`add_to_settings`] put the hooks into these arguments.
#[cfg(feature = "native-pty")]
pub(super) fn is_in(args: &[std::ffi::OsString]) -> bool {
    args.iter()
        .any(|arg| arg.to_string_lossy().contains(HOOK_FLAG))
}

/// Whether the notes about this tool come from a process of ours in any case.
#[cfg(feature = "native-pty")]
pub(super) fn has_a_process(tool: &str) -> bool {
    ASKING_TOOLS.contains(&tool)
}

/// What a note over HTTP says. It has the same words as the input of a hook
/// process.
#[cfg(feature = "native-pty")]
pub(super) fn read_note(note: &Value) -> Option<HookEvent> {
    read_event(note)
}

/// Add the session hooks to the `--settings` JSON in `args`, next to any hook
/// that is there. A settings file the user passes as an extra flag is left
/// alone; the session then works without these notes. `has_http`: what comes
/// after every tool arrives there.
pub(super) fn add_to_settings(
    args: Vec<String>,
    program: Option<&Path>,
    has_http: bool,
) -> Vec<String> {
    let Some(program) = program.and_then(Path::to_str) else {
        return args;
    };
    let hook = json!({
        "type": "command",
        "command": program,
        "args": [HOOK_FLAG],
        "timeout": HOOK_TIMEOUT_SECS,
    });
    let hooks = EVENTS.iter().map(|event| Hook {
        event,
        tools: (has_http && AFTER_A_TOOL.contains(event)).then(|| ASKING_TOOLS.join("|")),
        run: hook.clone(),
    });
    add_hooks(args, &hooks.collect::<Vec<_>>())
}

pub(super) struct Hook {
    pub event: &'static str,
    /// Only for these, as `a|b`.
    pub tools: Option<String>,
    pub run: Value,
}

/// Add hooks to the `--settings` JSON in `args`.
pub(super) fn add_hooks(args: Vec<String>, hooks: &[Hook]) -> Vec<String> {
    if hooks.is_empty() {
        return args;
    }
    change_settings(args, |settings| {
        if !settings["hooks"].is_object() {
            settings["hooks"] = json!({});
        }
        for Hook { event, tools, run } in hooks {
            let mut hook = json!({ "hooks": [run] });
            if let Some(tools) = tools {
                hook["matcher"] = json!(tools);
            }
            match &mut settings["hooks"][*event] {
                Value::Array(hooks) => hooks.push(hook),
                none => *none = json!([hook]),
            }
        }
    })
}

/// Without any hook, of the person or of a project.
pub(super) fn without_hooks(args: Vec<String>) -> Vec<String> {
    change_settings(args, |settings| settings["disableAllHooks"] = json!(true))
}

/// Change the `--settings` JSON in `args`. One that is a file stays as it is.
fn change_settings(mut args: Vec<String>, change: impl FnOnce(&mut Value)) -> Vec<String> {
    // The last one wins in Claude Code.
    let at = args.iter().rposition(|arg| arg == "--settings");
    let mut settings = match at {
        Some(at) => match args.get(at + 1).map(|text| serde_json::from_str(text)) {
            Some(Ok(settings @ Value::Object(_))) => settings,
            _ => return args,
        },
        None => json!({}),
    };
    change(&mut settings);
    let settings = settings.to_string();
    match at {
        Some(at) => args[at + 1] = settings,
        None => args.extend(["--settings".to_string(), settings]),
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(input: Value) -> HookEvent {
        read_event(&input).unwrap()
    }

    /// As Claude Code 2.1.354 sends them for a key that does not work.
    #[test]
    fn a_failed_turn_says_when_the_key_is_why() {
        let failed = |error: &str, last: &str| {
            let input = json!({
                "hook_event_name": "StopFailure",
                "error": error,
                "last_assistant_message": last,
            });
            event(input).key
        };
        let refused = "Invalid API key · Fix external API key";
        assert_eq!(
            failed("authentication_failed", refused),
            Some(KeyTrouble::Refused)
        );
        let gone = "Your apiKeyHelper script is failing. Restart the session in Owlroom.";
        assert_eq!(failed("invalid_request", gone), Some(KeyTrouble::Gone));
        assert_eq!(failed("invalid_request", "prompt is too long"), None);
        assert_eq!(failed("rate_limit", "Your apiKeyHelper script"), None);
        // An earlier version of this program wrote the note.
        let old = r#"{"event":"StopFailure"}"#;
        assert_eq!(serde_json::from_str::<HookEvent>(old).unwrap().key, None);
    }

    #[test]
    fn half_a_block_of_code_is_left_out_of_a_long_answer() {
        let code = "x".repeat(3_990);
        let end = the_end(&format!("ệ```\n{code}\n```\nWhat now, @Mai?"));
        assert_eq!(end, "\nWhat now, @Mai?");
        let end = the_end(&format!("ệ{code} `a` @Mai, and @Hiếu?"));
        assert_eq!(end.chars().count(), MAX_SAID);
        assert_eq!(the_end("Which, @Mai?"), "Which, @Mai?");
    }

    #[test]
    fn a_permission_question_names_the_tool_and_its_target() {
        let ask = |tool: &str, input: Value| {
            let e = event(json!({
                "hook_event_name": "PermissionRequest", "session_id": "c1",
                "tool_name": tool, "tool_input": input,
            }));
            (e.reason.unwrap(), e.detail)
        };
        let cases = [
            (
                "Bash",
                json!({"command": "\n npm test\nrm x"}),
                "Bash: npm test",
            ),
            ("Edit", json!({"file_path": "/a/b.rs"}), "Edit: /a/b.rs"),
            ("mcp__x__y", json!({"q": 1}), "mcp__x__y"),
        ];
        for (tool, input, detail) in cases {
            assert_eq!(ask(tool, input), (WaitReason::Confirm, Some(detail.into())));
        }
        let question = json!({"questions": [{"question": "Which colour?"}]});
        let expected = (WaitReason::Question, Some("Which colour?".to_string()));
        assert_eq!(ask("AskUserQuestion", question), expected);
        let plan = json!({"plan": "# Fix login\n1. a"});
        let expected = (WaitReason::Plan, Some("Fix login".to_string()));
        assert_eq!(ask("ExitPlanMode", plan), expected);
    }

    /// As Claude Code 2.1.358 sends them.
    #[test]
    fn an_approved_plan_is_known_again() {
        let event = |name: &str, tool: &str, input: Value| {
            let input = json!({"hook_event_name": name, "tool_name": tool, "tool_input": input});
            read_event(&input).unwrap()
        };
        let plan = json!({"plan": "# Fix login\n1. a", "planFilePath": "/h/.claude/plans/a.md"});
        let asked = event("PermissionRequest", "ExitPlanMode", plan);
        let approved = event("PostToolUse", "ExitPlanMode", json!({}));
        assert_eq!(asked.call, approved.call);
        assert_eq!(asked.detail.as_deref(), Some("Fix login"));
        // Other tools say the same both times, and two of them are two calls.
        let ls = event("PermissionRequest", "Bash", json!({"command": "ls"}));
        let pwd = event("PostToolUse", "Bash", json!({"command": "pwd"}));
        assert!(ls.call != pwd.call && ls.call != asked.call);
    }

    #[test]
    fn details_are_one_short_printable_line() {
        let raw = format!("a\u{1b}[31m\u{202e}\tb{}", "x".repeat(200));
        let clean = clean_detail(&raw).unwrap();
        assert!(clean.starts_with("a[31m b"), "{clean}");
        assert_eq!(clean.chars().count(), 120);
        assert_eq!(clean_detail(" \n"), None);
    }

    #[test]
    fn only_notifications_that_need_a_person_count() {
        let note = |kind: &str| json!({"hook_event_name": "Notification", "notification_type": kind, "message": "m"});
        assert_eq!(read_event(&note("permission_prompt")), None);
        assert_eq!(read_event(&note("idle_prompt")), None);
        let e = event(note("elicitation_dialog"));
        assert_eq!(e.reason, Some(WaitReason::Question));
        assert!(!e.subagent);
        assert!(event(json!({"hook_event_name": "Stop", "agent_id": "a"})).subagent);
    }

    #[test]
    fn the_end_of_a_turn_tells_what_still_runs() {
        let tasks = json!([
            {"id": "b1", "type": "shell", "status": "running", "command": "x"},
            {"id": "m1", "type": "monitor", "status": "running"},
        ]);
        let running = |event_name: &str, tasks: Value| {
            let input = json!({"hook_event_name": event_name, "background_tasks": tasks});
            event(input).running
        };
        let both = Some(vec!["b1".to_string(), "m1".to_string()]);
        assert_eq!(running("Stop", tasks.clone()), both);
        assert_eq!(running("Stop", json!([])), Some(vec![]));
        assert_eq!(running("UserPromptSubmit", tasks), None);
        // An older Claude Code does not say, and half a list is none.
        assert_eq!(event(json!({"hook_event_name": "Stop"})).running, None);
        assert_eq!(running("Stop", json!([{"id": "b1"}, {}])), None);
        // Nor does an older hook of this app.
        let old: HookEvent = serde_json::from_value(json!({"event": "Stop"})).unwrap();
        assert_eq!(old.running, None);
    }

    #[test]
    fn helpers_are_told_from_commands() {
        let left = |name: &str, tasks: Value| {
            let input = json!({"hook_event_name": name, "background_tasks": tasks});
            let left = event(input).still_runs.into_iter();
            left.map(|one| (one.id, one.helps)).collect::<Vec<_>>()
        };
        let tasks = json!([
            {"id": "a", "type": "subagent", "status": "running", "agent_type": "Explore"},
            {"id": "b", "type": "shell", "status": "running", "command": "x"},
            {"id": "c", "type": "monitor", "status": "running"},
            {"id": "d", "type": "something new", "status": "running"},
        ]);
        let known = [("a", true), ("b", false), ("c", false), ("d", false)];
        assert_eq!(
            left("Stop", tasks.clone()),
            known.map(|(id, helps)| (id.into(), helps))
        );
        assert_eq!(left("Stop", json!([])), []);
        assert_eq!(left("Stop", Value::Null), []);
        assert_eq!(left("UserPromptSubmit", tasks), []);
    }

    #[test]
    fn a_prompt_travels_whole_but_never_too_long() {
        let submit = |prompt: &str| {
            event(json!({"hook_event_name": "UserPromptSubmit", "prompt": prompt})).prompt
        };
        assert_eq!(submit("một\r\nhai").as_deref(), Some("một\nhai"));
        let note =
            event(json!({"hook_event_name": "UserPromptSubmit", "prompt": "é".repeat(2_000_000)}));
        assert!(serde_json::to_vec(&note).unwrap().len() < 32 * 1024);
        assert_eq!(submit("<task-notification>\n<task-id>b"), None);
        assert_eq!(submit(" "), None);
        let other = event(json!({"hook_event_name": "Stop", "prompt": "x"}));
        assert_eq!(other.prompt, None);
    }

    #[test]
    fn hooks_join_the_settings_that_are_there() {
        let args = [
            "--settings",
            r#"{"fastMode":true,"hooks":{"PostToolUse":[1]}}"#,
            "--x",
        ];
        let args = args.map(str::to_string).to_vec();
        let got = add_to_settings(args, Some(Path::new("/opt/my app/owlroom")), false);
        assert_eq!(got[2], "--x");
        let settings: Value = serde_json::from_str(&got[1]).unwrap();
        assert_eq!(settings["fastMode"], true);
        assert_eq!(settings["hooks"]["PostToolUse"][0], 1);
        let own = &settings["hooks"]["PostToolUse"][1]["hooks"][0];
        assert_eq!(own["command"], "/opt/my app/owlroom");
        assert_eq!(own["args"], json!([HOOK_FLAG]));
        for event in EVENTS {
            assert!(settings["hooks"][*event].is_array(), "{event}");
        }
        assert!(settings["hooks"].get("PreToolUse").is_none());
        assert!(settings["hooks"]["PostToolUse"][1]["matcher"].is_null());

        // With a lighter way for them, not every tool starts a process.
        let got = add_to_settings(Vec::new(), Some(Path::new("/c")), true);
        let settings: Value = serde_json::from_str(&got[1]).unwrap();
        for event in EVENTS {
            let tools = &settings["hooks"][*event][0]["matcher"];
            let few = AFTER_A_TOOL
                .contains(event)
                .then_some("AskUserQuestion|ExitPlanMode");
            assert_eq!(tools.as_str(), few, "{event}");
        }

        let bare = add_to_settings(
            vec!["--allowedTools".into(), "a".into()],
            Some(Path::new("/c")),
            false,
        );
        assert_eq!(bare[2], "--settings");
        let file = vec!["--settings".to_string(), "/home/u/s.json".to_string()];
        assert_eq!(
            add_to_settings(file.clone(), Some(Path::new("/c")), true),
            file
        );
    }
}
