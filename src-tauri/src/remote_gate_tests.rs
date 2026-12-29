use std::collections::BTreeSet;

use owlroom::model::{Attachment, ChatMessage, ChatRole, TerminalTab, TerminalTabKind};
use owlroom::scheduling::{RemoteSender, ScheduleTarget};

use super::*;
use crate::ipc::tests::{make_repo, make_workspace};

const HOST_SRC: &str = include_str!("remote_host.rs");

/// Every method `TauriRpcHost` can route: its own match arms (read from the
/// source, so a new arm is seen here), the factory methods, everything the
/// local IPC lists, and the Claude session methods.
fn routable_methods() -> BTreeSet<String> {
    let start = HOST_SRC.find("async fn dispatch(").unwrap();
    let end = start + HOST_SRC[start..].find("async fn dispatch_rpc(").unwrap();
    let mut methods: BTreeSet<String> = HOST_SRC[start..end]
        .lines()
        .filter_map(|line| line.trim().split_once(" =>"))
        .filter(|(arm, _)| arm.starts_with('"'))
        .flat_map(|(arm, _)| arm.split(" | "))
        .map(|name| name.trim_matches('"').to_string())
        .collect();
    assert!(methods.len() >= 15, "arms not found: {methods:?}");
    methods.extend(
        crate::ipc::capability_methods()
            .iter()
            .map(|m| m.to_string()),
    );
    methods.extend(CLAUDE_METHODS.iter().map(|m| m.to_string()));
    methods
}

const CLAUDE_METHODS: &[&str] = &[
    "open_claude_session",
    "leave_claude_session",
    "write_claude_session",
    "resize_claude_session",
    "stop_claude_session",
    "list_claude_sessions",
    "list_claude_session_activity",
    "get_claude_session_overview",
    "fork_claude_session",
    "open_claude_chat",
    "load_claude_chat",
    "leave_claude_chat",
    "answer_claude_ask",
    "give_claude_answer",
    "answer_claude_question",
    "set_claude_permission_mode",
    "take_back_claude_message",
    "load_claude_chat_file",
    "set_claude_session_shared",
    "get_cowork_identity",
    "set_cowork_identity",
    "rename_team_member",
    "list_team",
    "list_claude_tags",
    "set_workspace_shared",
    "set_project_shared",
    "list_shared_workspaces",
    "list_shared_projects",
];

struct World {
    db: Database,
    /// A Claude session nobody shared.
    private: String,
    /// A Claude session the host shared.
    shared: String,
    /// A Codex session.
    codex: String,
    /// Ids of routines that send to `private`, to `shared`, to a new session,
    /// and to a new session for somebody at a paired machine.
    routines: [String; 4],
}

/// A routine that sends to `target`, or to a new session.
fn routine(db: &Database, name: &str, target: Option<&str>) -> String {
    let target = match target {
        Some(id) => ScheduleTarget::Session(id.to_string()),
        None => ScheduleTarget::NewSessionInWorkspace("w1".into()),
    };
    db.create_agent_cron_task(&target, Some(name), "0 0 * * *", "p", true, None, None)
        .unwrap()
        .id
}

/// A routine with a new session each time, made at a paired machine.
fn theirs(db: &Database, name: &str) -> String {
    let mai = RemoteSender {
        name: "Mai".into(),
        role: "BA".into(),
        pairing: String::new(),
    };
    let target = ScheduleTarget::NewSessionInWorkspace("w1".into());
    let made = db.change_scheduled_task_as(Some(&mai), |db| {
        db.create_agent_cron_task(&target, Some(name), "0 0 * * *", "p", true, None, None)
            .map_err(|e| e.to_string())
    });
    made.unwrap().id
}

fn world() -> World {
    let db = Database::open_in_memory().unwrap();
    db.insert_repository(&make_repo("r1")).unwrap();
    db.insert_workspace(&make_workspace("w1", "r1")).unwrap();
    let session = || db.create_chat_session("w1").unwrap().id;
    let (private, shared, codex) = (session(), session(), session());
    db.set_app_setting(&format!("model_provider:{codex}"), "codex")
        .unwrap();
    let routines = [
        routine(&db, "nightly", Some(&private)),
        routine(&db, "weekly", Some(&shared)),
        routine(&db, "fresh", None),
        theirs(&db, "theirs"),
    ];
    for (message, attachment, session) in
        [("m1", "a-private", &private), ("m2", "a-shared", &shared)]
    {
        db.insert_chat_message(&ChatMessage {
            id: message.into(),
            workspace_id: "w1".into(),
            chat_session_id: session.clone(),
            role: ChatRole::User,
            content: "secret".into(),
            cost_usd: None,
            duration_ms: None,
            created_at: String::new(),
            thinking: None,
            input_tokens: None,
            output_tokens: None,
            cache_read_tokens: None,
            cache_creation_tokens: None,
            scheduled_task_id: None,
        })
        .unwrap();
        db.insert_attachment(&Attachment {
            id: attachment.into(),
            message_id: message.into(),
            filename: "f".into(),
            media_type: "text/plain".into(),
            data: vec![0],
            width: None,
            height: None,
            size_bytes: 1,
            created_at: String::new(),
            origin: Default::default(),
            tool_use_id: None,
        })
        .unwrap();
    }
    World {
        db,
        private,
        shared,
        codex,
        routines,
    }
}

impl World {
    fn with_gate<T>(&self, f: impl FnOnce(&Gate<'_>) -> T) -> T {
        f(&Gate {
            db: &self.db,
            is_shared: &|id| id == self.shared,
            runs_claude: &|_| false,
            session_for_credential: &|auth| match auth {
                "auth-private" => Some(self.private.clone()),
                "auth-shared" => Some(self.shared.clone()),
                _ => None,
            },
        })
    }

    fn admit(&self, method: &str, params: Value) -> Result<MethodRule, String> {
        self.with_gate(|gate| gate.admit(method, &params))
    }

    fn allowed(&self, event: &str, payload: Value) -> bool {
        self.with_gate(|gate| gate.event_allowed(event, &payload))
    }
}

/// A method added to any of the routers without a rule fails here, and is
/// refused at run time.
#[test]
fn every_routable_method_has_a_rule() {
    let missing: Vec<_> = routable_methods()
        .into_iter()
        .filter(|m| method_rule(m).is_none())
        .collect();
    assert_eq!(
        missing,
        Vec::<String>::new(),
        "add a rule in remote_gate.rs"
    );
    assert_eq!(
        world().admit("a_method_from_the_future", json!({})),
        Err("Unknown method: a_method_from_the_future".into())
    );
}

/// Another agent means another company that gets what is said, and the account
/// of the person at this computer.
#[test]
fn nobody_else_hands_a_session_to_another_agent() {
    let w = world();
    let methods = [
        "get_session_agents",
        "switch_session_agent",
        "get_session_models",
        "change_session_model",
        "get_session_servers",
        "get_session_shell",
    ];
    for method in methods {
        assert!(matches!(method_rule(method), Some(MethodRule::HostOnly)));
        let asked = json!({"chat_session_id": w.shared, "agent": "codex", "stop_work": true});
        assert!(w.admit(method, asked).is_err(), "{method}");
    }
}

/// It reads any file of the person at this computer.
#[test]
fn files_of_this_computer_are_not_read_for_others() {
    let name = "read_file_as_base64";
    assert!(!routable_methods().contains(name));
    assert!(method_rule(name).is_none());
    let sources = [
        HOST_SRC,
        include_str!("remote_gate.rs"),
        include_str!("ipc.rs"),
        include_str!("../../src-server/src/handler.rs"),
        include_str!("../../src-server/src/connection.rs"),
    ];
    assert!(sources.iter().all(|source| !source.contains(name)));
    let params = json!({ "path": "/etc/hostname", "any": true });
    assert_eq!(
        world().admit(name, params),
        Err(format!("Unknown method: {name}"))
    );
}

/// The files of a workspace are for those who see one of its sessions.
#[test]
fn files_are_shown_where_a_session_is_shared() {
    let w = world();
    w.db.insert_workspace(&make_workspace("w2", "r1")).unwrap();
    let methods = owlroom::workspace_files::METHODS.iter();
    for method in methods.chain(&["load_diff_files"]) {
        let look = |id: &str| w.admit(method, json!({ "workspace_id": id }));
        assert!(look("w1").is_ok(), "{method}");
        for hidden in ["w2", "nowhere", ""] {
            assert_eq!(look(hidden), Err(NOT_FOUND.into()), "{method} {hidden}");
        }
    }
}

/// The client names the folder whose changes it wants to see. Any other folder
/// of this computer would show the files in it.
#[test]
fn changes_are_only_read_in_the_folder_of_a_workspace() {
    let w = world();
    // Of one without a shared session, as when sharing ended.
    let mut quiet = make_workspace("w2", "r1");
    quiet.worktree_path = Some("/tmp/w2".into());
    w.db.insert_workspace(&quiet).unwrap();
    for method in ["load_file_diff", "load_commit_file_diff"] {
        let look = |params: Value| w.admit(method, params);
        // As `make_workspace` has it.
        assert!(look(json!({ "worktree_path": "/tmp/w1" })).is_ok());
        for other in [
            "/tmp/w2",
            "/etc",
            "/",
            "/tmp",
            "/tmp/w1/..",
            "/tmp/w1/src",
            "",
        ] {
            assert_eq!(
                look(json!({ "worktree_path": other, "file_path": "passwd" })),
                Err(NOT_FOUND.into()),
                "{method} {other}"
            );
        }
        assert_eq!(look(json!({})), Err(NOT_FOUND.into()), "{method}");
    }
}

/// Whatever the method, naming a private session in any spelling is refused
/// with the words used for a session that does not exist.
#[test]
fn no_method_accepts_a_private_session() {
    let w = world();
    for method in routable_methods() {
        for key in SESSION_KEYS {
            for id in [w.private.as_str(), "no-such-session"] {
                assert_eq!(
                    w.admit(&method, json!({ *key: id })),
                    Err(NOT_FOUND.into()),
                    "{method} {key}"
                );
            }
        }
        // A visible session does not carry a private one through.
        assert_eq!(
            w.admit(
                &method,
                json!({"chat_session_id": w.shared, "session_id": w.private})
            ),
            Err(NOT_FOUND.into()),
            "{method}"
        );
    }
}

/// The methods the contract lists serve shared and Codex sessions, and none
/// runs without naming one.
#[test]
fn session_methods_need_a_visible_session() {
    let w = world();
    let session_methods: Vec<String> = routable_methods()
        .into_iter()
        .filter(|m| {
            matches!(
                method_rule(m),
                Some(MethodRule::Session | MethodRule::Replaces)
            )
        })
        .collect();
    for listed in [
        "get_chat_session",
        "rename_chat_session",
        "archive_chat_session",
        "reset_agent_session",
        "stop_agent",
        "load_chat_history",
        "get_chat_snapshot",
        "load_completed_turns",
        "load_attachments_for_session",
        "send_chat_message",
        "steer_queued_chat_message",
        "list_session_additional_dirs",
        "add_session_additional_dir",
        "remove_session_additional_dir",
        "clear_session_additional_dirs",
        "submit_agent_answer",
        "submit_agent_approval",
        "submit_plan_approval",
        "clear_attention",
        "list_child_runs",
        "list_chat_child_processes",
        "request_child_run_stop",
        "get_subagent_runs",
        "stop_agent_background_task",
        "prepare_cross_harness_migration",
    ] {
        assert!(session_methods.iter().any(|m| m == listed), "{listed}");
    }
    for method in &session_methods {
        for id in [&w.shared, &w.codex] {
            assert!(w.admit(method, json!({"chat_session_id": id})).is_ok());
            assert!(w.admit(method, json!({"session_id": id})).is_ok());
        }
        assert!(w.admit(method, json!({})).is_err(), "{method}");
        assert!(w.admit(method, json!({"session_id": 7})).is_err());
    }
}

#[test]
fn rows_are_resolved_to_their_session() {
    let w = world();
    let refused = Err(NOT_FOUND.to_string());
    for key in ["attachment_id", "attachmentId"] {
        let load = |id: &str| w.admit("load_attachment_data", json!({ key: id }));
        assert_eq!(load("a-private"), refused);
        assert_eq!(load("nope"), refused);
        assert!(load("a-shared").is_ok());
    }
    for method in [
        "routine.update",
        "routine.delete",
        "routine.run",
        "routine.pause",
        "routine.resume",
    ] {
        assert_eq!(w.admit(method, json!({"id": w.routines[0]})), refused);
        // By name, in either param.
        assert_eq!(w.admit(method, json!({"id": "nightly"})), refused);
        assert_eq!(w.admit(method, json!({"name": "nightly"})), refused);
        assert!(w.admit(method, json!({"id": w.routines[1]})).is_ok());
        // This machine's own one opens its session here each time.
        assert_eq!(w.admit(method, json!({"id": w.routines[2]})), refused);
        assert_eq!(w.admit(method, json!({"id": "fresh"})), refused);
        assert!(w.admit(method, json!({"id": w.routines[3]})).is_ok());
    }
    // Pointing a visible routine at a private session.
    assert_eq!(
        w.admit(
            "routine.update",
            json!({"id": w.routines[1], "session": w.private})
        ),
        refused
    );
    for method in ["routine.create", "schedule_wakeup"] {
        assert_eq!(w.admit(method, json!({"session": w.private})), refused);
        assert!(w.admit(method, json!({"workspace_id": "w1"})).is_ok());
    }
    for method in ["child_run.start", "child_run.finish", "child_run.poll"] {
        assert_eq!(
            w.admit(method, json!({"child_auth": "auth-private"})),
            refused
        );
        assert_eq!(w.admit(method, json!({})), refused);
        assert!(
            w.admit(method, json!({"child_auth": "auth-shared"}))
                .is_ok()
        );
    }
    assert_eq!(
        w.admit("factory_run_report", json!({"run_id": "x"})),
        refused
    );
    assert_eq!(w.admit("factory_proposal_get", json!({"id": "x"})), refused);
    assert!(
        w.admit(
            "set_claude_session_shared",
            json!({"chat_session_id": w.shared, "shared": false})
        )
        .is_err()
    );
    assert!(
        w.admit("fork_claude_session", json!({"chat_session_id": w.shared}))
            .is_err()
    );
}

/// The history of every session in the workspace goes with it.
#[test]
fn a_workspace_with_a_private_session_is_not_archived_for_others() {
    let w = world();
    let archive = |id: &str| w.admit("archive_workspace", json!({ "workspace_id": id }));
    let refused = Err("Only the host can archive this workspace".to_string());
    assert_eq!(archive("w1"), refused);

    w.db.insert_workspace(&make_workspace("w2", "r1")).unwrap();
    let own = w.db.list_chat_sessions_for_workspace("w2", true).unwrap();
    let provider = format!("model_provider:{}", own[0].id);
    w.db.set_app_setting(&provider, "codex").unwrap();
    assert!(archive("w2").is_ok());
    // Also when the only private one is closed.
    let closed = w.db.create_chat_session("w2").unwrap().id;
    assert_eq!(archive("w2"), refused);
    w.db.archive_chat_session_only(&closed).unwrap();
    assert_eq!(archive("w2"), refused);
}

#[test]
fn workspaces_are_only_deleted_by_the_host() {
    let refused = world().admit("delete_workspaces_bulk", json!({ "ids": ["w1"] }));
    assert_eq!(refused, Err("Only the host machine can do this".into()));
}

/// Archiving a factory with its workers archives their workspaces.
#[test]
fn a_factory_is_not_archived_with_private_workers_for_others() {
    use owlroom::factory::state::{self, NewFactory, NewTask};
    let w = world();
    for id in ["lead", "w2"] {
        w.db.insert_workspace(&make_workspace(id, "r1")).unwrap();
    }
    let new = NewFactory {
        repository_id: "r1".into(),
        lead_workspace_id: "lead".into(),
        lead_session_id: None,
        name: "F".into(),
        goal: "G".into(),
        recipe: owlroom::factory::recipe::default_recipe(),
        permissions: Default::default(),
        max_workers: 2,
        budget_usd: None,
        delivery_mode: None,
        integration_branch: None,
    };
    let factory = state::create_factory(&w.db, new).unwrap().id;
    let new = NewTask {
        factory_id: factory.clone(),
        title: "T".into(),
        ..NewTask::default()
    };
    let task = state::create_task(&w.db, new).unwrap().id;
    state::attach_workspace(&w.db, &task, "w2").unwrap();
    let archive = |workers: bool| {
        let params = json!({ "factory_id": factory, "archive_workers": workers });
        w.admit("factory_archive", params)
    };

    let refused = "Only the host can archive the workspaces of this factory";
    assert_eq!(archive(true), Err(refused.into()));
    // The workspaces stay.
    assert!(archive(false).is_ok());
    let complete = w.admit("factory_complete", json!({ "factory_id": factory }));
    assert!(complete.is_ok());

    for session in w.db.list_chat_sessions_for_workspace("w2", true).unwrap() {
        let provider = format!("model_provider:{}", session.id);
        w.db.set_app_setting(&provider, "codex").unwrap();
    }
    assert!(archive(true).is_ok());
}

/// How Claude opens here (`claude_open_mode`) is decided on this machine.
#[test]
fn app_settings_are_out_of_reach() {
    let w = world();
    for method in ["set_app_setting", "delete_app_setting", "get_app_setting"] {
        let params = json!({"key": "claude_open_mode", "value": "bypass"});
        assert!(w.admit(method, params).is_err(), "{method}");
    }
}

/// A delete by id also takes a routine that has the id as its name.
#[test]
fn a_private_routine_named_like_a_shared_one_is_refused() {
    let w = world();
    let shared = &w.routines[1];
    assert!(w.admit("routine.delete", json!({ "id": shared })).is_ok());
    routine(&w.db, shared, Some(&w.private));
    assert!(w.admit("routine.delete", json!({ "id": shared })).is_err());
}

#[test]
fn results_leave_private_sessions_out() {
    let w = world();
    let filtered = |rule, mut value: Value| {
        w.with_gate(|gate| gate.filter_result(rule, &mut value));
        value
    };
    // A session row's own `session_id` is Claude's id, not ours.
    let row = |id: &str| json!({"id": id, "session_id": w.shared});
    assert_eq!(
        filtered(
            MethodRule::ListSessions,
            json!([row(&w.private), row(&w.shared), row(&w.codex)])
        ),
        json!([row(&w.shared), row(&w.codex)])
    );
    assert_eq!(
        filtered(
            MethodRule::InitialData,
            json!({"workspaces": [1], "last_messages": [
                {"chat_session_id": w.private, "content": "secret"},
                {"content": "names no session"},
                {"chat_session_id": w.shared, "content": "ok"},
            ]})
        ),
        json!({"workspaces": [1], "last_messages": [
            {"chat_session_id": w.shared, "content": "ok"},
        ], "may_open_sessions": false})
    );
    let routines = filtered(
        MethodRule::ListRoutines,
        json!([
            {"id": "1", "chat_session_id": w.private},
            {"id": "2", "chat_session_id": null, "last_run": {"chat_session_id": w.private}},
            {"id": "3", "chat_session_id": w.shared, "last_run": {"chat_session_id": w.shared}},
            {"id": "4", "remote_sender": {"name": "Mai"}, "last_run": {"chat_session_id": w.private}},
        ]),
    );
    assert!(!routines.to_string().contains(&w.private));
    let ids: Vec<_> = routines
        .as_array()
        .unwrap()
        .iter()
        .map(|r| &r["id"])
        .collect();
    assert_eq!(ids, ["3", "4"]);
}

/// The row as the app lists it says whose routine it is.
#[test]
fn a_listed_routine_names_its_sender() {
    let w = world();
    let rows = json!(w.db.list_agent_scheduled_tasks().unwrap());
    let mut listed = rows.clone();
    w.with_gate(|gate| gate.filter_result(MethodRule::ListRoutines, &mut listed));
    let mut ids: Vec<_> = listed
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str())
        .collect();
    ids.sort();
    let mut seen = [Some(w.routines[1].as_str()), Some(w.routines[3].as_str())];
    seen.sort();
    assert_eq!(ids, seen);
}

/// A review runs in a session; how it goes is that session's business.
#[test]
fn a_review_in_a_private_session_is_left_out() {
    let w = world();
    let link = |id: &str| json!({"workspace_id": "w1", "review_run": {"chat_session_id": id}});
    let bare = json!({"workspace_id": "w1"});
    let mut data = json!({"workspace_scm_links": [link(&w.private), link(&w.shared), bare]});
    w.with_gate(|gate| gate.filter_result(MethodRule::InitialData, &mut data));
    let seen = json!([bare, link(&w.shared), bare]);
    assert_eq!(data["workspace_scm_links"], seen);
}

/// Answers about routines and the factory board name the sessions they used.
#[test]
fn ids_of_private_sessions_are_blanked() {
    let w = world();
    let runs = |id: Value| json!({"id": "1", "last_run": {"chat_session_id": id, "error": null}});
    let board = |id: Value| {
        json!([{"id": "f", "lead_session_id": id, "tasks": [{"session_id": id,
            "reviewer_session_id": id, "abandoned_session": id}]}])
    };
    for (method, answer) in [
        ("routine.pause", &runs as &dyn Fn(Value) -> Value),
        ("routine.resume", &runs),
        ("factory_get", &board),
        ("factory_list", &board),
    ] {
        let rule = method_rule(method).unwrap();
        for (id, seen) in [
            (&w.private, Value::Null),
            (&w.shared, json!(w.shared)),
            (&w.codex, json!(w.codex)),
        ] {
            let mut result = answer(json!(id));
            w.with_gate(|gate| gate.filter_result(rule, &mut result));
            assert_eq!(result, answer(seen), "{method}");
        }
    }
}

#[test]
fn every_forwarded_event_has_a_rule_and_private_ones_stay_home() {
    let w = world();
    for &event in crate::remote_host::FORWARDED_EVENTS {
        let rule = event_rule(event).unwrap_or_else(|| panic!("no rule for {event}"));
        if rule != EventRule::Session {
            continue;
        }
        for key in ["chat_session_id", "session_id"] {
            assert!(!w.allowed(event, json!({ key: w.private })), "{event}");
            assert!(w.allowed(event, json!({ key: w.shared })), "{event}");
            assert!(w.allowed(event, json!({ key: w.codex })), "{event}");
        }
        assert!(!w.allowed(event, json!({"workspace_id": "w1"})), "{event}");
    }
    assert!(!w.allowed(
        "chat-session-created",
        json!({"id": w.private, "session_id": w.shared})
    ));
    assert!(w.allowed(
        "chat-session-created",
        json!({"id": w.shared, "session_id": null})
    ));
    assert!(w.allowed("pty-output", json!({"pty_id": 1, "data": []})));
    assert!(!w.allowed(
        "an-event-without-a-rule",
        json!({"chat_session_id": w.shared})
    ));
}

/// Agent task output names only its tab.
#[test]
fn agent_task_output_follows_the_tab_to_its_session() {
    let w = world();
    let tab = |id: i64, session: &str| {
        w.db.insert_terminal_tab(&TerminalTab {
            id,
            workspace_id: "w1".into(),
            title: "t".into(),
            kind: TerminalTabKind::AgentTask,
            is_script_output: false,
            sort_order: 0,
            created_at: String::new(),
            agent_chat_session_id: Some(session.into()),
            agent_tool_use_id: None,
            agent_task_id: None,
            output_path: None,
            task_status: None,
            task_summary: None,
        })
        .unwrap();
    };
    tab(11, &w.private);
    tab(12, &w.shared);
    assert!(!w.allowed("agent-task-output", json!({"tab_id": 11, "data": [1]})));
    assert!(w.allowed("agent-task-output", json!({"tab_id": 12, "data": [1]})));
    assert!(!w.allowed("agent-task-output", json!({"tab_id": 99, "data": [1]})));
}

#[test]
fn stopping_to_share_sends_one_short_message() {
    let live = json!({"chat_session_id": "s", "workspace_id": "w", "state": "running",
        "viewers": [{"name": "Mai"}], "shared": true});
    assert_eq!(changed_payload(&live, true, true), Some(live.clone()));
    assert_eq!(
        changed_payload(&live, false, true),
        Some(json!({"chat_session_id": "s", "workspace_id": "w", "shared": false}))
    );
    assert_eq!(changed_payload(&live, false, false), None);
}

/// A session stored as another agent's, in which Claude runs all the same,
/// is as private as any other Claude session.
#[test]
fn a_running_claude_is_private_whatever_is_stored() {
    let w = world();
    let gate = |runs_claude: bool| Gate {
        db: &w.db,
        is_shared: &|_| false,
        runs_claude: if runs_claude { &|_| true } else { &|_| false },
        session_for_credential: &|_| None,
    };
    assert!(gate(false).is_visible(&w.codex));
    assert!(!gate(true).is_visible(&w.codex));
}
