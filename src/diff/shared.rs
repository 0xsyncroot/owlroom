//! Changes that many people look at at the same time are read once for all.
//!
//! Every window that shows the changes asks again every few seconds, for the
//! list and for each file in sight, and each answer takes one or more `git`
//! processes on the computer that has the files.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::DiffError;
use crate::model::diff::{CommitEntry, DiffFile, FileDiff, StagedDiffFiles};

/// So long an answer is good enough for the next who asks.
const FRESH: Duration = Duration::from_secs(1);

/// The changed files of a folder, all of them and by where git has them.
#[derive(Debug, Clone)]
pub struct Changes {
    pub files: Vec<DiffFile>,
    pub staged_files: Option<StagedDiffFiles>,
    pub commits: Vec<CommitEntry>,
}

/// Everything that is changed since `merge_base`.
pub async fn changes(worktree_path: &str, merge_base: &str) -> Result<Changes, DiffError> {
    static SEEN: LazyLock<Answers<Changes>> = LazyLock::new(Answers::default);
    // In a box: a command of the app is moved around on the main thread's stack
    // before it runs, and this one is by far the largest here.
    let read = Box::pin(async {
        let (files, staged_files, commits) = tokio::join!(
            super::changed_files(worktree_path, merge_base),
            super::staged_changed_files(worktree_path, merge_base),
            super::commits_in_range(worktree_path, merge_base),
        );
        Ok(Changes {
            files: files?,
            staged_files: staged_files.ok(),
            commits: commits.unwrap_or_default(),
        })
    });
    SEEN.get(worktree_path, &[merge_base], read).await
}

/// The changed lines of a file, see [`super::file_diff_for_layer`].
pub async fn file(
    worktree_path: &str,
    merge_base: &str,
    file_path: &str,
    layer: Option<&str>,
) -> Result<FileDiff, DiffError> {
    let what = [merge_base, file_path, layer.unwrap_or_default()];
    FILES
        .get(worktree_path, &what, async {
            super::file_diff_for_layer(worktree_path, merge_base, file_path, layer)
                .await
                .map(|printed| lines_of(&printed, file_path))
        })
        .await
}

/// What a commit changed in a file.
pub async fn commit_file(
    worktree_path: &str,
    commit_hash: &str,
    file_path: &str,
) -> Result<FileDiff, DiffError> {
    FILES
        .get(worktree_path, &[commit_hash, file_path], async {
            super::commit_file_diff(worktree_path, commit_hash, file_path)
                .await
                .map(|printed| lines_of(&printed, file_path))
        })
        .await
}

fn lines_of(printed: &super::Printed, file_path: &str) -> FileDiff {
    FileDiff {
        truncated: printed.cut,
        ..super::parse_unified_diff(printed, file_path)
    }
}

static FILES: LazyLock<Answers<FileDiff>> = LazyLock::new(Answers::default);

/// When the app itself last changed something in a folder: who looks after
/// that gets a new answer.
static CHANGED: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Mutex::default);

/// Held while the app changes files or what is staged.
pub(super) struct Changing<'a>(&'a str);

pub(super) fn changing(worktree_path: &str) -> Changing<'_> {
    Changing(worktree_path)
}

impl Drop for Changing<'_> {
    fn drop(&mut self) {
        let mut changed = CHANGED.lock().unwrap_or_else(PoisonError::into_inner);
        changed.insert(self.0.to_owned(), Instant::now());
    }
}

fn changed_since(worktree_path: &str, started: Instant) -> bool {
    let changed = CHANGED.lock().unwrap_or_else(PoisonError::into_inner);
    changed.get(worktree_path).is_some_and(|at| *at >= started)
}

struct Answer<V> {
    started: Instant,
    finished: Instant,
    value: V,
}

type Slot<V> = Arc<tokio::sync::Mutex<Option<Answer<V>>>>;

struct Answers<V>(Mutex<HashMap<String, Slot<V>>>);

impl<V> Default for Answers<V> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

impl<V: Clone> Answers<V> {
    /// The answer of somebody who asked the same just now, or one that `read`
    /// finds. Those who ask while it is being read wait for it.
    async fn get(
        &self,
        worktree_path: &str,
        what: &[&str],
        read: impl Future<Output = Result<V, DiffError>>,
    ) -> Result<V, DiffError> {
        let arrived = Instant::now();
        let slot = self.slot(format!("{worktree_path}\0{}", what.join("\0")));
        let mut last = slot.lock().await;
        if let Some(answer) = &*last
            && (answer.started >= arrived || answer.finished.elapsed() < FRESH)
            && !changed_since(worktree_path, answer.started)
        {
            return Ok(answer.value.clone());
        }
        let started = Instant::now();
        let value = read.await?;
        *last = Some(Answer {
            started,
            finished: Instant::now(),
            value: value.clone(),
        });
        Ok(value)
    }

    /// The place of one question. Those that nobody asked lately go.
    fn slot(&self, key: String) -> Slot<V> {
        let mut slots = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        slots.retain(|_, slot| {
            Arc::strong_count(slot) > 1
                || slot
                    .try_lock()
                    .is_ok_and(|last| last.as_ref().is_some_and(|a| a.finished.elapsed() < FRESH))
        });
        Arc::clone(slots.entry(key).or_default())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    async fn ask(answers: &Answers<usize>, folder: &str, read: &AtomicUsize) -> usize {
        answers
            .get(folder, &["a"], async {
                tokio::time::sleep(Duration::from_millis(20)).await;
                Ok(read.fetch_add(1, Ordering::SeqCst) + 1)
            })
            .await
            .unwrap()
    }

    /// Windows closed the app at the first look at the changes: its main thread
    /// ran out of stack while it handed this over (0.3.2, 31 KB at that time).
    #[test]
    fn what_reads_the_changes_is_small() {
        let sizes = [
            size_of_val(&changes("/a", "HEAD")),
            size_of_val(&file("/a", "HEAD", "a.txt", None)),
            size_of_val(&commit_file("/a", "HEAD", "a.txt")),
        ];
        assert!(sizes.iter().all(|size| *size < 8 * 1024), "{sizes:?}");
    }

    #[tokio::test]
    async fn many_who_ask_at_once_make_one_read() {
        let (answers, read) = (Answers::default(), AtomicUsize::new(0));
        let all = futures_util::future::join_all((0..50).map(|_| ask(&answers, "many", &read)));
        assert!(all.await.iter().all(|value| *value == 1));
        assert_eq!(read.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn what_the_app_changes_itself_shows_at_once() {
        let (answers, read) = (Answers::default(), AtomicUsize::new(0));
        assert_eq!(ask(&answers, "own", &read).await, 1);
        assert_eq!(ask(&answers, "own", &read).await, 1);
        drop(changing("other"));
        assert_eq!(ask(&answers, "own", &read).await, 1);
        drop(changing("own"));
        assert_eq!(ask(&answers, "own", &read).await, 2);
    }

    #[tokio::test]
    async fn a_failure_is_told_and_tried_again() {
        let answers: Answers<usize> = Answers::default();
        let failed = answers
            .get("fails", &[], async {
                Err(DiffError::CommandFailed("no".into()))
            })
            .await;
        assert!(failed.is_err());
        assert_eq!(answers.get("fails", &[], async { Ok(7) }).await.unwrap(), 7);
    }

    #[tokio::test]
    async fn old_answers_are_not_kept() {
        let (answers, read) = (Answers::default(), AtomicUsize::new(0));
        ask(&answers, "old", &read).await;
        for slot in answers.0.lock().unwrap().values() {
            let long_ago = Instant::now() - FRESH * 2;
            let mut last = slot.try_lock().unwrap();
            let answer = last.as_mut().unwrap();
            (answer.started, answer.finished) = (long_ago, long_ago);
        }
        assert_eq!(ask(&answers, "old", &read).await, 2);
        ask(&answers, "new", &read).await;
        assert_eq!(answers.0.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn staging_a_file_changes_what_the_next_one_sees() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().to_str().unwrap();
        for args in [
            &["init", "-q"][..],
            &["config", "user.name", "t"],
            &["config", "user.email", "t@example.com"],
            &["commit", "-q", "--allow-empty", "-m", "first"],
        ] {
            super::super::run_git(path, args).await.unwrap();
        }
        std::fs::write(folder.path().join("a.txt"), "one\n").unwrap();
        let layers = async || {
            let staged = changes(path, "HEAD").await.unwrap().staged_files.unwrap();
            (staged.staged.len(), staged.untracked.len())
        };
        assert_eq!(layers().await, (0, 1));
        super::super::stage_file(path, "a.txt").await.unwrap();
        assert_eq!(layers().await, (1, 0));
        let lines = file(path, "HEAD", "a.txt", Some("staged")).await.unwrap();
        assert_eq!(lines.hunks[0].lines[0].content, "one");
        assert!(!lines.truncated);

        // A file that git doesn't track is all new, however large it is.
        let dump = "INSERT INTO orders VALUES (1);\n".repeat(100_000);
        std::fs::write(folder.path().join("dump.sql"), &dump).unwrap();
        for layer in [None, Some("untracked")] {
            let lines = file(path, "HEAD", "dump.sql", layer).await.unwrap();
            assert!(lines.truncated && !lines.is_binary);
            let shown = lines.hunks[0].lines.len();
            assert!((50_000..100_000).contains(&shown), "{shown} lines");
        }
    }
}
