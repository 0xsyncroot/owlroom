//! Reads branches straight from the files of a repository.
//!
//! The first screen of the app and every person who joins need the branch of
//! each workspace. A `git` process for each of them takes seconds on Windows
//! once there are many. Whatever these files don't say in the plain, common
//! way is `None` here, and `git` is asked.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

/// The refs of one checkout.
pub(super) struct Refs {
    /// Has the `HEAD` of this checkout.
    git_dir: PathBuf,
    /// Has what all worktrees share.
    common_dir: PathBuf,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Head {
    Branch(String),
    /// A branch without a commit yet.
    Unborn(String),
    Detached,
}

/// `text` without the line break that ends it.
fn line(text: &str) -> &str {
    text.trim_end_matches(['\n', '\r'])
}

impl Refs {
    /// `None` unless `checkout` itself has a `.git`.
    fn open(checkout: &Path) -> Option<Self> {
        let dot_git = checkout.join(".git");
        let git_dir = if dot_git.is_dir() {
            dot_git
        } else {
            let text = fs::read_to_string(&dot_git).ok()?;
            checkout.join(line(text.strip_prefix("gitdir: ")?))
        };
        let common_dir = match fs::read_to_string(git_dir.join("commondir")) {
            Ok(text) => git_dir.join(line(&text)),
            Err(_) => git_dir.clone(),
        };
        // Refs in another format than files.
        if common_dir.join("reftable").exists() {
            return None;
        }
        Some(Self {
            git_dir,
            common_dir,
        })
    }

    /// The name of the ref that `file` points to.
    fn target(file: &Path) -> Option<String> {
        let text = fs::read_to_string(file).ok()?;
        Some(line(text.strip_prefix("ref: ")?).to_string())
    }

    /// Whether the ref `name` is there. `None` when it can't be told.
    fn exists(&self, name: &str) -> Option<bool> {
        if self.common_dir.join(name).is_file() {
            return Some(true);
        }
        let packed = match fs::File::open(self.common_dir.join("packed-refs")) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(false),
            Err(_) => return None,
        };
        for line in BufReader::new(packed).split(b'\n') {
            let line = line.ok()?;
            let ref_name = line.iter().position(|b| *b == b' ').map(|i| &line[i + 1..]);
            if ref_name == Some(name.as_bytes()) {
                return Some(true);
            }
        }
        Some(false)
    }

    fn head(&self) -> Option<Head> {
        let file = self.git_dir.join("HEAD");
        let text = fs::read_to_string(&file).ok()?;
        let Some(target) = text.strip_prefix("ref: ") else {
            let id = line(&text);
            let is_id = id.len() >= 40 && id.bytes().all(|b| b.is_ascii_hexdigit());
            return (is_id && !file.is_symlink()).then_some(Head::Detached);
        };
        let target = line(target);
        let branch = target.strip_prefix("refs/heads/")?;
        let has_commit = self.exists(target)?;
        let head = if has_commit {
            Head::Branch
        } else {
            Head::Unborn
        };
        Some(head(branch.to_string()))
    }

    /// The remotes with their address, in the order of `git remote`.
    fn remotes(&self) -> Option<Vec<(String, Option<String>)>> {
        let config = fs::read_to_string(self.common_dir.join("config")).ok()?;
        let mut remotes = std::collections::BTreeMap::<String, Option<String>>::new();
        let mut within: Option<String> = None;
        for text in config.lines().map(str::trim) {
            let Some(header) = text.strip_prefix('[') else {
                if let Some(remote) = &within
                    && let Some((key, value)) = text.split_once('=')
                    && key.trim().eq_ignore_ascii_case("url")
                {
                    let value = value.trim();
                    // Quotes, escapes and comments are for git to read.
                    let is_plain = !value.contains(['"', '\\', '#', ';']);
                    let url = remotes.entry(remote.clone()).or_default();
                    if url.is_none() && is_plain && !value.is_empty() {
                        *url = Some(value.to_string());
                    }
                }
                continue;
            };
            within = None;
            let lower = header.to_ascii_lowercase();
            // More of it stands in other files.
            if lower.starts_with("include") || lower.starts_with("extensions") {
                return None;
            }
            if !lower.starts_with("remote") {
                continue;
            }
            let rest = header["remote".len()..].trim_start();
            // `[remote]` holds settings, not a remote.
            if let Some(rest) = rest.strip_prefix('"') {
                let name = rest.split('"').next()?;
                if name.contains('\\') {
                    return None;
                }
                remotes.entry(name.to_string()).or_default();
                within = Some(name.to_string());
            }
        }
        Some(remotes.into_iter().collect())
    }

    /// The branches of all remotes, as `git branch -r` names them, but for the
    /// `HEAD` of each.
    fn remote_branches(&self) -> Option<Vec<String>> {
        let mut found = self.names_in("refs/remotes")?;
        found.retain(|name| !name.ends_with("/HEAD"));
        Some(found)
    }

    /// The refs in `space`, such as `refs/heads`, without that. In order.
    fn names_in(&self, space: &str) -> Option<Vec<String>> {
        let mut found = std::collections::BTreeSet::new();
        let mut folders = vec![(self.common_dir.join(space), String::new())];
        while let Some((folder, within)) = folders.pop() {
            let entries = match fs::read_dir(folder) {
                Ok(entries) => entries,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => return None,
            };
            for entry in entries {
                let entry = entry.ok()?;
                let name = format!("{within}{}", entry.file_name().to_str()?);
                if entry.file_type().ok()?.is_dir() {
                    folders.push((entry.path(), format!("{name}/")));
                } else {
                    found.insert(name);
                }
            }
        }
        match fs::read_to_string(self.common_dir.join("packed-refs")) {
            Ok(text) => found.extend(
                (text.lines())
                    .filter_map(|line| line.split_once(' ')?.1.strip_prefix(space))
                    .filter_map(|name| name.strip_prefix('/'))
                    .map(str::to_string),
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return None,
        }
        found.retain(|name| !name.ends_with(".lock"));
        Some(found.into_iter().collect())
    }

    /// As [`super::default_branch`] looks for it. `None`: ask git.
    /// `Some(None)`: git finds none either.
    fn default_branch(&self, remote: Option<&str>) -> Option<Option<String>> {
        let remote = match remote {
            Some(remote) => remote.to_string(),
            None => match self.remotes()?.into_iter().next() {
                Some((name, _)) => name,
                None => "origin".to_string(),
            },
        };
        let head = format!("refs/remotes/{remote}/HEAD");
        if let Some(target) = Self::target(&self.common_dir.join(head)) {
            let name = target.strip_prefix("refs/remotes/")?;
            return Some(Some(name.to_string()));
        }
        for name in ["main", "master"] {
            if self.exists(&format!("refs/remotes/{remote}/{name}"))? {
                return Some(Some(format!("{remote}/{name}")));
            }
        }
        for name in ["main", "master"] {
            if self.exists(&format!("refs/heads/{name}"))? {
                return Some(Some(name.to_string()));
            }
        }
        // The best guess for a repository with names of its own.
        Some(match self.head()? {
            Head::Branch(branch) | Head::Unborn(branch) => Some(branch),
            Head::Detached => None,
        })
    }
}

/// Whether the repository in `checkout` ever got a worktree besides itself.
/// True when these files don't say it.
pub(super) fn has_worktrees(checkout: &Path) -> bool {
    match Refs::open(checkout) {
        Some(refs) => refs.common_dir.join("worktrees").exists(),
        None => !is_outside(checkout),
    }
}

/// Whether `folder` holds the repository itself, and is no linked worktree of
/// it. False when there is no telling.
pub fn is_main_checkout(folder: &Path) -> bool {
    let dot_git = folder.join(".git");
    if dot_git.is_dir() {
        return true;
    }
    // A submodule has such a file, too.
    let Ok(text) = fs::read_to_string(&dot_git) else {
        return false;
    };
    text.strip_prefix("gitdir: ").is_some_and(|dir| {
        let git_dir = folder.join(line(dir));
        git_dir.is_dir() && !git_dir.join("commondir").exists()
    })
}

/// Whether `folder` is in no repository at all, so that there is nothing to
/// ask git.
pub fn is_outside(folder: &Path) -> bool {
    let is_bare = |up: &Path| up.join("HEAD").is_file() && up.join("objects").is_dir();
    !(folder.ancestors()).any(|up| up.join(".git").exists() || is_bare(up))
}

/// The main folder of the repository that `folder` is in, also when that is in
/// another worktree of it. `None` outside a repository.
pub fn main_checkout(folder: &Path) -> Option<PathBuf> {
    let checkout = folder.ancestors().find(|up| up.join(".git").exists())?;
    let shared = Refs::open(checkout).and_then(|refs| refs.common_dir.canonicalize().ok());
    // Otherwise a submodule, or a repository without files of its own.
    let shared = shared.filter(|dir| dir.file_name().is_some_and(|name| name == ".git"));
    let main = shared.as_deref().and_then(Path::parent);
    Some(main.unwrap_or(checkout).to_path_buf())
}

/// The top of the checkout that `folder` is in, and the way from there to
/// `folder`: empty, or like `"packages/app/"`.
pub(crate) fn place_in_checkout(folder: &Path) -> (PathBuf, String) {
    let top = (folder.ancestors())
        .find(|up| up.join(".git").exists())
        .unwrap_or(folder);
    let inside = folder.strip_prefix(top).unwrap_or(Path::new(""));
    let inside = inside
        .components()
        .map(|part| format!("{}/", part.as_os_str().to_string_lossy()))
        .collect();
    (top.to_path_buf(), inside)
}

/// The branch that whoever opens `folder` is on, also from a folder further
/// down in the repository. `None` on no branch and outside a repository.
pub fn branch_at(folder: &Path) -> Option<String> {
    let checkout = folder.ancestors().find(|up| up.join(".git").exists())?;
    match Refs::open(checkout)?.head()? {
        Head::Branch(branch) | Head::Unborn(branch) => Some(branch),
        Head::Detached => None,
    }
}

/// The branches of the repository that `folder` is in, in order. Empty when
/// there are none, and when these files don't say it.
pub fn branches_at(folder: &Path) -> Vec<String> {
    let checkout = folder.ancestors().find(|up| up.join(".git").exists());
    let refs = checkout.and_then(Refs::open);
    refs.and_then(|refs| refs.names_in("refs/heads"))
        .unwrap_or_default()
}

/// The commit that `folder` is at, also further down in a repository. `None`
/// when these files don't say it.
pub fn commit(folder: &Path) -> Option<String> {
    let refs = Refs::open(&place_in_checkout(folder).0)?;
    let is_id = |id: &&str| id.len() >= 40 && id.bytes().all(|b| b.is_ascii_hexdigit());
    let head = fs::read_to_string(refs.git_dir.join("HEAD")).ok()?;
    let Some(name) = head.strip_prefix("ref: ").map(line) else {
        return Some(line(&head)).filter(is_id).map(str::to_string);
    };
    match fs::read_to_string(refs.common_dir.join(name)) {
        Ok(text) => Some(line(&text)).filter(is_id).map(str::to_string),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let packed = fs::read_to_string(refs.common_dir.join("packed-refs")).ok()?;
            let mut lines = packed.lines().filter_map(|line| line.split_once(' '));
            let (id, _) = lines.find(|(_, packed)| *packed == name)?;
            Some(id).filter(is_id).map(str::to_string)
        }
        Err(_) => None,
    }
}

/// Reads off the async threads: a repository may be on a slow drive.
async fn read<T: Send + 'static>(
    checkout: &str,
    look: impl FnOnce(&Refs) -> Option<T> + Send + 'static,
) -> Option<T> {
    let checkout = PathBuf::from(checkout);
    tokio::task::spawn_blocking(move || look(&Refs::open(&checkout)?))
        .await
        .ok()
        .flatten()
}

pub(super) async fn head(checkout: &str) -> Option<Head> {
    read(checkout, Refs::head).await
}

pub(super) async fn remotes(checkout: &str) -> Option<Vec<(String, Option<String>)>> {
    read(checkout, Refs::remotes).await
}

pub(super) async fn remote_branches(checkout: &str) -> Option<Vec<String>> {
    read(checkout, Refs::remote_branches).await
}

/// The outer `None`: ask git.
pub(super) async fn default_branch(checkout: &str, remote: Option<&str>) -> Option<Option<String>> {
    let remote = remote.map(str::to_string);
    read(checkout, move |refs| refs.default_branch(remote.as_deref())).await
}

#[cfg(test)]
mod tests {
    use super::super::run_git;
    use super::*;

    /// A repository with one commit on `main`.
    async fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_str().unwrap();
        for args in [
            &["init", "-b", "main"][..],
            &["config", "user.email", "test@test.com"],
            &["config", "user.name", "Test"],
            &["commit", "--allow-empty", "-m", "initial"],
        ] {
            run_git(path, args).await.unwrap();
        }
        dir
    }

    /// The remotes and their branches, as git names them.
    async fn asked_remotes(path: &str) -> (Vec<String>, Vec<String>) {
        let lines = |text: String| text.lines().map(str::to_string).collect::<Vec<_>>();
        let names = lines(run_git(path, &["remote"]).await.unwrap());
        let args = ["branch", "-r", "--format=%(refname:short)"];
        let mut branches = lines(run_git(path, &args).await.unwrap());
        branches.retain(|name| name.contains('/') && !name.ends_with("/HEAD"));
        (names, branches)
    }

    async fn read_remotes(path: &str) -> (Vec<String>, Vec<String>) {
        let names = remotes(path)
            .await
            .unwrap()
            .into_iter()
            .map(|(name, _)| name);
        (names.collect(), remote_branches(path).await.unwrap())
    }

    #[tokio::test]
    async fn it_knows_the_checkout_a_folder_is_in() {
        let dir = repo().await;
        let app = dir.path().join("apps/web");
        std::fs::create_dir_all(&app).unwrap();
        let place = (dir.path().to_path_buf(), "apps/web/".to_string());
        assert_eq!(place_in_checkout(&app), place);
        assert_eq!(place_in_checkout(dir.path()).1, "");
        assert!(commit(&app).is_some());
        assert_eq!(commit(&app), commit(dir.path()));
        assert!(!is_outside(&app));
        let plain = tempfile::tempdir().unwrap();
        assert!(is_outside(plain.path()));
        assert_eq!(commit(plain.path()), None);
        assert_eq!(place_in_checkout(plain.path()).0, plain.path());

        assert!(!has_worktrees(dir.path()));
        assert!(!has_worktrees(plain.path()));
        let path = dir.path().to_str().unwrap();
        let copy = plain.path().join("copy");
        let add = ["worktree", "add", "-b", "b", copy.to_str().unwrap()];
        run_git(path, &add).await.unwrap();
        assert!(has_worktrees(dir.path()));
        // Whoever asks from the copy hears of it too.
        assert!(has_worktrees(&copy));
    }

    #[tokio::test]
    async fn the_remotes_are_the_ones_git_names() {
        let dir = repo().await;
        let path = dir.path().to_str().unwrap();
        assert_eq!(read_remotes(path).await, (vec![], vec![]));
        for (name, url) in [
            ("upstream", "https://example.com/tfs/Team/_git/app"),
            ("my.fork", "git@example.com:me/app.git"),
        ] {
            run_git(path, &["remote", "add", name, url]).await.unwrap();
            for branch in ["main", "feature/a", "feature/b"] {
                let name = format!("refs/remotes/{name}/{branch}");
                run_git(path, &["update-ref", &name, "HEAD"]).await.unwrap();
            }
        }
        let head = ["remote", "set-head", "upstream", "main"];
        run_git(path, &head).await.unwrap();
        assert_eq!(read_remotes(path).await, asked_remotes(path).await);
        run_git(path, &["pack-refs", "--all"]).await.unwrap();
        assert_eq!(read_remotes(path).await, asked_remotes(path).await);
        for (name, url) in remotes(path).await.unwrap() {
            let asked = run_git(path, &["remote", "get-url", &name]).await;
            assert_eq!(url, asked.ok());
        }
    }

    #[tokio::test]
    async fn whoever_opens_a_folder_sees_its_branch() {
        let dir = tempfile::tempdir().unwrap();
        let inside = dir.path().join("src/deep");
        fs::create_dir_all(&inside).unwrap();
        assert_eq!(branch_at(&inside), None);
        assert!(is_outside(&inside));
        let path = dir.path().to_str().unwrap();
        run_git(path, &["init", "-b", "feature/new"]).await.unwrap();
        // Before the first commit, too.
        assert_eq!(branch_at(dir.path()).as_deref(), Some("feature/new"));
        assert_eq!(branch_at(&inside).as_deref(), Some("feature/new"));
        assert!(branches_at(&inside).is_empty());
        assert!(!is_outside(&inside));
        let dir = repo().await;
        let path = dir.path().to_str().unwrap();
        run_git(path, &["checkout", "--detach"]).await.unwrap();
        assert_eq!(branch_at(dir.path()), None);

        run_git(path, &["branch", "fix/one"]).await.unwrap();
        run_git(path, &["pack-refs", "--all"]).await.unwrap();
        run_git(path, &["branch", "fix/two"]).await.unwrap();
        let args = ["branch", "--format=%(refname:lstrip=2)"];
        let asked = run_git(path, &args).await.unwrap();
        let asked: Vec<_> = asked
            .lines()
            .filter(|name| !name.starts_with('('))
            .collect();
        assert!(asked.contains(&"fix/one") && asked.contains(&"fix/two"));
        assert_eq!(branches_at(dir.path()), asked);
    }

    #[tokio::test]
    async fn the_commit_is_the_one_git_says() {
        let dir = repo().await;
        let path = dir.path().to_str().unwrap();
        let tree = dir.path().join("tree");
        let of_git = async |at: &Path| {
            let id = run_git(at.to_str().unwrap(), &["rev-parse", "HEAD"]).await;
            Some(id.unwrap())
        };
        let first = commit(dir.path());
        assert_eq!(first, of_git(dir.path()).await);

        run_git(
            path,
            &["worktree", "add", "-b", "side", tree.to_str().unwrap()],
        )
        .await
        .unwrap();
        let in_tree = ["commit", "--allow-empty", "-m", "second"];
        run_git(tree.to_str().unwrap(), &in_tree).await.unwrap();
        assert_eq!(commit(&tree), of_git(&tree).await);
        assert_ne!(commit(&tree), first);
        assert_eq!(commit(dir.path()), first);

        run_git(path, &["pack-refs", "--all"]).await.unwrap();
        assert_eq!(commit(&tree), of_git(&tree).await);
        run_git(path, &["checkout", "--detach"]).await.unwrap();
        assert_eq!(commit(dir.path()), first);
    }

    #[test]
    fn nobody_knows_the_commit_of_a_folder_without_one() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(commit(dir.path()), None);
        fs::create_dir(dir.path().join(".git")).unwrap();
        fs::write(dir.path().join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        assert_eq!(commit(dir.path()), None);
    }

    /// What git says to the same question.
    async fn asked(path: &str) -> Option<Head> {
        let name = run_git(path, &["rev-parse", "--abbrev-ref", "HEAD"])
            .await
            .ok()?;
        Some(match name.as_str() {
            "HEAD" => Head::Detached,
            _ => Head::Branch(name),
        })
    }

    #[tokio::test]
    async fn the_branch_is_the_one_git_names() {
        let dir = repo().await;
        let path = dir.path().to_str().unwrap();
        let tree = dir.path().join("tree");
        let tree = tree.to_str().unwrap();
        run_git(path, &["worktree", "add", "-b", "feature/a-b", tree])
            .await
            .unwrap();
        assert_eq!(head(path).await, Some(Head::Branch("main".into())));
        assert_eq!(head(tree).await, Some(Head::Branch("feature/a-b".into())));
        // The same once the refs are no files of their own.
        run_git(path, &["pack-refs", "--all"]).await.unwrap();
        assert_eq!(head(tree).await, asked(tree).await);
        run_git(tree, &["checkout", "--detach"]).await.unwrap();
        assert_eq!(head(tree).await, Some(Head::Detached));
        assert_eq!(asked(tree).await, Some(Head::Detached));
    }

    #[tokio::test]
    async fn what_the_files_do_not_say_is_left_to_git() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_str().unwrap();
        assert_eq!(head(path).await, None, "no repository");
        run_git(path, &["init", "-b", "main"]).await.unwrap();
        assert_eq!(head(path).await, Some(Head::Unborn("main".into())));
        assert_eq!(asked(path).await, None, "a branch without a commit");
        let dir = repo().await;
        let sub = dir.path().join("sub");
        fs::create_dir(&sub).unwrap();
        assert_eq!(head(sub.to_str().unwrap()).await, None, "a folder inside");
    }

    #[tokio::test]
    async fn the_default_branch_is_found_like_git_finds_it() {
        /// What stands in the files, which hold all of it here.
        async fn default_branch(path: &str, remote: Option<&str>) -> Option<String> {
            super::default_branch(path, remote).await.unwrap()
        }
        let dir = repo().await;
        let path = dir.path().to_str().unwrap();
        assert_eq!(default_branch(path, None).await.as_deref(), Some("main"));
        for name in ["upstream", "fork"] {
            run_git(path, &["remote", "add", name, "https://example.com/x"])
                .await
                .unwrap();
            for branch in ["main", "develop"] {
                let name = format!("refs/remotes/{name}/{branch}");
                run_git(path, &["update-ref", &name, "HEAD"]).await.unwrap();
            }
        }
        // `git remote` lists `fork` first.
        let found = default_branch(path, None).await;
        assert_eq!(found.as_deref(), Some("fork/main"));
        run_git(path, &["remote", "set-head", "upstream", "develop"])
            .await
            .unwrap();
        run_git(path, &["pack-refs", "--all"]).await.unwrap();
        let found = default_branch(path, Some("upstream")).await;
        assert_eq!(found.as_deref(), Some("upstream/develop"));
        assert_eq!(
            default_branch(path, Some("fork")).await.as_deref(),
            Some("fork/main")
        );

        let dir = repo().await;
        let path = dir.path().to_str().unwrap();
        run_git(path, &["branch", "-m", "trunk"]).await.unwrap();
        assert_eq!(default_branch(path, None).await.as_deref(), Some("trunk"));
        run_git(path, &["checkout", "--detach"]).await.unwrap();
        assert_eq!(default_branch(path, None).await, None);
    }

    #[tokio::test]
    async fn remotes_that_stand_elsewhere_are_left_to_git() {
        let dir = repo().await;
        let path = dir.path().to_str().unwrap();
        run_git(path, &["config", "include.path", "more"])
            .await
            .unwrap();
        assert_eq!(default_branch(path, None).await, None);
        let known = default_branch(path, Some("origin")).await;
        assert_eq!(known, Some(Some("main".into())));
    }
}
