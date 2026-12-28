//! What git prints about one file, as much of it as anybody looks at.
//!
//! The changes of a new file are the whole file, and that may be a database
//! dump. Reading all of it took the memory several times over: here, on the
//! way to the window, and in the window.

use std::io;
use std::ops::Deref;
use std::process::{ExitStatus, Stdio};

use tokio::io::AsyncReadExt;
use tokio::process::Command;

/// About 50,000 lines of code.
const MAX_BYTES: usize = 2 * 1024 * 1024;

/// The changes of a file in git's words.
#[derive(Debug, Clone)]
pub struct Printed {
    text: String,
    /// There is more: this is how it begins.
    pub cut: bool,
}

impl Deref for Printed {
    type Target = str;

    fn deref(&self) -> &str {
        &self.text
    }
}

pub(super) struct Answer {
    pub printed: Printed,
    pub status: ExitStatus,
    pub errors: String,
}

pub(super) async fn read(command: Command) -> io::Result<Answer> {
    read_up_to(command, MAX_BYTES).await
}

async fn read_up_to(mut command: Command, max: usize) -> io::Result<Answer> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    let (mut text, mut errors) = (Vec::new(), Vec::new());
    let printing = async {
        let Some(stdout) = stdout else { return Ok(()) };
        // One more, to know whether there is more.
        let mut some = stdout.take(max as u64 + 1);
        some.read_to_end(&mut text).await?;
        if text.len() > max {
            // It may have ended just now.
            let _ = child.start_kill();
        }
        io::Result::Ok(())
    };
    let complaining = async {
        match stderr {
            Some(mut stderr) => stderr.read_to_end(&mut errors).await.map(|_| ()),
            None => Ok(()),
        }
    };
    let (printed, complained) = tokio::join!(printing, complaining);
    printed?;
    complained?;
    let status = child.wait().await?;

    let cut = text.len() > max;
    text.truncate(max);
    let mut text = String::from_utf8_lossy(&text).into_owned();
    if cut {
        // Half a letter.
        text.truncate(text.trim_end_matches('\u{FFFD}').len());
    }
    Ok(Answer {
        printed: Printed { text, cut },
        status,
        errors: String::from_utf8_lossy(&errors).trim().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shows(folder: &std::path::Path, file: &str) -> Command {
        let mut git = crate::process::command("git");
        git.current_dir(folder)
            .args(["diff", "--no-index", "--", "/dev/null", file]);
        git
    }

    #[tokio::test]
    async fn a_large_change_is_read_as_far_as_the_limit() {
        let folder = tempfile::tempdir().unwrap();
        // Far more than a pipe holds, so git would wait for a reader.
        std::fs::write(folder.path().join("dump.sql"), "một dòng\n".repeat(200_000)).unwrap();
        for max in 1000..1004 {
            let answer = read_up_to(shows(folder.path(), "dump.sql"), max).await;
            let printed = answer.unwrap().printed;
            assert!(printed.cut);
            assert!(printed.len() <= max && printed.len() > max - 4);
            assert!(!printed.contains('\u{FFFD}'), "half a letter at {max}");
            assert!(printed.contains("+một dòng\n"));
        }
    }

    #[tokio::test]
    async fn a_small_change_is_read_whole_with_what_git_says() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("a.txt"), "one\n").unwrap();
        let answer = read(shows(folder.path(), "a.txt")).await.unwrap();
        assert!(!answer.printed.cut && answer.printed.ends_with("+one\n"));
        // Different, in the words of `--no-index`.
        assert_eq!(answer.status.code(), Some(1));

        let answer = read(shows(folder.path(), "none.txt")).await.unwrap();
        assert!(answer.printed.is_empty() && !answer.errors.is_empty());
    }
}
