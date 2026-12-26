//! A process that looks like Claude at work, and the transcript it writes.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::{Value, json};

use super::*;
use crate::claude_sessions::chat::{Transcript, use_title};
use crate::claude_sessions::fork::NOTHING_TO_FORK;
use crate::claude_sessions::lead::CREATED_EVENT;
use crate::claude_sessions::{
    LOCAL_VIEWER, LiveSession, NOT_FOUND, NativeCommand, PermissionMode, PtyOut, Viewer,
    out_channel,
};
use crate::db::Database;
use crate::db::test_support::{make_repo, make_workspace};

struct Host {
    dir: PathBuf,
    args: Mutex<Vec<String>>,
    changes: Mutex<Vec<LiveSession>>,
    emitted: Mutex<Vec<(String, Value)>>,
    renames: Mutex<Vec<Value>>,
}

/// Works while there is a file `works`, and says so in its title.
const SCRIPT: &str = r#"
while :; do
  if [ -e works ]; then printf '\033]0;\342\240\202 Claude\007.'
  else printf '\033]0;\342\234\263 Claude\007'; fi
  sleep 0.05
done"#;

#[async_trait::async_trait]
impl ClaudeHost for Host {
    async fn prepare(&self, _: &str, _: Option<&str>) -> Result<(String, NativeCommand), String> {
        let mut args = vec!["-c".to_string(), SCRIPT.to_string()];
        args.extend(lock(&self.args).iter().cloned());
        let command = NativeCommand {
            program: "/bin/sh".into(),
            args: args.into_iter().map(Into::into).collect(),
            cwd: self.dir.clone(),
            env: vec![("CLAUDE_CONFIG_DIR".into(), self.dir.join("config").into())],
            env_remove: Vec::new(),
            paste_prompt: None,
            permission_mode: PermissionMode::Cli,
            signs_in: false,
            other: None,
        };
        Ok(("w1".into(), command))
    }

    fn changed(&self, session: &LiveSession) {
        lock(&self.changes).push(session.clone());
    }

    fn emit(&self, event: &str, payload: Value) {
        lock(&self.emitted).push((event.to_string(), payload));
    }

    fn renamed(&self, id: &str, name: &str) {
        lock(&self.renames).push(json!({ "session_id": id, "name": name }));
    }

    fn claude_session_id(&self, id: &str, claude_id: &str) {
        let db = self.open_db().unwrap();
        db.save_chat_session_state(id, claude_id, 0).unwrap();
    }

    fn open_db(&self) -> Result<Database, String> {
        Database::open(&self.dir.join("test.db")).map_err(|e| e.to_string())
    }
}

struct Rig {
    sessions: Arc<ClaudeSessions>,
    host: Arc<Host>,
    id: String,
    _dir: tempfile::TempDir,
}

const CLAUDE_ID: &str = "c1";

impl Rig {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().canonicalize().unwrap();
        let host = Arc::new(Host {
            dir: path.clone(),
            args: Mutex::default(),
            changes: Mutex::default(),
            emitted: Mutex::default(),
            renames: Mutex::default(),
        });
        let db = host.open_db().unwrap();
        db.insert_repository(&make_repo("r1", "/r", "r")).unwrap();
        let mut workspace = make_workspace("w1", "r1", "w");
        workspace.worktree_path = Some(path.to_string_lossy().into_owned());
        db.insert_workspace(&workspace).unwrap();
        let id = db.create_chat_session("w1").unwrap().id;
        db.save_chat_session_state(&id, CLAUDE_ID, 1).unwrap();
        // Else it would be looked for in the folder of this process.
        let file = transcript(&path, CLAUDE_ID);
        db.save_claude_transcript(&id, CLAUDE_ID, &file.to_string_lossy())
            .unwrap();
        let sessions = ClaudeSessions::new(true);
        sessions.set_host(host.clone());
        Self {
            sessions,
            host,
            id,
            _dir: dir,
        }
    }

    fn write(&self, claude_id: &str, rows: &[Value]) {
        let path = transcript(&self.host.dir, claude_id);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut file = std::fs::File::options();
        let mut file = file.create(true).append(true).open(path).unwrap();
        for row in rows {
            writeln!(file, "{row}").unwrap();
        }
    }

    async fn open(&self, id: &str) -> tokio::sync::mpsc::Receiver<PtyOut> {
        let (out, seen) = out_channel();
        self.sessions.open(id, me(), 80, 24, out).await.unwrap();
        self.sessions.hub.sending(id, "x", &me(), Moment::now());
        seen
    }

    fn works(&self, works: bool) {
        let file = self.host.dir.join("works");
        match works {
            true => std::fs::write(file, "").unwrap(),
            false => std::fs::remove_file(file).unwrap(),
        }
    }

    fn told(&self) -> Vec<Value> {
        let emitted = lock(&self.host.emitted);
        let ours = emitted.iter().filter(|(event, _)| event == OVERVIEW_EVENT);
        ours.map(|(_, payload)| payload.clone()).collect()
    }
}

fn transcript(dir: &Path, claude_id: &str) -> PathBuf {
    let folder = dir.to_string_lossy();
    crate::agent::naming::claude_transcript_path_in(&dir.join("config"), &folder, claude_id)
}

fn me() -> Viewer {
    Viewer::new(LOCAL_VIEWER, "A", "")
}

async fn until(what: &str, ready: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready() {
        assert!(Instant::now() < deadline, "never: {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn row(n: u32, mut row: Value) -> Value {
    row["uuid"] = json!(format!("u{n}"));
    row["parentUuid"] = json!((n > 1).then(|| format!("u{}", n - 1)));
    row["timestamp"] = json!(chrono::Utc::now().to_rfc3339());
    row
}

fn asks(n: u32, text: &str) -> Value {
    let message = json!({"role": "user", "content": text});
    row(
        n,
        json!({"type": "user", "promptId": "p", "message": message}),
    )
}

fn calls(n: u32, call: &str, name: &str, input: Value) -> Value {
    let tool = json!({"type": "tool_use", "id": call, "name": name, "input": input});
    let message = json!({"id": call, "role": "assistant", "content": [tool]});
    row(n, json!({"type": "assistant", "message": message}))
}

fn done(n: u32, call: &str, said: Value) -> Value {
    let result = json!([{"type": "tool_result", "tool_use_id": call, "content": "ok"}]);
    let message = json!({"role": "user", "content": result});
    let row = row(n, json!({"type": "user", "message": message}));
    let mut row = row;
    row["toolUseResult"] = said;
    row
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_works_has_a_step_and_an_idle_one_has_none() {
    let rig = Rig::new();
    rig.write(CLAUDE_ID, &[asks(1, "Go")]);
    let _seen = rig.open(&rig.id).await;
    let step = || rig.sessions.get(&rig.id).unwrap().step;
    let input = json!({"command": "cargo test", "description": "Run the tests"});
    rig.write(CLAUDE_ID, &[calls(2, "t1", "Bash", input)]);
    assert_eq!(step(), None);
    rig.works(true);
    until("a step", || step().is_some()).await;
    let now = step().unwrap();
    assert_eq!(now.title, "Bash: Run the tests");
    assert_eq!(now.about.as_deref(), Some("Run the tests"));
    let told = || lock(&rig.host.changes).last().unwrap().step.clone();
    until("told", || told().is_some()).await;
    rig.works(false);
    until("idle", || told().is_none()).await;
    assert_eq!(step(), None);
    rig.write(CLAUDE_ID, &[done(3, "t1", json!({}))]);
    rig.works(true);
    let works = || !rig.sessions.hub.working().is_empty();
    until("works", works).await;
    tokio::time::sleep(PAUSE * 3 / 2).await;
    assert_eq!(step(), None);
    rig.sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_asked_hears_what_changes() {
    let rig = Rig::new();
    rig.write(CLAUDE_ID, &[asks(1, "Go")]);
    let _seen = rig.open(&rig.id).await;
    let started = [
        calls(2, "t1", "Bash", json!({"command": "make"})),
        done(3, "t1", json!({"backgroundTaskId": "b1"})),
    ];
    rig.write(CLAUDE_ID, &started);
    rig.works(true);
    until("works", || !rig.sessions.hub.working().is_empty()).await;
    tokio::time::sleep(PAUSE * 3 / 2).await;
    assert!(rig.told().is_empty(), "nobody asked");

    let first = rig.sessions.overview(&rig.id).await.unwrap();
    assert_eq!(first.tasks[0].status, TaskStatus::Running);
    let file = rig.host.dir.join("a.rs");
    let changed = [
        calls(4, "t2", "Write", json!({"file_path": file})),
        done(5, "t2", json!({"filePath": file})),
    ];
    rig.write(CLAUDE_ID, &changed);
    until("a file", || rig.told().len() == 1).await;
    let told = rig.told().remove(0);
    assert_eq!(told["chat_session_id"], *rig.id);
    assert_eq!(told["files"][0]["path"], json!(file));
    assert_eq!(told["tasks"][0]["status"], "running");

    // Idle, but the task goes on, so its end is seen.
    rig.works(false);
    until("idle", || rig.sessions.hub.working().is_empty()).await;
    tokio::time::sleep(PAUSE * 3).await;
    assert_eq!(rig.told().len(), 1, "the same is not told again");
    let end = "<task-notification>\n<task-id>b1</task-id>\n<status>completed</status>";
    let mut row = json!({"type": "queue-operation", "operation": "enqueue", "content": end});
    row["timestamp"] = json!(chrono::Utc::now().to_rfc3339());
    rig.write(CLAUDE_ID, &[row]);
    until("the end", || rig.told().len() == 2).await;
    assert_eq!(rig.told()[1]["finished"], 1);

    // With nothing left to wait for nobody looks.
    let one = rig.sessions.looks.of(&rig.id);
    let rests = || one.due.load(SeqCst) == 0 && !one.busy.load(SeqCst);
    until("rest", rests).await;
    assert!(rig.sessions.looks.due(&[]).is_empty());
    rig.sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn tasks_go_with_their_process() {
    let rig = Rig::new();
    let _seen = rig.open(&rig.id).await;
    let started = [
        asks(1, "Go"),
        calls(2, "t1", "Bash", json!({"command": "make"})),
        done(3, "t1", json!({"backgroundTaskId": "b1"})),
    ];
    rig.write(CLAUDE_ID, &started);
    let first = rig.sessions.overview(&rig.id).await.unwrap();
    assert_eq!((first.tasks.len(), first.finished), (1, 0));
    rig.sessions.stop(&rig.id).await;
    until("told", || !rig.told().is_empty()).await;
    assert_eq!(rig.told()[0]["tasks"][0]["status"], "stopped");
    let later = rig.sessions.overview(&rig.id).await.unwrap();
    assert_eq!(later.finished, 1);
    assert_eq!(later.tasks[0].status, TaskStatus::Stopped);
    // Whoever asked still hears it when it runs again.
    let _seen = rig.open(&rig.id).await;
    let file = rig.host.dir.join("a.rs");
    let changed = [
        calls(4, "t2", "Write", json!({"file_path": file})),
        done(5, "t2", json!({"filePath": file})),
    ];
    rig.write(CLAUDE_ID, &changed);
    rig.works(true);
    let has_file = || rig.told().iter().any(|told| told["files"][0].is_object());
    until("a file", has_file).await;
    rig.sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn there_is_no_overview_of_a_session_that_is_not_there() {
    let rig = Rig::new();
    let unknown = rig.sessions.overview("x").await;
    assert_eq!(unknown.unwrap_err(), NOT_FOUND);
    let empty = rig.sessions.overview(&rig.id).await.unwrap();
    assert_eq!(empty, Overview::default());
}

/// Another machine sees what belongs to a shared session, and can't fork.
#[tokio::test(flavor = "multi_thread")]
async fn the_overview_is_for_those_who_may_see_the_session() {
    let rig = Rig::new();
    rig.write(CLAUDE_ID, &[asks(1, "Go")]);
    let (out, _seen) = out_channel();
    let mai = Viewer::new("c1", "Mai", "BA");
    let params = json!({ "chat_session_id": rig.id });
    let call = async |method: &str| {
        let done = rig.sessions.rpc(method, &params, &mai, &out, true).await;
        done.unwrap()
    };
    let seen = call("get_claude_session_overview").await.unwrap();
    let mut keys: Vec<_> = seen.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["failed", "files", "finished", "tasks"]);
    let event = json!({ "event": OVERVIEW_EVENT, "payload": params });
    let personal = rig.sessions.personal(&mai, &event);
    assert_eq!(
        personal,
        crate::claude_sessions::team::Personal::No,
        "not in it"
    );
    assert!(call("fork_claude_session").await.is_err());
    rig.sessions.hub.set_shared(&rig.id, false, Moment::now());
    let refused = call("get_claude_session_overview").await;
    assert_eq!(refused.unwrap_err(), NOT_FOUND);
}

/// The person's own files stay on their machine.
#[tokio::test(flavor = "multi_thread")]
async fn other_machines_read_only_the_instructions_of_the_project() {
    let rig = Rig::new();
    let dir = &rig.host.dir;
    std::fs::create_dir_all(dir.join("config")).unwrap();
    std::fs::write(dir.join("CLAUDE.md"), "for all").unwrap();
    std::fs::write(dir.join("CLAUDE.local.md"), "secret").unwrap();
    std::fs::write(dir.join("config/CLAUDE.md"), "secret").unwrap();
    let _seen = rig.open(&rig.id).await;
    let (out, _) = out_channel();
    let params = json!({ "chat_session_id": rig.id, "whose": "project", "text": "x" });
    let call = async |method: &str, remote: bool| {
        rig.sessions.rpc(method, &params, &me(), &out, remote).await
    };
    let here = call("get_claude_instructions", false).await.unwrap();
    let here = here.unwrap();
    assert_eq!(here["project"]["text"], "for all");
    assert_eq!(here["local"]["text"], "secret");
    assert_eq!(here["user"]["text"], "secret");
    let there = call("get_claude_instructions", true).await.unwrap();
    let there = there.unwrap();
    assert_eq!(there["project"], here["project"]);
    assert!(!there.to_string().contains("secret"), "{there}");
    for method in ["save_claude_instructions", "list_claude_notes"] {
        assert!(call(method, true).await.is_none(), "{method}");
    }
    #[cfg(unix)]
    {
        let outside = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(outside.path(), "secret").unwrap();
        std::fs::remove_file(dir.join("CLAUDE.md")).unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.join("CLAUDE.md")).unwrap();
        let there = call("get_claude_instructions", true).await.unwrap();
        assert_eq!(there.unwrap()["project"]["text"], "");
    }
    rig.sessions.hub.set_shared(&rig.id, false, Moment::now());
    let refused = call("get_claude_instructions", true).await.unwrap();
    assert_eq!(refused.unwrap_err(), NOT_FOUND);
    rig.sessions.stop_all().await;
}

fn titled(title: &str) -> Value {
    json!({"type": "ai-title", "aiTitle": title})
}

impl Rig {
    fn name(&self, id: &str) -> String {
        let db = self.host.open_db().unwrap();
        db.get_chat_session(id).unwrap().unwrap().name
    }

    /// A turn of `id` is over, and its transcript has these lines too.
    async fn turn_ends(&self, id: &str, claude_id: &str, rows: &[Value]) {
        self.write(claude_id, rows);
        let transcript = Transcript::at(&transcript(&self.host.dir, claude_id));
        let naming = use_title(Arc::downgrade(&self.sessions), id.into(), transcript);
        // It would look again for a title that comes late.
        let _ = tokio::time::timeout(Duration::from_secs(1), naming).await;
    }
}

/// Claude copies the title into the fork and says it again there.
#[tokio::test(flavor = "multi_thread")]
async fn the_title_of_the_original_is_no_name_for_a_fork() {
    let mut rig = Rig::new();
    let db = rig.host.open_db().unwrap();
    db.name_new_chat_session(&rig.id, "What is it").unwrap();
    // Forked before there is a title.
    rig.write(CLAUDE_ID, &[asks(1, "What is it")]);
    let early = rig.sessions.fork(&rig.id).await.unwrap().id;
    assert_eq!(rig.name(&early), "What is it (fork)");
    // Forked before our row has the title.
    rig.write(CLAUDE_ID, &[titled("Secret")]);
    let fork = rig.sessions.fork(&rig.id).await.unwrap().id;
    assert_eq!(rig.name(&fork), "Secret (fork)");
    rig.turn_ends(&rig.id, CLAUDE_ID, &[]).await;
    assert_eq!(rig.name(&rig.id), "Secret");
    let copied = [titled("Secret"), asks(1, "What is it"), titled("Secret")];
    rig.turn_ends(&early, "e", &copied).await;
    rig.turn_ends(&fork, "f", &copied).await;
    assert_eq!(rig.name(&early), "Secret (fork) 2");
    assert_eq!(rig.name(&fork), "Secret (fork)");
    let renamed = json!({ "session_id": early, "name": "Secret (fork) 2" });
    assert_eq!(
        *lock(&rig.host.renames),
        [json!({ "session_id": rig.id, "name": "Secret" }), renamed]
    );

    // Also after a restart, when the original is called something else.
    rig.turn_ends(&rig.id, CLAUDE_ID, &[titled("Other")]).await;
    assert_eq!(rig.name(&rig.id), "Other");
    rig.sessions = ClaudeSessions::new(true);
    rig.sessions.set_host(rig.host.clone());
    rig.turn_ends(&early, "e", &[titled("Secret")]).await;
    rig.turn_ends(&fork, "f", &[titled("Secret")]).await;
    assert_eq!(rig.name(&early), "Secret (fork) 2");
    assert_eq!(rig.name(&fork), "Secret (fork)");

    // A fork of a fork, and a title that is new.
    db.save_claude_transcript(
        &fork,
        "f",
        &transcript(&rig.host.dir, "f").to_string_lossy(),
    )
    .unwrap();
    db.save_chat_session_state(&fork, "f", 1).unwrap();
    db.claude_fork_began(&fork).unwrap();
    let third = rig.sessions.fork(&fork).await.unwrap();
    assert_eq!(third.name, "Secret (fork) 3");
    rig.turn_ends(&fork, "f", &[titled("Its own")]).await;
    assert_eq!(rig.name(&fork), "Its own");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fork_keeps_the_name_that_a_person_gave() {
    let rig = Rig::new();
    let db = rig.host.open_db().unwrap();
    db.rename_chat_session(&rig.id, "Mine").unwrap();
    rig.write(CLAUDE_ID, &[asks(1, "Go"), titled("Secret")]);
    let fork = rig.sessions.fork(&rig.id).await.unwrap();
    rig.turn_ends(&fork.id, "f", &[titled("Secret")]).await;
    assert_eq!(rig.name(&fork.id), "Mine (fork)");
    let second = rig.sessions.fork(&rig.id).await.unwrap();
    rig.write(CLAUDE_ID, &[titled("Later")]);
    rig.turn_ends(&second.id, "g", &[titled("Later")]).await;
    assert_eq!(rig.name(&second.id), "Mine (fork) 2");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fork_of_a_private_session_is_private() {
    let rig = Rig::new();
    rig.write(CLAUDE_ID, &[asks(1, "Go")]);
    let open = rig.sessions.fork(&rig.id).await.unwrap();
    rig.sessions.hub.set_shared(&rig.id, false, Moment::now());
    let private = rig.sessions.fork(&rig.id).await.unwrap();
    assert!(rig.sessions.is_shared(&open.id));
    assert!(!rig.sessions.is_shared(&private.id));
    // Also after the next start of the app.
    let later = ClaudeSessions::new(true);
    later.set_host(rig.host.clone());
    assert!(later.is_shared(&open.id) && !later.is_shared(&private.id));
    // From now on each is on its own.
    rig.sessions.hub.set_shared(&rig.id, true, Moment::now());
    assert!(!rig.sessions.is_shared(&private.id));
}

/// What Claude 2.1.354 does: a fork has no file before its first message.
#[tokio::test(flavor = "multi_thread")]
async fn a_fork_shows_the_past_and_then_its_own() {
    let rig = Rig::new();
    let refused = rig.sessions.fork(&rig.id).await;
    assert_eq!(refused.unwrap_err(), NOTHING_TO_FORK);
    rig.write(CLAUDE_ID, &[asks(1, "First")]);
    let fork = rig.sessions.fork(&rig.id).await.unwrap();
    assert_eq!(fork.name, "New chat (fork)");
    let second = rig.sessions.fork(&rig.id).await.unwrap();
    assert_eq!(second.name, "New chat (fork) 2");
    assert_eq!(fork.parent_session_id, None);
    let is_new = |(event, row): &(String, Value)| event == CREATED_EVENT && row["id"] == *fork.id;
    assert!(lock(&rig.host.emitted).iter().any(is_new));

    let db = rig.host.open_db().unwrap();
    let own = db.claude_fork_id(&fork.id).unwrap().unwrap();
    let saved = || db.get_chat_session(&fork.id).unwrap().unwrap().session_id;
    let args = [
        "--resume",
        CLAUDE_ID,
        "--fork-session",
        "--session-id",
        &own,
    ];
    *lock(&rig.host.args) = args.map(String::from).to_vec();
    let _seen = rig.open(&fork.id).await;
    let chat = async || {
        let (out, _changes) = out_channel();
        let me = me();
        let page = rig
            .sessions
            .open_chat(&fork.id, &me, Default::default(), out);
        let page = json!(page.await.unwrap());
        let entries = page["entries"].as_array().unwrap().iter();
        let text = |entry: &Value| entry["text"].as_str().unwrap_or("?").to_string();
        entries.map(text).collect::<Vec<_>>()
    };
    assert_eq!(chat().await, ["First"]);
    // The original goes on, which is nothing to the fork.
    rig.write(CLAUDE_ID, &[asks(2, "Second")]);
    assert_eq!(chat().await, ["First"]);
    assert_eq!(saved().as_deref(), Some(CLAUDE_ID));
    rig.write(&own, &[asks(1, "First"), asks(2, "Other")]);
    assert_eq!(chat().await, ["First", "Other"]);
    rig.sessions.stop(&fork.id).await;
    until("saved", || saved().as_deref() == Some(&*own)).await;
    assert_eq!(db.claude_fork_id(&fork.id).unwrap(), None);
    assert_eq!(chat().await, ["First", "Other"]);
}
