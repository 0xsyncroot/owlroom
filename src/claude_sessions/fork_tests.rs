use std::path::Path;

use super::*;
use crate::db::test_support::setup_db_with_workspace;

const OLD: &str = "11111111-2222-4333-8444-555555555555";

/// Claude's folder with these conversations about `/w`.
fn runtime(dir: &Path, conversations: &[&str]) -> AgentBackendRuntime {
    let folder = dir.join("projects/-w");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    for id in conversations {
        std::fs::write(folder.join(format!("{id}.jsonl")), "{}\n").unwrap();
    }
    AgentBackendRuntime {
        claude_config_dir: Some(dir.to_path_buf()),
        ..Default::default()
    }
}

#[test]
fn a_fork_starts_from_its_original_until_it_has_words_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let db = setup_db_with_workspace();
    let id = db.create_chat_session("w1").unwrap().id;
    db.save_chat_session_state(&id, OLD, 2).unwrap();
    let original = db.get_chat_session(&id).unwrap().unwrap();
    let fork = db
        .create_claude_fork(&original, "x (fork)", |_| {})
        .unwrap()
        .id;
    let own = db.claude_fork_id(&fork).unwrap().unwrap();
    let start = |id: &str, saved: Option<&str>, has: &[&str]| {
        let runtime = runtime(dir.path(), has);
        start_for(&db, id, Path::new("/w"), saved, &runtime, None).unwrap()
    };

    // Also when it was started before, and nobody wrote anything.
    for _ in 0..2 {
        let first = start(&fork, Some(OLD), &[OLD]);
        save(&db, &fork, &first, 2).unwrap();
        assert_eq!(first.fork_of.as_deref(), Some(OLD));
        assert_eq!((first.session_id.as_str(), first.saved_id()), (&*own, OLD));
    }
    let plain = start(&id, Some(OLD), &[OLD]);
    assert_eq!((plain.saved_id(), plain.resume), (OLD, true));
    assert_eq!(plain.fork_of, None);

    // It wrote, and the app ended before it could note that.
    let later = start(&fork, Some(OLD), &[OLD, &own]);
    assert_eq!((later.saved_id(), later.resume), (&*own, true));
    assert_eq!(later.fork_of, None);
    // That start did not happen: nobody was signed in. It is still the fork.
    let again = start(&fork, Some(OLD), &[OLD, &own]);
    assert_eq!(again, later);
    save(&db, &fork, &later, 2).unwrap();
    assert_eq!(db.claude_fork_id(&fork).unwrap(), None);
    let row = db.get_chat_session(&fork).unwrap().unwrap();
    assert_eq!(row.session_id.as_deref(), Some(&*own));
    // And goes on with whatever is saved.
    assert_eq!(start(&fork, Some(&own), &[OLD, &own]).session_id, own);
}

#[test]
fn a_fork_whose_original_is_gone_begins_anew() {
    let dir = tempfile::tempdir().unwrap();
    let db = setup_db_with_workspace();
    let id = db.create_chat_session("w1").unwrap().id;
    let original = db.get_chat_session(&id).unwrap().unwrap();
    let fork = db
        .create_claude_fork(&original, "x (fork)", |_| {})
        .unwrap()
        .id;
    let runtime = runtime(dir.path(), &[]);
    let start = start_for(&db, &fork, Path::new("/w"), Some(OLD), &runtime, None).unwrap();
    assert!(!start.resume && start.fork_of.is_none());
    save(&db, &fork, &start, 0).unwrap();
    assert_eq!(db.claude_fork_id(&fork).unwrap(), None);
}

#[cfg(feature = "native-pty")]
#[test]
fn a_fork_of_a_fork_is_no_longer_name() {
    use super::sessions::without_fork;
    assert_eq!(without_fork("Tax (fork)"), "Tax");
    assert_eq!(without_fork("Tax (fork) 12"), "Tax");
    assert_eq!(without_fork("Tax (fork) rules"), "Tax (fork) rules");
    assert_eq!(without_fork("Tax 2"), "Tax 2");
}
