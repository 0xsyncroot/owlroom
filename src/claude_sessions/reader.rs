//! Reads a PTY and hands its output on in batches.
//!
//! A TUI redraw or a noisy build arrives as hundreds of small reads. Sending
//! each one on its own makes the webview, the event bus and the network do
//! hundreds of times the work for the same bytes, so output is joined for up
//! to [`FLUSH_INTERVAL`] (or as long as the caller says) or [`FLUSH_BYTES`]. The first bytes after a pause go
//! out at once: typing one key shows its echo without waiting.

use std::io::{self, Read, Write};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Longest time output waits for more output to join it.
pub const FLUSH_INTERVAL: Duration = Duration::from_millis(8);
/// The same for a stream that answers no key. What a window draws of it costs
/// far more than the output itself.
pub(super) const STREAM_INTERVAL: Duration = Duration::from_millis(33);
/// Output this soon after a key is its echo.
pub(super) const ECHO_WINDOW: Duration = Duration::from_millis(300);
/// Largest batch handed on.
pub const FLUSH_BYTES: usize = 32 * 1024;
/// Unread output held before reading stops and the process has to wait.
const MAX_PENDING: usize = 8 * FLUSH_BYTES;
/// Most sessions are silent most of the time, so they wait with a small
/// buffer, and the thread that hands on goes when nothing came for a while.
const SMALL_READ: usize = 4 * 1024;
const TAKER_STAYS: Duration = Duration::from_secs(2);

#[derive(Default)]
struct Pending {
    bytes: Vec<u8>,
    closed: bool,
    /// Somebody takes what is pushed.
    taken: bool,
}

/// Joins small writes into batches. One thread pushes, one takes.
#[derive(Default)]
struct OutputCoalescer {
    pending: Mutex<Pending>,
    changed: Condvar,
}

impl OutputCoalescer {
    fn lock(&self) -> MutexGuard<'_, Pending> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Add output. Waits while the taker is far behind. True when there is
    /// none, so that the caller has to start one.
    fn push(&self, bytes: &[u8]) -> bool {
        let mut pending = self.lock();
        while pending.bytes.len() >= MAX_PENDING && !pending.closed {
            pending = self
                .changed
                .wait(pending)
                .unwrap_or_else(PoisonError::into_inner);
        }
        pending.bytes.extend_from_slice(bytes);
        let had_taker = std::mem::replace(&mut pending.taken, true);
        drop(pending);
        self.changed.notify_all();
        !had_taker
    }

    /// No more output. What is pending can still be taken.
    fn close(&self) {
        self.lock().closed = true;
        self.changed.notify_all();
    }

    /// The next batch, or `None` once closed and empty, or when none came for
    /// `stay`. `last` is when the previous batch was taken; the next one comes
    /// `pace` later at the earliest.
    fn next(
        &self,
        last: Option<Instant>,
        pace: impl Fn() -> Duration,
        stay: Duration,
    ) -> Option<Vec<u8>> {
        let mut pending = self.lock();
        let until = Instant::now() + stay;
        while pending.bytes.is_empty() {
            let left = until.saturating_duration_since(Instant::now());
            if pending.closed || left.is_zero() {
                pending.taken = false;
                return None;
            }
            pending = self
                .changed
                .wait_timeout(pending, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        // Asked without the lock, and only now: it depends on what came.
        if let Some(last) = last {
            drop(pending);
            let due = last + pace();
            pending = self.lock();
            while pending.bytes.len() < FLUSH_BYTES && !pending.closed {
                let left = due.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                pending = self
                    .changed
                    .wait_timeout(pending, left)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0;
            }
        }
        let batch = if pending.bytes.len() <= FLUSH_BYTES {
            std::mem::take(&mut pending.bytes)
        } else {
            let rest = pending.bytes.split_off(FLUSH_BYTES);
            std::mem::replace(&mut pending.bytes, rest)
        };
        drop(pending);
        self.changed.notify_all();
        Some(batch)
    }
}

/// When something was last written into a shell's terminal.
#[derive(Clone)]
pub struct Typing(Arc<Mutex<Instant>>);

impl Typing {
    /// `writer`, and what knows when it was used.
    pub fn of(writer: Box<dyn Write + Send>) -> (Box<dyn Write + Send>, Self) {
        let typing = Self(Arc::new(Mutex::new(Instant::now())));
        let writer = Typed(writer, typing.clone());
        (Box::new(writer), typing)
    }

    fn pace(&self) -> Duration {
        let last = *self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match last.elapsed() < ECHO_WINDOW {
            true => FLUSH_INTERVAL,
            false => STREAM_INTERVAL,
        }
    }
}

struct Typed(Box<dyn Write + Send>, Typing);

impl Write for Typed {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        *self.1.0.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

/// Read the `reader` of a shell's terminal until it ends, on threads of its
/// own. `on_data` gets each batch in order; `on_eof` runs once, after the last
/// one.
pub fn spawn_reader<R, D, E>(reader: R, typing: Typing, on_data: D, on_eof: E) -> io::Result<()>
where
    R: Read + Send + 'static,
    D: FnMut(Vec<u8>) + Send + 'static,
    E: FnOnce() + Send + 'static,
{
    spawn_paced_reader(reader, move || typing.pace(), on_data, on_eof)
}

/// The same for any terminal, with a `pace` of its own.
pub(super) fn spawn_paced_reader<R, P, D, E>(
    mut reader: R,
    pace: P,
    on_data: D,
    on_eof: E,
) -> io::Result<()>
where
    R: Read + Send + 'static,
    P: Fn() -> Duration + Send + Sync + 'static,
    D: FnMut(Vec<u8>) + Send + 'static,
    E: FnOnce() + Send + 'static,
{
    let output = Arc::new(Output {
        pending: OutputCoalescer::default(),
        pace,
        on_data: Mutex::new(on_data),
    });
    std::thread::Builder::new()
        .name("pty-read".into())
        .spawn(move || {
            let mut buf = vec![0u8; SMALL_READ];
            loop {
                let n = match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    // Linux reports EIO once the last process is gone.
                    Err(_) => break,
                };
                if output.pending.push(&buf[..n]) {
                    output.start_taker();
                }
                if n == buf.len() && n < FLUSH_BYTES {
                    buf = vec![0u8; n * 2];
                } else if n < SMALL_READ && buf.len() > SMALL_READ {
                    buf = vec![0u8; SMALL_READ];
                }
            }
            output.pending.close();
            // Whatever is left, or nothing once the other thread has it.
            output.take();
            on_eof();
        })?;
    Ok(())
}

struct Output<P, D> {
    pending: OutputCoalescer,
    pace: P,
    on_data: Mutex<D>,
}

impl<P, D> Output<P, D>
where
    P: Fn() -> Duration + Send + Sync + 'static,
    D: FnMut(Vec<u8>) + Send + 'static,
{
    fn start_taker(self: &Arc<Self>) {
        let output = self.clone();
        let started = std::thread::Builder::new()
            .name("pty-output".into())
            .spawn(move || output.take());
        if started.is_err() {
            // No room for another thread: then reading waits.
            self.take();
        }
    }

    /// One thread at a time, so the batches stay in order.
    fn take(&self) {
        let mut on_data = self.on_data.lock().unwrap_or_else(PoisonError::into_inner);
        let mut last = None;
        while let Some(batch) = self.pending.next(last, &self.pace, TAKER_STAYS) {
            on_data(batch);
            last = Some(Instant::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn eight() -> Duration {
        FLUSH_INTERVAL
    }

    #[test]
    fn a_lone_echo_goes_out_at_once_and_a_burst_is_joined() {
        let c = OutputCoalescer::default();
        c.push(b"a");
        assert_eq!(c.next(None, eight, TAKER_STAYS).unwrap(), b"a");
        let last = Instant::now();
        for _ in 0..100 {
            c.push(b"xy");
        }
        let batch = c.next(Some(last), eight, TAKER_STAYS).unwrap();
        assert_eq!(batch.len(), 200);
        // Long after the last batch: no wait at all.
        c.push(b"b");
        let asked = Instant::now();
        let old = asked.checked_sub(Duration::from_secs(1)).unwrap();
        assert_eq!(c.next(Some(old), eight, TAKER_STAYS).unwrap(), b"b");
        assert!(asked.elapsed() < FLUSH_INTERVAL);
    }

    #[test]
    fn a_batch_is_never_larger_than_the_limit_and_close_flushes() {
        let c = OutputCoalescer::default();
        c.push(&vec![1; FLUSH_BYTES + 10]);
        c.close();
        assert_eq!(
            c.next(Some(Instant::now()), eight, TAKER_STAYS)
                .unwrap()
                .len(),
            FLUSH_BYTES
        );
        assert_eq!(
            c.next(Some(Instant::now()), eight, TAKER_STAYS)
                .unwrap()
                .len(),
            10
        );
        assert!(c.next(None, eight, TAKER_STAYS).is_none());
    }

    #[test]
    fn a_batch_comes_as_late_as_the_pace_says() {
        let c = OutputCoalescer::default();
        c.push(b"a");
        let (last, slow) = (Instant::now(), Duration::from_millis(60));
        assert!(c.next(Some(last), || slow, TAKER_STAYS).is_some());
        assert!(last.elapsed() >= slow);
        c.push(b"b");
        let last = Instant::now();
        assert!(c.next(Some(last), || Duration::ZERO, TAKER_STAYS).is_some());
        assert!(last.elapsed() < slow);
    }

    #[test]
    fn after_a_silence_somebody_else_takes() {
        let c = OutputCoalescer::default();
        for _ in 0..2 {
            assert!(c.push(b"a"));
            assert!(!c.push(b"b"));
            assert_eq!(c.next(None, eight, Duration::ZERO).unwrap(), b"ab");
            assert!(c.next(None, eight, Duration::ZERO).is_none());
        }
    }

    #[test]
    fn only_what_answers_a_key_comes_at_the_fast_pace() {
        let (mut writer, typing) = Typing::of(Box::new(io::sink()));
        *typing.0.lock().unwrap() -= ECHO_WINDOW;
        assert_eq!(typing.pace(), STREAM_INTERVAL);
        writer.write_all(b"l").unwrap();
        assert_eq!(typing.pace(), FLUSH_INTERVAL);
    }

    /// 5 MB in 1 KiB reads: every byte in order, far fewer batches.
    #[test]
    fn a_flood_keeps_every_byte_in_a_few_batches() {
        struct Small(io::Cursor<Vec<u8>>);
        impl Read for Small {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                let n = buf.len().min(1024);
                self.0.read(&mut buf[..n])
            }
        }
        let sent: Vec<u8> = (0..5_000_000u32).map(|i| (i % 251) as u8).collect();
        let (tx, rx) = mpsc::channel();
        let got = Arc::new(Mutex::new((Vec::new(), 0usize)));
        let sink = got.clone();
        spawn_reader(
            Small(io::Cursor::new(sent.clone())),
            Typing::of(Box::new(io::sink())).1,
            move |batch| {
                let mut got = sink.lock().unwrap();
                got.0.extend_from_slice(&batch);
                got.1 += 1;
            },
            move || tx.send(()).unwrap(),
        )
        .unwrap();
        rx.recv_timeout(Duration::from_secs(20)).unwrap();
        let got = got.lock().unwrap();
        assert!(got.0 == sent, "bytes changed or moved");
        assert!(got.1 * 2 < sent.len() / 1024, "{} batches", got.1);
    }
}
