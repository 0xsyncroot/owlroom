//! Where the transcript of a session is.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use std::time::SystemTime;

use super::super::{ClaudeHost, NOT_FOUND, NativeCommand};
use crate::agent::naming::claude_transcript_path_in;
use crate::agent_backend::AgentBackendRuntime;
use crate::claude_accounts::{CLAUDE_CONFIG_DIR_ENV, apply_workspace_account};
use crate::db::Database;

/// The value `key` has for a process started with `command`.
pub(super) fn env_of(command: &NativeCommand, key: &str) -> Option<OsString> {
    let is_it = |name: &OsStr| match cfg!(windows) {
        true => name.eq_ignore_ascii_case(key),
        false => name == key,
    };
    let set = command.env.iter().rev().find(|(name, _)| is_it(name));
    match set {
        Some((_, value)) => Some(value.clone()),
        None if command.env_remove.iter().any(|name| is_it(name)) => None,
        None => std::env::var_os(key),
    }
}

/// Claude's config folder for a process started with `command`.
pub(super) fn config_dir_of(command: &NativeCommand) -> Option<PathBuf> {
    let set = env_of(command, CLAUDE_CONFIG_DIR_ENV).filter(|dir| !dir.is_empty());
    let home = || {
        let key = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        let home = env_of(command, key).map(PathBuf::from);
        home.or_else(dirs::home_dir)
            .map(|home| home.join(".claude"))
    };
    set.map(PathBuf::from).or_else(home)
}

/// A transcript, and the folder where Claude keeps all of them. Which file it
/// is comes from a hook, and programs that Claude runs could name any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct Transcript {
    path: PathBuf,
    projects: PathBuf,
}

impl Transcript {
    /// `path` as Claude's hook named it, if it may be a transcript. Doesn't
    /// look at the disk: a folder of another machine may keep us for ever.
    pub(super) fn named(path: &str, config_dir: &Path) -> Option<Self> {
        if is_on_a_share(path) && !is_on_a_share(&config_dir.to_string_lossy()) {
            return None;
        }
        let path = PathBuf::from(path);
        let has_name = path.extension().is_some_and(|end| end == "jsonl");
        let is_plain = path.is_absolute()
            && !path
                .components()
                .any(|part| matches!(part, Component::ParentDir | Component::CurDir));
        (has_name && is_plain).then(|| Self {
            path,
            projects: config_dir.join("projects"),
        })
    }

    /// One that was checked before it was stored: `<config>/projects/<folder>/<id>.jsonl`.
    fn stored(path: &str) -> Option<Self> {
        let config_dir = Path::new(path).ancestors().nth(3)?.to_path_buf();
        Self::named(path, &config_dir)
    }

    pub(in super::super) fn path(&self) -> &Path {
        &self.path
    }

    /// Where it really is. Fails unless that is in the folder, without a link
    /// that leads out of it. It need not exist. May block.
    pub(in super::super) fn resolve(&self) -> io::Result<PathBuf> {
        let outside = || io::Error::from(io::ErrorKind::PermissionDenied);
        let real = |path: &Path| {
            let real = path.canonicalize()?;
            let real = crate::path::strip_verbatim_prefix(&real.to_string_lossy()).to_string();
            io::Result::Ok(PathBuf::from(real))
        };
        let (mut at, path) = (self.projects.clone(), self.path.clone());
        if !is_inside(&path, &at) {
            // The folder may be reached through a link. Only this one is
            // looked up: a hook could name a place that never answers.
            at = real(&at)?;
            if !is_inside(&path, &at) {
                return Err(outside());
            }
        }
        for part in path.components().skip(at.components().count()) {
            at.push(part);
            match at.symlink_metadata() {
                Ok(found) if found.is_symlink() => return Err(outside()),
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => break,
                Err(e) => return Err(e),
            }
        }
        Ok(path)
    }

    /// The one of a session that doesn't run, see [`saved`].
    pub(in super::super) fn saved(host: &dyn ClaudeHost, id: &str) -> Result<Option<Self>, String> {
        saved(host, id, None)
    }

    /// Another conversation of the same folder.
    pub(in super::super) fn next_to(&self, claude_id: &str) -> Self {
        self.beside(&self.path.with_file_name(format!("{claude_id}.jsonl")))
    }

    /// Claude Code has one for each folder that it works in.
    pub(super) fn folder(&self) -> &Path {
        self.path.parent().unwrap_or(&self.path)
    }

    /// Something else that this Claude wrote.
    pub(super) fn beside(&self, path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            projects: self.projects.clone(),
        }
    }

    /// May block.
    pub(super) fn is_there(&self) -> bool {
        self.written().is_some()
    }

    /// When it was last written to. May block.
    pub(super) fn written(&self) -> Option<SystemTime> {
        let path = self.resolve().ok()?;
        path.symlink_metadata().ok()?.modified().ok()
    }

    /// `None` while Claude has not written it yet. Claude can go on writing,
    /// renaming and deleting: Rust opens files for that on Windows, too.
    pub(super) fn open(&self) -> io::Result<Option<File>> {
        let path = match self.resolve() {
            Ok(path) => path,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let mut options = File::options();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            // A pipe would wait for somebody to write.
            options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
        }
        let file = match options.open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        if !file.metadata()?.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(Some(file))
    }

    #[cfg(test)]
    pub(in super::super) fn at(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            projects: path.parent().unwrap().to_path_buf(),
        }
    }
}

/// The transcript that stands for a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Shown {
    pub path: Transcript,
    /// Only what is before it: a fork has no more of its original.
    pub until: Option<u64>,
}

impl Shown {
    /// Where to stop in a file that is complete up to `end`.
    pub(super) fn end(&self, end: u64) -> u64 {
        self.until.map_or(end, |until| end.min(until))
    }
}

impl From<Transcript> for Shown {
    fn from(path: Transcript) -> Self {
        Self { path, until: None }
    }
}

/// `\\server\share`, a device, or anything else than a drive. Opening one
/// can take for ever, and tells the server who we are.
pub(super) fn is_on_a_share(path: &str) -> bool {
    let path = path.replace('/', "\\");
    let Some(rest) = path.strip_prefix("\\\\") else {
        return false;
    };
    let drive = rest.strip_prefix("?\\").map(str::as_bytes);
    !matches!(drive, Some([letter, b':', ..]) if letter.is_ascii_alphabetic())
}

pub(super) fn is_inside(path: &Path, folder: &Path) -> bool {
    if !cfg!(windows) {
        return path.starts_with(folder);
    }
    let plain = |path: &Path| {
        let path = path.to_string_lossy().to_lowercase();
        PathBuf::from(crate::path::strip_verbatim_prefix(&path))
    };
    plain(path).starts_with(plain(folder))
}

/// The folder that a Claude was started in.
pub(super) struct Folder {
    as_named: PathBuf,
    /// Behind any links, as Claude Code writes it. Looked up when needed.
    real: OnceLock<PathBuf>,
}

impl Folder {
    pub(super) fn new(folder: &Path) -> Self {
        Self {
            as_named: folder.to_path_buf(),
            real: OnceLock::new(),
        }
    }

    /// Whether `other` is this folder or one in it. May block.
    pub(super) fn holds(&self, other: &str) -> bool {
        let real = || {
            let real = || std::fs::canonicalize(&self.as_named);
            self.real
                .get_or_init(|| real().unwrap_or_else(|_| self.as_named.clone()))
        };
        is_in(&self.as_named, other) || is_in(real(), other)
    }
}

fn is_in(folder: &Path, other: &str) -> bool {
    let written = |path: &Path| {
        let path = crate::path::plain(path);
        // Names have no case there, and drives are written either way.
        PathBuf::from(if cfg!(windows) {
            path.to_lowercase()
        } else {
            path
        })
    };
    written(Path::new(other)).starts_with(written(folder))
}

/// The transcript of the conversation that was saved for a session, from
/// the folder and account it belongs to. `Ok(None)` when it has none. Fails
/// when there is no such session. May block.
pub(super) fn saved(
    host: &dyn ClaudeHost,
    id: &str,
    config_dir: Option<PathBuf>,
) -> Result<Option<Transcript>, String> {
    let db = host.open_db()?;
    let session = db.get_chat_session(id).map_err(|e| e.to_string())?;
    let session = session.ok_or(NOT_FOUND)?;
    let Some(claude_id) = session.session_id.filter(|id| is_plain_name(id)) else {
        return Ok(None);
    };
    let known = db.claude_transcript_of(id, &claude_id);
    let known = known.map_err(|e| e.to_string())?;
    let known = known.as_deref().and_then(Transcript::stored);
    if let Some(known) = known.filter(|known| matches!(known.open(), Ok(Some(_)))) {
        return Ok(Some(known));
    }
    let mut workspaces = db.list_workspaces().map_err(|e| e.to_string())?.into_iter();
    let workspace = workspaces.find(|w| w.id == session.workspace_id);
    let Some(worktree) = workspace.and_then(|w| w.worktree_path) else {
        return Ok(None);
    };
    let config_dir = config_dir.or_else(|| config_dir_in(&db, &session.workspace_id));
    let Some(config_dir) = config_dir else {
        return Ok(None);
    };
    let at = |folder: &str| Transcript {
        path: claude_transcript_path_in(&config_dir, folder, &claude_id),
        projects: config_dir.join("projects"),
    };
    let named = at(&worktree);
    if named.path.is_file() {
        return Ok(Some(named));
    }
    // Claude names the folder after its own cwd, which has no links.
    let real = Path::new(&worktree).canonicalize().ok();
    let real = real.map(|real| at(&crate::path::plain(&real)));
    Ok(Some(real.unwrap_or(named)))
}

/// Claude's config folder for the sessions of a workspace that don't run.
pub(super) fn config_dir_in(db: &Database, workspace_id: &str) -> Option<PathBuf> {
    let mut runtime = AgentBackendRuntime::default();
    // Without its account there is no way to tell the folder.
    apply_workspace_account(db, workspace_id, &mut runtime).ok()?;
    super::super::launch::claude_config_dir(&runtime, None)
}

/// It becomes a part of a path.
pub(super) fn is_plain_name(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// What `NO_PROXY` must be, so that Claude reaches our hook at `port`.
///
/// Older versions (seen with 2.1.310) send hooks through the proxy of the
/// environment, even to this machine. Only our own port is added: the user's
/// proxy stays in charge of everything else.
pub(super) fn no_proxy(command: &NativeCommand, port: u16) -> Vec<(&'static str, OsString)> {
    // Not every program reads both, and one may be set without the other.
    let keys: &[&str] = match cfg!(windows) {
        true => &["NO_PROXY"],
        false => &["NO_PROXY", "no_proxy"],
    };
    let set = |key: &&str| env_of(command, key).filter(|value| !value.is_empty());
    let any = keys.iter().find_map(set);
    let ours = format!("127.0.0.1:{port}");
    let with_ours = |key: &&'static str| {
        let mut value = set(key).or_else(|| any.clone()).unwrap_or_default();
        if value == "*" {
            return (*key, value);
        }
        if !value.is_empty() {
            value.push(",");
        }
        value.push(&ours);
        (*key, value)
    };
    keys.iter().map(with_ours).collect()
}

/// Claude's own switch, see <https://code.claude.com/docs/en/env-vars>.
const NO_PLUGIN_LIST: &str = "CLAUDE_CODE_DISABLE_OFFICIAL_MARKETPLACE_AUTOINSTALL";

/// Claude clones its list of plugins from GitHub by itself. Where GitHub can't
/// be reached, every session tries again and again, and thirty of them took
/// the whole computer. Whoever has set the switch decides.
pub(super) fn no_plugin_list(command: &NativeCommand) -> Option<(&'static str, OsString)> {
    let is_set = env_of(command, NO_PLUGIN_LIST).is_some();
    (!is_set).then(|| (NO_PLUGIN_LIST, "1".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::claude_sessions::PermissionMode;

    fn command(env: &[(&str, &str)], env_remove: &[&str]) -> NativeCommand {
        NativeCommand {
            program: "claude".into(),
            args: Vec::new(),
            cwd: PathBuf::new(),
            env: env.iter().map(|(k, v)| (k.into(), v.into())).collect(),
            env_remove: env_remove.iter().map(OsString::from).collect(),
            paste_prompt: None,
            permission_mode: PermissionMode::Cli,
            signs_in: false,
            other: None,
        }
    }

    #[test]
    fn claude_fetches_no_plugin_list_unless_it_was_asked_to() {
        let off = Some((NO_PLUGIN_LIST, OsString::from("1")));
        assert_eq!(no_plugin_list(&command(&[], &[NO_PLUGIN_LIST])), off);
        let asked = command(&[(NO_PLUGIN_LIST, "0")], &[]);
        assert_eq!(no_plugin_list(&asked), None);
    }

    #[test]
    fn the_config_folder_is_the_one_claude_uses() {
        let set = command(&[(CLAUDE_CONFIG_DIR_ENV, "/a")], &[]);
        assert_eq!(config_dir_of(&set), Some(PathBuf::from("/a")));
        let home = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        let plain = command(&[(home, "/h")], &[CLAUDE_CONFIG_DIR_ENV]);
        assert_eq!(config_dir_of(&plain), Some(Path::new("/h").join(".claude")));
    }

    #[cfg(unix)]
    #[test]
    fn only_a_transcript_of_this_claude_is_read() {
        let dir = tempfile::tempdir().unwrap();
        // Where macOS keeps these, the way there has a link in it.
        let dir = dir.path().canonicalize().unwrap();
        let config = dir.join("config");
        let folder = config.join("projects/-w");
        std::fs::create_dir_all(&folder).unwrap();
        let path = |rest: &str| format!("{}/{rest}", config.display());
        let good = path("projects/-w/a.jsonl");
        let checked = |path: &str, config: &Path| {
            let named = Transcript::named(path, config)?;
            named.resolve().is_ok().then(|| named.path().to_path_buf())
        };
        assert_eq!(checked(&good, &config), Some(PathBuf::from(&good)));
        // Reached through a link, as with a linked home.
        let link = dir.join("link");
        std::os::unix::fs::symlink(&config, &link).unwrap();
        assert!(checked(&good, &link).is_some());
        let linked = format!("{}/projects/-w/a.jsonl", link.display());
        assert!(checked(&linked, &link).is_some());
        // Claude names the folder as we do. Looking up another one could
        // take for ever.
        assert_eq!(checked(&linked, &config), None);
        for bad in [
            path("projects/-w/a.json"),
            path("history.jsonl"),
            path("projects/../secret.jsonl"),
            path("projects2/-w/a.jsonl"),
            "projects/-w/a.jsonl".to_string(),
            "/etc/a.jsonl".to_string(),
            String::new(),
        ] {
            assert_eq!(checked(&bad, &config), None, "{bad}");
        }
    }

    /// Whatever a hook names, only our own folder is looked up.
    #[cfg(unix)]
    #[test]
    fn a_folder_elsewhere_is_not_even_looked_at() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().canonicalize().unwrap();
        std::fs::create_dir(config.join("projects")).unwrap();
        let gone = Transcript::named("/nowhere/-w/a.jsonl", &config).unwrap();
        // Looking there would say that it isn't found.
        let refused = gone.resolve().unwrap_err().kind();
        assert_eq!(refused, io::ErrorKind::PermissionDenied);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_or_a_pipe_is_no_transcript() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("projects/-w");
        std::fs::create_dir_all(&folder).unwrap();
        let open = |name: &str| {
            let path = dir.path().join("projects").join(name);
            Transcript::named(path.to_str().unwrap(), dir.path())
                .unwrap()
                .open()
        };
        assert!(matches!(open("-w/a.jsonl"), Ok(None)));
        std::fs::write(folder.join("a.jsonl"), "{}\n").unwrap();
        assert!(matches!(open("-w/a.jsonl"), Ok(Some(_))));

        let secret = dir.path().join("secret");
        std::fs::create_dir(&secret).unwrap();
        std::fs::write(secret.join("b.jsonl"), "secret").unwrap();
        symlink(secret.join("b.jsonl"), folder.join("b.jsonl")).unwrap();
        symlink(&secret, dir.path().join("projects/-x")).unwrap();
        assert!(open("-w/b.jsonl").is_err());
        assert!(open("-x/b.jsonl").is_err());

        // Nobody writes to it, so opening it must not wait.
        let pipe = folder.join("c.jsonl");
        let name = std::ffi::CString::new(pipe.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        assert!(open("-w/c.jsonl").is_err());
        std::fs::create_dir(folder.join("d.jsonl")).unwrap();
        assert!(open("-w/d.jsonl").is_err());
    }

    /// Asking for a file there would log in to that machine.
    #[test]
    fn a_share_is_only_used_when_claude_itself_is_on_one() {
        let local = Path::new("/home/x/.claude");
        for share in [
            r"\\host\s\projects\-w\a.jsonl",
            "//host/s/projects/-w/a.jsonl",
            r"\\?\UNC\host\s\projects\-w\a.jsonl",
            r"\\.\pipe\a.jsonl",
        ] {
            assert!(is_on_a_share(share), "{share}");
            assert_eq!(Transcript::named(share, local), None);
        }
        for own in [
            r"C:\Users\a.jsonl",
            r"\\?\C:\Users\a.jsonl",
            "/home/a.jsonl",
        ] {
            assert!(!is_on_a_share(own), "{own}");
        }
        let config = Path::new("//host/s/.claude");
        let there = "//host/s/.claude/projects/-w/a.jsonl";
        assert!(Transcript::named(there, config).is_some());
    }

    #[test]
    fn our_hook_never_goes_through_a_proxy() {
        let value = |env: &[(&str, &str)]| {
            let gone = ["NO_PROXY", "no_proxy"];
            let all = no_proxy(&command(env, &gone), 7);
            all.into_iter()
                .map(|(_, value)| value.into_string().unwrap())
                .collect::<Vec<_>>()
        };
        fn all(expected: &str) -> Vec<&str> {
            vec![expected; if cfg!(windows) { 1 } else { 2 }]
        }
        assert_eq!(value(&[]), all("127.0.0.1:7"));
        assert_eq!(value(&[("NO_PROXY", "a.b")]), all("a.b,127.0.0.1:7"));
        assert_eq!(value(&[("NO_PROXY", "*")]), all("*"));
        if cfg!(unix) {
            // Setting the other one must not hide what the user has.
            assert_eq!(value(&[("no_proxy", "a.b")]), all("a.b,127.0.0.1:7"));
            let both = [("NO_PROXY", "a"), ("no_proxy", "b")];
            assert_eq!(value(&both), ["a,127.0.0.1:7", "b,127.0.0.1:7"]);
        }
    }
}
