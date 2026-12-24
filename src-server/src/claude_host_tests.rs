use super::*;

fn restricted(level: &str) -> Limits {
    Limits {
        level: Some(level.into()),
        plan_mode: false,
    }
}

fn prompt(params: Value) -> Prompt {
    serde_json::from_value(params).unwrap()
}

/// The app on another machine sends all fields.
#[test]
fn what_nobody_chose_may_be_null() {
    let asked = prompt(json!({
        "content": null, "model": null, "effort": null, "plan_mode": null,
        "permission_level": null, "attachments": null, "mentioned_files": null,
    }));
    assert!(asked.content.is_none() && asked.attachments.is_none());
    let file = json!({"filename": "a.png", "media_type": null, "data_base64": ""});
    prompt(json!({"attachments": [file]}));
}

#[test]
fn the_apps_defaults_are_not_a_choice() {
    let db = Database::open_in_memory().unwrap();
    let asked = json!({
        "content": "hi", "model": "opus", "effort": "high",
        "plan_mode": true, "permission_level": "full", "fast_mode": true,
    });
    let choice = prompt(asked.clone()).choice(&db).unwrap();
    assert_eq!(choice.model.as_deref(), Some("opus"));
    assert_eq!(choice.effort.as_deref(), Some("high"));
    assert!(choice.plan_mode);
    assert_eq!(choice.level, None);

    db.set_app_setting("default_model", "opus").unwrap();
    db.set_app_setting("default_effort", "high").unwrap();
    db.set_app_setting("default_plan_mode", "true").unwrap();
    assert_eq!(prompt(asked).choice(&db).unwrap(), Choice::default());
}

#[test]
fn a_limited_prompt_never_reaches_a_process_that_may_do_more() {
    let mut launches = Launches::default();
    let choose = |launches: &mut Launches, limits: &Limits, runs| {
        launches.choose("s", Choice::default(), limits, runs)
    };
    let readonly = restricted("readonly");
    // Nothing runs: the launch will be limited.
    assert_eq!(choose(&mut launches, &readonly, false), Ok(()));
    assert!(launches.chosen.remove("s").is_some());
    // Running, started by nobody we know, or with fewer limits.
    assert!(choose(&mut launches, &readonly, true).is_err());
    assert_eq!(choose(&mut launches, &Limits::default(), true), Ok(()));
    let started = |limits: Limits| (limits, Instant::now());
    launches
        .limits
        .insert("s".into(), started(readonly.clone()));
    assert_eq!(choose(&mut launches, &readonly, true), Ok(()));
    assert!(choose(&mut launches, &restricted("standard"), true).is_err());
    // Starting right now.
    launches
        .limits
        .insert("s".into(), started(Limits::default()));
    assert!(choose(&mut launches, &readonly, false).is_err());
    assert!(launches.chosen.is_empty());
}

#[test]
fn other_agents_are_known_by_their_pick_or_their_past() {
    assert!(ran_other("'/opt/codex app/codex' app-server") || ran_other("/usr/bin/codex exec"));
    assert!(ran_other(r"C:\bin\agy.exe --x"));
    assert!(!ran_other("/usr/local/bin/claude --resume x"));
    assert!(!ran_other(""));
}
