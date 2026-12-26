//! What is shared stays so when the app starts again.

use super::*;
use crate::claude_sessions::sharing::Scope;
use crate::db::Database;
use crate::db::test_support::{make_repo, make_workspace};

/// Projects `r1`, with the workspaces `w1` and `w2`, and `r2` with `w3`.
fn host() -> Rig {
    Rig::with("", |host| {
        let path = host.dir.join("test.db");
        let db = Database::open(&path).unwrap();
        for repo in ["r1", "r2"] {
            let folder = format!("/tmp/{repo}");
            db.insert_repository(&make_repo(repo, &folder, repo))
                .unwrap();
        }
        for (workspace, repo) in [("w1", "r1"), ("w2", "r1"), ("w3", "r2")] {
            db.insert_workspace(&make_workspace(workspace, repo, workspace))
                .unwrap();
        }
        host.db = Some(path);
    })
}

impl Rig {
    /// The app as it is after a start.
    fn app(&self, default_shared: bool) -> Arc<ClaudeSessions> {
        let sessions = ClaudeSessions::new(default_shared);
        sessions.set_host(self.host.clone());
        sessions
    }

    fn database(&self) -> Database {
        self.host.open_db().unwrap()
    }

    fn session(&self, workspace: &str) -> String {
        self.database().create_chat_session(workspace).unwrap().id
    }

    fn opened_by(&self, lead: &str) -> String {
        let made = self
            .database()
            .create_named_session("w1", "Child", Some(lead));
        made.unwrap().id
    }
}

fn workspace(id: &str) -> Scope {
    Scope::Workspace(id.into())
}

fn project(id: &str) -> Scope {
    Scope::Project(id.into())
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_shared_is_so_again_after_a_start() {
    let rig = host();
    let [in_w1, private, in_w2, in_w3, alone] =
        ["w1", "w1", "w2", "w3", "w3"].map(|workspace| rig.session(workspace));
    let child = rig.opened_by(&private);
    let me = Viewer::new(LOCAL_VIEWER, "Host", "");

    let app = rig.app(false);
    app.share_all(project("r1"), true, &me).await.unwrap();
    app.share_all(workspace("w2"), false, &me).await.unwrap();
    app.set_shared(&private, false);
    app.set_shared(&alone, true);
    let open = |app: &ClaudeSessions| {
        let all = [&in_w1, &private, &child, &in_w2, &in_w3, &alone];
        all.map(|id| app.is_shared(id))
    };
    let expected = [true, false, false, false, false, true];
    assert_eq!(open(&app), expected);
    drop(app);

    let app = rig.app(false);
    assert_eq!(app.shared_projects(), ["r1"]);
    assert!(app.shared_workspaces().is_empty());
    assert_eq!(open(&app), expected);
    // Later ones follow their project, as before.
    assert!(app.is_shared(&rig.session("w1")));
    assert!(!app.is_shared(&rig.session("w2")));

    // What is switched off stays off, and a workspace that was off is let in
    // with its project.
    app.set_shared(&alone, false);
    app.share_all(project("r1"), true, &me).await.unwrap();
    let expected = [true, false, false, true, false, false];
    assert_eq!(open(&app), expected);
    assert_eq!(open(&rig.app(false)), expected);
    app.share_all(project("r1"), false, &me).await.unwrap();
    let app = rig.app(false);
    assert!(app.shared_projects().is_empty());
    assert_eq!(open(&app), [false; 6]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_keeps_private_what_was_made_so() {
    let rig = host();
    let (lead, plain) = (rig.session("w1"), rig.session("w1"));
    let child = rig.opened_by(&lead);
    let app = rig.app(true);
    assert!(app.is_shared(&lead) && app.is_shared(&child));
    app.set_shared(&lead, false);
    let later = rig.opened_by(&lead);

    let app = rig.app(true);
    assert!(!app.is_shared(&lead) && !app.is_shared(&child) && !app.is_shared(&later));
    // One that nobody knew at the start, too.
    assert!(!app.is_shared(&rig.opened_by(&lead)));
    assert!(app.is_shared(&plain));

    // It stands alone when its lead is gone, but shows no more than before.
    app.removed(&lead).await;
    let app = rig.app(true);
    assert!(!app.is_shared(&child) && app.is_shared(&plain));
}

/// Somebody switched it off, so it must not be on again after a start.
#[tokio::test(flavor = "multi_thread")]
async fn a_choice_that_could_not_be_written_is_written_later() {
    let rig = host();
    let (one, other) = (rig.session("w1"), rig.session("w1"));
    let app = rig.app(false);
    app.set_shared(&one, true);
    let refuse = "CREATE TRIGGER refuse BEFORE UPDATE OF remote_shared ON chat_sessions
                  BEGIN SELECT RAISE(ABORT, 'disk full'); END;";
    rig.database().execute_batch(refuse).unwrap();
    app.set_shared(&one, false);
    app.set_shared(&other, true);
    assert!(!app.is_shared(&one) && app.is_shared(&other));
    assert!(rig.app(false).is_shared(&one), "nothing was written");
    rig.database().execute_batch("DROP TRIGGER refuse").unwrap();
    app.stop_all().await;
    let app = rig.app(false);
    assert!(!app.is_shared(&one) && app.is_shared(&other));
}

/// A server may hear of a choice before it needs its database.
#[tokio::test(flavor = "multi_thread")]
async fn a_choice_from_before_the_start_is_not_lost() {
    let rig = host();
    let (one, other) = (rig.session("w1"), rig.session("w1"));
    let app = rig.app(true);
    app.set_shared(&one, false);
    app.set_shared(&other, false);
    let app = ClaudeSessions::new(true);
    app.set_shared(&other, true);
    app.set_host(rig.host.clone());
    assert!(!app.is_shared(&one) && app.is_shared(&other));
    let app = rig.app(true);
    assert!(!app.is_shared(&one) && app.is_shared(&other));
}
