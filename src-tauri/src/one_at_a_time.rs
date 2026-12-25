//! Work that follows a state: when it is asked for while it runs, it runs
//! once more afterwards, however often it was asked for.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

#[derive(Default)]
struct State {
    is_running: bool,
    again: bool,
}

pub(crate) struct OneAtATime(Mutex<State>);

/// Sets everything back, also when the work panicked.
struct Running<'a>(&'a OneAtATime);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        *self.0.state() = State::default();
    }
}

impl OneAtATime {
    pub(crate) const fn new() -> Self {
        Self(Mutex::new(State {
            is_running: false,
            again: false,
        }))
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the caller has to see to it that [`Self::run`] runs.
    pub(crate) fn ask(&self) -> bool {
        let mut state = self.state();
        state.again = state.is_running;
        !std::mem::replace(&mut state.is_running, true)
    }

    /// Do `work` until nobody asked for it since it began, with a pause
    /// before each more time.
    pub(crate) fn run(&self, pause: Duration, work: impl Fn()) {
        let running = Running(self);
        loop {
            work();
            let mut state = self.state();
            if !std::mem::take(&mut state.again) {
                // Under the same lock, so none that asks now is missed.
                *state = State::default();
                drop(state);
                std::mem::forget(running);
                return;
            }
            drop(state);
            std::thread::sleep(pause);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn many_requests_meanwhile_are_one_more_time() {
        let one = OneAtATime::new();
        let times = Cell::new(0);
        assert!(one.ask());
        one.run(Duration::ZERO, || {
            times.set(times.get() + 1);
            if times.get() == 1 {
                assert!(!one.ask());
                assert!(!one.ask());
                assert!(!one.ask());
            }
        });
        assert_eq!(times.get(), 2);
        assert!(one.ask(), "the next one runs again");
    }

    #[test]
    fn work_that_panics_does_not_stop_the_next() {
        let one = OneAtATime::new();
        assert!(one.ask());
        let work = std::panic::AssertUnwindSafe(|| one.run(Duration::ZERO, || panic!("no menu")));
        assert!(std::panic::catch_unwind(work).is_err());
        assert!(one.ask());
    }
}
