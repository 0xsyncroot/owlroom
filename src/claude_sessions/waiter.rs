//! Notices when a session's process ends, with one thread for all of them.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use portable_pty::Child;

/// How often to look when nothing says that a process ended. Mostly its
/// output ends with it, and that says so at once.
const LOOK: Duration = Duration::from_millis(250);
/// How long output may still arrive after the process ended.
const LAST_OUTPUT_WAIT: Duration = Duration::from_millis(500);

type OnEnd = Box<dyn FnOnce(Option<i32>) + Send>;

struct Waiting {
    child: Box<dyn Child + Send + Sync>,
    output_over: Arc<AtomicBool>,
    /// Its exit code, and since when it is gone.
    gone: Option<(Option<i32>, Instant)>,
    on_end: OnEnd,
}

#[derive(Default)]
struct State {
    all: Vec<Waiting>,
    looking: bool,
}

#[derive(Default)]
struct Waiter {
    state: Mutex<State>,
    look: Condvar,
}

static WAITER: LazyLock<Waiter> = LazyLock::new(Waiter::default);

/// Says that a process will print nothing more.
pub(super) struct OutputEnd(Arc<AtomicBool>);

impl Drop for OutputEnd {
    fn drop(&mut self) {
        // Under the lock, or the thread could miss it.
        let _state = WAITER.lock();
        self.0.store(true, Ordering::SeqCst);
        WAITER.look.notify_all();
    }
}

/// A process to wait for.
pub(super) struct Ending {
    output_over: Arc<AtomicBool>,
}

/// Drop the first one when the output is over.
pub(super) fn ending() -> (OutputEnd, Ending) {
    let output_over = Arc::new(AtomicBool::new(false));
    (OutputEnd(output_over.clone()), Ending { output_over })
}

impl Ending {
    /// Calls `on_end` with the exit code once `child` has ended and its
    /// output is read. `on_end` gets a thread of its own.
    pub(super) fn wait(
        self,
        child: Box<dyn Child + Send + Sync>,
        on_end: impl FnOnce(Option<i32>) + Send + 'static,
    ) -> std::io::Result<()> {
        let mut state = WAITER.lock();
        if !state.looking {
            std::thread::Builder::new()
                .name("claude-wait".into())
                .spawn(|| WAITER.run())?;
            state.looking = true;
        }
        state.all.push(Waiting {
            child,
            output_over: self.output_over,
            gone: None,
            on_end: Box::new(on_end),
        });
        WAITER.look.notify_all();
        Ok(())
    }
}

impl Waiting {
    /// Whether nothing more is to come.
    fn is_over(&mut self) -> bool {
        if self.gone.is_none() {
            let code = match self.child.try_wait() {
                Ok(None) => return false,
                Ok(Some(status)) => Some(status.exit_code() as i32),
                Err(_) => None,
            };
            self.gone = Some((code, Instant::now()));
        }
        let waited = self
            .gone
            .is_some_and(|(_, at)| at.elapsed() >= LAST_OUTPUT_WAIT);
        waited || self.output_over.load(Ordering::SeqCst)
    }
}

impl Waiter {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Until there is nothing left to wait for.
    fn run(&self) {
        let mut state = self.lock();
        loop {
            let over: Vec<Waiting> = state.all.extract_if(.., Waiting::is_over).collect();
            if !over.is_empty() {
                drop(state);
                for waiting in over {
                    waiting.end();
                }
                state = self.lock();
                continue;
            }
            if state.all.is_empty() {
                state.looking = false;
                return;
            }
            // Its output is over, or it is gone: the other follows soon.
            let soon = state
                .all
                .iter()
                .any(|w| w.gone.is_some() || w.output_over.load(Ordering::SeqCst));
            let pause = if soon { LOOK / 10 } else { LOOK };
            state = self
                .look
                .wait_timeout(state, pause)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

impl Waiting {
    /// Telling everybody may take a moment, and the others go on ending.
    fn end(self) {
        let code = self.gone.and_then(|(code, _)| code);
        let on_end = Arc::new(Mutex::new(Some(self.on_end)));
        let call = move |on_end: &Mutex<Option<OnEnd>>| {
            let on_end = on_end.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(on_end) = on_end {
                on_end(code);
            }
        };
        let theirs = on_end.clone();
        let started = std::thread::Builder::new()
            .name("claude-end".into())
            .spawn(move || call(&theirs));
        if started.is_err() {
            call(&on_end);
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
    use std::sync::mpsc;

    /// Closing its terminal would end it.
    fn child(script: &str) -> (Box<dyn MasterPty + Send>, Box<dyn Child + Send + Sync>) {
        let pair = native_pty_system().openpty(PtySize::default()).unwrap();
        let mut command = CommandBuilder::new("/bin/sh");
        command.args(["-c", script]);
        (pair.master, pair.slave.spawn_command(command).unwrap())
    }

    #[test]
    fn every_end_is_told_once_with_its_code() {
        let (tell, told) = mpsc::channel();
        let (mut open, mut terminals) = (Vec::new(), Vec::new());
        for code in 0..40 {
            let (output, end) = ending();
            let tell = tell.clone();
            let (terminal, child) = child(&format!("exit {code}"));
            terminals.push(terminal);
            end.wait(child, move |got| {
                tell.send((code, got)).unwrap();
            })
            .unwrap();
            // Every other one leaves something behind that keeps its output.
            if code % 2 == 0 {
                drop(output);
            } else {
                open.push(output);
            }
        }
        drop(tell);
        let mut all: Vec<_> = told.iter().collect();
        all.sort_unstable();
        let expected: Vec<_> = (0..40).map(|code| (code, Some(code))).collect();
        assert_eq!(all, expected);
    }
}
