use std::fs;
use std::path::PathBuf;

use super::*;
use crate::git::{branch_at, remove_or_reclaim_worktree, remove_worktree};
use crate::ops::NoopHooks;
use crate::ops::workspace::{
    ArchiveParams, CreateOutput, CreateParams, RestoreParams, archive, create, restore,
};
use crate::ops::workspace_title::rename_after_title;
use crate::process::std_command;
use crate::workspace_sync::{reconcile_all_workspace_branches, reconcile_single_workspace_branch};

struct Project {
    dir: tempfile::TempDir,
    folder: PathBuf,
}

impl Project {
    /// A folder with a file and nothing else.
    fn plain() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().canonicalize().unwrap().join("my app");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("notes.txt"), "mine").unwrap();
        let project = Self { dir, folder };
        let mut repo = crate::db::test_support::make_repo("r1", "", "my app");
        repo.path = project.path();
        repo.required_inputs = None;
        project.db().insert_repository(&repo).unwrap();
        project
    }

    /// The same as a repository on the branch `work`, with uncommitted work
    /// and files that git ignores.
    fn repository() -> Self {
        let project = Self::plain();
        project.git(&["init", "-q", "-b", "main"]);
        fs::write(project.folder.join(".gitignore"), ".env\nbuild/\n").unwrap();
        project.git(&["add", "-A"]);
        project.git(&["commit", "-q", "-m", "x"]);
        project.git(&["checkout", "-q", "-b", "work"]);
        fs::write(project.folder.join("notes.txt"), "changed").unwrap();
        fs::write(project.folder.join(".env"), "secret").unwrap();
        fs::create_dir(project.folder.join("build")).unwrap();
        fs::write(project.folder.join("build/out"), "long work").unwrap();
        project
    }

    fn path(&self) -> String {
        self.folder.to_string_lossy().into_owned()
    }

    fn db(&self) -> Database {
        Database::open(&self.dir.path().join("test.db")).unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        let who = ["-c", "user.name=T", "-c", "user.email=t@t"];
        let mut git = std_command("git");
        git.current_dir(&self.folder).args(who).args(args);
        let out = git.output().unwrap();
        assert!(out.status.success(), "{args:?} {out:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    async fn open(&self, name: &str) -> CreateOutput {
        let params = CreateParams {
            repo_id: "r1",
            name,
            branch_prefix: "",
            input_values: None,
            base_branch_override: None,
            branch_name_override: None,
            code_trust: CodeTrust::Trusted,
            place: Place::Project,
        };
        let copies = self.dir.path().join("copies");
        let made = create(&mut self.db(), &NoopHooks, &copies, params).await;
        assert!(!copies.exists());
        made.unwrap()
    }

    fn stored(&self, id: &str) -> Workspace {
        let all = self.db().list_workspaces().unwrap();
        all.into_iter().find(|w| w.id == id).unwrap()
    }

    /// Every file with what is in it, the ones of git too.
    fn files(&self) -> Vec<(PathBuf, Vec<u8>)> {
        let mut folders = vec![self.folder.clone()];
        let mut files = Vec::new();
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                match path.is_dir() {
                    true => folders.push(path),
                    false => files.push((path.clone(), fs::read(path).unwrap())),
                }
            }
        }
        files.sort();
        files
    }
}

#[tokio::test]
async fn any_folder_opens_without_a_change_to_it() {
    for (project, branch) in [(Project::plain(), ""), (Project::repository(), "work")] {
        let before = project.files();
        let first = project.open("mossy-fern").await;
        let second = project.open("mossy-fern").await;
        for (made, name) in [(&first, "mossy-fern"), (&second, "mossy-fern-2")] {
            assert_eq!(made.workspace.name, name);
            assert_eq!(made.workspace.branch_name, branch);
            assert_eq!(made.worktree_path, project.path());
            let stored = project.stored(&made.workspace.id);
            assert!(stored.in_project);
            assert_eq!(stored.branch_name, "", "a branch of the user's is stored");
            assert_eq!(stored.worktree_path, Some(project.path()));
        }
        assert_eq!(project.files(), before);
    }
}

#[tokio::test]
async fn archive_and_restore_leave_the_folder_and_its_branches() {
    let project = Project::repository();
    let before = project.files();
    let id = project.open("mossy-fern").await.workspace.id;
    let other = project.open("calm-ivy").await.workspace.id;
    let params = ArchiveParams {
        workspace_id: &id,
        // Also with the setting that deletes the branch of an archived one.
        delete_branch: true,
    };
    let out = archive(&mut project.db(), &NoopHooks, params)
        .await
        .unwrap();
    assert!(!out.branch_deleted);
    // Others still work there: nobody may stop watching it.
    assert_eq!(out.worktree_path, None);
    let archived = project.stored(&id);
    assert_eq!(archived.status, WorkspaceStatus::Archived);
    assert!(archived.in_project);
    assert_eq!(
        project.stored(&other).worktree_path,
        Some(project.path()),
        "the other one goes on"
    );
    assert_eq!(project.files(), before);

    let params = RestoreParams { workspace_id: &id };
    let copies = project.dir.path().join("copies");
    let back = restore(&mut project.db(), &NoopHooks, &copies, params).await;
    let back = back.unwrap();
    assert_eq!(back.worktree_path, project.path());
    assert_eq!(back.workspace.branch_name, "work");
    assert_eq!(project.stored(&id).branch_name, "");
    assert_eq!(project.files(), before);
}

/// Whoever calls them by mistake.
#[tokio::test]
async fn what_removes_a_worktree_refuses_the_projects_own_folder() {
    let project = Project::repository();
    let before = project.files();
    let path = project.path();
    let same = format!("{path}/.");
    for folder in [&path, &same] {
        assert!(remove_worktree(&path, folder, true).await.is_err());
        assert!(remove_or_reclaim_worktree(&path, folder).await.is_err());
    }
    let copies = project.dir.path().canonicalize().unwrap();
    crate::git::remove_worktree_and_branch_fast(&path, Some(&path), "", Some(&copies)).await;
    assert_eq!(project.files(), before);
    assert_eq!(branch_at(&project.folder).as_deref(), Some("work"));
    assert!(check_files_can_go_back(&project.open("x").await.workspace).is_err());
}

#[tokio::test]
async fn it_shows_the_branch_that_is_checked_out_and_never_stores_it() {
    let project = Project::repository();
    let id = project.open("mossy-fern").await.workspace.id;
    let file = project.dir.path().join("test.db");
    for branch in ["work", "main"] {
        project.git(&["stash", "-q"]);
        project.git(&["checkout", "-q", branch]);
        let one = reconcile_single_workspace_branch(&file, &id).await.unwrap();
        assert_eq!(one.as_deref(), Some(branch));
        let all = reconcile_all_workspace_branches(&file).await.unwrap();
        assert_eq!(all, [(id.clone(), branch.to_string())]);
        assert_eq!(project.stored(&id).branch_name, "");
    }
}

#[tokio::test]
async fn a_title_names_it_but_not_the_branch() {
    let project = Project::repository();
    let before = project.git(&["branch"]);
    let id = project.open("mossy-fern").await.workspace.id;
    let other = project.open("calm-ivy").await.workspace.id;
    for (id, name) in [(&id, "sua-loi"), (&other, "sua-loi-2")] {
        let renamed = rename_after_title(project.db(), id, "Sửa lỗi").await;
        let renamed = renamed.unwrap().unwrap();
        assert_eq!((&*renamed.name, &*renamed.branch_name), (name, "work"));
        let stored = project.stored(id);
        assert_eq!((&*stored.name, &*stored.branch_name), (name, ""));
        // Only once.
        let again = rename_after_title(project.db(), id, "Another").await;
        assert_eq!(again.unwrap(), None);
    }
    assert_eq!(project.git(&["branch"]), before);
}

#[tokio::test]
async fn a_folder_that_is_gone_or_a_branch_of_its_own_is_refused() {
    let project = Project::plain();
    let params = |base| CreateParams {
        repo_id: "r1",
        name: "mossy-fern",
        branch_prefix: "",
        input_values: None,
        base_branch_override: base,
        branch_name_override: None,
        code_trust: CodeTrust::Trusted,
        place: Place::Project,
    };
    let copies = project.dir.path().join("copies");
    let mut db = project.db();
    let made = create(&mut db, &NoopHooks, &copies, params(Some("main"))).await;
    assert!(matches!(made, Err(OpsError::Validation(_))));
    fs::remove_dir_all(&project.folder).unwrap();
    let made = create(&mut db, &NoopHooks, &copies, params(None)).await;
    assert!(matches!(made, Err(OpsError::Validation(_))));
    assert!(db.list_workspaces().unwrap().is_empty());
}

#[test]
fn a_project_is_called_like_its_folder() {
    let name = |taken: &[&str]| project_name("/home/me/work/app", taken);
    assert_eq!(name(&[]), "app");
    assert_eq!(name(&["other"]), "app");
    assert_eq!(name(&["App"]), "work/app");
    assert_eq!(name(&["app", "work/app"]), "me/work/app");
    assert_eq!(project_name("/", &[]), "/");
    #[cfg(windows)]
    assert_eq!(project_name(r"C:\work\app", &["app"]), "work/app");
}

/// The project can be a folder further down in a repository: what is shown of
/// git is then what is in that folder, with the paths from there.
#[tokio::test]
async fn a_folder_further_down_shows_only_its_own_changes() {
    let project = Project::repository();
    let app = project.folder.join("app/web");
    fs::create_dir_all(&app).unwrap();
    fs::write(app.join("page.html"), "one\n").unwrap();
    project.git(&["add", "app"]);
    project.git(&["commit", "-q", "-m", "page"]);
    fs::write(app.join("page.html"), "one\ntwo\n").unwrap();
    fs::write(app.join("new.css"), "").unwrap();
    project.git(&["mv", "-k", ".gitignore", "app/web/ignored"]);

    let at = app.to_string_lossy().into_owned();
    let status = crate::diff::file_tree_git_status(&at).await.unwrap();
    let mut paths: Vec<_> = status.keys().map(String::as_str).collect();
    paths.sort();
    assert_eq!(paths, ["ignored", "new.css", "page.html"]);

    let changed = crate::diff::changed_files(&at, "HEAD").await.unwrap();
    let mut paths: Vec<_> = changed.iter().map(|f| f.path.as_str()).collect();
    paths.sort();
    assert_eq!(paths, ["ignored", "new.css", "page.html"]);
    let page = crate::diff::file_diff(&at, "HEAD", "page.html").await;
    assert!(page.unwrap().contains("+two"));

    assert_eq!(branch_at(&app).as_deref(), Some("work"));
}

/// "Import worktrees" lists every checkout of the repository, to take over or
/// to delete.
#[tokio::test]
async fn only_a_copy_is_taken_over_or_deleted() {
    let project = Project::repository();
    let app = project.folder.join("packages/app");
    fs::create_dir_all(&app).unwrap();
    let at = |name: &str| project.dir.path().canonicalize().unwrap().join(name);
    for name in ["copy", "opened", "around"] {
        let path = at(name).to_string_lossy().into_owned();
        project.git(&["worktree", "add", "-q", "-b", name, &path]);
    }
    fs::create_dir_all(at("around/web")).unwrap();
    let kept: Vec<String> = [app.clone(), at("opened"), at("around/web")]
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    let check = |path: &Path| check_is_only_a_copy(path, &kept);

    check(&at("copy")).unwrap();
    // The project is a folder in it, and nobody opened the repository.
    assert!(check(&project.folder).unwrap_err().contains("repository"));
    assert!(check_is_only_a_copy(&project.folder, &[]).is_err());
    assert!(check(&at("opened")).unwrap_err().contains("project"));
    assert!(check(&at("around")).unwrap_err().contains("project"));
    // Written another way.
    assert!(check(&at("copy").join("../opened")).is_err());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(at("opened"), at("link")).unwrap();
        assert!(check(&at("link")).is_err());
    }
    // Its repository is gone, so it is nothing but files.
    fs::remove_dir_all(&project.folder).unwrap();
    check(&at("copy")).unwrap();
}

#[tokio::test]
async fn a_submodule_is_a_repository_of_its_own() {
    let project = Project::repository();
    let part = project.folder.join("part");
    let git_dir = project.folder.join(".git/modules/part");
    fs::create_dir_all(&part).unwrap();
    fs::create_dir_all(&git_dir).unwrap();
    fs::write(part.join(".git"), "gitdir: ../.git/modules/part\n").unwrap();
    assert!(check_is_only_a_copy(&part, &[]).is_err());
}

#[tokio::test]
async fn what_is_in_use_is_every_project_and_session() {
    let project = Project::repository();
    project.open("a").await;
    let mut copy = crate::db::test_support::make_workspace("copy", "r1", "b");
    copy.worktree_path = Some("/copies/b".into());
    project.db().insert_workspace(&copy).unwrap();
    let mut folders = folders_in_use(&project.db()).unwrap();
    folders.sort();
    folders.dedup();
    let mut all = vec![project.path(), "/copies/b".to_string()];
    all.sort();
    assert_eq!(folders, all);
}

/// Whoever asks for it: a new session, the command palette, or "run again".
#[tokio::test]
async fn the_setup_script_never_runs_in_the_projects_folder() {
    let project = Project::repository();
    let mut ws = project.open("a").await.workspace;
    let run = async |ws: &Workspace| {
        crate::ops::workspace::resolve_and_run_setup_streaming(
            ws,
            &project.folder,
            &project.folder,
            Some("echo ran > ran.txt"),
            None,
            None,
            None,
            None,
        )
        .await
    };
    assert!(run(&ws).await.is_none());
    assert!(!project.folder.join("ran.txt").exists());
    ws.in_project = false;
    assert!(run(&ws).await.is_some_and(|done| done.success));
}

#[tokio::test]
async fn a_folder_without_git_has_nothing_to_compare_with() {
    let project = Project::plain();
    let ws = project.open("a").await.workspace;
    let db = project.db();
    let base = crate::diff::resolve_workspace_merge_base(&db, &ws.id);
    assert_eq!(base.await, Ok((String::new(), project.path())));
}

#[tokio::test]
async fn sessions_move_with_the_projects_folder_but_copies_stay() {
    let project = Project::repository();
    let here = project.open("a").await.workspace;
    let mut copy = crate::db::test_support::make_workspace("copy", "r1", "b");
    copy.worktree_path = Some("/copies/b".into());
    project.db().insert_workspace(&copy).unwrap();

    project.db().update_repository_path("r1", "/moved").unwrap();
    let at = |id: &str| project.stored(id).worktree_path.unwrap();
    assert_eq!(at(&here.id), "/moved");
    assert_eq!(at("copy"), "/copies/b");
}
