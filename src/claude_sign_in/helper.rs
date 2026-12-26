//! How a session's `claude` gets the key: it starts this program, as its
//! `apiKeyHelper` setting says, and reads the key from there.
//!
//! The command line says which address the session talks to. The key is only
//! given while it is saved for that address, so a key that is changed later
//! never goes to the place of an older one.

use std::io::Write;
use std::path::{Path, PathBuf};

use super::{Store, address};

/// First argument of such a process. A mark and the path of the file with
/// the key follow.
pub const FLAG: &str = "--claude-api-key";

/// Claude Code shows this when it can't get the key.
const GONE: &str = "This session's API key was removed or changed. Restart the session in Owlroom.";

/// Settings that nobody can see from here, such as the ones an organization
/// sends, win over the address we gave the session.
const ELSEWHERE: &str = "Other settings on this computer send Claude to another address than the \
     one your API key is saved for, so it does not get the key. Choose Claude Code sign-in in \
     Owlroom, in Settings › Claude.";

const NO_PROGRAM: &str =
    "Owlroom was updated while it was open. Restart it, then open this session again.";

/// Answer and return the exit code, or return `None` when this process was
/// not started for a key. Call it first thing in `main`.
pub fn run_if_requested() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    args.next().filter(|arg| arg == FLAG)?;
    let mark = args.next().unwrap_or_default();
    let file = args.next().unwrap_or_default();
    // Claude Code hands over its variables as its settings left them.
    let goes_to = std::env::var_os(super::session::BASE_URL);
    let goes_to = goes_to.as_ref().map(|url| url.to_string_lossy());
    let store = Store::at(file.into());
    Some(
        match key(&mark.to_string_lossy(), &store, goes_to.as_deref()) {
            Ok(key) => i32::from(writeln!(std::io::stdout(), "{key}").is_err()),
            Err(why) => {
                let _ = writeln!(std::io::stderr(), "{why}");
                1
            }
        },
    )
}

/// Whether a session with these arguments gets the saved key. A prompt can
/// name the flag too.
#[cfg(feature = "native-pty")]
pub(crate) fn is_in(args: &[std::ffi::OsString]) -> bool {
    let mut pairs = args.windows(2).filter(|pair| pair[0] == "--settings");
    pairs.any(|pair| pair[1].to_string_lossy().contains(FLAG))
}

/// Switching the key off changes nothing here: a session keeps the way it
/// started with. `goes_to` is the base URL that this session really has.
fn key(mark: &str, store: &Store, goes_to: Option<&str>) -> Result<String, String> {
    let kept = store.load()?;
    let kept = kept.filter(|kept| address::mark(kept.address()) == mark);
    let kept = kept.ok_or(GONE)?;
    match goes_to {
        Some(url) if !address::is_at(url, kept.address()) => Err(ELSEWHERE.into()),
        _ => Ok(kept.key),
    }
}

/// The command for a session, as its shell reads it.
pub(super) fn command(mark: &str, file: &Path) -> Result<String, String> {
    let program = program().ok_or(NO_PROGRAM)?;
    line(&program, mark, file, cfg!(windows)).ok_or_else(|| {
        let (program, file) = (program.display(), file.display());
        format!(
            "Claude can't get the saved API key, because a folder name is not valid text. \
             Rename it in one of these: {program}, {file}"
        )
    })
}

fn line(program: &Path, mark: &str, file: &Path, windows: bool) -> Option<String> {
    let quoted = |path: &Path| {
        let path = path.to_str()?;
        Some(if windows {
            // `cmd` has no escape for a quote, and no path can have one.
            let path = crate::path::strip_verbatim_prefix(path);
            format!("\"{}\"", path.replace('\\', "/"))
        } else {
            format!("'{}'", path.replace('\'', r"'\''"))
        })
    };
    Some(format!(
        "{} {FLAG} {mark} {}",
        quoted(program)?,
        quoted(file)?
    ))
}

/// This program. On Windows the app has no console to answer on, so the
/// command line tool that comes with it goes first.
fn program() -> Option<PathBuf> {
    let own = crate::claude_sessions::hook::own_program()?;
    let tool = cfg!(windows).then(|| tool_in(own.parent()?)).flatten();
    Some(tool.unwrap_or(own))
}

/// In the Windows zip the app itself is `Owlroom.exe`, the same name to
/// Windows, and the tool is in `cli`. So `cli` goes first.
fn tool_in(dir: &Path) -> Option<PathBuf> {
    let names = ["cli/owlroom.exe", "owlroom.exe"];
    let mut found = names.iter().map(|name| dir.join(name));
    found.find(|tool| tool.is_file())
}

#[cfg(test)]
mod tests {
    use super::super::{Check, Kept};
    use super::*;

    #[test]
    fn a_session_gets_the_key_only_for_its_own_address() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("k.json"));
        let gateway = "https://gw.example.com";
        let mark = address::mark(gateway);
        assert_eq!(key(&mark, &store, None), Err(GONE.to_string()));

        let mut kept = Kept {
            in_use: true,
            key: "sk-ant-first-0001".into(),
            base_url: Some(gateway.into()),
            check: Check::Accepted,
        };
        store.write(&kept).unwrap();
        assert_eq!(key(&mark, &store, None).unwrap(), "sk-ant-first-0001");
        assert_eq!(
            key(&address::mark(address::ANTHROPIC), &store, None),
            Err(GONE.to_string())
        );
        assert_eq!(key("", &store, None), Err(GONE.to_string()));

        // A new key for the same address, also while it is switched off.
        kept.key = "sk-ant-second-002".into();
        kept.in_use = false;
        store.write(&kept).unwrap();
        assert_eq!(key(&mark, &store, None).unwrap(), "sk-ant-second-002");

        // Another address: not for this session.
        kept.base_url = None;
        store.write(&kept).unwrap();
        assert_eq!(key(&mark, &store, None), Err(GONE.to_string()));
        store.remove().unwrap();
        assert_eq!(
            key(&address::mark(address::ANTHROPIC), &store, None),
            Err(GONE.to_string())
        );
    }

    /// Settings of an organization win over ours, wherever they come from.
    #[test]
    fn a_session_that_goes_to_another_address_gets_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("k.json"));
        let mut kept = Kept {
            in_use: true,
            key: "sk-ant-first-0001".into(),
            base_url: Some("https://gw.example.com".into()),
            check: Check::Accepted,
        };
        let key = |kept: &Kept, goes_to| {
            store.write(kept).unwrap();
            key(&address::mark(kept.address()), &store, goes_to)
        };
        let elsewhere = Err(ELSEWHERE.to_string());
        assert!(key(&kept, Some("https://gw.example.com")).is_ok());
        for url in ["https://gw.example.org", "http://gw.example.com", ""] {
            assert_eq!(key(&kept, Some(url)), elsewhere, "{url}");
        }
        kept.base_url = None;
        assert!(key(&kept, Some("https://api.anthropic.com")).is_ok());
        assert!(key(&kept, Some("")).is_ok());
        assert_eq!(key(&kept, Some("https://gw.example.com")), elsewhere);
    }

    #[cfg(feature = "native-pty")]
    #[test]
    fn a_prompt_that_names_the_flag_is_no_key() {
        let args = |list: &[&str]| list.iter().map(|arg| arg.into()).collect::<Vec<_>>();
        let settings = format!(r#"{{"apiKeyHelper":"owlroom {FLAG} 0a1b k.json"}}"#);
        assert!(is_in(&args(&["--settings", &settings, "hello"])));
        let prompt = format!("What does {FLAG} do?");
        assert!(!is_in(&args(&["--settings", "{}", &prompt])));
        assert!(!is_in(&args(&[&prompt])));
    }

    #[test]
    fn the_command_survives_a_shell() {
        let line = |program: &str, file: &str, windows| {
            line(Path::new(program), "0a1b", Path::new(file), windows).unwrap()
        };
        assert_eq!(
            line(
                "/opt/My Apps/it's/owlroom",
                "/home/a/.owlroom/k.json",
                false
            ),
            r"'/opt/My Apps/it'\''s/owlroom' --claude-api-key 0a1b '/home/a/.owlroom/k.json'"
        );
        assert_eq!(
            line(
                r"\\?\C:\Program Files\Owlroom\cli\owlroom.exe",
                r"C:\Users\Lê An\.owlroom\k.json",
                true
            ),
            "\"C:/Program Files/Owlroom/cli/owlroom.exe\" --claude-api-key 0a1b \
             \"C:/Users/Lê An/.owlroom/k.json\""
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_real_shell_reads_it_the_same_way() {
        let dir = tempfile::tempdir().unwrap();
        let odd = dir.path().join("it's $HOME `x`");
        let text = line(Path::new("/bin/echo"), "0a1b", &odd, false).unwrap();
        let output = crate::process::std_command("/bin/sh")
            .args(["-c", &text])
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8(output.stdout).unwrap().trim_end(),
            format!("{FLAG} 0a1b {}", odd.display())
        );
    }

    #[test]
    fn the_command_line_tool_goes_first_on_windows() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(tool_in(dir.path()), None);
        let app = dir.path().join("owlroom.exe");
        std::fs::write(&app, "").unwrap();
        assert_eq!(tool_in(dir.path()), Some(app));
        std::fs::create_dir(dir.path().join("cli")).unwrap();
        let tool = dir.path().join("cli/owlroom.exe");
        std::fs::write(&tool, "").unwrap();
        assert_eq!(tool_in(dir.path()), Some(tool));
    }
}
