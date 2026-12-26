//! The files of a workspace: what a listing looks like, and the way people at
//! other machines look at them. They only read, and nothing here starts git.

pub mod browser;
mod folder;
pub mod page;

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, UNIX_EPOCH};

use base64::Engine as _;
use serde::Serialize;
use serde_json::{Value, json};

use crate::file_expand::{read_worktree_file_bytes, read_worktree_file_with_limit};
use crate::model::diff::{FileStatus, GitFileLayer};

pub use folder::{is_high_volume_path, list};

/// What other machines may call. Each names a `workspace_id`.
pub const METHODS: [&str; 3] = [
    "list_workspace_files",
    "read_workspace_file",
    "read_workspace_file_bytes",
];

/// It travels on the line that also carries the terminals and chats of that
/// person, so it is less than what a file on this machine may have.
const MAX_TEXT: usize = 2 * 1024 * 1024;
const MAX_BYTES: usize = 8 * 1024 * 1024;
/// Everybody who looks at the same folder meanwhile gets the same listing.
const FRESH: Duration = Duration::from_secs(4);
const NOT_THERE: &str = "WORKSPACE_FILE_NOT_FOUND";

#[derive(Clone, Serialize)]
pub struct FileEntry {
    pub path: String,
    pub is_directory: bool,
    pub git_status: Option<FileStatus>,
    pub git_layer: Option<GitFileLayer>,
}

#[derive(Clone, Serialize)]
pub struct FileContent {
    pub path: String,
    pub content: Option<String>,
    pub is_binary: bool,
    pub size_bytes: u64,
    pub truncated: bool,
    /// True when the workspace path is a symlink on disk. Used by the
    /// frontend to suppress noisy decorations whose semantics depend on
    /// comparing the loaded buffer to the git blob: a symlink's blob is
    /// the literal target string ("CLAUDE.md\n"), while the loaded
    /// buffer is the resolved file contents, so the gutter would mark
    /// every line as "modified". The viewer reads through the symlink
    /// intentionally — this flag just tells the UI to skip the diff.
    pub is_symlink: bool,
}

#[derive(Clone, Serialize)]
pub struct FileBytesContent {
    pub path: String,
    /// Base64-encoded bytes. Used for image rendering in the file viewer
    /// where we want to embed the bytes as a data URL on the frontend.
    pub bytes_b64: String,
    pub size_bytes: u64,
    pub truncated: bool,
}

/// One listing for all who ask.
struct Listing {
    at: Instant,
    mark: String,
    /// Folders end with "/".
    files: Arc<Vec<String>>,
}

static LISTINGS: Mutex<Option<HashMap<PathBuf, Listing>>> = Mutex::new(None);

/// The answer to one of [`METHODS`] about the workspace in `folder`. The
/// caller has checked that the person may see that workspace.
///
/// An answer has a `mark`. Whoever sends it back as `known` gets the mark
/// alone while nothing changed, so that many people can keep looking.
pub async fn serve(method: &str, folder: &Path, params: &Value) -> Result<Value, String> {
    let known = params["known"].as_str();
    if method == METHODS[0] {
        let (mark, files) = shared_listing(folder.to_path_buf()).await?;
        return Ok(answer(mark, known, "files", || json!(*files)));
    }
    let path = params["relative_path"].as_str().unwrap_or_default();
    let real = for_others(folder, path).await.ok_or(NOT_THERE)?;
    let mark = mark_of(&real).await.ok_or(NOT_THERE)?;
    if known == Some(&*mark) {
        return Ok(json!({ "mark": mark }));
    }
    let file = match method == METHODS[1] {
        true => {
            let read = read_worktree_file_with_limit(folder, path, MAX_TEXT).await;
            let read = read.ok_or(NOT_THERE)?;
            let link = tokio::fs::symlink_metadata(folder.join(path)).await;
            json!(FileContent {
                path: path.into(),
                content: read.content,
                is_binary: read.is_binary,
                size_bytes: read.size_bytes,
                truncated: read.truncated,
                is_symlink: link.is_ok_and(|found| found.is_symlink()),
            })
        }
        false => {
            let read = read_worktree_file_bytes(folder, path, MAX_BYTES).await;
            let read = read.ok_or(NOT_THERE)?;
            json!(FileBytesContent {
                path: path.into(),
                bytes_b64: base64::engine::general_purpose::STANDARD.encode(&read.bytes),
                size_bytes: read.size_bytes,
                truncated: read.truncated,
            })
        }
    };
    Ok(answer(mark, known, "file", || file))
}

/// A file for a page, whatever is in it. None when it is not there, not for
/// others, or too long to be shown.
pub async fn bytes_for_page(folder: &Path, path: &str) -> Option<Vec<u8>> {
    for_others(folder, path).await?;
    let read = read_worktree_file_bytes(folder, path, MAX_BYTES).await?;
    (!read.truncated).then_some(read.bytes)
}

fn answer(mark: String, known: Option<&str>, key: &str, value: impl FnOnce() -> Value) -> Value {
    match known == Some(&*mark) {
        true => json!({ "mark": mark }),
        false => json!({ "mark": mark, key: value() }),
    }
}

/// Where the file really is, unless that is outside of `folder` or in git's own
/// folder, which is in no listing: it may hold the password of a server.
async fn for_others(folder: &Path, path: &str) -> Option<PathBuf> {
    let is_plain = |path: &Path| {
        let is_git = |name: &std::ffi::OsStr| name.eq_ignore_ascii_case(".git");
        path.components()
            .all(|part| matches!(part, Component::Normal(name) if !is_git(name)))
    };
    if path.is_empty() || !is_plain(Path::new(path)) {
        return None;
    }
    let real = tokio::fs::canonicalize(folder.join(path)).await.ok()?;
    let folder = tokio::fs::canonicalize(folder).await.ok()?;
    // A link, or a short name of Windows, may lead there too.
    is_plain(real.strip_prefix(folder).ok()?).then_some(real)
}

/// Changes when the file does.
async fn mark_of(file: &Path) -> Option<String> {
    let found = tokio::fs::metadata(file).await.ok()?;
    let changed = found.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    (found.is_file()).then(|| format!("{}-{}", found.len(), changed.as_nanos()))
}

async fn shared_listing(folder: PathBuf) -> Result<(String, Arc<Vec<String>>), String> {
    let look = move || {
        // Held while it reads, so that ten who ask at once read once.
        let mut listings = LISTINGS.lock().unwrap_or_else(PoisonError::into_inner);
        let listings = listings.get_or_insert_default();
        listings.retain(|_, one| one.at.elapsed() < FRESH);
        if !listings.contains_key(&folder) {
            let files: Vec<_> = list(&folder)?.into_iter().map(|one| one.path).collect();
            let mut hash = DefaultHasher::new();
            files.hash(&mut hash);
            let new = Listing {
                at: Instant::now(),
                mark: format!("{:x}", hash.finish()),
                files: Arc::new(files),
            };
            listings.insert(folder.clone(), new);
        }
        let one = &listings[&folder];
        Ok((one.mark.clone(), one.files.clone()))
    };
    tokio::task::spawn_blocking(look)
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn ask(method: usize, folder: &Path, params: Value) -> Result<Value, String> {
        serve(METHODS[method], folder, &params).await
    }

    #[tokio::test]
    async fn others_see_the_tree_and_open_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("shop");
        std::fs::create_dir_all(folder.join("docs")).unwrap();
        std::fs::create_dir_all(folder.join(".git")).unwrap();
        std::fs::write(folder.join(".git/config"), "url = https://me:pass@host").unwrap();
        std::fs::write(folder.join("docs/plan.md"), "# Plan").unwrap();
        std::fs::write(dir.path().join("outside.txt"), "mine").unwrap();

        let tree = ask(0, &folder, json!({})).await.unwrap();
        assert_eq!(tree["files"], json!(["docs/", "docs/plan.md"]));
        // Nothing changed: only the mark.
        let again = ask(0, &folder, json!({ "known": tree["mark"] }));
        assert_eq!(again.await.unwrap(), json!({ "mark": tree["mark"] }));

        let plan = |known: &Value| json!({ "relative_path": "docs/plan.md", "known": known });
        let read = ask(1, &folder, plan(&Value::Null)).await.unwrap();
        assert_eq!(read["file"]["content"], "# Plan");
        let same = ask(1, &folder, plan(&read["mark"])).await.unwrap();
        assert_eq!(same, json!({ "mark": read["mark"] }));
        std::fs::write(folder.join("docs/plan.md"), "# Plan 2").unwrap();
        let newer = ask(1, &folder, plan(&read["mark"])).await.unwrap();
        assert_eq!(newer["file"]["content"], "# Plan 2");
        let bytes = ask(2, &folder, plan(&Value::Null)).await.unwrap();
        assert_eq!(bytes["file"]["bytes_b64"], "IyBQbGFuIDI=");

        let whole = dir.path().join("outside.txt").display().to_string();
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink(&whole, folder.join("link")).unwrap();
            symlink(folder.join(".git"), folder.join("settings")).unwrap();
        }
        for path in [
            "",
            "../outside.txt",
            "docs/../../outside.txt",
            &whole,
            "link",
            "settings/config",
            ".git/config",
            "docs/../.git/config",
            ".GIT/config",
            "docs",
            "gone.md",
        ] {
            for method in [1, 2] {
                let refused = ask(method, &folder, json!({ "relative_path": path })).await;
                assert_eq!(refused, Err(NOT_THERE.to_string()), "{path}");
            }
        }
    }
}
