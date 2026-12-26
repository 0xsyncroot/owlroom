//! How long the way to a server and back takes. The pings that keep a
//! connection alive carry the time they were sent, and a server returns what
//! a ping carries, whatever its version.

use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::watch;
use tokio_tungstenite::tungstenite::Bytes;

/// Of one connection.
#[derive(Clone)]
pub(super) struct Latency {
    began: Instant,
    last: Arc<watch::Sender<Option<Duration>>>,
}

impl Latency {
    pub(super) fn new() -> Self {
        Self {
            began: Instant::now(),
            last: Arc::new(watch::channel(None).0),
        }
    }

    /// The time in a stamp.
    pub(super) fn now(&self) -> Duration {
        Duration::from_micros(self.began.elapsed().as_micros() as u64)
    }

    /// For a ping that leaves now.
    pub(super) fn stamp(&self) -> Bytes {
        Bytes::copy_from_slice(&micros(self.now()))
    }

    /// For the ping behind a part of a large message ([`super::flow`]). What
    /// it takes is the part's time, too, so it doesn't count here.
    pub(super) fn stamp_of_part(left: Duration) -> Bytes {
        [&micros(left)[..], &[0]].concat().into()
    }

    /// When a ping with this in it left.
    pub(super) fn left(stamp: &[u8]) -> Option<Duration> {
        let ((left, []) | (left, [0])) = stamp.split_first_chunk()? else {
            return None;
        };
        Some(Duration::from_micros(u64::from_be_bytes(*left)))
    }

    /// A pong is here with this in it.
    pub(super) fn is_back(&self, stamp: &[u8]) {
        let Some(left) = Self::left(stamp).filter(|_| stamp.len() == 8) else {
            return;
        };
        if let Some(took) = self.now().checked_sub(left) {
            self.took(took);
        }
    }

    pub(super) fn took(&self, time: Duration) {
        self.last.send_replace(Some(time));
    }

    pub(super) fn last(&self) -> Option<Duration> {
        *self.last.borrow()
    }

    pub(super) fn watch(&self) -> watch::Receiver<Option<Duration>> {
        self.last.subscribe()
    }
}

fn micros(time: Duration) -> [u8; 8] {
    (time.as_micros() as u64).to_be_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pong_tells_how_long_its_own_ping_was_away() {
        let latency = Latency::new();
        let first = latency.stamp();
        std::thread::sleep(Duration::from_millis(20));
        let second = latency.stamp();
        latency.is_back(&first);
        assert!(latency.last().unwrap() >= Duration::from_millis(20));
        latency.is_back(&second);
        assert!(latency.last().unwrap() < Duration::from_millis(20));
    }

    #[test]
    fn a_pong_that_is_not_ours_says_nothing() {
        let latency = Latency::new();
        latency.is_back(b"");
        latency.is_back(b"hello");
        // From the future.
        latency.is_back(&u64::MAX.to_be_bytes());
        latency.is_back(&Latency::stamp_of_part(latency.now()));
        assert_eq!(latency.last(), None);
    }
}
