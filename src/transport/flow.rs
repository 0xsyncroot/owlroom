//! Sends large messages in parts, and only as many at once as the way takes
//! without a queue. What the system has accepted can't be overtaken any more,
//! and it accepts megabytes: over a slow link those are seconds.
//!
//! A ping follows each part. Its pong says that the part has arrived, and how
//! long it took. An end answers several pings with the last pong alone, so
//! each pong stands for all pings before it, whatever they were for.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures_util::{Sink, SinkExt};
use tokio::sync::{Notify, Semaphore};
use tokio_tungstenite::tungstenite::{Error, Message, Utf8Bytes};

use super::MAX_REQUEST_BYTES;
use super::latency::Latency;
use super::parts::{PART, WHOLE, part};

/// The other messages wait about this long for the parts before them.
const QUEUE: Duration = Duration::from_millis(100);
/// On the way at first. It doubles with every way there and back.
const FIRST: usize = 2 * PART;
/// Enough for 200 Mbit/s when the way there and back takes 160 ms.
const MOST: usize = 4 << 20;

/// How much may be on its way.
struct Window {
    bytes: usize,
    /// What a part takes when nothing is before it.
    shortest: Duration,
}

impl Window {
    const NEW: Self = Self {
        bytes: FIRST,
        shortest: Duration::MAX,
    };

    /// Parts of `bytes` have arrived, the last one after `took`.
    fn arrived(&mut self, bytes: usize, took: Duration) {
        self.shortest = self.shortest.min(took);
        self.bytes = match took - self.shortest < QUEUE {
            true => (self.bytes + bytes).min(MOST),
            false => self.bytes.saturating_sub(bytes).max(PART),
        };
    }
}

struct State {
    window: Window,
    /// The parts on their way: when they left, and their size.
    parts: VecDeque<(Duration, usize)>,
    /// These, and the one that is about to leave.
    bytes: usize,
    is_over: bool,
}

/// The large messages of one end of a connection.
pub struct Flow {
    latency: Latency,
    takes_parts: AtomicBool,
    next: AtomicU64,
    /// For all that are sent at the same time: the other end takes no more.
    room: Semaphore,
    state: Mutex<State>,
    changed: Notify,
}

impl Default for Flow {
    fn default() -> Self {
        Self {
            latency: Latency::new(),
            takes_parts: AtomicBool::new(false),
            next: AtomicU64::new(0),
            room: Semaphore::new(MAX_REQUEST_BYTES),
            state: Mutex::new(State {
                window: Window::NEW,
                parts: VecDeque::new(),
                bytes: 0,
                is_over: false,
            }),
            changed: Notify::new(),
        }
    }
}

impl Flow {
    pub(super) fn latency(&self) -> &Latency {
        &self.latency
    }

    /// The other end has said that it puts parts together.
    pub fn set_takes_parts(&self) {
        self.takes_parts.store(true, Ordering::Relaxed);
    }

    /// Whether [`Self::send`] is for this one. Any other goes whole.
    pub fn is_for(&self, text: &str) -> bool {
        self.takes_parts.load(Ordering::Relaxed) && text.len() > WHOLE
    }

    /// Asks the other end for a sign of life. A ping with anything else in it
    /// would hide that parts have arrived.
    pub fn ping(&self) -> Message {
        Message::Ping(self.latency.stamp())
    }

    /// A pong is here with this in it.
    pub fn is_back(&self, stamp: &[u8]) {
        self.latency.is_back(stamp);
        let Some(left) = Latency::left(stamp) else {
            return;
        };
        let mut state = self.lock();
        let (mut arrived, mut last) = (0, None);
        while let Some((at, bytes)) = state.parts.pop_front_if(|(at, _)| *at <= left) {
            (arrived, last) = (arrived + bytes, Some(at));
        }
        let Some(last) = last else { return };
        let took = self.latency.now().saturating_sub(last);
        state.bytes -= arrived;
        state.window.arrived(arrived, took);
        drop(state);
        self.changed.notify_waiters();
    }

    /// The connection has ended: nobody waits for a pong any more.
    pub fn end(&self) {
        self.lock().is_over = true;
        self.changed.notify_waiters();
    }

    /// Send `text` in parts. Others can use `writer` in between. When this is
    /// dropped before its end, a part of the message stays at the other end
    /// for as long as the connection lasts.
    #[allow(clippy::result_large_err)]
    pub async fn send<W>(
        &self,
        writer: &tokio::sync::Mutex<W>,
        text: Utf8Bytes,
    ) -> Result<(), Error>
    where
        W: Sink<Message, Error = Error> + Unpin,
    {
        let bytes = u32::try_from(text.len().min(MAX_REQUEST_BYTES)).unwrap_or(u32::MAX);
        let _room = self.room.acquire_many(bytes).await;
        let began = self.latency.now();
        self.starts();
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        let mut shares = text.as_bytes().chunks(PART).peekable();
        while let Some(share) = shares.next() {
            if !self.may_leave(share.len()).await {
                return Err(Error::ConnectionClosed);
            }
            let part = part(number, shares.peek().is_none(), share);
            let mut writer = writer.lock().await;
            let ping = self.leaves(share.len());
            let sent = async {
                writer.feed(Message::Binary(part.into())).await?;
                writer.send(ping).await
            };
            if let Err(error) = sent.await {
                self.end();
                return Err(error);
            }
        }
        tracing::info!(
            target: "owlroom::latency",
            bytes = text.len(),
            sent_ms = self.latency.now().saturating_sub(began).as_millis() as u64,
            "sent in parts"
        );
        Ok(())
    }

    /// The way may be another one by now.
    fn starts(&self) {
        let mut state = self.lock();
        if state.bytes == 0 {
            state.window = Window::NEW;
        }
    }

    /// Waits until there is room on the way. `false`: the connection is over.
    async fn may_leave(&self, bytes: usize) -> bool {
        loop {
            let changed = self.changed.notified();
            {
                let mut state = self.lock();
                if state.is_over {
                    return false;
                }
                if state.bytes == 0 || state.bytes + bytes <= state.window.bytes {
                    state.bytes += bytes;
                    return true;
                }
            }
            changed.await;
        }
    }

    /// The ping for a part that leaves now.
    fn leaves(&self, bytes: usize) -> Message {
        let now = self.latency.now();
        self.lock().parts.push_back((now, bytes));
        Message::Ping(Latency::stamp_of_part(now))
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use futures_util::sink;
    use tokio::sync::mpsc;

    use super::*;

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn the_window_grows_until_parts_have_to_queue() {
        // Far away, and nothing in the way.
        let mut window = Window::NEW;
        for _ in 0..7 {
            window.arrived(window.bytes, 160 * MS);
        }
        assert_eq!(window.bytes, MOST);

        // A slow link: each part on its way makes the next ones wait.
        let mut window = Window::NEW;
        let took = |bytes: usize| (bytes / PART) as u32 * 26 * MS + 20 * MS;
        for _ in 0..100 {
            window.arrived(PART, took(window.bytes));
        }
        let wait = took(window.bytes);
        assert!((100 * MS..200 * MS).contains(&wait), "{wait:?}");
        // It gets worse, but something always goes.
        for _ in 0..100 {
            window.arrived(PART, 5000 * MS);
        }
        assert_eq!(window.bytes, PART);
    }

    #[tokio::test]
    async fn parts_wait_for_the_ones_before_them() {
        let flow = Arc::new(Flow::default());
        let (sent, mut seen) = mpsc::unbounded_channel();
        let put = |sent: mpsc::UnboundedSender<Message>, message| async move {
            let _ = sent.send(message);
            Ok::<_, Error>(sent)
        };
        let writer = Arc::new(tokio::sync::Mutex::new(Box::pin(sink::unfold(sent, put))));
        let (flowing, text) = (flow.clone(), Utf8Bytes::from("A".repeat(10 * PART)));
        let sending = tokio::spawn({
            let writer = writer.clone();
            async move { flowing.send(&writer, text).await }
        });
        // How many parts have left, and the last ping.
        let mut left = async || {
            let (mut parts, mut last) = (0, None);
            while let Ok(Some(message)) = tokio::time::timeout(50 * MS, seen.recv()).await {
                match message {
                    Message::Ping(stamp) => last = Some(stamp),
                    _ => parts += 1,
                }
            }
            (parts, last)
        };
        let (parts, last) = left().await;
        assert_eq!(parts, FIRST / PART);
        // The pong to the first ping never comes: the last stands for both.
        flow.is_back(&last.unwrap());
        let (parts, last) = left().await;
        assert_eq!(parts, 4);
        // Nor does this one, but that of a sign of life after it.
        drop(last);
        let Message::Ping(later) = flow.ping() else {
            unreachable!()
        };
        flow.is_back(b"");
        assert_eq!(left().await.0, 0);
        flow.is_back(&later);
        assert_eq!(left().await.0, 4);
        sending.await.unwrap().unwrap();

        // The next one hears that nobody is there any more.
        let more = flow.send(&writer, "A".repeat(10 * PART).into());
        let end = async {
            tokio::time::sleep(20 * MS).await;
            flow.end();
        };
        assert!(tokio::join!(more, end).0.is_err());
    }
}
