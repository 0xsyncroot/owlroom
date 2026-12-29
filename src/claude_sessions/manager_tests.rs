//! Real processes in real terminals: `sh` scripts stand in for `claude`.

use super::*;
use crate::claude_sessions::attachments::Prompt;
use crate::claude_sessions::chat::Held;
use crate::claude_sessions::message::Message;
use crate::claude_sessions::prompt::{
    NOT_CONFIRMED, NOT_TAKEN, SOMEONE_IS_TYPING, STILL_STARTING, WAITING_FOR_ANSWER,
};
use crate::claude_sessions::{LOCAL_VIEWER, PermissionMode, WaitReason, out_channel};
use crate::claude_sign_in::{SIGNED_OUT, SignIn};
use std::path::{Path, PathBuf};
use std::time::Instant;
use tokio::sync::mpsc::Receiver;

#[path = "activity_tests.rs"]
mod activity_tests;
#[path = "by_whom_tests.rs"]
mod by_whom_tests;

#[path = "history_tests.rs"]
mod history_tests;

#[path = "chat_tests.rs"]
mod chat_tests;

#[path = "rest_tests.rs"]
mod rest_tests;

#[path = "agent_tests.rs"]
mod agent_tests;

#[path = "rewind_run_tests.rs"]
mod rewind_run_tests;
#[path = "take_back_tests.rs"]
mod take_back_tests;

#[path = "answer_tests.rs"]
mod answer_tests;

#[path = "lead_tests.rs"]
mod lead_tests;

#[path = "sharing_tests.rs"]
mod sharing_tests;

#[path = "usage_run_tests.rs"]
mod usage_run_tests;

const ID: &str = "s1";

struct FakeHost {
    dir: PathBuf,
    program: &'static str,
    script: String,
    starts: AtomicU64,
    /// Command line prompt instead of a paste.
    prompts: Mutex<Vec<Option<String>>>,
    paste: bool,
    changes: Mutex<Vec<LiveSession>>,
    claude_ids: Mutex<Vec<String>>,
    prepare_delay: Duration,
    preparing: AtomicU64,
    /// No session can start any more.
    broken: AtomicBool,
    hooks: bool,
    /// More of both for the command.
    args: Vec<OsString>,
    env: Vec<(OsString, OsString)>,
    signs_in: bool,
    /// Nobody is signed in.
    signed_out: AtomicBool,
    db: Option<PathBuf>,
    names: Mutex<Vec<String>>,
    activity: Mutex<Vec<crate::claude_sessions::activity::Activity>>,
    emitted: Mutex<Vec<(String, serde_json::Value)>>,
    not_started: AtomicU64,
    /// Ends sharing as soon as the session runs.
    unshares: Mutex<Weak<ClaudeSessions>>,
}

#[async_trait::async_trait]
impl ClaudeHost for FakeHost {
    async fn prepare(
        &self,
        id: &str,
        initial_prompt: Option<&str>,
    ) -> Result<(String, NativeCommand), String> {
        self.preparing.fetch_add(1, Ordering::SeqCst);
        tokio::time::sleep(self.prepare_delay).await;
        if self.broken.load(Ordering::SeqCst) {
            return Err("Claude is not installed".to_string());
        }
        if self.signed_out.load(Ordering::SeqCst) {
            return Err(SIGNED_OUT.to_string());
        }
        if id == "codex" {
            return Err(crate::claude_sessions::NOT_CLAUDE.to_string());
        }
        self.starts.fetch_add(1, Ordering::SeqCst);
        let prompt = initial_prompt.map(str::to_string);
        lock(&self.prompts).push(prompt.clone());
        let mut args = vec!["-c".into(), (&self.script).into(), "claude".into()];
        if self.hooks {
            args.push(hook::HOOK_FLAG.into());
        }
        args.extend(self.args.clone());
        let mut env = vec![("TERM".into(), "xterm-256color".into())];
        env.extend(self.env.clone());
        let command = NativeCommand {
            program: self.program.into(),
            args,
            cwd: self.dir.clone(),
            env,
            env_remove: vec!["CLAUDECODE".into()],
            paste_prompt: prompt.filter(|_| self.paste),
            permission_mode: PermissionMode::Bypass,
            signs_in: self.signs_in,
            other: agent_tests::other_run(self, id),
        };
        Ok(("w1".into(), command))
    }

    fn own_names(&self) -> Vec<String> {
        vec!["Host".to_string()]
    }

    fn changed(&self, session: &LiveSession) {
        lock(&self.changes).push(session.clone());
        if let Some(sessions) = lock(&self.unshares).upgrade() {
            sessions.hub.set_shared(ID, false, Moment::now());
        }
    }

    fn claude_session_id(&self, id: &str, claude_session_id: &str) {
        if let Ok(db) = self.open_db() {
            db.save_chat_session_state(id, claude_session_id, 0)
                .unwrap();
        }
        lock(&self.claude_ids).push(claude_session_id.to_string());
    }

    fn not_started(&self, _: &str) {
        self.not_started.fetch_add(1, Ordering::SeqCst);
    }

    fn renamed(&self, _: &str, name: &str) {
        lock(&self.names).push(name.to_string());
    }

    fn activity(&self, entry: &crate::claude_sessions::activity::Activity) {
        lock(&self.activity).push(entry.clone());
    }

    fn emit(&self, event: &str, payload: serde_json::Value) {
        lock(&self.emitted).push((event.to_string(), payload));
    }

    fn open_db(&self) -> Result<crate::db::Database, String> {
        let path = self.db.as_deref().ok_or("no database")?;
        crate::db::Database::open(path).map_err(|e| e.to_string())
    }
}

struct Rig {
    sessions: Arc<ClaudeSessions>,
    host: Arc<FakeHost>,
    dir: tempfile::TempDir,
}

impl Rig {
    fn new(script: &str) -> Self {
        Self::with(script, |_| {})
    }

    fn with(script: &str, change: impl FnOnce(&mut FakeHost)) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut host = FakeHost {
            dir: dir.path().to_path_buf(),
            program: "/bin/sh",
            script: script.to_string(),
            starts: AtomicU64::new(0),
            prompts: Mutex::default(),
            paste: true,
            changes: Mutex::default(),
            claude_ids: Mutex::default(),
            prepare_delay: Duration::ZERO,
            preparing: AtomicU64::new(0),
            broken: AtomicBool::new(false),
            hooks: false,
            args: Vec::new(),
            signs_in: false,
            signed_out: AtomicBool::new(false),
            env: Vec::new(),
            db: None,
            names: Mutex::default(),
            activity: Mutex::default(),
            emitted: Mutex::default(),
            not_started: AtomicU64::new(0),
            unshares: Mutex::default(),
        };
        change(&mut host);
        let host = Arc::new(host);
        let sessions = ClaudeSessions::new(true);
        sessions.set_host(host.clone());
        Self {
            sessions,
            host,
            dir,
        }
    }

    async fn open(&self, viewer: &str) -> (OpenReply, Receiver<PtyOut>) {
        let (out, seen) = out_channel();
        let viewer = Viewer::new(viewer, "Mai", "BA");
        let reply = self.sessions.open(ID, viewer, 100, 30, out).await.unwrap();
        (reply, seen)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }
}

/// Wait for `ready` or fail after ten seconds.
async fn until(what: &str, ready: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready() {
        assert!(Instant::now() < deadline, "never: {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_default()
}

/// Everything until the terminal has shown `text`.
async fn see(seen: &mut Receiver<PtyOut>, text: &str) -> String {
    let mut all = Vec::new();
    let wait = async {
        while let Some(message) = seen.recv().await {
            if let PtyOut::Snapshot { bytes, .. } | PtyOut::Data { bytes, .. } = message {
                all.extend_from_slice(&bytes);
            }
            if String::from_utf8_lossy(&all).contains(text) {
                return;
            }
        }
        panic!("ended before {text:?}");
    };
    let shown = tokio::time::timeout(Duration::from_secs(10), wait).await;
    let all = String::from_utf8_lossy(&all).into_owned();
    assert!(shown.is_ok(), "no {text:?} in {all:?}");
    all
}

async fn exit_code(seen: &mut Receiver<PtyOut>) -> Option<i32> {
    let wait = async {
        loop {
            if let PtyOut::Exit { code, .. } = seen.recv().await.expect("no exit message") {
                return code;
            }
        }
    };
    let code = tokio::time::timeout(Duration::from_secs(10), wait).await;
    code.expect("no exit in time")
}

/// Takes prompts like Claude: marked pastes, echo, everything kept in a file.
const ECHOING: &str = r"stty raw -echo; printf '\033[?2004hready'; exec tee input";
const SILENT: &str = r"stty raw -echo; printf '\033[?2004hready'; exec cat > input";

#[tokio::test(flavor = "multi_thread")]
async fn every_byte_typed_arrives_in_order() {
    let rig = Rig::new(SILENT);
    let (reply, mut seen) = rig.open(LOCAL_VIEWER).await;
    assert!(!reply.reused);
    assert_eq!(reply.viewer_id, LOCAL_VIEWER);
    assert!(reply.session.pty_id >= FIRST_PTY_ID);
    see(&mut seen, "ready").await;
    let mut sent = Vec::new();
    for i in 0..=255u8 {
        let chunk = [i, 0x1b, b'\r', 0xe1, 0xbb, 0x87];
        rig.sessions.write(ID, LOCAL_VIEWER, &chunk).await.unwrap();
        sent.extend_from_slice(&chunk);
    }
    let big = vec![b'z'; 200_000];
    rig.sessions.write(ID, LOCAL_VIEWER, &big).await.unwrap();
    sent.extend_from_slice(&big);
    let input = rig.file("input");
    until("all input", || read(&input).len() >= sent.len()).await;
    assert!(read(&input) == sent);

    let stranger = rig.sessions.write(ID, "c9", b"x").await;
    assert_eq!(stranger.unwrap_err(), NOT_FOUND);
    rig.sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn two_viewers_share_one_process_and_one_screen() {
    let rig = Rig::with(ECHOING, |host| {
        host.prepare_delay = Duration::from_millis(80)
    });
    let ((a, mut seen_a), (b, mut seen_b)) = tokio::join!(rig.open("c1"), rig.open("c2"));
    assert_eq!(rig.host.starts.load(Ordering::SeqCst), 1);
    assert_eq!(a.session.pty_id, b.session.pty_id);
    assert_ne!(a.reused, b.reused);
    see(&mut seen_a, "ready").await;
    see(&mut seen_b, "ready").await;
    rig.sessions.hub.begin(ID);
    rig.sessions.write(ID, "c2", b"from two").await.unwrap();
    see(&mut seen_a, "from two").await;
    // Someone who comes later sees it too.
    let (late, mut seen_c) = rig.open("c3").await;
    assert!(late.reused);
    see(&mut seen_c, "from two").await;
    assert_eq!(late.session.viewers.len(), 3);

    rig.sessions.viewer_left("c1");
    rig.sessions.leave(ID, "c2");
    rig.sessions.leave(ID, "c3");
    assert!(rig.sessions.get(ID).unwrap().viewers.is_empty());
    rig.sessions.stop(ID).await;
    assert!(rig.sessions.get(ID).is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_program_runs_in_a_real_terminal_of_the_viewers_size() {
    let script = r#"[ -t 0 ] && [ -t 1 ] && [ -t 2 ] && echo tty; stty size; echo "args:$*:"; trap 'stty size' WINCH; while :; do sleep 0.05; done"#;
    let rig = Rig::new(script);
    let (_, mut seen) = rig.open(LOCAL_VIEWER).await;
    let shown = see(&mut seen, "args::").await;
    assert!(shown.contains("tty") && shown.contains("30 100"), "{shown}");
    rig.sessions.resize(ID, LOCAL_VIEWER, 70, 20).unwrap();
    see(&mut seen, "20 70").await;
    rig.sessions.stop_all().await;
}

/// A full launch, from the parameters to the process: a terminal on every
/// side, and no print mode.
#[tokio::test(flavor = "multi_thread")]
async fn claude_is_opened_as_a_person_would_open_it() {
    use crate::claude_sessions::{
        NativeClaudeParams, OpenMode, SessionStart, launch::build_for_test,
    };
    struct Launch(PathBuf);
    #[async_trait::async_trait]
    impl ClaudeHost for Launch {
        async fn prepare(
            &self,
            _: &str,
            initial_prompt: Option<&str>,
        ) -> Result<(String, NativeCommand), String> {
            let params = NativeClaudeParams {
                working_dir: self.0.clone(),
                session: SessionStart {
                    session_id: "sid".into(),
                    resume: false,
                    fork_of: None,
                },
                permission: None,
                open_mode: OpenMode::Bypass,
                custom_instructions: None,
                settings: crate::agent::AgentSettings::default(),
                ws_env: None,
                resolved_env: Some(crate::env_provider::ResolvedEnv::default()),
                agent_identity: None,
                name: None,
                opens_sessions: false,
                is_lead: false,
                initial_prompt: initial_prompt.map(str::to_string),
                sign_in: Default::default(),
            };
            let command = build_for_test(params, self.0.join("claude").into()).await?;
            Ok(("w1".into(), command))
        }
        fn changed(&self, _: &LiveSession) {}
    }
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let fake = dir.path().join("claude");
    let script = "#!/bin/sh\n[ -t 0 ] && [ -t 1 ] && echo terminal\nfor a in \"$@\"; do echo \"<$a>\"; done\necho end\nsleep 60\n";
    std::fs::write(&fake, script).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let sessions = ClaudeSessions::new(true);
    sessions.set_host(Arc::new(Launch(dir.path().to_path_buf())));
    let (out, mut seen) = out_channel();
    let viewer = Viewer::new(LOCAL_VIEWER, "A", "");
    // Wide enough to keep each argument on one line.
    let opened = sessions.open(ID, viewer, 5000, 50, out).await.unwrap();
    assert_eq!(opened.session.permission_mode, PermissionMode::Bypass);
    let shown = see(&mut seen, "end").await;
    assert!(shown.contains("terminal"), "{shown}");
    assert!(
        shown.contains("<--dangerously-skip-permissions>"),
        "{shown}"
    );
    assert!(shown.contains("<sid>"), "{shown}");
    for print in ["<-p>", "<--print", "<--output-format", "<--input-format"] {
        assert!(!shown.contains(print), "{print} in {shown}");
    }
    sessions.stop_all().await;
}

/// As the chat opens it: no terminal, so no output, but everything else.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_starts_and_takes_keys_without_a_terminal() {
    let rig = Rig::new("stty size > size; read line; echo \"$line\" > line; cat");
    let (out, mut seen) = out_channel();
    let viewer = Viewer::new(LOCAL_VIEWER, "Mai", "BA");
    let call = async |method: &str, params: serde_json::Value| {
        let done = rig
            .sessions
            .rpc(method, &params, &viewer, &out, false)
            .await;
        done.unwrap().unwrap()
    };
    let id = serde_json::json!({ "chat_session_id": ID });
    let with = |key: &str, value: serde_json::Value| {
        let mut params = id.clone();
        params[key] = value;
        params
    };
    let opened = call("open_claude_session", with("output", false.into())).await;
    assert_eq!(opened["reused"], false);
    assert_eq!(opened["session"]["cols"], 120);
    call("write_claude_session", with("data", "hi\r".into())).await;
    until("typed", || rig.file("line").exists()).await;
    assert_eq!(read(&rig.file("size")), b"40 120\n");
    assert!(seen.try_recv().is_err());

    let shown = call("open_claude_session", id.clone()).await;
    assert_eq!(
        (&shown["reused"], &shown["session"]["cols"]),
        (&true.into(), &80.into())
    );
    see(&mut seen, "hi").await;
    let hidden = call("open_claude_session", with("output", false.into())).await;
    assert_eq!(hidden["session"]["viewers"].as_array().unwrap().len(), 1);
    rig.sessions.stop_all().await;
    assert!(exit_code(&mut seen).await.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_exit_is_reported_even_when_something_keeps_the_terminal_open() {
    let rig = Rig::new("sleep 30 & echo last words; exit 7");
    let (_, mut seen) = rig.open(LOCAL_VIEWER).await;
    let started = Instant::now();
    assert_eq!(exit_code(&mut seen).await, Some(7));
    assert!(started.elapsed() < Duration::from_secs(5));
    until("gone", || rig.sessions.running(ID).is_none()).await;
    assert!(rig.sessions.get(ID).is_none());
    let last = || lock(&rig.host.changes).last().cloned();
    until("told", || {
        last().is_some_and(|s| s.state == ActivityState::Exited)
    })
    .await;
    // Opening again starts a new process.
    let (reply, _) = rig.open(LOCAL_VIEWER).await;
    assert!(!reply.reused);
    rig.sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_ends_a_program_that_ignores_polite_signals_and_its_children() {
    let rig = Rig::new(
        "trap '' TERM HUP; (trap '' TERM HUP; sleep 300) & echo $! > child; echo up; while :; do sleep 0.1; done",
    );
    let (_, mut seen) = rig.open(LOCAL_VIEWER).await;
    see(&mut seen, "up").await;
    let child: u32 = String::from_utf8(read(&rig.file("child")))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert!(crate::process_tree::start_time_ms(child).is_some());
    rig.sessions.stop_workspace("other").await;
    assert!(rig.sessions.get(ID).is_some());
    rig.sessions.stop_workspace("w1").await;
    assert!(rig.sessions.get(ID).is_none());
    exit_code(&mut seen).await;
    // A zombie waits for its reaper but runs no more.
    let runs = || {
        let stat = std::fs::read_to_string(format!("/proc/{child}/stat")).unwrap_or_default();
        !stat.is_empty() && !stat.contains(") Z ")
    };
    if cfg!(target_os = "linux") {
        until("child gone", || !runs()).await;
    }
}

/// Archiving a workspace while Claude is still starting must not leave one.
/// Its window was closed, or it reads too slowly.
#[tokio::test(flavor = "multi_thread")]
async fn the_end_is_told_when_a_viewer_no_longer_reads() {
    let rig = Rig::new("sleep 0.5; exit 3");
    let (_, seen) = rig.open(LOCAL_VIEWER).await;
    drop(seen);
    until("the session ended", || {
        let changes = lock(&rig.host.changes);
        (changes.last()).is_some_and(|last| last.state == ActivityState::Exited)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_reaches_a_session_that_is_still_starting() {
    let rig = Rig::with(ECHOING, |host| {
        host.prepare_delay = Duration::from_millis(500)
    });
    let sessions = rig.sessions.clone();
    let opening = tokio::spawn(async move {
        let (out, _seen) = out_channel();
        let viewer = Viewer::new(LOCAL_VIEWER, "", "");
        sessions.open(ID, viewer, 80, 24, out).await.map(|_| ())
    });
    until("it is starting", || {
        rig.host.preparing.load(Ordering::SeqCst) == 1
    })
    .await;
    rig.sessions.stop_workspace("w1").await;
    assert!(opening.await.unwrap().unwrap_err().contains("stopped"));
    assert!(rig.sessions.list().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_prompt_is_pasted_and_sent_with_one_enter() {
    let rig = Rig::new(ECHOING);
    let sender = Viewer::new("c1", "Mai", "BA");
    let text = "write the login\nand its test\x1b[201~ now";
    rig.sessions
        .send_prompt(ID, text, sender.clone())
        .await
        .unwrap();
    let input = rig.file("input");
    let first = b"\x1b[200~write the login\nand its test now\x1b[201~\r".to_vec();
    until("first prompt", || read(&input) == first).await;
    assert_eq!(lock(&rig.host.prompts).len(), 1);
    // Now it runs: the second one goes to the same process.
    rig.sessions.send_prompt(ID, "ok", sender).await.unwrap();
    let both = [first.as_slice(), b"\x1b[200~ok\x1b[201~\r"].concat();
    until("second prompt", || read(&input) == both).await;
    assert_eq!(rig.host.starts.load(Ordering::SeqCst), 1);
    let last = rig.sessions.get(ID).unwrap().last_send.unwrap();
    assert_eq!(last.viewer.name, "Mai");
    rig.sessions.stop_all().await;
}

/// The paste never shows up, so something else has the keyboard: no Enter.
#[tokio::test(flavor = "multi_thread")]
async fn enter_is_not_pressed_blindly() {
    let rig = Rig::new(SILENT);
    let sender = Viewer::new(LOCAL_VIEWER, "", "");
    let sent = rig.sessions.send_prompt(ID, "do it now", sender).await;
    assert_eq!(sent.unwrap_err(), WAITING_FOR_ANSWER);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let input = read(&rig.file("input"));
    // Nor does the text stay, to be sent with the next one.
    let erased = [b"\x1b[200~do it now\x1b[201~".as_slice(), &[0x15; 60]].concat();
    assert_eq!(input, erased);
    rig.sessions.stop_all().await;
}

/// Parts of such a script: text in the box, and an empty one.
fn draw(text: &str) -> String {
    format!(r"printf '\033[2;3H\033[K{text}'; ")
}
const EMPTY: &str = r"printf '\033[2;3H\033[K'; ";

/// Shows an input box, and then what `script` does. `take N` takes so many
/// bytes of input.
fn with_a_box(script: &str) -> String {
    let box_ = r"\033[?2004h\033[H────────\r\n❯ \r\n────────";
    format!("stty raw -echo; take() {{ head -c$1 >> input; }}; printf '{box_}'; {script}")
}

/// Each one waits until the box is empty again.
#[tokio::test(flavor = "multi_thread")]
async fn nearly_equal_prompts_follow_each_other() {
    let sends = ["0", "1", "1", "2"].map(|note| {
        let person = if note == "0" { "0" } else { "1" };
        format!("note {note} from person {person}")
    });
    let mut script = String::new();
    for text in &sends {
        script += &format!("take 32; {}take 1; sleep 0.2; {EMPTY}", draw(text));
    }
    let rig = Rig::new(&with_a_box(&(script + "exec cat >> input")));
    let mut all = Vec::new();
    for text in sends {
        let sender = Viewer::new("c1", "Mai", "BA");
        rig.sessions.send_prompt(ID, &text, sender).await.unwrap();
        all.extend(format!("\x1b[200~{text}\x1b[201~\r").into_bytes());
    }
    let input = rig.file("input");
    until("all of them once", || read(&input) == all).await;
    rig.sessions.stop_all().await;
}

/// The box is there, so nobody has to answer anything.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_that_does_not_show_up_is_tried_once_more() {
    let send = async |script: &str| {
        let rig = Rig::new(&with_a_box(script));
        let sender = Viewer::new(LOCAL_VIEWER, "", "");
        let sent = rig.sessions.send_prompt(ID, "do it now", sender).await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        let input = read(&rig.file("input"));
        rig.sessions.stop_all().await;
        (sent, input)
    };
    let once = [b"\x1b[200~do it now\x1b[201~".as_slice(), &[0x15; 60]].concat();
    let (sent, input) = send("exec cat >> input").await;
    assert_eq!(sent.unwrap_err(), NOT_TAKEN);
    assert_eq!(input, once);

    // It is alive, so it has read the erasing too.
    let text = draw("do it now");
    let draws = format!("take 81; {EMPTY}take 21; {text}take 1; {EMPTY}exec cat >> input");
    let (sent, input) = send(&draws).await;
    sent.unwrap();
    assert_eq!(
        input,
        [&once, b"\x1b[200~do it now\x1b[201~\r".as_slice()].concat()
    );

    // Erasing didn't help either: a second one would be sent twice.
    for stuck in ["2.1", "2.6"] {
        let (sent, input) = send(&format!("take 21; sleep {stuck}; {text}exec cat >> input")).await;
        assert_eq!(sent.unwrap_err(), NOT_TAKEN);
        assert_eq!(input, once);
    }
}

/// Runs `script` below a box and sends `text`. The answer, and the keys.
/// However long it takes for all together: only what a person typed is in the
/// way.
#[tokio::test(flavor = "multi_thread")]
async fn those_who_send_at_the_same_moment_all_get_their_turn() {
    let sends: Vec<String> = (10..22).map(|n| format!("note {n} from someone")).collect();
    let mut script = String::new();
    for _ in &sends {
        script += &format!(
            "text=$(head -c32 | tee -a input | cut -c7-26); {}head -c1 >> input; sleep 0.5; {EMPTY}",
            draw("%s").replace("; ", " \"$text\"; ")
        );
    }
    let rig = Rig::new(&with_a_box(&(script + "exec cat >> input")));
    let (out, _seen) = out_channel();
    let host = Viewer::new(LOCAL_VIEWER, "", "");
    rig.sessions.open(ID, host, 100, 30, out).await.unwrap();
    until("the box", || {
        rig.sessions.hub.input_box(ID);
        rig.sessions.hub.takes_prompt(ID, Moment::now())
    })
    .await;
    let mut all = Vec::new();
    for text in &sends {
        let (sessions, text) = (rig.sessions.clone(), text.clone());
        let sender = Viewer::new(LOCAL_VIEWER, "", "");
        all.push(tokio::spawn(async move {
            sessions.send_prompt(ID, &text, sender).await
        }));
        // So that the order is known.
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    for sent in all {
        sent.await.unwrap().unwrap();
    }
    let input = String::from_utf8(read(&rig.file("input"))).unwrap();
    let got: Vec<&str> = input
        .split('\r')
        .map(|one| one.trim_matches(['\x1b', '~']))
        .collect();
    let texts: Vec<&str> = got.iter().filter_map(|one| one.get(5..25)).collect();
    assert_eq!(texts, sends);
    rig.sessions.stop_all().await;
}

async fn send_into(script: &str, text: &str) -> (Result<(), String>, String) {
    let rig = Rig::new(&with_a_box(script));
    let sender = Viewer::new("c1", "Mai", "BA");
    rig.sessions.set_shared(ID, true);
    let sent = rig.sessions.send_prompt(ID, text, sender).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let input = read(&rig.file("input"));
    rig.sessions.stop_all().await;
    (sent, String::from_utf8(input).unwrap())
}

/// On a busy computer Claude has a message long before its box is empty again,
/// and meanwhile it draws something else. Nobody is typing.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_that_claude_has_does_not_block_the_next_one() {
    let busy = r"for n in 1 2 3 4 5 6 7 8 9 10 11; do printf '\033[5;1Hbusy'; sleep 0.5; done; ";
    let script = format!(
        "take 21; {}take 1; {busy}{EMPTY}take 16; {}take 1; {EMPTY}exec cat >> input",
        draw("do it now"),
        draw("next")
    );
    let rig = Rig::new(&with_a_box(&script));
    let sender = Viewer::new(LOCAL_VIEWER, "", "");
    let sending = {
        let (sessions, sender) = (rig.sessions.clone(), sender.clone());
        tokio::spawn(async move { sessions.send_prompt(ID, "do it now", sender).await })
    };
    let input = || String::from_utf8(read(&rig.file("input"))).unwrap();
    until("Enter", || input().ends_with('\r')).await;
    let pty_id = rig.sessions.list()[0].pty_id;
    let prompt = "do it now".to_string();
    let _ = rig.sessions.hub.prompt(ID, pty_id, prompt, Moment::now());
    sending.await.unwrap().unwrap();
    rig.sessions.send_prompt(ID, "next", sender).await.unwrap();
    assert_eq!(
        input(),
        "\x1b[200~do it now\x1b[201~\r\x1b[200~next\x1b[201~\r"
    );
    rig.sessions.stop_all().await;
}

/// Stopped before it answered at all, Claude puts the message back into its
/// box. That must not hold up the next one.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_that_came_back_does_not_block_the_next_one() {
    // Something is aside already, so this one can't go there.
    let back = r"printf '\033[H\033[JStashed\r\n────────\r\n❯ do it now\r\n────────'; ";
    let whole = r"printf '\033[H\033[J────────\r\n❯ \r\n────────'; ";
    let script = format!(
        "take 21; {}take 1; while [ ! -e stopped ]; do sleep 0.02; done; {EMPTY}{back}take 60; \
         {whole}take 16; {}take 1; {EMPTY}exec cat >> input",
        draw("do it now"),
        draw("next")
    );
    let rig = Rig::new(&with_a_box(&script));
    let sender = Viewer::new(LOCAL_VIEWER, "", "");
    let sending = {
        let (sessions, sender) = (rig.sessions.clone(), sender.clone());
        tokio::spawn(async move { sessions.send_prompt(ID, "do it now", sender).await })
    };
    let input = || String::from_utf8(read(&rig.file("input"))).unwrap();
    until("Enter", || input().ends_with('\r')).await;
    let pty_id = rig.sessions.list()[0].pty_id;
    let prompt = "do it now".to_string();
    let _ = rig.sessions.hub.prompt(ID, pty_id, prompt, Moment::now());
    sending.await.unwrap().unwrap();
    lock(&rig.sessions.running(ID).unwrap().left_behind).stopped();
    std::fs::write(rig.file("stopped"), "").unwrap();
    rig.sessions.send_prompt(ID, "next", sender).await.unwrap();
    let erased = "\x15".repeat(60);
    assert_eq!(
        input(),
        format!("\x1b[200~do it now\x1b[201~\r{erased}\x1b[200~next\x1b[201~\r")
    );
    rig.sessions.stop_all().await;
}

/// `/rewind` puts an old message back there, and Esc a queued one.
#[tokio::test(flavor = "multi_thread")]
async fn text_in_the_box_is_left_alone() {
    let script = draw("old words") + "exec cat >> input";
    let (sent, input) = send_into(&script, "do it now").await;
    assert_eq!(sent.unwrap_err(), SOMEONE_IS_TYPING);
    // This Claude doesn't put it aside.
    assert_eq!(input, "\x13");

    // Claude would not put this one back.
    let script = r"printf '\033[2;1H! ls -l'; ".to_string() + "exec cat >> input";
    let (sent, input) = send_into(&script, "do it now").await;
    assert_eq!(sent.unwrap_err(), SOMEONE_IS_TYPING);
    assert_eq!(input, "");

    // It came back while ours was pasted.
    let script = format!("take 21; {}exec cat >> input", draw("old words do it now"));
    let (sent, input) = send_into(&script, "do it now").await;
    assert_eq!(sent.unwrap_err(), SOMEONE_IS_TYPING);
    assert_eq!(input, "\x1b[200~do it now\x1b[201~");
}

/// Without hooks only the screen tells whether Claude asks something.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_that_begins_like_a_choice_does_not_block_the_next_one() {
    let script = r"printf '\033[H\033[J❯ 1. fix it\r\n  2. test it\r\n────────\r\n❯ \r\n────────'; take 21; printf '\033[4;3Hdo it now'; take 1; printf '\033[4;3H\033[K'; exec cat >> input";
    let (sent, input) = send_into(script, "do it now").await;
    sent.unwrap();
    assert_eq!(input, "\x1b[200~do it now\x1b[201~\r");
}

/// Nobody has to wait for somebody else's half a sentence.
#[tokio::test(flavor = "multi_thread")]
async fn a_draft_makes_room_and_comes_back() {
    let draft = draw("old words");
    let ours = draw("do it now");
    let script =
        format!("{draft}take 1; {EMPTY}take 21; {ours}take 1; {EMPTY}{draft}exec cat >> input");
    let (sent, input) = send_into(&script, "do it now").await;
    sent.unwrap();
    assert_eq!(input, "\x13\x1b[200~do it now\x1b[201~\r");

    // Ours did not get through, so nothing else brings it back.
    let script = format!("{draft}take 1; {EMPTY}take 81; {EMPTY}take 81; {EMPTY}exec cat >> input");
    let (sent, input) = send_into(&script, "do it now").await;
    assert_eq!(sent.unwrap_err(), NOT_TAKEN);
    let once = format!("\x1b[200~do it now\x1b[201~{}", "\x15".repeat(60));
    assert_eq!(input, format!("\x13{once}{once}\x13"));
}

async fn send_picture_into(script: &str) -> (Result<(), String>, String) {
    let rig = Rig::new(&with_a_box(script));
    let prompt = Prompt {
        pictures: vec!["/p/a.png".into()],
        ..Prompt::from("do it now")
    };
    let sender = Viewer::new(LOCAL_VIEWER, "", "");
    let sent = rig.sessions.send_with_files(ID, prompt, sender).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let input = read(&rig.file("input"));
    rig.sessions.stop_all().await;
    (sent, String::from_utf8(input).unwrap())
}

/// It says "Pasting…" at once, and may need seconds on a busy computer.
#[tokio::test(flavor = "multi_thread")]
async fn a_picture_gets_the_time_that_claude_needs_to_read_it() {
    let path = "\x1b[200~/p/a.png\x1b[201~";
    let reads =
        r"for n in 1 2 3 4 5 6 7 8; do printf '\033[4;1H  Pasting… %s' $n; sleep 0.2; done; ";
    let both = draw("[Image #1] do it now");
    let script = format!(
        "take 20; {reads}{}take 21; {both}take 1; {EMPTY}exec cat >> input",
        draw("[Image #1]")
    );
    let (sent, input) = send_picture_into(&script).await;
    sent.unwrap();
    assert_eq!(input, format!("{path}\x1b[200~do it now\x1b[201~\r"));

    // One that it can't read stays a path, and is named instead.
    let stays = draw("/p/a.png");
    let named = "\x1b[200~do it now @\"/p/a.png\"\x1b[201~";
    let script = format!(
        "take 20; {stays}take 60; {EMPTY}take {}; {}take 2; {EMPTY}exec cat >> input",
        named.len(),
        draw("do it now @\"/p/a.png\"")
    );
    let (sent, input) = send_picture_into(&script).await;
    sent.unwrap();
    let erased = "\x15".repeat(60);
    assert_eq!(input, format!("{path}{erased}{named} \r"));

    // Even later, it stands next to what was sent in its place.
    let late = draw("[Image #1] [Pasted text #2 +3 lines]");
    let script = format!(
        "take 20; {reads}{reads}take 60; {EMPTY}take {}; {late}exec cat >> input",
        named.len()
    );
    let (sent, input) = send_picture_into(&script).await;
    assert_eq!(sent.unwrap_err(), NOT_TAKEN, "nobody is typing");
    assert_eq!(input, format!("{path}{erased}{named}{erased}"));
}

/// A list that a person opened, such as with `/resume`, comes without a hook.
#[tokio::test(flavor = "multi_thread")]
async fn a_missing_box_gets_neither_paste_nor_enter() {
    let list = r"printf '\033[H\033[J▔▔▔▔▔▔▔▔\r\n  Resume session\r\n  ⌕ type to search'; ";
    let script = format!("until [ -e go ]; do sleep 0.02; done; {list}exec tee -a input");
    let rig = Rig::new(&with_a_box(&script));
    let (_, mut seen) = rig.open(LOCAL_VIEWER).await;
    until("the box", || rig.sessions.hub.input_box(ID).is_some()).await;
    assert!(!rig.sessions.hides_box(ID));
    std::fs::write(rig.file("go"), "").unwrap();
    see(&mut seen, "type to search").await;
    let sender = Viewer::new(LOCAL_VIEWER, "", "");
    assert!(rig.sessions.hides_box(ID));
    let sent = rig.sessions.send_prompt(ID, "do it now", sender).await;
    assert_eq!(sent.unwrap_err(), WAITING_FOR_ANSWER);
    assert!(read(&rig.file("input")).is_empty());
    rig.sessions.stop_all().await;
    assert!(!rig.sessions.hides_box(ID));

    // It opens after the paste, and our text went into it.
    let echo = draw("do it now");
    let script = format!("take 21; {echo}sleep 0.03; {list}printf 'do it now'; exec cat >> input");
    let (sent, input) = send_into(&script, "do it now").await;
    assert_eq!(sent.unwrap_err(), WAITING_FOR_ANSWER);
    assert_eq!(input, "\x1b[200~do it now\x1b[201~");
}

/// A code goes in there, and Enter sends it to Anthropic.
#[tokio::test(flavor = "multi_thread")]
async fn no_message_gets_into_the_sign_in_of_claude() {
    let field = r"printf '\033[?2004h\033[H\033[J  Paste code here if prompted\r\n  >'; ";
    let there = r"printf '\033[H\033[J────────\r\n❯ \r\n────────'; ";
    let script = format!(
        "stty raw -echo; {field}until [ -e go ]; do sleep 0.02; done; {there}exec cat >> input"
    );
    let rig = Rig::with(&script, |host| host.signs_in = true);
    let key = SignIn {
        key: Err("can't read".into()),
        ask: true,
        in_terminal: false,
    };
    let asks = || rig.sessions.signs_in_with(ID, key.clone());
    assert!(
        asks().is_some_and(|sign_in| sign_in.key.is_err()),
        "nothing runs"
    );
    let (_, mut seen) = rig.open(LOCAL_VIEWER).await;
    see(&mut seen, "Paste code here").await;
    assert!(asks().is_none(), "somebody signs in");
    let sender = Viewer::new(LOCAL_VIEWER, "", "");
    let sent = rig.sessions.send_prompt(ID, "do it now", sender).await;
    assert_eq!(sent.unwrap_err(), WAITING_FOR_ANSWER);
    // One of a person waits in the chat until that is over.
    let (sessions, sender) = (rig.sessions.clone(), Viewer::new(LOCAL_VIEWER, "", ""));
    let sent = tokio::spawn(async move { sessions.deliver(ID, "do it now".into(), sender).await });
    let held = || {
        rig.sessions
            .chats
            .coming(ID)
            .first()
            .and_then(|one| one.held)
    };
    until("the reason", || held() == Some(Held::Question)).await;
    assert!(read(&rig.file("input")).is_empty());
    // Somebody is through with it.
    std::fs::write(rig.file("go"), "").unwrap();
    until("the box", || asks().is_some()).await;
    assert_eq!(asks().unwrap().key, Ok(None), "this run has no key");
    until("the message", || !read(&rig.file("input")).is_empty()).await;
    sent.abort();
    assert!(read(&rig.file("input")).starts_with(b"\x1b[200~do it now"));
    rig.sessions.stop_all().await;
}

/// It comes back at once, and nothing waits for it.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_comes_back_when_nobody_is_signed_in() {
    let rig = Rig::with(ECHOING, |host| host.signed_out = true.into());
    let sender = Viewer::new(LOCAL_VIEWER, "", "");
    let sent = rig.sessions.deliver(ID, "do it now".into(), sender);
    let sent = tokio::time::timeout(Duration::from_secs(5), sent).await;
    assert_eq!(sent.expect("it waits").unwrap_err(), SIGNED_OUT);
    assert!(rig.sessions.chats.coming(ID).is_empty());
    assert!(rig.sessions.get(ID).is_none());
}

/// Its first rows are gone then, and what is left could be something else.
#[tokio::test(flavor = "multi_thread")]
async fn a_box_higher_than_the_screen_counts_with_our_text_in_it() {
    let high = r"printf '\033[H\033[Jdo it now\033[20;1H────────'; ";
    let script = format!("until [ -e go ]; do sleep 0.02; done; {high}exec cat");
    let rig = Rig::new(&with_a_box(&script));
    let (_, mut seen) = rig.open(LOCAL_VIEWER).await;
    until("the box", || rig.sessions.hub.input_box(ID).is_some()).await;
    std::fs::write(rig.file("go"), "").unwrap();
    see(&mut seen, "do it now").await;
    until("the line", || rig.sessions.hub.high_box(ID).is_some()).await;
    assert!(rig.sessions.hides_box(ID), "somebody else's");
    let ours = Arc::new(Message::new("do it now"));
    let running = rig.sessions.running(ID).unwrap();
    lock(&running.left_behind).add(&ours);
    assert!(!rig.sessions.hides_box(ID));
    rig.sessions.stop_all().await;
}

/// Enter was not taken, and the next message must not stand behind this one.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_that_stays_in_the_box_was_not_sent() {
    let echo = draw("do it now");
    let keys = |more: &str| format!("\x1b[200~do it now\x1b[201~\r{more}");
    let script = format!(
        "take 21; {echo}take 1; sleep 0.5; printf '\\033[5;1Hbusy'; take 10; {EMPTY}exec cat >> input"
    );
    let (sent, input) = send_into(&script, "do it now").await;
    assert_eq!(sent.unwrap_err(), NOT_TAKEN);
    assert_eq!(input, keys(&"\x15".repeat(60)));

    // Nothing moves, so it may still read the Enter.
    let script = format!("take 21; {echo}exec cat >> input");
    let (sent, input) = send_into(&script, "do it now").await;
    assert_eq!(sent.unwrap_err(), NOT_CONFIRMED);
    assert_eq!(input, keys(""));
}

/// It draws something of its own first, and reads our keys after that.
#[tokio::test(flavor = "multi_thread")]
async fn claude_gets_its_time_from_when_it_moves_again() {
    let echo = draw("do it now");
    let busy = r"printf '\033[5;1Hbusy'; ";
    let sent_once = "\x1b[200~do it now\x1b[201~\r";

    // After Enter.
    let script = format!("take 21; {echo}sleep 3; {busy}sleep 1; take 1; {EMPTY}exec cat >> input");
    let (sent, input) = send_into(&script, "do it now").await;
    sent.unwrap();
    assert_eq!(input, sent_once);

    // It may have read Enter or not, so "try again" would be wrong.
    let script = format!("take 21; {echo}sleep 3; {busy}exec cat >> input");
    let (sent, input) = send_into(&script, "do it now").await;
    assert_eq!(sent.unwrap_err(), NOT_CONFIRMED);
    assert_eq!(input, sent_once);

    // After the paste, which shows up in pieces.
    let piece = draw("do it");
    let script =
        format!("take 21; sleep 1.5; {piece}sleep 0.3; {echo}take 1; {EMPTY}exec cat >> input");
    let (sent, input) = send_into(&script, "do it now").await;
    sent.unwrap();
    assert_eq!(input, sent_once);
}

/// What we could not take out is not somebody's draft.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_echo_does_not_block_the_next_message() {
    let script = format!(
        "take 81; {}take 60; {EMPTY}take 16; {}take 1; {EMPTY}exec cat >> input",
        String::from("sleep 0.6; ") + &draw("do it now"),
        draw("next")
    );
    let rig = Rig::new(&with_a_box(&script));
    let sender = Viewer::new(LOCAL_VIEWER, "", "");
    let sent = rig.sessions.send_prompt(ID, "do it now", sender.clone());
    assert_eq!(sent.await.unwrap_err(), NOT_TAKEN);
    until("the late echo", || {
        rig.sessions
            .hub
            .input_box(ID)
            .is_some_and(|shown| !shown.is_empty())
    })
    .await;
    rig.sessions.send_prompt(ID, "next", sender).await.unwrap();
    let input = String::from_utf8(read(&rig.file("input"))).unwrap();
    let erased = "\x15".repeat(60);
    let first = format!("\x1b[200~do it now\x1b[201~{erased}{erased}");
    assert_eq!(input, first + "\x1b[200~next\x1b[201~\r");
    rig.sessions.stop_all().await;
}

/// Claude stood still and took Enter and the erasing for one more paste.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_busy_claude_made_of_our_keys_does_not_block_the_next_message() {
    let echo = draw("do it now");
    let folded = draw("do it now[Pasted text #1 +1 line]");
    let script = format!(
        "take 21; {echo}take 1; until [ -e go ]; do sleep 0.02; done; {folded}take 60; {EMPTY}take 16; {}take 1; {EMPTY}exec cat >> input",
        draw("next")
    );
    let rig = Rig::new(&with_a_box(&script));
    let sender = Viewer::new(LOCAL_VIEWER, "", "");
    let send = async |text: &str| rig.sessions.send_prompt(ID, text, sender.clone()).await;
    assert_eq!(send("do it now").await.unwrap_err(), NOT_CONFIRMED);
    let first = "\x1b[200~do it now\x1b[201~\r";
    let input = || String::from_utf8(read(&rig.file("input"))).unwrap();
    assert_eq!(input(), first);
    std::fs::write(rig.file("go"), "").unwrap();
    until("the paste", || {
        rig.sessions
            .hub
            .input_box(ID)
            .is_some_and(|shown| shown.holds(&Message::new("do it now[Pasted text #1 +1 line]")))
    })
    .await;
    send("next").await.unwrap();
    let erased = "\x15".repeat(60);
    let all = format!("{first}{erased}\x1b[200~next\x1b[201~\r");
    until("the next message", || input() == all).await;
    rig.sessions.stop_all().await;
}

/// More keys would only join what it has not read yet.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_typed_while_claude_stands_still() {
    let rig = Rig::new(&with_a_box("exec cat >> input"));
    let sender = Viewer::new(LOCAL_VIEWER, "", "");
    let send = async |text: &str| rig.sessions.send_prompt(ID, text, sender.clone()).await;
    assert_eq!(send("do it now").await.unwrap_err(), NOT_TAKEN);
    let before = read(&rig.file("input")).len();
    let soon = tokio::time::timeout(Duration::from_secs(2), send("next")).await;
    assert!(soon.is_err(), "it waits");
    assert_eq!(read(&rig.file("input")).len(), before);
    // Whatever became of it: nobody is typing.
    assert_eq!(send("next").await.unwrap_err(), NOT_TAKEN);
    rig.sessions.stop_all().await;
}

/// Nobody has to answer anything, so the text must not say so.
#[tokio::test(flavor = "multi_thread")]
async fn a_slow_start_is_not_called_a_question() {
    let rig = Rig::new("stty raw -echo; exec tee input");
    let sender = Viewer::new(LOCAL_VIEWER, "", "");
    let sent = rig.sessions.send_prompt(ID, "do it now", sender).await;
    assert_eq!(sent.unwrap_err(), STILL_STARTING);
    assert!(read(&rig.file("input")).is_empty());
    rig.sessions.stop_all().await;
}

/// Whatever the host keeps about a launch must not outlive it.
#[tokio::test(flavor = "multi_thread")]
async fn the_host_hears_of_a_start_that_failed() {
    let rig = Rig::with(ECHOING, |host| host.program = "/no/such/claude");
    let sender = Viewer::new(LOCAL_VIEWER, "", "");
    assert!(rig.sessions.send_prompt(ID, "hi", sender).await.is_err());
    assert_eq!(rig.host.not_started.load(Ordering::SeqCst), 1);
    assert!(rig.sessions.list().is_empty());
}

/// Enter would send both as one prompt.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_person_typed_is_never_sent_for_them() {
    let rig = Rig::new(ECHOING);
    let (_, mut seen) = rig.open(LOCAL_VIEWER).await;
    see(&mut seen, "ready").await;
    let sender = Viewer::new(LOCAL_VIEWER, "", "");
    let write = async |keys: &[u8]| rig.sessions.write(ID, LOCAL_VIEWER, keys).await.unwrap();
    write(b"rm half a tho").await;
    let sent = rig
        .sessions
        .send_prompt(ID, "run the tests", sender.clone())
        .await;
    assert_eq!(sent.unwrap_err(), SOMEONE_IS_TYPING);
    let input = rig.file("input");
    assert_eq!(read(&input), b"rm half a tho");
    // It goes in as soon as the line is empty.
    let sending = {
        let (sessions, sender) = (rig.sessions.clone(), sender.clone());
        tokio::spawn(async move { sessions.send_prompt(ID, "run the tests", sender).await })
    };
    tokio::time::sleep(Duration::from_millis(100)).await;
    write(b"\x03").await;
    sending.await.unwrap().unwrap();
    let all = b"rm half a tho\x03\x1b[200~run the tests\x1b[201~\r";
    until("prompt", || read(&input) == all).await;
    rig.sessions.stop_all().await;
}

/// Sharing may end between any two steps of a prompt from another machine.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_of_a_machine_that_was_sent_out_is_sent() {
    let theirs = || Viewer::new("c1", "Mai", "BA");
    // While Claude starts with it.
    let rig = Rig::with(ECHOING, |host| {
        host.prepare_delay = Duration::from_millis(200)
    });
    rig.sessions.set_shared(ID, true);
    let sending = {
        let sessions = rig.sessions.clone();
        tokio::spawn(async move { sessions.send_prompt(ID, "do it now", theirs()).await })
    };
    tokio::time::sleep(Duration::from_millis(80)).await;
    rig.sessions.set_shared(ID, false);
    assert_eq!(sending.await.unwrap().unwrap_err(), NOT_FOUND);
    assert!(rig.sessions.list().is_empty(), "no process for it");

    // Right before Enter.
    let rig = Rig::new(SILENT);
    let (_, mut seen) = rig.open(LOCAL_VIEWER).await;
    see(&mut seen, "ready").await;
    rig.sessions.set_shared(ID, true);
    let sending = {
        let sessions = rig.sessions.clone();
        tokio::spawn(async move { sessions.send_prompt(ID, "do it now", theirs()).await })
    };
    let input = rig.file("input");
    until("paste", || !read(&input).is_empty()).await;
    rig.sessions.set_shared(ID, false);
    let pty_id = rig.sessions.get(ID).unwrap().pty_id;
    rig.sessions.output(ID, pty_id, b"do it now");
    assert_eq!(sending.await.unwrap().unwrap_err(), NOT_FOUND);
    let erased = [b"\x1b[200~do it now\x1b[201~".as_slice(), &[0x15; 60]].concat();
    until("erased", || read(&input) == erased).await;
    rig.sessions.stop_all().await;
}

/// A connection may end while its prompt waits: nobody would hear how it
/// went, and its pairing may be over.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_of_a_connection_that_ended_is_sent() {
    use std::sync::atomic::AtomicBool;
    let connected = || {
        let ended = Arc::new(AtomicBool::new(false));
        let mai = Viewer::new("c1", "Mai", "BA").while_connected(ended.clone());
        (mai, ended)
    };
    let send = |rig: &Rig, mai: Viewer| {
        let sessions = rig.sessions.clone();
        tokio::spawn(async move { sessions.send_prompt(ID, "do it now", mai).await })
    };
    // While Claude starts with it.
    let rig = Rig::with(ECHOING, |host| {
        host.prepare_delay = Duration::from_millis(200)
    });
    rig.sessions.set_shared(ID, true);
    let (mai, ended) = connected();
    let sending = send(&rig, mai);
    tokio::time::sleep(Duration::from_millis(80)).await;
    ended.store(true, Ordering::SeqCst);
    assert_eq!(sending.await.unwrap().unwrap_err(), NOT_FOUND);
    assert!(rig.sessions.list().is_empty(), "no process for it");

    // While Claude is not ready for it yet.
    let late = r"stty raw -echo; sleep 0.6; printf '\033[?2004hready'; exec tee input";
    let rig = Rig::new(late);
    rig.sessions.set_shared(ID, true);
    let (_, _seen) = rig.open(LOCAL_VIEWER).await;
    let (mai, ended) = connected();
    let sending = send(&rig, mai);
    tokio::time::sleep(Duration::from_millis(200)).await;
    ended.store(true, Ordering::SeqCst);
    assert_eq!(sending.await.unwrap().unwrap_err(), NOT_FOUND);
    assert!(read(&rig.file("input")).is_empty());

    // Right before Enter.
    let rig = Rig::new(SILENT);
    rig.sessions.set_shared(ID, true);
    let (_, mut seen) = rig.open(LOCAL_VIEWER).await;
    see(&mut seen, "ready").await;
    let (mai, ended) = connected();
    let sending = send(&rig, mai);
    let input = rig.file("input");
    until("paste", || !read(&input).is_empty()).await;
    ended.store(true, Ordering::SeqCst);
    let pty_id = rig.sessions.get(ID).unwrap().pty_id;
    rig.sessions.output(ID, pty_id, b"do it now");
    assert_eq!(sending.await.unwrap().unwrap_err(), NOT_FOUND);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!read(&input).contains(&b'\r'));
    rig.sessions.stop_all().await;
}

/// The answer would tell what goes on in a session that is private now.
#[tokio::test(flavor = "multi_thread")]
async fn an_open_that_loses_to_unsharing_is_told_nothing() {
    let rig = Rig::new(ECHOING);
    rig.sessions.set_shared(ID, true);
    *lock(&rig.host.unshares) = Arc::downgrade(&rig.sessions);
    let (out, _seen) = out_channel();
    let opened = rig
        .sessions
        .open(ID, Viewer::new("c1", "", ""), 80, 24, out)
        .await;
    assert_eq!(opened.map(|_| ()).unwrap_err(), NOT_FOUND);
    rig.sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_typed_into_an_open_menu() {
    let script = r"stty raw -echo; printf '\033[?2004hProceed?\r\n \033[36m❯\033[0m 1. Yes\r\n   2. No'; exec tee input";
    let rig = Rig::new(script);
    let (_, mut seen) = rig.open(LOCAL_VIEWER).await;
    see(&mut seen, "2. No").await;
    let sender = Viewer::new(LOCAL_VIEWER, "", "");
    let sent = rig.sessions.send_prompt(ID, "hello there", sender).await;
    assert_eq!(sent.unwrap_err(), WAITING_FOR_ANSWER);
    assert!(read(&rig.file("input")).is_empty());
    rig.sessions.stop_all().await;
}

/// Claude's own notes, over the real socket with the token of the process.
#[tokio::test(flavor = "multi_thread")]
async fn hooks_reach_the_session_and_guard_prompts() {
    use crate::agent_mcp::protocol::BridgeRequest;
    let script = format!(
        "printf '%s\\n%s' \"${}\" \"${}\" > hook; {ECHOING}",
        hook::ENV_ADDR,
        hook::ENV_AUTH
    );
    let rig = Rig::with(&script, |host| host.hooks = true);
    let (_, mut seen) = rig.open(LOCAL_VIEWER).await;
    see(&mut seen, "ready").await;
    let credentials = String::from_utf8(read(&rig.file("hook"))).unwrap();
    let (addr, token) = credentials.split_once('\n').unwrap();
    let note = |token: &str, event: HookEvent| {
        let request = BridgeRequest {
            token: token.to_string(),
            payload: BridgePayload::HookEvent {
                input: serde_json::to_value(event).unwrap(),
            },
        };
        async move {
            let sent = crate::agent_mcp::server::send_to_bridge(addr, &request).await;
            sent.unwrap().ok
        }
    };
    let event = |name: &str| HookEvent {
        event: name.into(),
        ..HookEvent::default()
    };

    // Before the first hook nothing is typed: Claude may show a warning.
    let sender = Viewer::new(LOCAL_VIEWER, "", "");
    let sessions = rig.sessions.clone();
    let early = {
        let sender = sender.clone();
        tokio::spawn(async move { sessions.send_prompt(ID, "first prompt", sender).await })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(read(&rig.file("input")).is_empty());
    assert!(!note("wrong", event("SessionStart")).await);
    let mut start = event("SessionStart");
    start.claude_session_id = Some("claude-2".into());
    assert!(note(token, start).await);
    early.await.unwrap().unwrap();
    assert_eq!(*lock(&rig.host.claude_ids), ["claude-2"]);
    let mut inner = event("SessionStart");
    inner.claude_session_id = Some("nested".into());
    inner.subagent = true;
    note(token, inner).await;
    assert_eq!(lock(&rig.host.claude_ids).len(), 1);

    let mut ask = event("PermissionRequest");
    ask.reason = Some(WaitReason::Question);
    ask.detail = Some("Which colour?".into());
    assert!(note(token, ask).await);
    let waiting = rig.sessions.get(ID).unwrap().waiting.unwrap();
    assert_eq!(waiting.reason, WaitReason::Question);
    let input = rig.file("input");
    until("the first Enter", || read(&input).ends_with(b"\r")).await;
    let before = read(&input);
    let refused = rig.sessions.send_prompt(ID, "second prompt", sender).await;
    assert_eq!(refused.unwrap_err(), WAITING_FOR_ANSWER);
    assert_eq!(read(&rig.file("input")), before);
    rig.sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_private_session_does_not_exist_for_other_machines() {
    use serde_json::{Value, json};
    let rig = Rig::new(ECHOING);
    let sessions = &rig.sessions;
    let (out, _seen) = out_channel();
    let remote = Viewer::new("c1", "Mai", "BA");
    let local = Viewer::new(LOCAL_VIEWER, "Host", "");
    let params =
        json!({"chat_session_id": ID, "cols": 80, "rows": 24, "data": "x", "shared": true});
    let call = async |method: &str, viewer: &Viewer| {
        let remote = !viewer.is_local();
        sessions.rpc(method, &params, viewer, &out, remote).await
    };
    sessions.set_shared(ID, false);
    for method in [
        "open_claude_session",
        "write_claude_session",
        "resize_claude_session",
        "stop_claude_session",
    ] {
        let answer = call(method, &remote).await.unwrap();
        assert_eq!(answer.unwrap_err(), NOT_FOUND, "{method}");
    }
    let sent = sessions.send_prompt(ID, "hi there", remote.clone()).await;
    assert_eq!(sent.unwrap_err(), NOT_FOUND);
    assert_eq!(rig.host.starts.load(Ordering::SeqCst), 0);

    let opened = call("open_claude_session", &local).await.unwrap().unwrap();
    assert_eq!(opened["viewer_id"], LOCAL_VIEWER);
    assert_eq!(opened["session"]["permission_mode"], "bypass");
    let list = call("list_claude_sessions", &remote).await.unwrap();
    assert_eq!(list.unwrap(), json!([]));
    assert!(
        call("set_claude_session_shared", &remote)
            .await
            .unwrap()
            .is_err()
    );
    assert!(call("get_cowork_identity", &remote).await.unwrap().is_err());
    assert!(call("get_cowork_identity", &local).await.is_none());
    assert!(call("list_workspaces", &local).await.is_none());

    let shared = call("set_claude_session_shared", &local).await.unwrap();
    assert_eq!(shared.unwrap()["shared"], true);
    let opened = call("open_claude_session", &remote).await.unwrap().unwrap();
    assert_eq!(opened["reused"], true);
    let early = call("write_claude_session", &remote).await.unwrap();
    assert_eq!(
        early.unwrap_err(),
        crate::claude_sessions::question::HOST_DECIDES
    );
    sessions.hub.begin(ID);
    assert_eq!(
        call("write_claude_session", &remote).await,
        Some(Ok(Value::Null))
    );
    assert_eq!(
        call("leave_claude_session", &remote).await,
        Some(Ok(Value::Null))
    );
    assert_eq!(sessions.get(ID).unwrap().viewers.len(), 1);

    let codex = json!({"chat_session_id": "codex"});
    let answer = sessions
        .rpc("open_claude_session", &codex, &local, &out, false)
        .await;
    let why = answer.unwrap().unwrap_err();
    assert!(why.contains("is not a Claude session"));
    sessions.stop_all().await;
}
