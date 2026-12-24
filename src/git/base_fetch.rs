//! Brings the base of a new worktree up to date, without waiting long for a
//! git server that is slow or can't be reached, such as a company server
//! without its VPN.

use std::collections::HashMap;
use std::process::Stdio;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tokio::sync::watch;

use super::{GitError, git_in, run_git};

/// When a fetch is given up.
const FETCH_LIMIT: Duration = Duration::from_secs(15);

/// How long a new worktree waits for all its remotes together. The fetch goes
/// on after that.
const WAIT: Duration = Duration::from_secs(3);

/// How long nobody waits for a remote that failed or was slow.
const NO_WAIT: Duration = Duration::from_secs(5 * 60);

/// How long refs count as new. Not shorter than [`NO_WAIT`]: what a slow
/// server sent in the background is as good as what one waits for.
const NEW: Duration = NO_WAIT;

#[derive(Default)]
struct Remote {
    /// Says whether it went well. Closed when the fetch is over.
    fetching: Option<watch::Receiver<Option<bool>>>,
    no_wait_until: Option<Instant>,
    /// When the last fetch that went well began.
    fetched: Option<Instant>,
}

/// By repository and name.
type Remotes = HashMap<(String, String), Remote>;

static REMOTES: LazyLock<Mutex<Remotes>> = LazyLock::new(Mutex::default);

fn remotes() -> MutexGuard<'static, Remotes> {
    REMOTES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Fetches from `remotes`. `false` when the first one, which has the base,
/// has not answered in time and not lately either.
pub(super) async fn bring_up_to_date(repo_path: &str, remotes: &[String]) -> bool {
    let deadline = tokio::time::Instant::now() + WAIT;
    let fetches: Vec<_> = remotes.iter().map(|name| start(repo_path, name)).collect();
    let mut base_is_new = true;
    for (nth, (mut result, waits)) in fetches.into_iter().enumerate() {
        if waits {
            let done = tokio::time::timeout_at(deadline, result.wait_for(Option::is_some)).await;
            if !matches!(done, Ok(Ok(went_well)) if *went_well == Some(true)) {
                remember_slow(repo_path, &remotes[nth]);
            }
        }
        if nth == 0 {
            base_is_new = was_fetched(repo_path, &remotes[nth]);
        }
    }
    base_is_new
}

fn was_fetched(repo_path: &str, name: &str) -> bool {
    let key = (repo_path.to_string(), name.to_string());
    let fetched = remotes().get(&key).and_then(|remote| remote.fetched);
    fetched.is_some_and(|at| at.elapsed() < NEW)
}

fn remember_slow(repo_path: &str, name: &str) {
    let mut remotes = remotes();
    let key = (repo_path.to_string(), name.to_string());
    remotes.entry(key).or_default().no_wait_until = Some(Instant::now() + NO_WAIT);
}

/// Starts a fetch that ends by itself, unless one is running, and says
/// whether to wait for it.
fn start(repo_path: &str, name: &str) -> (watch::Receiver<Option<bool>>, bool) {
    let key = (repo_path.to_string(), name.to_string());
    let mut all = remotes();
    let remote = all.entry(key.clone()).or_default();
    let waits = remote.no_wait_until.is_none_or(|t| t <= Instant::now());
    if let Some(running) = &remote.fetching
        && running.has_changed().is_ok()
    {
        return (running.clone(), waits);
    }
    let (tell, result) = watch::channel(None);
    remote.fetching = Some(result.clone());
    tokio::spawn(async move {
        let started = Instant::now();
        let went_well = fetch(&key.0, &key.1).await.unwrap_or(false);
        {
            let mut all = remotes();
            if let Some(remote) = all.get_mut(&key) {
                remote.fetching = None;
                if went_well {
                    remote.fetched = Some(started);
                }
                if went_well && started.elapsed() < WAIT {
                    remote.no_wait_until = None;
                }
            }
        }
        let _ = tell.send(Some(went_well));
    });
    (result, waits)
}

/// The first configured remote.
pub(super) async fn first_remote(repo_path: &str) -> Option<String> {
    match run_git(repo_path, &["remote"]).await {
        Ok(names) => names.lines().next().map(str::to_string),
        Err(e) => {
            tracing::warn!(
                target: "claudette::git",
                repo_path = %repo_path,
                error = %e,
                "failed to list remotes"
            );
            None
        }
    }
}

/// Fetch from the primary remote (best-effort).
///
/// Resolves the first configured remote and runs `git fetch` with a 15-second
/// timeout. Failures are logged but never propagated — callers can proceed with
/// potentially stale refs when the network is unavailable.
#[tracing::instrument(
    level = "debug",
    target = "claudette::git",
    skip_all,
    fields(repo_path = %repo_path, remote = remote_override),
)]
pub async fn fetch_remote(repo_path: &str, remote_override: Option<&str>) -> Result<(), GitError> {
    let remote = match remote_override {
        Some(name) => Some(name.to_string()),
        None => first_remote(repo_path).await,
    };
    if let Some(remote) = remote {
        fetch(repo_path, &remote).await?;
    }
    Ok(())
}

/// Whether it went well.
async fn fetch(repo_path: &str, remote: &str) -> Result<bool, GitError> {
    // Spawn with kill_on_drop so the child is terminated if the timeout fires.
    let child = git_in(repo_path)
        .await?
        .args(["fetch", remote])
        .kill_on_drop(true)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let done = match child {
        Ok(mut child) => tokio::time::timeout(FETCH_LIMIT, child.wait()).await,
        Err(e) => Ok(Err(e)),
    };
    let problem = match done {
        Ok(Ok(status)) if status.success() => return Ok(true),
        Ok(Ok(status)) => format!("ended with {status}"),
        Ok(Err(e)) => e.to_string(),
        Err(_) => format!("no end after {} s", FETCH_LIMIT.as_secs()),
    };
    tracing::warn!(
        target: "claudette::git",
        repo_path = %repo_path,
        remote = %remote,
        problem = %problem,
        "fetch failed — continuing with local refs"
    );
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::super::{NewWorktree, create_worktree_from_base};
    use super::*;
    use crate::model::CodeTrust;
    use std::path::Path;

    /// A repository with a clone of it, whose remote is `origin`.
    struct Rig {
        dir: tempfile::TempDir,
    }

    impl Rig {
        async fn new() -> Self {
            let rig = Self {
                dir: tempfile::tempdir().unwrap(),
            };
            let server = rig.path("server");
            std::fs::create_dir(&server).unwrap();
            run_git(&server, &["init", "-b", "main"]).await.unwrap();
            rig.commit("first").await;
            let clone = rig.path("clone");
            run_git(&server, &["clone", ".", &clone]).await.unwrap();
            rig
        }

        fn path(&self, name: &str) -> String {
            self.dir.path().join(name).to_str().unwrap().to_string()
        }

        async fn commit(&self, message: &str) {
            let who = ["-c", "user.name=t", "-c", "user.email=t@t"];
            let commit = ["commit", "--allow-empty", "-m", message];
            run_git(&self.path("server"), &[&who[..], &commit].concat())
                .await
                .unwrap();
        }

        async fn set(&self, key: &str, value: &str) {
            let set = ["config", key, value];
            run_git(&self.path("clone"), &set).await.unwrap();
        }

        async fn worktree(&self, name: &str) -> (NewWorktree, Duration) {
            let started = Instant::now();
            let (repo, path) = (self.path("clone"), self.path(name));
            let made =
                create_worktree_from_base(&repo, name, &path, None, None, CodeTrust::Trusted)
                    .await
                    .unwrap();
            (made, started.elapsed())
        }
    }

    async fn head(path: impl AsRef<Path>) -> String {
        let path = path.as_ref().to_str().unwrap();
        run_git(path, &["log", "-1", "--format=%s"]).await.unwrap()
    }

    #[tokio::test]
    async fn a_quick_server_gives_the_newest_base() {
        let rig = Rig::new().await;
        for message in ["second", "third"] {
            rig.commit(message).await;
            let (made, _) = rig.worktree(message).await;
            assert_eq!(made.older_base, None);
            assert_eq!(head(&made.path).await, message);
        }
    }

    #[tokio::test]
    async fn without_a_remote_nothing_is_older() {
        let rig = Rig::new().await;
        let clone = rig.path("clone");
        run_git(&clone, &["remote", "remove", "origin"])
            .await
            .unwrap();
        assert_eq!(rig.worktree("a").await.0.older_base, None);
    }

    #[tokio::test]
    async fn a_server_that_never_answers_is_waited_for_once() {
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let here = format!("git://{}/x", silent.local_addr().unwrap());
        for url in [here.as_str(), "http://10.255.255.1/x"] {
            let rig = Rig::new().await;
            rig.set("remote.origin.url", url).await;
            let (made, first) = rig.worktree("a").await;
            assert!(made.older_base.unwrap().contains("origin/main"));
            assert_eq!(head(&made.path).await, "first");
            // Git itself needs a moment too.
            assert!(first < WAIT + Duration::from_secs(5), "{url}: {first:?}");
            let started = Instant::now();
            assert!(!bring_up_to_date(&rig.path("clone"), &["origin".to_string()]).await);
            assert!(started.elapsed() < Duration::from_secs(1), "{url}");
        }
    }

    #[tokio::test]
    async fn a_server_without_an_address_is_not_waited_for() {
        let rig = Rig::new().await;
        rig.set("remote.origin.url", "http://no-such-host.invalid/x")
            .await;
        let (made, _) = rig.worktree("a").await;
        assert!(made.older_base.is_some());
        let started = Instant::now();
        assert!(!bring_up_to_date(&rig.path("clone"), &["origin".to_string()]).await);
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    /// The next worktree has what the first one didn't wait for.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_slow_server_is_heard_to_the_end() {
        let rig = Rig::new().await;
        rig.set("remote.origin.uploadpack", "sleep 5; git-upload-pack")
            .await;
        rig.commit("second").await;
        let (made, _) = rig.worktree("a").await;
        assert!(made.older_base.is_some());
        assert_eq!(head(&made.path).await, "first");
        let key = (rig.path("clone"), "origin".to_string());
        while remotes()[&key].fetching.is_some() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let (made, _) = rig.worktree("b").await;
        assert_eq!(head(&made.path).await, "second");
        assert_eq!(made.older_base, None);
        // Long ago.
        if let Some(remote) = remotes().get_mut(&key) {
            remote.fetched = Instant::now().checked_sub(NEW);
        }
        let (made, _) = rig.worktree("c").await;
        assert!(made.older_base.is_some());
    }

    #[tokio::test]
    async fn the_other_remote_does_not_make_the_base_older() {
        let rig = Rig::new().await;
        let clone = rig.path("clone");
        let add = ["remote", "add", "other", "http://no-such-host.invalid/x"];
        run_git(&clone, &add).await.unwrap();
        let both = ["origin", "other"].map(str::to_string);
        assert!(bring_up_to_date(&clone, &both).await);
        let (key, slow) = ((clone, "other".to_string()), Instant::now());
        assert!(remotes()[&key].no_wait_until.unwrap() > slow);
    }

    /// What `git worktree add` leaves for a moment in the repository.
    #[tokio::test]
    async fn a_fetch_outlasts_a_worktree_that_is_being_made() {
        let rig = Rig::new().await;
        rig.commit("second").await;
        let half = Path::new(&rig.path("clone")).join(".git/worktrees/half");
        std::fs::create_dir_all(&half).unwrap();
        std::fs::write(half.join("HEAD"), format!("{}\n", "0".repeat(40))).unwrap();
        std::fs::write(half.join("commondir"), "../..\n").unwrap();
        std::fs::write(half.join("gitdir"), rig.path("half/.git")).unwrap();
        let clone = rig.path("clone");
        let fetch = || super::super::fetch_refspec(&clone, None, "+refs/heads/main:refs/x");
        let stuck = fetch().await.unwrap_err().to_string();
        assert!(stuck.contains("bad object worktrees/half"), "{stuck}");

        let made = async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            std::fs::remove_dir_all(&half).unwrap();
        };
        tokio::join!(fetch(), made).0.unwrap();
    }
}
