//! The real server binary with a stand-in for the `claude` CLI: two people
//! on one session, prompts, limits, and the ends of a session.
#![cfg(unix)]

mod common;

use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, ChildStdout, Stdio};
use std::time::{Duration, Instant};

use common::{call, event, request, see};
use owlroom::db::Database;
use owlroom::model::{Person, Repository};
use owlroom::transport::Transport;
use owlroom::transport::ws::WebSocketTransport;
use serde_json::{Value, json};

/// An interactive program that reports its start like `claude` does, and
/// answers each line. Its arguments go to `starts`, one start per line, and
/// its settings to `settings`.
const FAKE_CLAUDE: &str = r#"#!/bin/sh
case "$1" in --version) echo "2.1.354 (Claude Code)"; exit;; --help) echo "  --model <model>  x"; exit;; esac
[ -t 0 ] || { echo "no terminal" >> "$FAKE_DIR/starts"; exit 3; }
all=
for arg; do
  case "$last" in --settings) settings=$arg;; --session-id|--resume) id=$arg;; esac
  [ "$last" = --settings ] || all="$all$arg|"
  last=$arg
done
printf '%s\n' "$all" | tr '\n' ' ' >> "$FAKE_DIR/starts"; echo >> "$FAKE_DIR/starts"
printf %s "$settings" > "$FAKE_DIR/settings"
echo $$ > "$FAKE_DIR/pid"
folder=$CLAUDE_CONFIG_DIR/projects/$(pwd -P | sed 's/[^A-Za-z0-9]/-/g')
mkdir -p "$folder"; echo '{}' >> "$folder/$id.jsonl"
hook=$(printf %s "$settings" | sed 's/.*"command":"\([^"]*\)".*/\1/')
note() { printf '{"hook_event_name":"%s","session_id":"%s"}' "$1" "$id" | "$hook" --claude-session-hook; }
note SessionStart
printf '\033[?2004hREADY\r\n'
while read -r line; do
  text=$(printf %s "$line" | sed 's/.\[20[01]~//g')
  printf '%s\n' "$text" >> "$FAKE_DIR/prompts"
  printf '{"hook_event_name":"UserPromptSubmit","session_id":"%s","prompt":"%s"}' "$id" "$text" | "$hook" --claude-session-hook
  echo "GOT <$line>"; note Stop
done
"#;

struct Machine {
    dir: tempfile::TempDir,
    server: Child,
    _output: std::io::Lines<BufReader<ChildStdout>>,
    port: u16,
    token: String,
}

impl Machine {
    async fn start() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        for name in ["bin", "data", "home", "repo"] {
            std::fs::create_dir(at(name)).unwrap();
        }
        let claude = at("bin").join("claude");
        std::fs::write(&claude, FAKE_CLAUDE).unwrap();
        std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
        let identity = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
        let commit = ["commit", "-q", "--allow-empty", "-m", "first"];
        for args in [
            vec!["init", "-q", "-b", "main"],
            [&identity[..], &commit[..]].concat(),
        ] {
            let mut git = owlroom::process::std_command("git");
            let done = git.args(args).current_dir(at("repo")).status().unwrap();
            assert!(done.success());
        }
        Database::open(&at("data").join("owlroom.db"))
            .unwrap()
            .insert_repository(&repository(&at("repo")))
            .unwrap();

        let path = format!("{}:/usr/local/bin:/usr/bin:/bin", at("bin").display());
        let mut server = owlroom::process::std_command(env!("CARGO_BIN_EXE_owlroom-server"))
            .args(["--port", "0", "--bind", "127.0.0.1", "--no-mdns"])
            .arg("--config")
            .arg(at("server.toml"))
            .current_dir(dir.path())
            .env_clear()
            .env("PATH", path)
            .env("SHELL", "/bin/sh")
            .env("HOME", at("home"))
            .env("OWLROOM_HOME", at("home"))
            .env("OWLROOM_DATA_DIR", at("data"))
            .env("CLAUDE_CONFIG_DIR", at("home").join("claude"))
            .env("FAKE_DIR", dir.path())
            .stdout(Stdio::piped())
            .stderr(std::fs::File::create(at("errors")).unwrap())
            .spawn()
            .unwrap();
        // Kept open: the server could not go on printing otherwise.
        let mut lines = BufReader::new(server.stdout.take().unwrap()).lines();
        let address = lines
            .by_ref()
            .map(|line| line.unwrap())
            .find_map(|line| Some(line.trim().strip_prefix("owlroom://")?.to_string()))
            .unwrap_or_else(|| panic!("{}", std::fs::read_to_string(at("errors")).unwrap()));
        let (host, token) = address.split_once('/').unwrap();
        Self {
            port: host.rsplit(':').next().unwrap().parse().unwrap(),
            token: token.to_string(),
            server,
            _output: lines,
            dir,
        }
    }

    async fn join(&self, name: &str) -> WebSocketTransport {
        let client = WebSocketTransport::connect("127.0.0.1", self.port, None).await;
        let client = client.unwrap().transport;
        let me = Person::new(name, "BA");
        let paired = client.authenticate_pairing_as(&self.token, &me).await;
        paired.unwrap();
        client
    }

    /// The arguments of every start so far.
    fn starts(&self) -> Vec<String> {
        let starts = std::fs::read_to_string(self.dir.path().join("starts"));
        starts
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// What Claude was asked, once it was asked something.
    async fn asked(&self) -> String {
        self.asked_times(1).await
    }

    /// The same once it was asked `count` times. It writes that down a moment
    /// after a message counts as sent.
    async fn asked_times(&self, count: usize) -> String {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let prompts = std::fs::read_to_string(self.dir.path().join("prompts"));
            let prompts = prompts.unwrap_or_default();
            if prompts.ends_with('\n') && prompts.lines().count() >= count {
                return prompts;
            }
            assert!(Instant::now() < deadline, "only {prompts:?}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The arguments of start number `count`, once it happened.
    async fn started(&self, count: usize) -> String {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            if let Some(start) = self.starts().get(count - 1) {
                return start.clone();
            }
            assert!(Instant::now() < deadline, "no start number {count}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Add a line to the only transcript there is.
    fn claude_writes(&self, line: &Value) {
        use std::io::Write;
        let projects = self.dir.path().join("home/claude/projects");
        let folder = std::fs::read_dir(projects).unwrap().next().unwrap();
        let mut files = std::fs::read_dir(folder.unwrap().path()).unwrap();
        let mut file = std::fs::File::options();
        let file = file
            .append(true)
            .open(files.next().unwrap().unwrap().path());
        writeln!(file.unwrap(), "{line}").unwrap();
    }

    fn claude_runs(&self) -> bool {
        let pid = std::fs::read_to_string(self.dir.path().join("pid")).unwrap();
        runs(pid.trim())
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        signal("-TERM", &self.server.id().to_string());
        let _ = self.server.wait();
    }
}

fn signal(name: &str, pid: &str) -> bool {
    let mut kill = owlroom::process::std_command("kill");
    let kill = kill.args([name, pid]).stderr(Stdio::null());
    kill.status().unwrap().success()
}

fn runs(pid: &str) -> bool {
    signal("-0", pid)
}

fn repository(path: &Path) -> Repository {
    Repository {
        id: "repo".to_string(),
        name: "test".to_string(),
        path: path.to_string_lossy().to_string(),
        path_slug: "test".to_string(),
        icon: None,
        created_at: "0".to_string(),
        setup_script: None,
        custom_instructions: None,
        sort_order: 0,
        branch_rename_preferences: None,
        setup_script_auto_run: false,
        archive_script: None,
        archive_script_auto_run: false,
        base_branch: None,
        default_remote: None,
        required_inputs: None,
        path_valid: true,
    }
}

/// A new workspace: its id and the id of its session.
async fn workspace(client: &WebSocketTransport, name: &str) -> (String, String) {
    let wanted = json!({"repository_id": "repo", "name": name});
    let created = call(client, "create_workspace", wanted).await;
    let id = created["workspace"]["id"].as_str().unwrap().to_string();
    let sessions = call(client, "list_chat_sessions", json!({"workspace_id": id})).await;
    let session = sessions[0]["id"].as_str().unwrap().to_string();
    (id, session)
}

fn of(session: &str) -> Value {
    json!({ "chat_session_id": session, "cols": 100, "rows": 30 })
}

fn prompt(session: &str, content: &str) -> Value {
    json!({ "chat_session_id": session, "content": content })
}

#[tokio::test(flavor = "multi_thread")]
async fn two_people_share_the_real_cli() {
    let machine = Machine::start().await;
    let (mai, binh) = (machine.join("Mai").await, machine.join("Binh").await);
    let (workspace_id, id) = workspace(&mai, "shared").await;
    let (mut mai_sees, mut binh_sees) = (mai.event_stream(), binh.event_stream());

    let opened = call(&mai, "open_claude_session", of(&id)).await;
    let pty_id = opened["session"]["pty_id"].as_u64().unwrap();
    see(&mut mai_sees, pty_id, "READY").await;
    let joined = call(&binh, "open_claude_session", of(&id)).await;
    assert_eq!(joined["reused"], true);
    see(&mut binh_sees, pty_id, "READY").await;

    // The interactive CLI, never print mode.
    let starts = machine.starts();
    assert_eq!(starts.len(), 1);
    assert!(starts[0].contains("--session-id|"), "{starts:?}");
    assert!(!starts[0].contains("--print") && !starts[0].contains("-p|"));

    // A prompt from the composer lands in the same terminal, under its
    // sender's name.
    let mut changes = mai.event_stream();
    let text = "hello from the composer";
    call(&binh, "send_chat_message", prompt(&id, text)).await;
    see(&mut mai_sees, pty_id, "GOT <").await;
    let sent = event(&mut changes, |e| {
        e.event == "claude-session-changed" && !e.payload["last_send"].is_null()
    })
    .await;
    assert_eq!(sent.payload["last_send"]["viewer"]["name"], "Binh");
    assert_eq!(machine.starts().len(), 1);

    // Everyone can read who sent it, and the session has a name now.
    let told = event(&mut changes, |e| {
        e.event == "claude-session-changed" && !e.payload["last_prompt"].is_null()
    })
    .await;
    let last = &told.payload["last_prompt"];
    assert_eq!(
        (&last["name"], &last["preview"]),
        (&json!("Binh"), &json!(text))
    );
    let history = call(&mai, "list_claude_session_prompts", of(&id)).await;
    assert_eq!(history.as_array().unwrap().len(), 1);
    assert_eq!(history[0]["id"], last["id"]);
    assert_eq!(
        (&history[0]["role"], &history[0]["text"]),
        (&json!("BA"), &json!(text))
    );
    let renamed = event(&mut binh_sees, |e| e.event == "session-renamed").await;
    assert_eq!(renamed.payload, json!({"session_id": id, "name": text}));

    // Ended for one is ended for all, and the next start goes on with the
    // same conversation.
    call(&mai, "stop_agent", of(&id)).await;
    let ended = event(&mut binh_sees, |e| {
        e.event == "claude-session-changed" && e.payload["state"] == "exited"
    })
    .await;
    assert_eq!(ended.payload["stopped_by"]["name"], "Mai");
    assert!(!machine.claude_runs());
    let again = call(&mai, "open_claude_session", of(&id)).await;
    let pty_id = again["session"]["pty_id"].as_u64().unwrap();
    see(&mut mai_sees, pty_id, "READY").await;
    let starts = machine.starts();
    let conversation = |start: &str, flag: &str| {
        let at = start
            .find(flag)
            .unwrap_or_else(|| panic!("no {flag} in {start}"));
        start[at + flag.len()..]
            .split('|')
            .next()
            .unwrap()
            .to_string()
    };
    assert_eq!(
        conversation(&starts[1], "--resume|"),
        conversation(&starts[0], "--session-id|")
    );

    call(
        &mai,
        "archive_workspace",
        json!({"workspace_id": workspace_id}),
    )
    .await;
    assert!(!machine.claude_runs());
    let gone = request(&mai, "open_claude_session", of(&id)).await;
    assert!(gone.is_err());
}

/// The way of the key from its file through this program to `claude`.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_fetches_the_saved_key() {
    const KEY: &str = "sk-test-saved-key-0001";
    let machine = Machine::start().await;
    let mai = machine.join("Mai").await;
    let save = |key: &str, base_url: &str| {
        let kept = json!({"in_use": true, "key": key, "base_url": base_url});
        let file = machine.dir.path().join("home/claude-sign-in.json");
        std::fs::write(file, kept.to_string()).unwrap();
    };
    save(KEY, "https://gw.example.com");
    let (_, id) = workspace(&mai, "key").await;
    let mut sees = mai.event_stream();
    let opened = call(&mai, "open_claude_session", of(&id)).await;
    let pty_id = opened["session"]["pty_id"].as_u64().unwrap();
    see(&mut sees, pty_id, "READY").await;

    let settings = std::fs::read_to_string(machine.dir.path().join("settings")).unwrap();
    assert!(!settings.contains(KEY));
    let settings: Value = serde_json::from_str(&settings).unwrap();
    assert_eq!(
        settings["env"]["ANTHROPIC_BASE_URL"],
        "https://gw.example.com"
    );
    // As `claude` runs it: in a shell, with an environment of its own.
    let fetch = || {
        let mut shell = owlroom::process::std_command("/bin/sh");
        shell
            .arg("-c")
            .arg(settings["apiKeyHelper"].as_str().unwrap());
        let done = shell.env_clear().current_dir("/").output().unwrap();
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_string();
        (done.status.code(), text(&done.stdout), text(&done.stderr))
    };
    assert_eq!(fetch(), (Some(0), KEY.to_string(), String::new()));
    save("sk-test-another-0002", "https://gw.example.com");
    assert_eq!(fetch().1, "sk-test-another-0002");
    // This session goes on talking to the first address.
    save("sk-test-another-0003", "https://other.example.com");
    let (code, key, why) = fetch();
    assert_eq!((code, key.as_str()), (Some(1), ""));
    assert!(why.contains("Restart the session"), "{why}");
}

/// The session as a chat: a page, then changes, for as long as one watches.
/// Claude takes the messages one after the other. The people don't wait for
/// that to see what the others wrote.
#[tokio::test(flavor = "multi_thread")]
async fn ten_people_write_at_once_and_all_see_it() {
    const PEOPLE: usize = 10;
    let machine = Machine::start().await;
    let mut people = Vec::new();
    for n in 0..PEOPLE {
        people.push(machine.join(&format!("P{n}")).await);
    }
    let (_, id) = workspace(&people[0], "busy").await;
    let mut starts = people[0].event_stream();
    let opened = call(&people[0], "open_claude_session", of(&id)).await;
    let pty_id = opened["session"]["pty_id"].as_u64().unwrap();
    see(&mut starts, pty_id, "READY").await;
    call(&people[0], "send_chat_message", prompt(&id, "begin")).await;
    for person in &people {
        call(person, "open_claude_chat", of(&id)).await;
    }

    let begin = Instant::now();
    let sees = people.iter().map(|person| {
        let mut events = person.event_stream();
        async move {
            let mut seen = [None; PEOPLE];
            while seen.contains(&None) {
                let told = event(&mut events, |e| e.payload["coming"].is_array()).await;
                for one in told.payload["coming"].as_array().unwrap() {
                    let text = one["text"].as_str().unwrap();
                    if let Some(n) = text.strip_prefix("note ") {
                        let at = &mut seen[n.parse::<usize>().unwrap()];
                        at.get_or_insert(begin.elapsed());
                    }
                }
            }
            seen.map(Option::unwrap)
        }
    });
    let writes = people.iter().enumerate().map(|(n, person)| {
        let id = &id;
        async move {
            call(
                person,
                "send_chat_message",
                prompt(id, &format!("note {n}")),
            )
            .await;
            begin.elapsed()
        }
    });
    let (seen, taken) = tokio::join!(
        futures_util::future::join_all(sees),
        futures_util::future::join_all(writes)
    );
    let mut all: Vec<_> = seen.into_iter().flatten().collect();
    all.sort();
    let (last_seen, last_taken) = (all[all.len() - 1], taken.into_iter().max().unwrap());
    println!(
        "seen p50 {:?}, last {last_seen:?}; Claude has all after {last_taken:?}",
        all[all.len() / 2]
    );
    assert!(last_seen < last_taken, "{last_seen:?}, {last_taken:?}");
}

/// The app of somebody is closed when they are asked something.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_name_shows_at_once_and_after_connecting_again() {
    let machine = Machine::start().await;
    let mai = machine.join("Mai").await;
    let hieu = WebSocketTransport::connect("127.0.0.1", machine.port, None).await;
    let hieu = hieu.unwrap().transport;
    let me = Person::new("vdi-7", "");
    let paired = hieu.authenticate_pairing_as(&machine.token, &me).await;
    let token = paired.unwrap().session_token.unwrap();
    let (_, session) = workspace(&mai, "names").await;
    call(&hieu, "open_claude_session", of(&session)).await;
    let mut events = mai.event_stream();

    let now = json!({"name": " Hieu\n", "role": "SA", "emoji": "🦊"});
    let shown = call(&hieu, "set_my_identity", now.clone()).await;
    assert_eq!(shown, json!({"name": "Hieu", "role": "SA", "emoji": "🦊"}));
    let is_told = |members: &Value| {
        let mut members = members.as_array().unwrap().iter();
        members.any(|one| one["name"] == "Hieu" && one["role"] == "SA" && one["emoji"] == "🦊")
    };
    event(&mut events, |e| {
        e.event == "claude-team" && is_told(&e.payload["members"])
    })
    .await;
    assert!(request(&hieu, "set_my_identity", json!([])).await.is_err());

    // Nobody says so of those who are there.
    let is_idle = |members: &Value| {
        let mut members = members.as_array().unwrap().iter();
        members.any(|one| one["name"] == "Hieu" && one["is_idle"] == true)
    };
    for idle in [true, false] {
        call(&hieu, "set_my_presence", json!({ "idle": idle })).await;
        event(&mut events, |e| {
            e.event == "claude-team" && is_idle(&e.payload["members"]) == idle
        })
        .await;
    }
    assert!(request(&hieu, "set_my_presence", json!({})).await.is_err());

    // An app that says less than it did changes nothing.
    hieu.close().await.unwrap();
    let back = WebSocketTransport::connect("127.0.0.1", machine.port, None).await;
    let back = back.unwrap().transport;
    back.authenticate_session(&token).await.unwrap();
    assert!(is_told(&call(&back, "list_team", json!({})).await));
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_was_away_learns_who_tagged_them() {
    let machine = Machine::start().await;
    let mai = machine.join("Mai").await;
    let hieu = WebSocketTransport::connect("127.0.0.1", machine.port, None).await;
    let hieu = hieu.unwrap().transport;
    let me = Person::new("Hieu", "SA");
    let paired = hieu.authenticate_pairing_as(&machine.token, &me).await;
    let token = paired.unwrap().session_token.unwrap();
    let (_, session) = workspace(&mai, "tags").await;
    for client in [&mai, &hieu] {
        call(client, "open_claude_session", of(&session)).await;
    }
    hieu.close().await.unwrap();
    let is_away = async || {
        let team = call(&mai, "list_team", json!({})).await;
        let mut team = team.as_array().unwrap().iter();
        team.any(|one| one["name"] == "Hieu" && one["is_away"] == true)
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while !is_away().await {
        let team = call(&mai, "list_team", json!({})).await;
        assert!(Instant::now() < deadline, "still here: {team}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let asks = prompt(&session, "@Hieu which database?");
    call(&mai, "send_chat_message", asks).await;
    let back = WebSocketTransport::connect("127.0.0.1", machine.port, None).await;
    let back = back.unwrap().transport;
    back.authenticate_session(&token).await.unwrap();
    // Sending is over once Claude has the message, a moment before those it
    // names are told.
    let asked = Instant::now();
    let tags = loop {
        let tags = call(&back, "list_claude_tags", json!({})).await;
        if tags != json!([]) {
            break tags;
        }
        assert!(asked.elapsed() < Duration::from_secs(10), "no tag");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(tags.as_array().unwrap().len(), 1, "{tags}");
    assert_eq!(tags[0]["chat_session_id"], json!(session));
    assert_eq!(tags[0]["by"]["name"], "Mai");
    assert!(
        tags[0]["text"]
            .as_str()
            .unwrap()
            .contains("which database?")
    );
    assert!(!is_away().await);
    call(&back, "open_claude_session", of(&session)).await;
    let tags = call(&back, "list_claude_tags", json!({})).await;
    assert_eq!(tags, json!([]), "once they looked");
}

#[tokio::test(flavor = "multi_thread")]
async fn two_people_read_one_chat() {
    let machine = Machine::start().await;
    let (mai, binh) = (machine.join("Mai").await, machine.join("Binh").await);
    let (_, id) = workspace(&mai, "chat").await;
    let page = call(&mai, "open_claude_chat", of(&id)).await;
    assert_eq!(
        (&page["entries"], &page["started"]),
        (&json!([]), &json!(false))
    );
    let (mut mai_sees, mut binh_sees) = (mai.event_stream(), binh.event_stream());
    call(&binh, "open_claude_chat", of(&id)).await;
    call(&mai, "open_claude_session", of(&id)).await;
    call(&binh, "send_chat_message", prompt(&id, "hi there")).await;
    // Claude takes a prompt, so it has started.
    let started = event(&mut mai_sees, |e| {
        e.event == "claude-session-chat" && e.payload["started"] == true
    })
    .await;
    // Its transcript is another one than none, so everyone opens it again.
    let new = |e: &owlroom::transport::ServerEvent| {
        e.event == "claude-session-chat" && e.payload["epoch"] != page["epoch"]
    };
    // It may have come with the same event.
    if !new(&started) {
        event(&mut mai_sees, new).await;
    }
    call(&mai, "open_claude_chat", of(&id)).await;
    call(&binh, "open_claude_chat", of(&id)).await;

    let asked = json!({
        "type": "user", "uuid": "u1", "parentUuid": null, "timestamp": now(),
        "message": { "role": "user", "content": "hi there" },
    });
    machine.claude_writes(&asked);
    let answer = json!({
        "type": "assistant", "uuid": "u2", "parentUuid": "u1", "timestamp": now(),
        "message": { "id": "m", "role": "assistant", "content": [{ "type": "text", "text": "hello Binh" }] },
    });
    machine.claude_writes(&answer);
    let shows = |text: &'static str| {
        move |e: &owlroom::transport::ServerEvent| {
            let all = e.payload["upserts"].as_array();
            e.event == "claude-session-chat"
                && all.is_some_and(|all| all.iter().any(|one| one["text"] == text))
        }
    };
    event(&mut mai_sees, shows("hello Binh")).await;
    let seen = event(&mut binh_sees, shows("hello Binh")).await;
    assert_eq!(seen.payload["chat_session_id"], id);

    // Claude's hook and its transcript come in either order.
    let deadline = Instant::now() + Duration::from_secs(15);
    let page = loop {
        let page = call(&mai, "open_claude_chat", of(&id)).await;
        if !page["entries"][0]["sender"].is_null() || Instant::now() > deadline {
            break page;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let entries = page["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    // Everyone sees a person in the same color.
    let color = &entries[0]["sender"]["color"];
    assert!(color.is_u64(), "{color}");
    let sender = json!({ "name": "Binh", "role": "BA", "color": color });
    assert_eq!(
        (&entries[0]["kind"], &entries[0]["sender"]),
        (&json!("prompt"), &sender)
    );
    let older = json!({
        "chat_session_id": id, "epoch": page["epoch"], "before": entries[1]["id"], "limit": 5,
    });
    let older = call(&mai, "load_claude_chat", older).await;
    assert_eq!(older, json!({ "entries": [entries[0]], "has_more": false }));

    let late = json!({
        "chat_session_id": id, "ask_id": "gone", "answer": { "type": "allow" },
    });
    let late = request(&mai, "answer_claude_ask", late).await;
    assert_eq!(late.unwrap_err(), owlroom::claude_sessions::chat::ASK_OVER);

    // Binh leaves, Mai still watches.
    call(&binh, "leave_claude_chat", of(&id)).await;
    let mut binh_sees = binh.event_stream();
    let more = json!({
        "type": "assistant", "uuid": "u3", "parentUuid": "u2", "timestamp": now(),
        "message": { "id": "n", "role": "assistant", "content": [{ "type": "text", "text": "more" }] },
    });
    machine.claude_writes(&more);
    event(&mut mai_sees, shows("more")).await;
    while let Ok(e) = binh_sees.try_recv() {
        assert_ne!(e.event, "claude-session-chat");
    }
}

/// They wait on the machine of the session, where everybody sees all of them.
#[tokio::test(flavor = "multi_thread")]
async fn messages_of_one_person_wait_and_go_in_by_themselves() {
    let machine = Machine::start().await;
    let (mai, binh) = (machine.join("Mai").await, machine.join("Binh").await);
    let (_, id) = workspace(&mai, "line").await;
    call(&mai, "open_claude_session", of(&id)).await;
    call(&binh, "open_claude_session", of(&id)).await;
    call(&binh, "send_chat_message", prompt(&id, "begin")).await;
    let keys = |data: &str| json!({ "chat_session_id": id, "data": data });
    call(&binh, "write_claude_session", keys("half")).await;

    let (mai, id) = (std::sync::Arc::new(mai), &id);
    let send = |text: &str| {
        let (mai, params) = (mai.clone(), prompt(id, text));
        tokio::spawn(async move { request(&mai, "send_chat_message", params).await })
    };
    let first = send("one");
    tokio::time::sleep(Duration::from_millis(200)).await;
    let (second, third) = (send("wrong"), send("three"));
    let waits = async |wanted: &[(&str, &str)]| {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let page = call(&binh, "open_claude_chat", of(id)).await;
            let coming = page["coming"].as_array().cloned().unwrap_or_default();
            let mut shown: Vec<_> = (coming.iter())
                .filter_map(|one| Some((one["text"].as_str()?, one["held"].as_str()?)))
                .collect();
            shown.sort_unstable();
            if shown == wanted {
                let mut held = coming.iter().filter(|one| one["held"].is_string());
                assert!(held.all(|one| one["sender"]["name"] == "Mai"), "{page}");
                return;
            }
            assert!(Instant::now() < deadline, "{page}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    waits(&[("one", "typing"), ("three", "turn"), ("wrong", "turn")]).await;
    let wrong = json!({ "chat_session_id": id, "text": "wrong" });
    let refused = request(&binh, "take_back_claude_message", wrong.clone()).await;
    assert!(refused.is_err());
    let taken = call(&mai, "take_back_claude_message", wrong).await;
    assert_eq!(taken["text"], "wrong");
    waits(&[("one", "typing"), ("three", "turn")]).await;

    call(&binh, "write_claude_session", keys("\r")).await;
    for sent in [first, second, third] {
        sent.await.unwrap().unwrap();
    }
    assert_eq!(machine.asked_times(4).await, "begin\nhalf\none\nthree\n");
}

/// The log says where the time of a message went, and not what it says.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_leaves_its_times_in_the_log() {
    let machine = Machine::start().await;
    let mai = machine.join("Mai").await;
    let way = mai.latency().borrow().expect("known as soon as connected");
    let (_, id) = workspace(&mai, "timed").await;
    for text in ["secret one", "secret two"] {
        call(&mai, "send_chat_message", prompt(&id, text)).await;
    }

    let logs = machine.dir.path().join("home/logs");
    let deadline = Instant::now() + Duration::from_secs(15);
    let times = loop {
        let files = std::fs::read_dir(&logs).into_iter().flatten();
        let all: String = files
            .filter_map(|file| std::fs::read_to_string(file.ok()?.path()).ok())
            .collect();
        let times = all.lines().filter(|line| line.contains("owlroom::latency"));
        let times: Vec<_> = times.map(str::to_string).collect();
        let count = |what: &str| times.iter().filter(|line| line.contains(what)).count();
        if count("message from another machine") == 2 && count("message to Claude") == 2 {
            break times;
        }
        assert!(Instant::now() < deadline, "{times:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    println!("network {way:?}\n{}", times.join("\n"));
    for line in &times {
        assert!(line.contains(&id), "{line}");
        assert!(!line.contains("secret"), "{line}");
    }
    for part in ["lane_ms", "answered_ms", "waited_ms", "typed_ms", "tries"] {
        assert!(times.iter().any(|line| line.contains(part)), "{part}");
    }
}

fn now() -> String {
    let mut date = owlroom::process::std_command("date");
    let date = date.args(["-u", "+%Y-%m-%dT%H:%M:%SZ"]).output().unwrap();
    String::from_utf8(date.stdout).unwrap().trim().to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_prompt_starts_claude_with_what_its_sender_chose() {
    let machine = Machine::start().await;
    let mai = machine.join("Mai").await;
    let mut events = mai.event_stream();
    let mut idle = async |id: &str| {
        event(&mut events, |e| {
            e.event == "claude-session-changed"
                && e.payload["chat_session_id"] == id
                && e.payload["state"] == "idle"
        })
        .await;
    };

    let (_, limited) = workspace(&mai, "limited").await;
    let mut wanted = prompt(&limited, "only look");
    wanted["permission_level"] = json!("readonly");
    call(&mai, "send_chat_message", wanted).await;
    idle(&limited).await;
    let start = machine.started(1).await;
    assert!(start.contains("--allowedTools|"), "{start}");
    assert!(!start.contains("skip-permissions"), "{start}");
    assert!(start.trim_end().ends_with("only look|"), "{start}");

    // Files are saved, and named in the prompt.
    let (_, open) = workspace(&mai, "open").await;
    let mut with_file = prompt(&open, "read this");
    with_file["attachments"] = json!([
        {"filename": "note.txt", "media_type": "text/plain", "data_base64": "aGk="}
    ]);
    call(&mai, "send_chat_message", with_file).await;
    idle(&open).await;
    let start = machine.started(2).await;
    assert!(!start.contains("--allowedTools|"), "{start}");
    // It may open sessions, and gets its prompt once it knows how. The prompt
    // ends with `@"<path>"`.
    assert!(start.contains("--mcp-config|"), "{start}");
    let prompts = machine.asked().await;
    let (_, file) = prompts.rsplit_once("@\"").expect(&prompts);
    let file = file.split('"').next().unwrap();
    let saved = std::fs::read_to_string(file);
    assert_eq!(saved.expect(&prompts), "hi");

    // A prompt that asks for less never reaches a process that may do more.
    let mut careful = prompt(&open, "only look");
    careful["permission_level"] = json!("readonly");
    let refused = request(&mai, "send_chat_message", careful).await;
    assert!(refused.unwrap_err().contains("more permissions"));
    assert_eq!(machine.starts().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_is_paired_sees_the_overview_and_cannot_fork() {
    let machine = Machine::start().await;
    let mai = machine.join("Mai").await;
    let (workspace_id, id) = workspace(&mai, "overview").await;
    let overview = call(&mai, "get_claude_session_overview", of(&id)).await;
    let nothing = json!({"tasks": [], "finished": 0, "failed": 0, "files": []});
    assert_eq!(overview, nothing);
    let refused = request(&mai, "get_claude_session_overview", of("nobody")).await;
    assert_eq!(refused.unwrap_err(), "Session not found");
    let refused = request(&mai, "fork_claude_session", of(&id)).await;
    assert!(refused.unwrap_err().contains("Only the machine that runs"));
    let sessions = json!({ "workspace_id": workspace_id });
    let sessions = call(&mai, "list_chat_sessions", sessions).await;
    assert_eq!(sessions.as_array().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_is_paired_looks_into_the_folder() {
    let machine = Machine::start().await;
    let (mai, binh) = (machine.join("Mai").await, machine.join("Binh").await);
    let (id, _) = workspace(&mai, "files").await;
    let all = call(&mai, "list_workspaces", json!({})).await;
    let mut all = all.as_array().unwrap().iter();
    let folder = all.find(|one| one["id"] == *id).unwrap()["worktree_path"].clone();
    let folder = Path::new(folder.as_str().unwrap());
    std::fs::create_dir(folder.join("docs")).unwrap();
    std::fs::write(folder.join("docs/plan.md"), "# Plan").unwrap();

    let listed = call(&binh, "list_workspace_files", json!({"workspace_id": id})).await;
    let files = listed["files"].as_array().unwrap();
    assert!(files.contains(&json!("docs/plan.md")), "{files:?}");
    let plan = json!({"workspace_id": id, "relative_path": "docs/plan.md"});
    let read = call(&binh, "read_workspace_file", plan).await;
    assert_eq!(read["file"]["content"], "# Plan");
    let outside = json!({"workspace_id": id, "relative_path": "../../etc/hosts"});
    let refused = request(&binh, "read_workspace_file_bytes", outside).await;
    assert_eq!(refused.unwrap_err(), "WORKSPACE_FILE_NOT_FOUND");
    let unknown = request(&binh, "list_workspace_files", json!({"workspace_id": "x"})).await;
    assert_eq!(unknown.unwrap_err(), "Session not found");
}

#[tokio::test(flavor = "multi_thread")]
async fn sessions_of_other_agents_are_not_opened() {
    let machine = Machine::start().await;
    let mai = machine.join("Mai").await;
    let (_, id) = workspace(&mai, "codex").await;
    let picked = json!({"key": format!("model_provider:{id}"), "value": "codex"});
    call(&mai, "set_app_setting", picked).await;
    for method in ["open_claude_session", "send_chat_message"] {
        let mut wanted = of(&id);
        wanted["content"] = json!("hi");
        let refused = request(&mai, method, wanted).await.unwrap_err();
        assert!(refused.contains("is not a Claude session"), "{refused}");
    }
    assert!(machine.starts().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn stopping_the_server_ends_claude() {
    let mut machine = Machine::start().await;
    let mai = machine.join("Mai").await;
    let (_, id) = workspace(&mai, "running").await;
    let mut events = mai.event_stream();
    let opened = call(&mai, "open_claude_session", of(&id)).await;
    see(
        &mut events,
        opened["session"]["pty_id"].as_u64().unwrap(),
        "READY",
    )
    .await;
    assert!(machine.claude_runs());

    signal("-TERM", &machine.server.id().to_string());
    let deadline = Instant::now() + Duration::from_secs(15);
    while machine.server.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "the server did not stop");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(!machine.claude_runs());
}
