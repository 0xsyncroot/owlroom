//! When the other end of a connection last gave a sign of life. One large
//! message over a slow link takes minutes, so the bytes count, not only whole
//! messages.

use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, ready};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::time::Instant;

#[derive(Clone)]
pub struct Heard(Arc<Mutex<Instant>>);

impl Default for Heard {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Instant::now())))
    }
}

impl Heard {
    fn now(&self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
    }

    pub fn last(&self) -> Instant {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A connection that notes when it hears something.
pub struct Listening<S> {
    inner: S,
    heard: Heard,
    /// Nothing more could be sent.
    is_full: bool,
}

impl<S> Listening<S> {
    pub fn new(inner: S) -> (Self, Heard) {
        let heard = Heard::default();
        let listening = Self {
            inner,
            heard: heard.clone(),
            is_full: false,
        };
        (listening, heard)
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Listening<S> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let before = buf.filled().len();
        ready!(Pin::new(&mut this.inner).poll_read(cx, buf))?;
        if buf.filled().len() > before {
            this.heard.now();
        }
        Poll::Ready(Ok(()))
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Listening<S> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        let written = Pin::new(&mut this.inner).poll_write(cx, buf);
        // The system takes some bytes also when nobody is there. Room after
        // it was full means that the other end has received some.
        if matches!(written, Poll::Ready(Ok(1..))) && this.is_full {
            this.heard.now();
        }
        this.is_full = written.is_pending();
        written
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
    use std::time::Duration;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    #[tokio::test]
    async fn only_what_the_other_end_took_counts() {
        let (near, mut far) = tokio::io::duplex(8);
        let (mut near, heard) = Listening::new(near);
        let start = heard.last();
        near.write_all(b"12345678").await.unwrap();
        assert_eq!(heard.last(), start, "nobody has read it");
        let more = near.write_all(b"9");
        let stuck = tokio::time::timeout(Duration::from_millis(20), more).await;
        assert!(stuck.is_err());
        far.read_exact(&mut [0; 4]).await.unwrap();
        near.write_all(b"9").await.unwrap();
        assert!(heard.last() > start);
        let start = heard.last();
        far.write_all(b"x").await.unwrap();
        near.read_exact(&mut [0; 1]).await.unwrap();
        assert!(heard.last() > start);
    }
}
