//! Giving a new workspace, which has a made-up name, one that says what is
//! done in it.

use crate::agent::sanitize_branch_name;
use crate::db::Database;
use crate::git;
use crate::model::Workspace;
use crate::names::is_generated;
use crate::workspace_sync::branch_of;

use super::project_folder::free_name;
use super::workspace::{read_branch_prefix_settings, resolve_branch_prefix};

const MAX_LEN: usize = 40;

/// What a workspace is called now, as the event `workspace-renamed` says it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Renamed {
    pub workspace_id: String,
    pub name: String,
    pub branch_name: String,
}

/// Call the workspace after `title`, once in its life, while it still has the
/// name the app made up and nobody else knows its branch. Its folder stays
/// where it is. `None` when it stays as it is.
pub async fn rename_after_title(
    db: Database,
    workspace_id: &str,
    title: &str,
) -> Result<Option<Renamed>, String> {
    let slug = slug_of(title);
    let text = |e: rusqlite::Error| e.to_string();
    let all = db.list_workspaces().map_err(text)?;
    let workspace = all.into_iter().find(|w| w.id == workspace_id);
    let Some(workspace) = workspace else {
        return Ok(None);
    };
    if workspace.in_project {
        return rename_in_project(&db, workspace, &slug);
    }
    let Some(path) = workspace.worktree_path else {
        return Ok(None);
    };
    // One that a person chose doesn't end with a name of ours.
    let is_made_up = is_generated(&workspace.name)
        && (workspace.branch_name.strip_suffix(&*workspace.name))
            .is_some_and(|prefix| prefix.is_empty() || prefix.ends_with(['/', '-', '_']));
    if !is_made_up {
        return Ok(None);
    }
    let is_claimed = db.is_branch_auto_rename_claimed(workspace_id);
    if slug.is_empty() || is_claimed.map_err(text)? {
        return Ok(None);
    }
    let failed = |e: git::GitError| e.to_string();
    if git::is_busy(&path).await.map_err(failed)? {
        // The next turn may find it free.
        return Ok(None);
    }
    let current = git::current_branch(&path).await.map_err(failed)?;
    let is_ours = current == workspace.branch_name
        && !git::is_on_a_remote(&path, &current).await.map_err(failed)?;
    if !db.claim_branch_auto_rename(workspace_id).map_err(text)? || !is_ours {
        return Ok(None);
    }
    let (mode, custom) = read_branch_prefix_settings(&db);
    let prefix = resolve_branch_prefix(&mode, &custom).await;
    let old = (&*workspace.name, &*workspace.branch_name);
    rename_to_free(db, workspace_id, old, &path, &prefix, &slug).await
}

/// In the project's own folder only the name changes: the branch is the user's.
fn rename_in_project(
    db: &Database,
    workspace: Workspace,
    slug: &str,
) -> Result<Option<Renamed>, String> {
    let text = |e: rusqlite::Error| e.to_string();
    if slug.is_empty()
        || !is_generated(&workspace.name)
        || !db.claim_branch_auto_rename(&workspace.id).map_err(text)?
    {
        return Ok(None);
    }
    let name = free_name(db, &workspace.repository_id, slug).map_err(|e| e.to_string())?;
    db.update_workspace_name(&workspace.id, &name)
        .map_err(text)?;
    Ok(Some(Renamed {
        branch_name: branch_of(&workspace),
        workspace_id: workspace.id,
        name,
    }))
}

/// Rename the workspace and its branch to `slug`, or `slug-2`, `slug-3` when
/// that is taken. `old` is its name and its branch so far. `None` when all of them are.
pub async fn rename_to_free(
    db: Database,
    id: &str,
    old: (&str, &str),
    path: &str,
    prefix: &str,
    slug: &str,
) -> Result<Option<Renamed>, String> {
    let (old_name, old_branch) = old;
    for name in [slug.to_string(), format!("{slug}-2"), format!("{slug}-3")] {
        let branch = format!("{prefix}{name}");
        match db.rename_workspace(id, &name, &branch) {
            Ok(()) => {}
            Err(e) if e.to_string().contains("UNIQUE constraint failed") => continue,
            Err(e) => return Err(e.to_string()),
        }
        let Err(e) = git::rename_branch(path, old_branch, &branch).await else {
            return Ok(Some(Renamed {
                workspace_id: id.to_string(),
                name,
                branch_name: branch,
            }));
        };
        let _ = db.rename_workspace(id, old_name, old_branch);
        if !e.to_string().contains("already exists") {
            return Err(e.to_string());
        }
    }
    Ok(None)
}

/// `title` as a part of a branch name: plain letters, and whole words.
fn slug_of(title: &str) -> String {
    let plain: String = title.to_lowercase().chars().filter_map(plain).collect();
    let whole = sanitize_branch_name(&plain, usize::MAX);
    let cut = sanitize_branch_name(&plain, MAX_LEN);
    let is_whole = whole[cut.len()..].is_empty() || whole[cut.len()..].starts_with('-');
    match cut.rfind('-') {
        Some(end) if !is_whole => cut[..end].to_string(),
        _ => cut,
    }
}

/// `c` without its accents, or nothing for an accent of its own.
fn plain(c: char) -> Option<char> {
    Some(match c {
        '\u{300}'..='\u{36f}' => return None,
        'à' | 'á' | 'ạ' | 'ả' | 'ã' | 'â' | 'ầ' | 'ấ' | 'ậ' | 'ẩ' | 'ẫ' | 'ă' | 'ằ' | 'ắ' | 'ặ'
        | 'ẳ' | 'ẵ' | 'ä' | 'å' => 'a',
        'è' | 'é' | 'ẹ' | 'ẻ' | 'ẽ' | 'ê' | 'ề' | 'ế' | 'ệ' | 'ể' | 'ễ' | 'ë' => {
            'e'
        }
        'ì' | 'í' | 'ị' | 'ỉ' | 'ĩ' | 'î' | 'ï' => 'i',
        'ò' | 'ó' | 'ọ' | 'ỏ' | 'õ' | 'ô' | 'ồ' | 'ố' | 'ộ' | 'ổ' | 'ỗ' | 'ơ' | 'ờ' | 'ớ' | 'ợ'
        | 'ở' | 'ỡ' | 'ö' => 'o',
        'ù' | 'ú' | 'ụ' | 'ủ' | 'ũ' | 'ư' | 'ừ' | 'ứ' | 'ự' | 'ử' | 'ữ' | 'û' | 'ü' => {
            'u'
        }
        'ỳ' | 'ý' | 'ỵ' | 'ỷ' | 'ỹ' | 'ÿ' => 'y',
        'đ' => 'd',
        'ç' => 'c',
        'ñ' => 'n',
        other => other,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_support::{make_repo, make_workspace};
    use crate::process::std_command;

    #[test]
    fn a_title_becomes_plain_whole_words() {
        for (title, slug) in [
            ("Sửa lỗi đăng nhập", "sua-loi-dang-nhap"),
            ("ĐƯỜNG DẪN: src/ui…", "duong-dan-src-ui"),
            // The accents as characters of their own.
            ("Phe\u{301}p co\u{323}\u{302}ng", "phep-cong"),
            (
                "Kiểm tra toàn bộ luồng thanh toán của khách",
                "kiem-tra-toan-bo-luong-thanh-toan-cua",
            ),
            // The cut falls between two words.
            (
                "aaaaaaaaaaaaaaaaaaa bbbbbbbbbbbbbbbbbbbb cc",
                "aaaaaaaaaaaaaaaaaaa-bbbbbbbbbbbbbbbbbbbb",
            ),
            ("修复登录", ""),
        ] {
            assert_eq!(slug_of(title), slug);
        }
        assert_eq!(slug_of(&"x".repeat(60)), "x".repeat(40));
    }

    struct Repo(tempfile::TempDir);

    impl Repo {
        /// Workspaces `w1` and `w2` with the branches `mossy-fern` and `calm-ivy`.
        fn new() -> Self {
            let repo = Self(tempfile::tempdir().unwrap());
            repo.git(&["init", "-q", "-b", "mossy-fern"]);
            let who = ["-c", "user.name=T", "-c", "user.email=t@t"];
            repo.git(&[&who[..], &["commit", "-q", "--allow-empty", "-m", "x"]].concat());
            repo.git(&["branch", "calm-ivy"]);
            let db = repo.db();
            db.set_app_setting("git_branch_prefix_mode", "none")
                .unwrap();
            db.insert_repository(&make_repo("r1", "/tmp/r1", "r1"))
                .unwrap();
            for (id, name) in [("w1", "mossy-fern"), ("w2", "calm-ivy")] {
                let mut workspace = make_workspace(id, "r1", name);
                workspace.branch_name = name.into();
                workspace.worktree_path = Some(repo.path());
                db.insert_workspace(&workspace).unwrap();
            }
            repo
        }

        fn path(&self) -> String {
            self.0.path().to_string_lossy().into()
        }

        fn db(&self) -> Database {
            Database::open(&self.0.path().join("test.db")).unwrap()
        }

        fn git(&self, args: &[&str]) -> String {
            let mut git = std_command("git");
            let out = git.current_dir(self.0.path()).args(args).output().unwrap();
            assert!(out.status.success(), "{out:?}");
            String::from_utf8(out.stdout).unwrap().trim().to_string()
        }

        fn name(&self, id: &str) -> String {
            let all = self.db().list_workspaces().unwrap();
            all.into_iter().find(|w| w.id == id).unwrap().name
        }

        async fn rename(&self, id: &str, title: &str) -> Option<String> {
            let renamed = rename_after_title(self.db(), id, title).await.unwrap();
            renamed.map(|renamed| {
                assert_eq!(renamed.branch_name, renamed.name);
                assert_eq!(self.name(id), renamed.name);
                assert_eq!(self.git(&["branch", "--show-current"]), renamed.name);
                renamed.name
            })
        }
    }

    #[tokio::test]
    async fn the_first_title_names_a_workspace_and_its_branch() {
        let repo = Repo::new();
        assert_eq!(repo.rename("w1", "修复").await, None);
        repo.git(&["branch", "sua-loi"]);
        let named = repo.rename("w1", "Sửa lỗi").await;
        assert_eq!(named.as_deref(), Some("sua-loi-2"));
        assert_eq!(repo.rename("w1", "Another").await, None);
        // The folder has another branch than the workspace.
        assert_eq!(repo.rename("w2", "Another").await, None);
        assert_eq!(repo.name("w2"), "calm-ivy");
        assert_eq!(repo.rename("gone", "Another").await, None);
    }

    #[tokio::test]
    async fn a_name_that_a_person_chose_stays() {
        let repo = Repo::new();
        let db = repo.db();
        for (name, branch) in [("login", "login"), ("mossy-fern", "login")] {
            repo.git(&["branch", "-m", branch]);
            db.rename_workspace("w1", name, branch).unwrap();
            assert_eq!(repo.rename("w1", "Another").await, None);
            assert_eq!(repo.git(&["branch", "--show-current"]), "login");
        }
    }

    #[tokio::test]
    async fn waits_until_git_has_finished() {
        let repo = Repo::new();
        let lock = repo.0.path().join(".git/index.lock");
        std::fs::write(&lock, "").unwrap();
        assert_eq!(repo.rename("w1", "Another").await, None);
        std::fs::remove_file(&lock).unwrap();
        repo.git(&["config", "branch.mossy-fern.merge", "refs/heads/x"]);
        std::fs::write(repo.0.path().join(".git/MERGE_HEAD"), "").unwrap();
        assert_eq!(repo.rename("w1", "Another").await, None);
        std::fs::remove_file(repo.0.path().join(".git/MERGE_HEAD")).unwrap();
        // It follows a branch elsewhere.
        assert_eq!(repo.rename("w1", "Another").await, None);
        assert_eq!(repo.name("w1"), "mossy-fern");
    }

    #[tokio::test]
    async fn a_branch_that_others_have_keeps_its_name() {
        let repo = Repo::new();
        repo.git(&["update-ref", "refs/remotes/origin/mossy-fern", "HEAD"]);
        assert_eq!(repo.rename("w1", "Another").await, None);
        assert_eq!(repo.git(&["branch", "--show-current"]), "mossy-fern");
    }
}
