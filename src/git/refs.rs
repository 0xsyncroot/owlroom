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
        // A branch without a commit yet is none for git either.
        self.exists(target)?
            .then(|| Head::Branch(branch.to_string()))
    }

    /// The first remote, in the order of `git remote`.
    fn first_remote(&self) -> Option<Option<String>> {
        let config = fs::read_to_string(self.common_dir.join("config")).ok()?;
        let mut names = Vec::new();
        for header in config.lines().map(str::trim_start) {
            let Some(header) = header.strip_prefix('[') else {
                continue;
            };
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
                names.push(name.to_string());
            }
        }
        Some(names.into_iter().min())
    }

    /// As [`super::default_branch`] looks for it. `None`: ask git.
    fn default_branch(&self, remote: Option<&str>) -> Option<String> {
        let remote = match remote {
            Some(remote) => remote.to_string(),
            None => self.first_remote()?.unwrap_or_else(|| "origin".to_string()),
        };
        let head = format!("refs/remotes/{remote}/HEAD");
        if let Some(target) = Self::target(&self.common_dir.join(head)) {
            return target.strip_prefix("refs/remotes/").map(str::to_string);
        }
        for name in ["main", "master"] {
            if self.exists(&format!("refs/remotes/{remote}/{name}"))? {
                return Some(format!("{remote}/{name}"));
            }
        }
        for name in ["main", "master"] {
            if self.exists(&format!("refs/heads/{name}"))? {
                return Some(name.to_string());
            }
        }
        None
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

pub(super) async fn default_branch(checkout: &str, remote: Option<&str>) -> Option<String> {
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
        assert_eq!(head(path).await, None, "a branch without a commit");
        let dir = repo().await;
        let sub = dir.path().join("sub");
        fs::create_dir(&sub).unwrap();
        assert_eq!(head(sub.to_str().unwrap()).await, None, "a folder inside");
    }

    #[tokio::test]
    async fn the_default_branch_is_found_like_git_finds_it() {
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
    }

    #[tokio::test]
    async fn remotes_that_stand_elsewhere_are_left_to_git() {
        let dir = repo().await;
        let path = dir.path().to_str().unwrap();
        run_git(path, &["config", "include.path", "more"])
            .await
            .unwrap();
        assert_eq!(default_branch(path, None).await, None);
        assert_eq!(
            default_branch(path, Some("origin")).await.as_deref(),
            Some("main")
        );
    }
}
