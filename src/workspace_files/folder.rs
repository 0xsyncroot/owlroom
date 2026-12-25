use std::collections::VecDeque;
use std::path::Path;

use super::FileEntry;

/// Like the walk with git: what a panel can show.
const MAX_ENTRIES: usize = 10_000;

/// Top-level directory names that are always excluded from file listings,
/// regardless of `.gitignore`, to avoid overwhelming the panel with
/// dependency/build trees.
const SKIP_DIR_PREFIXES: &[&str] = &[
    "node_modules/",
    "target/",
    ".gradle/",
    "Pods/",
    ".venv/",
    "venv/",
    "__pycache__/",
    ".next/",
    ".nuxt/",
];

pub fn is_high_volume_path(path: &str) -> bool {
    SKIP_DIR_PREFIXES
        .iter()
        .any(|prefix| path.starts_with(prefix))
}

/// The files of a folder without asking git, the ones at the top
/// first, so that a big tree further down does not crowd them out. Folders
/// come before files. Links are listed and not followed.
pub fn list(folder: &Path) -> Result<Vec<FileEntry>, String> {
    let mut to_read = VecDeque::from([String::new()]);
    let mut folders = Vec::new();
    let mut files = Vec::new();
    while let Some(inside) = to_read.pop_front() {
        let entries = match std::fs::read_dir(folder.join(&inside)) {
            Ok(entries) => entries,
            Err(e) if inside.is_empty() => return Err(format!("Failed to read the folder: {e}")),
            // Some folders are closed to the user.
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            if folders.len() + files.len() >= MAX_ENTRIES {
                to_read.clear();
                break;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name();
            let mut path = format!("{inside}{}", name.to_string_lossy());
            if kind.is_dir() {
                path.push('/');
                if name == ".git"
                    || is_high_volume_path(&path)
                    || is_high_volume_path(&path[inside.len()..])
                {
                    continue;
                }
                to_read.push_back(path.clone());
                folders.push(path);
            } else {
                files.push(path);
            }
        }
    }
    folders.sort();
    files.sort();
    let entry = |path, is_directory| FileEntry {
        path,
        is_directory,
        git_status: None,
        git_layer: None,
    };
    let folders = folders.into_iter().map(|path| entry(path, true));
    let files = files.into_iter().map(|path| entry(path, false));
    Ok(folders.chain(files).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_listed_without_git() {
        let dir = tempfile::tempdir().unwrap();
        let files = [
            "b.txt",
            "a/deep/c.txt",
            "node_modules/x/y.js",
            "a/target/z",
            ".git/HEAD",
        ];
        for file in files {
            let path = dir.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        let listed = list(dir.path()).unwrap();
        let paths: Vec<_> = listed.iter().map(|e| (&*e.path, e.is_directory)).collect();
        let want = [
            ("a/", true),
            ("a/deep/", true),
            ("a/deep/c.txt", false),
            ("b.txt", false),
        ];
        assert_eq!(paths, want);
        assert!(list(&dir.path().join("gone")).is_err());
    }
}
