//! Finds the program behind npm's `claude.cmd` on Windows.
//!
//! A batch file can't be started safely with our arguments: `cmd.exe` reads
//! them again, and quotes, `&` and `%` in the settings JSON or in a
//! repository's instructions would change the command. npm's script only
//! starts one program, so start that one directly.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use crate::env_provider::ResolvedEnv;

/// What to start, and the arguments that come before Claude's own.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Program {
    pub program: OsString,
    pub leading_args: Vec<String>,
}

/// `claude` as found, or from the `PATH` this session gets. Fails with the
/// error that offers to install it.
pub(super) fn installed(
    claude: OsString,
    dir: &Path,
    env: Option<&ResolvedEnv>,
) -> Result<OsString, String> {
    if Path::new(&claude).is_absolute() {
        return Ok(claude);
    }
    let path = env.and_then(|env| {
        let is_path =
            |key: &str| key == "PATH" || cfg!(windows) && key.eq_ignore_ascii_case("PATH");
        env.vars
            .iter()
            .find(|(key, _)| is_path(key))
            .and_then(|(_, value)| value.as_deref())
    });
    if let Some(found) = path.and_then(|path| crate::agent::find_claude_in(OsStr::new(path))) {
        return Ok(found);
    }
    // A nix devshell may bring its own.
    let in_nix = env.is_some_and(|env| {
        crate::env_provider::nix_develop_command_wrap(dir, env, &claude, &[]).is_some()
    });
    if in_nix {
        return Ok(claude);
    }
    Err(crate::missing_cli::format_err("claude"))
}

/// `claude` itself unless it is a script.
pub(super) fn resolve(claude: &OsStr) -> Result<Program, String> {
    let path = Path::new(claude);
    if !is_script(path) {
        return Ok(Program {
            program: claude.to_os_string(),
            leading_args: Vec::new(),
        });
    }
    // npm writes `claude`, `claude.cmd` and `claude.ps1` side by side.
    std::fs::read_to_string(path.with_extension("cmd"))
        .ok()
        .and_then(|text| behind_npm_shim(&text, path.parent()?))
        .ok_or_else(|| {
            format!(
                "Claude Code is installed as a script that can't be started here: {}. Install \
                 the native version from https://claude.com/claude-code.",
                path.display()
            )
        })
}

fn is_script(path: &Path) -> bool {
    cfg!(windows)
        && path.extension().is_some_and(|ext| {
            ["cmd", "bat", "ps1"]
                .iter()
                .any(|script| ext.eq_ignore_ascii_case(script))
        })
}

/// The program npm's `.cmd` file in `dir` runs: a quoted path under
/// `node_modules`, either an `.exe` or a script for node.
fn behind_npm_shim(text: &str, dir: &Path) -> Option<Program> {
    let target = text.split('"').find_map(|quoted| {
        let inside = quoted
            .strip_prefix("%dp0%\\")
            .or_else(|| quoted.strip_prefix("%~dp0\\"))?;
        inside.starts_with("node_modules\\").then_some(inside)
    })?;
    let target = target
        .split('\\')
        .fold(PathBuf::from(dir), |path, part| path.join(part));
    if target
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    {
        return Some(Program {
            program: target.into_os_string(),
            leading_args: Vec::new(),
        });
    }
    let own_node = dir.join("node.exe");
    Some(Program {
        program: if own_node.is_file() {
            own_node.into_os_string()
        } else {
            "node".into()
        },
        leading_args: vec![target.to_string_lossy().into_owned()],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_native_program_is_used_as_is() {
        let got = resolve(OsStr::new("/usr/local/bin/claude")).unwrap();
        assert_eq!(got.program, "/usr/local/bin/claude");
        assert!(got.leading_args.is_empty());
    }

    #[test]
    fn a_missing_claude_offers_to_install_it() {
        let dir = tempfile::tempdir().unwrap();
        let bare = OsString::from("claude");
        let missing = installed(bare.clone(), dir.path(), None).unwrap_err();
        assert_eq!(crate::missing_cli::parse_err(&missing), Some("claude"));

        let mut env = ResolvedEnv::default();
        let path = format!(
            ".{}{}",
            if cfg!(windows) { ';' } else { ':' },
            dir.path().display()
        );
        env.vars.insert("PATH".into(), Some(path));
        assert!(installed(bare.clone(), dir.path(), Some(&env)).is_err());
        let claude = dir.path().join(if cfg!(windows) {
            "claude.exe"
        } else {
            "claude"
        });
        std::fs::write(&claude, "").unwrap();
        assert_eq!(installed(bare, dir.path(), Some(&env)).unwrap(), claude);
    }

    #[test]
    fn the_npm_shim_leads_to_the_real_program() {
        let dir = Path::new("npm");
        let native = "@ECHO off\r\nCALL :find_dp0\r\n\"%dp0%\\node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe\"   %*\r\n";
        let expected = dir.join("node_modules/@anthropic-ai/claude-code/bin/claude.exe");
        let got = behind_npm_shim(native, dir).unwrap();
        assert_eq!(Path::new(&got.program), expected);
        assert!(got.leading_args.is_empty());

        let script = "IF EXIST \"%dp0%\\node.exe\" (\r\n  SET \"_prog=%dp0%\\node.exe\"\r\n)\r\nendLocal & \"%_prog%\"  \"%dp0%\\node_modules\\@anthropic-ai\\claude-code\\cli.js\" %*";
        let got = behind_npm_shim(script, dir).unwrap();
        assert_eq!(got.program, "node");
        let cli = dir.join("node_modules/@anthropic-ai/claude-code/cli.js");
        assert_eq!(got.leading_args, [cli.to_string_lossy()]);

        assert!(behind_npm_shim("@echo off\r\nclaude %*", dir).is_none());
    }
}
