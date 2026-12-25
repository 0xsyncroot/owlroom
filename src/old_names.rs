//! The names from before Owlroom. The app was called Coclaude, and it is
//! based on Claudette, whose name was in folders, files, variables and links.
//!
//! Everything new gets the new name. What an earlier copy left is found here
//! and used where it is: git worktrees, the database and Claude's own session
//! history hold full paths into those folders, so moving them would lose
//! sessions.

use std::path::{Path, PathBuf};

/// The settings file of a repository, before `.owlroom.json`.
pub const REPO_CONFIG: &str = ".claudette.json";
/// Where deleted worktrees waited, before `.owlroom-trash`.
pub const WORKTREE_TRASH: &str = ".claudette-trash";
/// How a server was announced on the network, before `_owlroom._tcp`.
pub const MDNS_SERVICE: &str = "_claudette._tcp.local.";

const DATA_DIR: &str = "claudette";
const DATABASE: &str = "claudette.db";
const HOME: &str = ".claudette";
const SERVER_CONFIG_DIR: &str = "claudette-server";

/// The variables of a workspace under both names: scripts that people wrote
/// for an earlier copy read the old ones.
const WORKSPACE_VARS: [(&str, &str); 6] = [
    ("OWLROOM_WORKSPACE_NAME", "CLAUDETTE_WORKSPACE_NAME"),
    ("OWLROOM_WORKSPACE_ID", "CLAUDETTE_WORKSPACE_ID"),
    ("OWLROOM_WORKSPACE_PATH", "CLAUDETTE_WORKSPACE_PATH"),
    ("OWLROOM_ROOT_PATH", "CLAUDETTE_ROOT_PATH"),
    ("OWLROOM_DEFAULT_BRANCH", "CLAUDETTE_DEFAULT_BRANCH"),
    ("OWLROOM_BRANCH_NAME", "CLAUDETTE_BRANCH_NAME"),
];

/// The old name of a workspace variable.
pub fn workspace_var(name: &str) -> Option<&'static str> {
    let pair = WORKSPACE_VARS.iter().find(|(new, _)| *new == name)?;
    Some(pair.1)
}

/// A folder set in the environment, under the new name or the old one.
pub(crate) fn dir_from_env(new: &str, old: &str) -> Option<PathBuf> {
    [new, old]
        .into_iter()
        .filter_map(std::env::var_os)
        .find(|dir| !dir.is_empty())
        .map(PathBuf::from)
}

/// The folder with the database, in the system's folder for app data. The
/// old one only while it has a database and the new one has none: other
/// things can create the new folder first.
pub(crate) fn data_dir_in(base: &Path) -> PathBuf {
    let (new, old) = (base.join("owlroom"), base.join(DATA_DIR));
    if !new.join(crate::path::DATABASE).exists() && old.join(DATABASE).is_file() {
        old
    } else {
        new
    }
}

/// The database in `data_dir`, which may still have its old name.
pub(crate) fn database_in(data_dir: &Path) -> PathBuf {
    let (new, old) = (
        data_dir.join(crate::path::DATABASE),
        data_dir.join(DATABASE),
    );
    if !new.exists() && old.is_file() {
        old
    } else {
        new
    }
}

/// `~/.owlroom`, or `~/.claudette` as long as only that one is there.
pub(crate) fn home_in(user_home: &Path) -> PathBuf {
    existing(user_home.join(".owlroom"), user_home.join(HOME))
}

/// The folder with the settings, key and pairings of the server.
pub fn server_config_dir_in(base: &Path) -> PathBuf {
    existing(base.join("owlroom-server"), base.join(SERVER_CONFIG_DIR))
}

fn existing(new: PathBuf, old: PathBuf) -> PathBuf {
    if !new.exists() && old.is_dir() {
        old
    } else {
        new
    }
}

/// Whether a data folder is one that an earlier copy of the app may also
/// have open.
pub fn is_old_data_dir(data_dir: &Path) -> bool {
    data_dir.file_name().is_some_and(|name| name == DATA_DIR)
}

/// What follows the scheme in a pairing link. Servers from before Owlroom
/// hand out `claudette://`.
pub fn strip_link_scheme(link: &str) -> Option<&str> {
    link.strip_prefix("owlroom://")
        .or_else(|| link.strip_prefix("claudette://"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: PathBuf) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }

    #[test]
    fn a_new_copy_gets_the_new_names() {
        let base = tempfile::tempdir().unwrap();
        let data = data_dir_in(base.path());
        assert_eq!(data, base.path().join("owlroom"));
        assert_eq!(database_in(&data), data.join("owlroom.db"));
        assert_eq!(home_in(base.path()), base.path().join(".owlroom"));
        let server = server_config_dir_in(base.path());
        assert_eq!(server, base.path().join("owlroom-server"));
        assert!(!is_old_data_dir(&data));
    }

    #[test]
    fn what_an_earlier_copy_left_is_used_where_it_is() {
        let base = tempfile::tempdir().unwrap();
        touch(base.path().join("claudette/claudette.db"));
        touch(
            base.path()
                .join(".claudette/workspaces/shop/calm-ivy/README.md"),
        );
        touch(base.path().join("claudette-server/server.toml"));
        // The file that the command reads is written beside it, and some
        // systems see `Owlroom` and `owlroom` as one folder.
        touch(base.path().join("owlroom/app.json"));

        let data = data_dir_in(base.path());
        assert_eq!(data, base.path().join("claudette"));
        assert_eq!(database_in(&data), data.join("claudette.db"));
        assert_eq!(home_in(base.path()), base.path().join(".claudette"));
        let server = server_config_dir_in(base.path());
        assert_eq!(server, base.path().join("claudette-server"));
        assert!(is_old_data_dir(&data));
    }

    #[test]
    fn the_new_folders_win_once_they_are_in_use() {
        let base = tempfile::tempdir().unwrap();
        for file in [
            "claudette/claudette.db",
            "owlroom/owlroom.db",
            ".claudette/apps.json",
            ".owlroom/apps.json",
            "claudette-server/server.toml",
            "owlroom-server/server.toml",
        ] {
            touch(base.path().join(file));
        }
        assert_eq!(data_dir_in(base.path()), base.path().join("owlroom"));
        assert_eq!(home_in(base.path()), base.path().join(".owlroom"));
        let server = server_config_dir_in(base.path());
        assert_eq!(server, base.path().join("owlroom-server"));
    }

    #[test]
    fn a_folder_without_a_database_is_not_taken_for_data() {
        let base = tempfile::tempdir().unwrap();
        std::fs::create_dir(base.path().join("claudette")).unwrap();
        assert_eq!(data_dir_in(base.path()), base.path().join("owlroom"));
    }

    #[test]
    fn pairing_links_work_under_both_names() {
        assert_eq!(strip_link_scheme("owlroom://h:1/t"), Some("h:1/t"));
        assert_eq!(strip_link_scheme("claudette://h:1/t"), Some("h:1/t"));
        assert_eq!(strip_link_scheme("https://h:1/t"), None);
    }
}
