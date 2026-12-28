use super::*;
use crate::ipc::tests::{make_repo, make_workspace};

/// A Claude session in a workspace with a worktree.
fn world() -> (Database, String) {
    let db = Database::open_in_memory().unwrap();
    db.insert_repository(&make_repo("r1")).unwrap();
    let mut workspace = make_workspace("w1", "r1");
    workspace.worktree_path = Some("/tmp/w1".into());
    db.insert_workspace(&workspace).unwrap();
    let id = db.create_chat_session("w1").unwrap().id;
    (db, id)
}

fn read(db: &Database, id: &str, choice: Option<LaunchChoice>) -> Result<Plan, String> {
    Plan::read(db, id, nobody(), choice)
}

/// A session outside any factory and review.
fn nobody() -> SessionFactoryInfo {
    SessionFactoryInfo {
        active_run: None,
        reviewer: false,
        project_review: None,
    }
}

fn reviewer() -> SessionFactoryInfo {
    SessionFactoryInfo {
        reviewer: true,
        ..nobody()
    }
}

/// Opening a session is typing `claude` in its folder: what the app keeps for
/// its own chat does not reach the command line.
#[tokio::test]
async fn the_apps_defaults_do_not_reach_the_cli() {
    let (db, id) = world();
    // The person's own CLI settings decide about permissions, too.
    db.set_app_setting(OPEN_MODE_SETTING, "cli").unwrap();
    for (key, value) in [
        ("default_model".to_string(), "opus"),
        ("permission_level".to_string(), "full"),
        ("default_permission_level".to_string(), "full"),
        (format!("permission_level:{id}"), "full"),
        (format!("model:{id}"), "sonnet"),
        ("default_effort".to_string(), "high"),
        ("default_thinking".to_string(), "true"),
        ("default_fast_mode".to_string(), "true"),
        ("default_plan_mode".to_string(), "true"),
    ] {
        db.set_app_setting(&key, value).unwrap();
    }
    let plan = read(&db, &id, None).unwrap();
    assert_eq!(plan.permission(), None);
    assert_eq!(plan.settings.model, None);
    assert_eq!(plan.settings.effort, None);
    assert!(!plan.settings.plan_mode && !plan.settings.fast_mode);
    assert!(!plan.settings.thinking_enabled && !plan.settings.review_session);

    let args = args(plan).await;
    for flag in [
        "--model",
        "--effort",
        "--permission-mode",
        "--dangerously-skip-permissions",
        "--allowedTools",
        "--print",
    ] {
        assert!(!args.iter().any(|a| a.starts_with(flag)), "{args:?}");
    }
    assert!(!args.contains(&"-p".to_string()), "{args:?}");
    assert!(args.contains(&"--session-id".to_string()), "{args:?}");
}

/// The command line `plan` leads to, in a folder that exists.
async fn args(mut plan: Plan) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    plan.worktree = dir.path().to_path_buf();
    let start = SessionStart {
        session_id: "0b7e2c1a-0000-4000-8000-000000000000".into(),
        resume: false,
        fork_of: None,
    };
    let mut params = plan.params(start);
    params.resolved_env = Some(with_claude(dir.path()));
    let command = claude_sessions::build_native_claude(params).await;
    let args = command.map_err(|e| e.to_string()).unwrap().args;
    args.iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

/// An environment with a `claude` in `dir`, for a machine that has none. It is
/// only looked up, never started.
fn with_claude(dir: &Path) -> ResolvedEnv {
    let name = if cfg!(windows) {
        "claude.exe"
    } else {
        "claude"
    };
    std::fs::write(dir.join(name), "").unwrap();
    let path = dir.to_str().unwrap().to_string();
    ResolvedEnv {
        vars: [("PATH".to_string(), Some(path))].into_iter().collect(),
        ..Default::default()
    }
}

#[tokio::test]
async fn an_explicit_choice_reaches_the_cli() {
    let (db, id) = world();
    let choice = LaunchChoice {
        model: Some("opus".into()),
        effort: Some("high".into()),
        plan_mode: true,
        permission_level: Some("readonly".into()),
        ..Default::default()
    };
    let plan = read(&db, &id, Some(choice)).unwrap();
    assert_eq!(plan.settings.model.as_deref(), Some("opus"));
    assert_eq!(plan.settings.effort.as_deref(), Some("high"));
    assert!(plan.settings.plan_mode);
    assert_eq!(
        plan.permission(),
        Some(owlroom::permissions::tools_for_level("readonly"))
    );
    let args = args(plan).await;
    assert!(
        args.windows(2).any(|a| a == ["--model", "opus"]),
        "{args:?}"
    );
    let bypass = |a: &String| a.contains("dangerously") || a == "bypassPermissions";
    assert!(!args.iter().any(bypass), "{args:?}");
}

/// A reviewer stays capped, whoever starts it and whatever they ask for.
#[test]
fn a_review_is_capped_without_and_with_a_choice() {
    let (db, id) = world();
    let full = LaunchChoice {
        permission_level: Some("full".into()),
        ..Default::default()
    };
    for choice in [None, Some(full)] {
        let plan = Plan::read(&db, &id, reviewer(), choice).unwrap();
        assert_eq!(plan.level.as_deref(), Some("review"));
        assert!(plan.settings.review_session);
        assert!(!plan.permission().unwrap().contains(&"*".to_string()));
    }
}

#[test]
fn sessions_open_with_permissions_bypassed_unless_set_otherwise() {
    let (db, id) = world();
    assert_eq!(read(&db, &id, None).unwrap().open_mode, OpenMode::Bypass);
    db.set_app_setting(OPEN_MODE_SETTING, "cli").unwrap();
    assert_eq!(read(&db, &id, None).unwrap().open_mode, OpenMode::Cli);
}

#[test]
fn only_a_claude_session_that_exists_can_open() {
    let (db, id) = world();
    let error = |id: &str| read(&db, id, None).err().unwrap();
    assert_eq!(error("nope"), NOT_FOUND);

    let codex = db.create_chat_session("w1").unwrap().id;
    db.set_app_setting(&format!("model_provider:{codex}"), "codex")
        .unwrap();
    assert_eq!(error(&codex), NOT_CLAUDE);

    db.archive_chat_session_only(&id).unwrap();
    assert!(error(&id).contains("archived"));
}

#[test]
fn claude_moving_to_another_conversation_is_saved() {
    let (db, id) = world();
    db.save_chat_session_state(&id, "old", 3).unwrap();
    save_claude_id(&db, &id, "new").unwrap();
    let row = db.get_chat_session(&id).unwrap().unwrap();
    assert_eq!(
        (row.session_id.as_deref(), row.turn_count),
        (Some("new"), 3)
    );
    save_claude_id(&db, "gone", "x").unwrap();
}

#[test]
fn a_claude_on_the_workspaces_path_counts() {
    let dir = tempfile::tempdir().unwrap();
    let dirs = dir.path().to_string_lossy().into_owned();
    assert!(!on_path(&dirs));
    let name = if cfg!(windows) {
        "claude.exe"
    } else {
        "claude"
    };
    std::fs::write(dir.path().join(name), "").unwrap();
    assert!(on_path(&dirs));
}

fn readonly() -> LaunchChoice {
    LaunchChoice {
        permission_level: Some("readonly".into()),
        ..Default::default()
    }
}

/// The card comes back when Claude's own sign-in was not finished.
#[test]
fn the_terminal_is_chosen_for_one_start_of_one_session() {
    let launches = Launches::default();
    launches.use_terminal("a");
    assert!(!launches.takes_terminal("b"));
    assert!(launches.takes_terminal("a"));
    assert!(!launches.takes_terminal("a"));
}

/// The card asks whether somebody is signed in while a send may wait.
#[test]
fn a_question_takes_nothing_from_the_next_launch() {
    let (db, id) = world();
    let launches = Launches::default();
    let wanted = Limits::of(&nobody(), &readonly());
    launches.choose(&id, readonly(), &wanted, false).unwrap();
    launches.use_terminal(&id);
    let row = || format!("{:?}", db.get_chat_session(&id).unwrap());
    let before = row();

    assert_eq!(plan_of(&db, &id, None).unwrap().level, None);
    assert_eq!(row(), before);

    let launch = plan_of(&db, &id, Some(&launches)).unwrap();
    assert_eq!(launch.level.as_deref(), Some("readonly"));
    assert!(launches.takes_terminal(&id));
}

#[test]
fn a_session_that_waits_for_a_sign_in_stays_claudes() {
    let (db, id) = world();
    let marked = || db.get_chat_session(&id).unwrap().unwrap().cli_invocation;
    keep_as_claude(&db, &id, "Another trouble").unwrap();
    assert_eq!(marked(), None);
    keep_as_claude(&db, &id, SIGNED_OUT).unwrap();
    assert_eq!(marked().as_deref(), Some("claude"));
}

/// A prompt that asked for less must not reach a Claude that may do more.
#[test]
fn a_restricted_prompt_does_not_reach_an_open_process() {
    let launches = Launches::default();
    let choose = |choice: LaunchChoice, runs| {
        let wanted = Limits::of(&nobody(), &choice);
        launches.choose("s", choice, &wanted, runs)
    };
    // Nothing runs: the launch takes the choice.
    choose(readonly(), false).unwrap();
    assert_eq!(launches.begin("s", &nobody()), Some(readonly()));
    // Running read-only: the same and an unrestricted ask are fine.
    choose(readonly(), true).unwrap();
    choose(LaunchChoice::default(), true).unwrap();
    let plan = LaunchChoice {
        plan_mode: true,
        ..Default::default()
    };
    assert_eq!(choose(plan, true), Err(MORE_ALLOWED.into()));

    // Someone opened it without limits; also while it is still starting.
    launches.over("s");
    assert_eq!(launches.begin("s", &nobody()), None);
    for runs in [false, true] {
        assert_eq!(choose(readonly(), runs), Err(MORE_ALLOWED.into()));
    }
    launches.over("s");
    choose(readonly(), false).unwrap();
    launches.withdraw("s");
    assert_eq!(launches.begin("s", &nobody()), None);
}
