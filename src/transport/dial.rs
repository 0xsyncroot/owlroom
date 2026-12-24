//! TCP connect that tries every address of a host at nearly the same time.
//!
//! A computer name on a home or office network often resolves to several
//! IPv6 addresses before the IPv4 one the server listens on. Tried one after
//! the other, each dead address costs Windows about two seconds.

use std::io;
use std::net::SocketAddr;
use std::time::Duration;

use futures_util::StreamExt;
use futures_util::stream::FuturesUnordered;
use tokio::net::{TcpStream, lookup_host};

/// Head start of one address over the next.
const STAGGER: Duration = Duration::from_millis(100);

/// Connects to the first address of `host` that answers.
pub async fn dial(host: &str, port: u16) -> io::Result<TcpStream> {
    let name = host.trim_start_matches('[').trim_end_matches(']');
    let addrs: Vec<SocketAddr> = lookup_host((name, port)).await?.collect();
    dial_any(&addrs).await
}

async fn dial_any(addrs: &[SocketAddr]) -> io::Result<TcpStream> {
    let mut attempts: FuturesUnordered<_> = addrs
        .iter()
        .zip(0u32..)
        .map(|(addr, turn)| async move {
            tokio::time::sleep(STAGGER * turn).await;
            TcpStream::connect(addr).await
        })
        .collect();
    let mut last_error = io::Error::new(io::ErrorKind::NotFound, "the name has no address");
    while let Some(attempt) = attempts.next().await {
        match attempt {
            Ok(stream) => {
                // Keystrokes are tiny packets; do not hold them back.
                stream.set_nodelay(true)?;
                return Ok(stream);
            }
            Err(e) => last_error = e,
        }
    }
    Err(last_error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn a_dead_address_does_not_hold_up_the_live_one() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let live = listener.local_addr().unwrap();
        // 192.0.2.0/24 is reserved for documentation: nothing ever answers.
        let dead: SocketAddr = "192.0.2.1:9".parse().unwrap();

        let stream = tokio::time::timeout(Duration::from_secs(1), dial_any(&[dead, dead, live]))
            .await
            .expect("the live address must not wait for the dead ones")
            .unwrap();
        assert_eq!(stream.peer_addr().unwrap(), live);
        assert!(stream.nodelay().unwrap());
    }

    #[tokio::test]
    async fn reports_the_failure_when_no_address_answers() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let closed = listener.local_addr().unwrap();
        drop(listener);

        assert!(dial_any(&[closed]).await.is_err());
        assert!(dial_any(&[]).await.is_err());
    }

    #[tokio::test]
    async fn accepts_an_ipv6_address_in_brackets() {
        let Ok(listener) = TcpListener::bind("[::1]:0").await else {
            return; // no IPv6 on this machine
        };
        let port = listener.local_addr().unwrap().port();
        assert!(dial("[::1]", port).await.is_ok());
    }
}
