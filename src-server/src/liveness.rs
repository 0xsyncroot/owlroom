//! Notices a client that is gone without having said so: a machine that went
//! to sleep or lost its network leaves the socket open for ever.

use std::sync::Arc;
use std::time::Duration;

use claudette::transport::MAX_REQUEST_BYTES;
use claudette::transport::heard::Heard;
use futures_util::{SinkExt, Stream, StreamExt};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::{Bytes, Error, Message, Utf8Bytes};

use crate::limits::permits;
use crate::ws::Writer;

/// How long a client may be silent.
#[derive(Debug, Clone, Copy)]
pub struct Liveness {
    /// It is asked so often. Also while it is heard: during a long upload
    /// nothing else tells the client that the server is there, and its own
    /// pings wait behind the upload.
    pub ask_after: Duration,
    /// Then its connection is closed.
    pub close_after: Duration,
}

impl Default for Liveness {
    fn default() -> Self {
        Self {
            ask_after: Duration::from_secs(20),
            close_after: Duration::from_secs(60),
        }
    }
}

/// Requests that wait to be looked at.
const INBOX: usize = 1024;
/// Their size in all. The next one is only read once there is room.
const INBOX_BYTES: usize = MAX_REQUEST_BYTES;

pub(crate) struct Inbox(mpsc::Receiver<(Utf8Bytes, OwnedSemaphorePermit)>);

impl Inbox {
    pub(crate) async fn recv(&mut self) -> Option<Utf8Bytes> {
        self.0.recv().await.map(|(text, _)| text)
    }
}

/// Returns once the client was silent for too long. It is pinged through
/// `writer`.
pub(crate) async fn gone(heard: &Heard, limits: Liveness, writer: &Writer) {
    let mut ask_at = Instant::now() + limits.ask_after;
    loop {
        let close_at = heard.last() + limits.close_after;
        if Instant::now() >= close_at {
            return;
        }
        tokio::time::sleep_until(ask_at.min(close_at)).await;
        if Instant::now() >= ask_at {
            let ask = async { writer.lock().await.send(Message::Ping(Bytes::new())).await };
            // The link may be stuck.
            let _ = tokio::time::timeout_at(close_at, ask).await;
            ask_at = Instant::now() + limits.ask_after;
        }
    }
}

/// Reads the client's requests in a task of its own, so that it is heard
/// while a long answer is on its way to it. The task ends with the channel.
pub(crate) fn listen<S>(mut read: S) -> Inbox
where
    S: Stream<Item = Result<Message, Error>> + Unpin + Send + 'static,
{
    let (requests, inbox) = mpsc::channel(INBOX);
    let room = Arc::new(Semaphore::new(INBOX_BYTES));
    tokio::spawn(async move {
        loop {
            let message = tokio::select! {
                message = read.next() => message,
                () = requests.closed() => return,
            };
            match message {
                Some(Ok(Message::Text(text))) => {
                    let bytes = permits(text.len(), INBOX_BYTES);
                    let place = tokio::select! {
                        place = room.clone().acquire_many_owned(bytes) => place,
                        () = requests.closed() => return,
                    };
                    let Ok(place) = place else { return };
                    if requests.send((text, place)).await.is_err() {
                        return;
                    }
                }
                Some(Ok(Message::Close(_))) | None => return,
                // Tungstenite answers pings by itself.
                Some(Ok(_)) => {}
                Some(Err(e)) => {
                    tracing::warn!(target: "claudette::ws", error = %e, "connection error");
                    return;
                }
            }
        }
    });
    Inbox(inbox)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// While the server is busy sending, requests pile up only so far.
    #[tokio::test]
    async fn the_inbox_holds_so_many_bytes() {
        let large = Utf8Bytes::from("A".repeat(1 << 20));
        let read = Arc::new(AtomicUsize::new(0));
        let counting = read.clone();
        let sent = futures_util::stream::iter(0..500).map(move |_| {
            counting.fetch_add(1, Ordering::SeqCst);
            Message::Text(large.clone())
        });
        let sent = sent.map(Ok);
        let mut inbox = listen(sent);
        tokio::time::sleep(Duration::from_millis(100)).await;
        let waiting = read.load(Ordering::SeqCst);
        assert!((8..=66).contains(&waiting), "{waiting} MB");
        // None is lost.
        let mut taken = 0;
        while inbox.recv().await.is_some() {
            taken += 1;
        }
        assert_eq!(taken, 500);
    }
}
