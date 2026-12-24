//! How much one client may ask for before it is known, and at once.

use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll};

use claudette::transport::MAX_REQUEST_BYTES;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// What a client may send until it is authenticated, handshake included. The
/// limit of the WebSocket itself holds for the whole connection.
const STRANGER_BYTES: usize = 64 << 10;

/// Requests of one connection that are not answered yet.
const MAX_IN_FLIGHT: usize = 256;
/// The same for keys and sizes, counted apart. Each key is a request, one
/// that is refused is missing from what was typed, and they pile up while a
/// session opens or the link is slow.
const MAX_KEYS_IN_FLIGHT: usize = 4096;
/// One of them. A long text that somebody pastes is one key.
const MAX_KEY_BYTES: usize = 2 << 20;
const MAX_SIZE_BYTES: usize = 4 << 10;
const MAX_KEY_BYTES_IN_FLIGHT: usize = 16 << 20;

/// Something typed into a terminal, or its new size.
fn is_terminal_input(method: &str) -> bool {
    matches!(method, "write_pty" | "write_claude_session") || is_terminal_size(method)
}

fn is_terminal_size(method: &str) -> bool {
    matches!(method, "resize_pty" | "resize_claude_session")
}

/// Permits for `bytes`. More than there are would never be given.
pub(crate) fn permits(bytes: usize, all: usize) -> u32 {
    bytes.min(all).try_into().unwrap_or(u32::MAX)
}

/// Room for the requests that run or wait for their turn.
struct Room {
    requests: Arc<Semaphore>,
    bytes: Arc<Semaphore>,
    all_bytes: usize,
}

/// Held until a request is answered.
pub(crate) struct Place {
    _request: OwnedSemaphorePermit,
    _bytes: OwnedSemaphorePermit,
}

impl Room {
    fn new(requests: usize, all_bytes: usize) -> Self {
        Self {
            requests: Arc::new(Semaphore::new(requests)),
            bytes: Arc::new(Semaphore::new(all_bytes)),
            all_bytes,
        }
    }

    fn take(&self, bytes: usize) -> Option<Place> {
        let bytes = permits(bytes, self.all_bytes);
        Some(Place {
            _request: self.requests.clone().try_acquire_owned().ok()?,
            _bytes: self.bytes.clone().try_acquire_many_owned(bytes).ok()?,
        })
    }
}

/// The room of one connection.
pub(crate) struct Rooms {
    keys: Room,
    others: Room,
}

impl Default for Rooms {
    fn default() -> Self {
        Self {
            keys: Room::new(MAX_KEYS_IN_FLIGHT, MAX_KEY_BYTES_IN_FLIGHT),
            others: Room::new(MAX_IN_FLIGHT, 2 * MAX_REQUEST_BYTES),
        }
    }
}

impl Rooms {
    /// A place for a request of `bytes`, or why it is refused.
    pub(crate) fn take(&self, method: &str, bytes: usize) -> Result<Place, String> {
        let room = match is_terminal_input(method) {
            true => &self.keys,
            false => &self.others,
        };
        let most = match is_terminal_size(method) {
            true => MAX_SIZE_BYTES,
            false => MAX_KEY_BYTES,
        };
        if is_terminal_input(method) && bytes > most {
            return Err("Too much at once".into());
        }
        let place = room.take(bytes);
        place.ok_or_else(|| "Too many requests at once".into())
    }
}

/// A connection that ends when a client sends more than [`STRANGER_BYTES`]
/// before [`Known::set`].
pub(crate) struct Guarded<S> {
    inner: S,
    left: usize,
    known: Known,
}

/// Whether the client is authenticated.
#[derive(Clone, Default)]
pub(crate) struct Known(Arc<AtomicBool>);

impl Known {
    pub(crate) fn set(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

impl<S> Guarded<S> {
    pub(crate) fn new(inner: S, known: Known) -> Self {
        Self {
            inner,
            left: STRANGER_BYTES,
            known,
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Guarded<S> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        if this.known.0.load(Ordering::SeqCst) {
            return Pin::new(&mut this.inner).poll_read(cx, buf);
        }
        if this.left == 0 {
            let error = "too much before authentication";
            return Poll::Ready(Err(io::Error::other(error)));
        }
        // Little is read this way, so it may be copied.
        let mut part = [0; 1024];
        let most = this.left.min(buf.remaining()).min(part.len());
        let mut part = ReadBuf::new(&mut part[..most]);
        let read = Pin::new(&mut this.inner).poll_read(cx, &mut part);
        this.left -= part.filled().len();
        buf.put_slice(part.filled());
        read
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Guarded<S> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().inner).poll_write(cx, buf)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Requests that wait take memory, however few they are.
    #[test]
    fn only_so_much_waits_at_once() {
        let rooms = Rooms::default();
        let take = |method, megabytes: usize| rooms.take(method, megabytes << 20);
        let first = take("send_chat_message", 60).unwrap();
        let _second = take("send_chat_message", 60).unwrap();
        let refused = take("send_chat_message", 60).err();
        assert_eq!(refused.as_deref(), Some("Too many requests at once"));
        let _small = take("load_initial_data", 1).unwrap();
        // Keys have their own.
        let keys: Vec<_> = (0..16).map(|_| take("write_pty", 1).unwrap()).collect();
        assert!(take("write_pty", 1).is_err());
        drop((first, keys));
        assert!(take("write_pty", 1).is_ok());
        assert!(take("send_chat_message", 60).is_ok());
    }
}
