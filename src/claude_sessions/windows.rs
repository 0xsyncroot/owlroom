//! What keeps the commands that Claude runs from failing on Windows.
//!
//! In 30,600 commands of real sessions there, those in PowerShell failed six
//! times as often as those in Git Bash and took three times as long. Four of
//! ten calls of Python had to ask for UTF-8, and one command in fifteen began
//! with a repair of `PATH`. Claude finds each of these out by failing, so a
//! session starts with them settled. What the person has set stays, and `env`
//! in Claude Code's own settings wins over all of this.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use serde::Serialize;
use tokio::process::Command;

use super::NativeCommand;

/// Python reads and writes UTF-8 instead of the code page of this Windows.
const PYTHON_UTF8: &str = "PYTHONUTF8";
/// Claude Code takes PowerShell first when this is on, as it is by default
/// for most accounts, also where Git Bash is installed.
const USE_POWERSHELL: &str = "CLAUDE_CODE_USE_POWERSHELL_TOOL";
const BASH_PATH: &str = "CLAUDE_CODE_GIT_BASH_PATH";

/// What a computer with Windows has.
#[derive(Debug, Clone, Default)]
pub(super) struct Windows {
    /// `bash.exe` of Git for Windows.
    bash: Option<PathBuf>,
    /// Folders of programs that an installer may not have put on the `PATH`.
    tools: Vec<PathBuf>,
}

impl Windows {
    /// This computer.
    pub(super) fn here() -> Self {
        let var = |key: &str| std::env::var_os(key).map(PathBuf::from);
        let (programs, local) = (var("ProgramFiles"), var("LOCALAPPDATA"));
        let home = dirs::home_dir();
        let of_home = |dir: &str| home.as_ref().map(|home| home.join(dir));
        let installed = [
            programs.as_ref().map(|dir| dir.join("Git")),
            local.as_ref().map(|dir| dir.join("Programs/Git")),
            var("ProgramFiles(x86)").map(|dir| dir.join("Git")),
            // Wherever its installer was told to put it.
            registered_git(),
            of_home("scoop/apps/git/current"),
        ];
        let bash = git_bash(
            installed.into_iter().flatten(),
            &crate::env::enriched_path(),
        );
        if bash.is_none() {
            tracing::info!(
                target: "owlroom::pty",
                "Git Bash was not found, so Claude runs its commands in PowerShell"
            );
        }
        let tools = [
            of_home(".cargo/bin"),
            of_home(".local/bin"),
            of_home(".bun/bin"),
            var("APPDATA").map(|dir| dir.join("npm")),
            local.map(|dir| dir.join("Microsoft/WinGet/Links")),
            programs.map(|dir| dir.join("dotnet")),
        ];
        let tools = tools.into_iter().flatten().filter(|dir| dir.is_dir());
        // With one kind of slash.
        let plain = |path: PathBuf| path.components().collect();
        Self {
            bash: bash.map(plain),
            tools: tools.map(plain).collect(),
        }
    }

    /// Set what `cmd`, a `claude`, doesn't have from the person.
    pub(super) fn prepare(&self, cmd: &mut Command, config_dir: Option<&Path>) {
        if value(cmd, PYTHON_UTF8).is_none() {
            cmd.env(PYTHON_UTF8, "1");
        }
        if let Some(bash) = &self.bash
            && value(cmd, USE_POWERSHELL).is_none()
            && !wants_powershell(config_dir)
        {
            // Without a bash that it finds, Claude Code would not start now.
            if !value(cmd, BASH_PATH).is_some_and(|own| is_bash(Path::new(&own))) {
                cmd.env(BASH_PATH, bash);
            }
            cmd.env(USE_POWERSHELL, "0");
        }
        let path = value(cmd, "PATH").unwrap_or_default();
        if let Some(path) = with_tools(&path, &self.tools) {
            cmd.env("PATH", path);
        }
    }
}

/// What the commands of a session run in, for a person to see.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommandShell {
    pub is_git_bash: bool,
    /// The `bash.exe`, where it is known.
    pub program: Option<String>,
    /// There is no Git for Windows that could be used.
    pub git_is_missing: bool,
}

/// `None` where there is no choice: everywhere but on Windows.
pub fn command_shell(claude: &NativeCommand) -> Option<CommandShell> {
    let windows = cfg!(windows).then(Windows::here)?;
    let set = |key: &str| {
        let own = claude
            .env
            .iter()
            .find(|(own, _)| own.eq_ignore_ascii_case(key));
        let own = own.map(|(_, value)| value.clone());
        own.or_else(|| std::env::var_os(key))
    };
    let config_dir = set("CLAUDE_CONFIG_DIR").map(PathBuf::from);
    let config_dir = config_dir.or_else(|| Some(dirs::home_dir()?.join(".claude")));
    Some(shell_of(set, &windows, &settings_in(config_dir.as_deref())))
}

fn shell_of(
    set: impl Fn(&str) -> Option<OsString>,
    windows: &Windows,
    settings: &serde_json::Value,
) -> CommandShell {
    // `env` in the settings wins over what the session starts with.
    let value = |key: &str| {
        let own = settings["env"][key].as_str().map(str::to_string);
        own.or_else(|| Some(set(key)?.to_string_lossy().into_owned()))
    };
    let is_git_bash = value(USE_POWERSHELL).is_some_and(|on| on == "0" || on == "false");
    CommandShell {
        is_git_bash,
        program: is_git_bash.then(|| value(BASH_PATH)).flatten(),
        git_is_missing: windows.bash.is_none(),
    }
}

/// What `cmd` will see, set on it or inherited.
fn value(cmd: &Command, key: &str) -> Option<OsString> {
    let mut set = cmd.as_std().get_envs();
    match set.find(|(own, _)| own.eq_ignore_ascii_case(key)) {
        Some((_, value)) => value.map(OsStr::to_os_string),
        None => std::env::var_os(key),
    }
}

/// Whether the person chose PowerShell for the commands they type themself.
/// It needs the tool, too.
fn wants_powershell(config_dir: Option<&Path>) -> bool {
    settings_in(config_dir)["defaultShell"] == "powershell"
}

/// Claude Code's own settings of the person, `null` without any.
fn settings_in(config_dir: Option<&Path>) -> serde_json::Value {
    let settings = config_dir.map(|dir| dir.join("settings.json"));
    let text = settings.and_then(|file| std::fs::read_to_string(file).ok());
    let settings = text.and_then(|text| serde_json::from_str(&text).ok());
    settings.unwrap_or_default()
}

/// Claude Code looks elsewhere when the file has another name.
fn is_bash(file: &Path) -> bool {
    let name = file.file_stem().unwrap_or_default();
    (name.eq_ignore_ascii_case("bash") || name.eq_ignore_ascii_case("sh")) && file.is_file()
}

#[cfg(windows)]
fn registered_git() -> Option<PathBuf> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    let of = |hive| {
        let key = RegKey::predef(hive).open_subkey(r"SOFTWARE\GitForWindows");
        key.and_then(|key| key.get_value::<String, _>("InstallPath"))
    };
    let path = of(HKEY_CURRENT_USER).or_else(|_| of(HKEY_LOCAL_MACHINE));
    path.ok().map(PathBuf::from)
}

#[cfg(not(windows))]
fn registered_git() -> Option<PathBuf> {
    None
}

/// Of Git for Windows only: the `bash.exe` of Windows itself starts WSL.
fn git_bash(installed: impl Iterator<Item = PathBuf>, path: &OsStr) -> Option<PathBuf> {
    let bash_of = |root: &Path| {
        let bash = root.join("bin").join("bash.exe");
        (root.join("cmd").join("git.exe").is_file() && bash.is_file()).then_some(bash)
    };
    let mut installed = installed;
    installed.find_map(|root| bash_of(&root)).or_else(|| {
        // Its `cmd`, `bin` or `mingw64\bin`.
        let mut dirs = std::env::split_paths(path).filter(|dir| dir.join("git.exe").is_file());
        dirs.find_map(|dir| dir.ancestors().skip(1).take(2).find_map(bash_of))
    })
}

/// `path` with those of `tools` behind it that it doesn't have, so that they
/// never hide another program. `None` when it has all of them.
fn with_tools(path: &OsStr, tools: &[PathBuf]) -> Option<OsString> {
    let plain = |dir: &Path| {
        let dir = dir.to_string_lossy().replace('\\', "/").to_lowercase();
        dir.trim_end_matches('/').to_string()
    };
    let mut dirs: Vec<PathBuf> = std::env::split_paths(path).collect();
    let known: Vec<String> = dirs.iter().map(|dir| plain(dir)).collect();
    let missing = tools.iter().filter(|dir| !known.contains(&plain(dir)));
    dirs.extend(missing.cloned());
    if dirs.len() == known.len() {
        return None;
    }
    std::env::join_paths(dirs).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(file: PathBuf) -> PathBuf {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "").unwrap();
        file
    }

    /// Git for Windows in `dir`. Returns its bash.
    fn git_in(dir: &Path) -> PathBuf {
        touch(dir.join("cmd/git.exe"));
        touch(dir.join("mingw64/bin/git.exe"));
        touch(dir.join("bin/git.exe"));
        touch(dir.join("bin/bash.exe"))
    }

    fn claude(vars: &[(&str, &str)]) -> Command {
        let mut cmd = crate::process::command("claude");
        cmd.env("PATH", "/tools").envs(vars.iter().copied());
        cmd
    }

    fn prepared(windows: &Windows, vars: &[(&str, &str)], config: Option<&Path>) -> Command {
        let mut cmd = claude(vars);
        windows.prepare(&mut cmd, config);
        cmd
    }

    fn set(cmd: &Command, key: &str) -> Option<String> {
        let mut set = cmd.as_std().get_envs();
        let (_, value) = set.find(|(own, _)| *own == key)?;
        Some(value?.to_str().unwrap().to_string())
    }

    #[test]
    fn finds_the_bash_of_git_wherever_that_is() {
        let dir = tempfile::tempdir().unwrap();
        let (usual, own) = (
            dir.path().join("Program Files/Git"),
            dir.path().join("d/Git"),
        );
        let find = |path: &[PathBuf]| {
            let path = std::env::join_paths(path).unwrap();
            git_bash([usual.clone()].into_iter(), &path)
        };
        // Windows' own, and another git without a bash.
        let system = dir.path().join("System32");
        touch(system.join("bash.exe"));
        let small = dir.path().join("small/cmd");
        touch(small.join("git.exe"));
        assert_eq!(find(&[system.clone(), small.clone()]), None);

        let bash = git_in(&own);
        for of in ["cmd", "bin", "mingw64/bin"] {
            let path = [system.clone(), small.clone(), own.join(of)];
            assert_eq!(find(&path).as_ref(), Some(&bash), "{of}");
        }
        let bash = git_in(&usual);
        assert_eq!(find(&[own.join("cmd")]), Some(bash));
    }

    #[test]
    fn commands_run_in_git_bash_when_there_is_one() {
        let dir = tempfile::tempdir().unwrap();
        let bash = git_in(&dir.path().join("Git"));
        let windows = Windows {
            bash: Some(bash.clone()),
            tools: Vec::new(),
        };
        let cmd = prepared(&windows, &[], None);
        assert_eq!(set(&cmd, USE_POWERSHELL).as_deref(), Some("0"));
        assert_eq!(set(&cmd, BASH_PATH).as_deref(), bash.to_str());
        assert_eq!(set(&cmd, PYTHON_UTF8).as_deref(), Some("1"));
        assert_eq!(set(&cmd, "PATH").as_deref(), Some("/tools"));

        // One that is gone would leave Claude Code without any shell.
        let gone = prepared(&windows, &[(BASH_PATH, "/gone/bash.exe")], None);
        assert_eq!(set(&gone, BASH_PATH).as_deref(), bash.to_str());
        let own = touch(dir.path().join("own/bash.exe"));
        let own = own.to_str().unwrap();
        let cmd = prepared(&windows, &[(BASH_PATH, own)], None);
        assert_eq!(set(&cmd, BASH_PATH).as_deref(), Some(own));
        assert_eq!(set(&cmd, USE_POWERSHELL).as_deref(), Some("0"));

        let without = prepared(&Windows::default(), &[], None);
        assert_eq!(set(&without, USE_POWERSHELL), None);
        assert_eq!(set(&without, BASH_PATH), None);
        assert_eq!(set(&without, PYTHON_UTF8).as_deref(), Some("1"));
    }

    #[test]
    fn what_the_person_chose_stays() {
        let dir = tempfile::tempdir().unwrap();
        let windows = Windows {
            bash: Some(git_in(&dir.path().join("Git"))),
            tools: Vec::new(),
        };
        let own = [(USE_POWERSHELL, "1"), (PYTHON_UTF8, "0")];
        let cmd = prepared(&windows, &own, None);
        for (key, value) in own {
            assert_eq!(set(&cmd, key).as_deref(), Some(value));
        }
        assert_eq!(set(&cmd, BASH_PATH), None);

        let settings = |text: &str| std::fs::write(dir.path().join("settings.json"), text).unwrap();
        settings(r#"{"defaultShell": "powershell"}"#);
        let cmd = prepared(&windows, &[], Some(dir.path()));
        assert_eq!(set(&cmd, USE_POWERSHELL), None);
        for other in [r#"{"defaultShell": "bash"}"#, "{}", "no json"] {
            settings(other);
            let cmd = prepared(&windows, &[], Some(dir.path()));
            assert_eq!(set(&cmd, USE_POWERSHELL).as_deref(), Some("0"), "{other}");
        }
    }

    #[test]
    fn a_person_sees_what_commands_run_in() {
        let windows = Windows::default();
        let started = |key: &str| match key {
            USE_POWERSHELL => Some(OsString::from("0")),
            BASH_PATH => Some(OsString::from("C:/Git/bin/bash.exe")),
            _ => None,
        };
        let none = serde_json::Value::Null;
        let bash = shell_of(started, &windows, &none);
        assert!(bash.is_git_bash && bash.git_is_missing);
        assert_eq!(bash.program.as_deref(), Some("C:/Git/bin/bash.exe"));
        let own = serde_json::json!({ "env": { USE_POWERSHELL: "1" } });
        for powershell in [
            shell_of(started, &windows, &own),
            shell_of(|_| None, &windows, &none),
        ] {
            assert!(!powershell.is_git_bash);
            assert_eq!(powershell.program, None);
        }
    }

    #[test]
    fn tools_come_behind_what_is_there() {
        let tools = [PathBuf::from("/Home/.cargo/bin"), PathBuf::from("/dotnet")];
        let paths = |dirs: &[&str]| std::env::join_paths(dirs).unwrap();
        let path = with_tools(&paths(&["/a", "/home/.cargo/BIN/"]), &tools);
        assert_eq!(path, Some(paths(&["/a", "/home/.cargo/BIN/", "/dotnet"])));
        assert_eq!(with_tools(&path.unwrap(), &tools), None);
    }

    /// Runs `scripts/check-windows-commands.sh` the way Claude runs a command.
    async fn check_commands(
        windows: &Windows,
        bash: &Path,
        vars: &[(&str, &str)],
    ) -> (bool, String) {
        let script =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/check-windows-commands.sh");
        let mut cmd = crate::process::command(bash);
        cmd.arg(script).envs(vars.iter().copied());
        windows.prepare(&mut cmd, None);
        let out = cmd.output().await.unwrap();
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        )
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn commands_with_vietnamese_work_on_this_windows() {
        let windows = Windows::here();
        let Some(bash) = windows.bash.clone() else {
            return eprintln!("skipped: Git for Windows is not installed");
        };
        let (works, said) = check_commands(&windows, &bash, &[]).await;
        assert!(works, "{said}");
    }

    /// The same check here, and that it notices the letters of Windows.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_check_of_commands_notices_a_wrong_code_page() {
        let (windows, bash) = (Windows::default(), Path::new("bash"));
        let (works, said) = check_commands(&windows, bash, &[]).await;
        assert!(works, "{said}");
        if said.contains("Python prints") {
            let western = [("PYTHONIOENCODING", "cp1252")];
            let (works, said) = check_commands(&windows, bash, &western).await;
            assert!(
                !works && said.contains("FAILED  Python prints Vietnamese"),
                "{said}"
            );
        }
    }
}
