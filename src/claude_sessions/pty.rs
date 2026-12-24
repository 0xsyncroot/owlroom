//! One process in a pseudo-terminal: start it, write to it, end it.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use tokio::sync::oneshot;

use super::NativeCommand;

/// How long a write may wait for the program to read.
const WRITE_TIMEOUT: Duration = Duration::from_secs(20);

/// How long Claude may take to end after its terminal was closed.
const CLOSE_WAIT: Duration = Duration::from_millis(1500);

struct WriteJob {
    id: u64,
    data: Vec<u8>,
    done: oneshot::Sender<std::io::Result<()>>,
}

struct Terminal {
    master: Box<dyn MasterPty + Send>,
    size: (u16, u16),
}

/// The host's end of a session's terminal.
pub(super) struct Pty {
    pub pid: Option<u32>,
    /// `None` once the process has ended.
    terminal: Mutex<Option<Terminal>>,
    input: Arc<Input>,
    pub written: LastWrite,
}

/// A process that just started. Nothing reads it yet.
pub(super) struct Spawned {
    pub pty: Pty,
    pub output: Box<dyn Read + Send>,
    pub child: Box<dyn Child + Send + Sync>,
}

fn pty_size((cols, rows): (u16, u16)) -> PtySize {
    PtySize {
        rows,
        cols,
        pixel_width: 0,
        pixel_height: 0,
    }
}

pub(super) fn spawn(
    command: &NativeCommand,
    extra_env: &[(&str, OsString)],
    size: (u16, u16),
) -> Result<Spawned, String> {
    let pair = native_pty_system()
        .openpty(pty_size(size))
        .map_err(|e| format!("Failed to open a terminal: {e}"))?;
    let mut builder = CommandBuilder::new(&command.program);
    builder.args(&command.args);
    let cwd = command.cwd.to_string_lossy();
    builder.cwd(crate::path::strip_verbatim_prefix(&cwd));
    for key in &command.env_remove {
        builder.env_remove(key);
    }
    for (key, value) in &command.env {
        builder.env(key, value);
    }
    for (key, value) in extra_env {
        builder.env(key, value);
    }
    let output = pair
        .master
        .try_clone_reader()
        .map_err(|e| format!("Failed to read the terminal: {e}"))?;
    let input = pair
        .master
        .take_writer()
        .map_err(|e| format!("Failed to write to the terminal: {e}"))?;
    let child = pair.slave.spawn_command(builder).map_err(|e| {
        let program = Path::new(&command.program);
        if program.is_absolute() && !program.is_file() {
            // Uninstalled since it was found.
            return crate::missing_cli::format_err("claude");
        }
        format!("Failed to start Claude: {e}")
    })?;
    crate::process::ends_with_us::terminal(child.process_id());
    // Only the child may hold this end, or its exit would never show.
    drop(pair.slave);
    let pty = Pty {
        pid: child.process_id(),
        terminal: Mutex::new(Some(Terminal {
            master: pair.master,
            size,
        })),
        written: LastWrite(Arc::new(Mutex::new(Instant::now()))),
        input: Arc::new(Input {
            writer: Mutex::new(input),
            jobs: Mutex::default(),
        }),
    };
    Ok(Spawned { pty, output, child })
}

/// When something was last written into the terminal. At first, when it began.
#[derive(Clone)]
pub(super) struct LastWrite(Arc<Mutex<Instant>>);

impl LastWrite {
    fn now(&self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
    }

    pub fn elapsed(&self) -> Duration {
        let at = *self.0.lock().unwrap_or_else(PoisonError::into_inner);
        at.elapsed()
    }
}

/// Writes block while the program does not read, so they get a thread, but
/// only while there is something to write.
struct Input {
    writer: Mutex<Box<dyn Write + Send>>,
    jobs: Mutex<Jobs>,
}

#[derive(Default)]
struct Jobs {
    waiting: VecDeque<WriteJob>,
    /// A thread takes them.
    taken: bool,
    last_id: u64,
}

impl Input {
    fn jobs(&self) -> MutexGuard<'_, Jobs> {
        self.jobs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Its id.
    fn add(self: &Arc<Self>, mut job: WriteJob) -> std::io::Result<u64> {
        let mut jobs = self.jobs();
        if !jobs.taken {
            let input = self.clone();
            // It waits for the lock, then finds the job.
            std::thread::Builder::new()
                .name("claude-input".into())
                .spawn(move || input.write_all())?;
            jobs.taken = true;
        }
        jobs.last_id += 1;
        job.id = jobs.last_id;
        jobs.waiting.push_back(job);
        Ok(jobs.last_id)
    }

    fn write_all(&self) {
        let mut writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            let job = {
                let mut jobs = self.jobs();
                let job = jobs.waiting.pop_front();
                jobs.taken = job.is_some();
                job
            };
            let Some(job) = job else { return };
            let written = writer.write_all(&job.data).and_then(|()| writer.flush());
            let _ = job.done.send(written);
        }
    }
}

impl Pty {
    /// Returns once the terminal has taken all of `data`.
    pub async fn write(&self, data: &[u8]) -> Result<(), String> {
        self.written.now();
        let (done, written) = oneshot::channel();
        let job = WriteJob {
            id: 0,
            data: data.to_vec(),
            done,
        };
        let failed = |e| format!("Failed to write to Claude: {e}");
        let id = self.input.add(job).map_err(failed)?;
        match tokio::time::timeout(WRITE_TIMEOUT, written).await {
            Ok(Ok(result)) => result.map_err(failed),
            Ok(Err(_)) => Err("The session has ended".to_string()),
            Err(_) => {
                // Not begun yet: whoever hears that it failed sends it again.
                self.input.jobs().waiting.retain(|job| job.id != id);
                Err("Claude is not reading its input".to_string())
            }
        }
    }

    /// Set the size that `current` returns. It is asked under the lock, so
    /// two resizes at once end on the newer size.
    pub fn resize(&self, current: impl FnOnce() -> Option<(u16, u16)>) {
        let mut terminal = self.lock();
        let (Some(terminal), Some(size)) = (terminal.as_mut(), current()) else {
            return;
        };
        if terminal.size == size {
            return;
        }
        match terminal.master.resize(pty_size(size)) {
            Ok(()) => terminal.size = size,
            Err(e) => tracing::warn!(target: "claudette::pty", "resize failed: {e}"),
        }
    }

    /// Close the terminal after the process ended. Windows keeps the output
    /// open until then.
    pub fn close(&self) {
        // Out of the lock first: on Windows closing can wait for the process,
        // and a resize would wait with it.
        let terminal = self.lock().take();
        drop(terminal);
    }

    fn lock(&self) -> MutexGuard<'_, Option<Terminal>> {
        self.terminal.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// End the process and what it started: politely, then by force. `close`
/// closes its terminal, `gone` resolves when it has ended.
pub(super) async fn kill(
    pid: u32,
    close: impl FnOnce() + Send + 'static,
    gone: impl Future<Output = ()>,
) {
    let children = tokio::task::spawn_blocking(move || crate::process_tree::descendants(pid))
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
    let stopped = if cfg!(windows) {
        // `taskkill` only asks programs with a window. Closing the terminal
        // tells Claude what closing a console window would. It can take until
        // Claude is gone, so nobody waits for it.
        tokio::task::spawn_blocking(close);
        match tokio::time::timeout(CLOSE_WAIT, gone).await {
            Ok(()) => Ok(()),
            Err(_) => crate::agent::stop_agent(pid).await,
        }
    } else {
        crate::agent::stop_agent_graceful(pid).await
    };
    if let Err(e) = stopped {
        tracing::warn!(target: "claudette::pty", pid, "stopping Claude failed: {e}");
    }
    for child in children {
        // Same start time: still the same process.
        if child.started_at_ms.is_some()
            && crate::process_tree::start_time_ms(child.pid) == child.started_at_ms
        {
            let _ = crate::agent::stop_agent(child.pid).await;
        }
    }
}
