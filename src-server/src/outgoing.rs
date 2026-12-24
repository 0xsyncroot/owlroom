//! Events for all connections of a server. Each is packed once, however many
//! people get it.

use std::sync::{Arc, OnceLock};

use serde_json::{Value, json};
use tokio::sync::broadcast::{self, error::RecvError};
use tokio_tungstenite::tungstenite::Utf8Bytes;

/// How far a connection may fall behind.
const CAPACITY: usize = 4096;

pub(crate) struct Outgoing {
    pub value: Value,
    text: OnceLock<Utf8Bytes>,
}

impl Outgoing {
    fn new(value: Value) -> Arc<Self> {
        let text = OnceLock::new();
        Arc::new(Self { value, text })
    }

    pub(crate) fn text(&self) -> Utf8Bytes {
        let packed = self.text.get_or_init(|| self.value.to_string().into());
        packed.clone()
    }
}

pub(crate) type Events = broadcast::Sender<Arc<Outgoing>>;

pub(crate) fn channel() -> Events {
    broadcast::channel(CAPACITY).0
}

/// Passes the host's events on until the host is gone.
pub(crate) async fn pass_on(mut events: broadcast::Receiver<Value>, to: Events) {
    loop {
        let event = match events.recv().await {
            Ok(event) => event,
            Err(RecvError::Lagged(skipped)) => dropped(skipped),
            Err(RecvError::Closed) => return,
        };
        let _ = to.send(Outgoing::new(event));
    }
}

/// Tells a client to get everything anew.
pub(crate) fn dropped(skipped: u64) -> Value {
    json!({
        "event": claudette::transport::EVENTS_DROPPED_EVENT,
        "payload": { "skipped": skipped },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_event_is_packed_once_for_everybody() {
        let (host, events) = broadcast::channel(2);
        let to = channel();
        let (mut mai, mut binh) = (to.subscribe(), to.subscribe());
        host.send(json!({"event": "a", "payload": 1})).unwrap();
        let passing = tokio::spawn(pass_on(events, to));
        let (one, two) = (mai.recv().await.unwrap(), binh.recv().await.unwrap());
        assert_eq!(one.text().as_str(), r#"{"event":"a","payload":1}"#);
        assert_eq!(one.text().as_ptr(), two.text().as_ptr());

        // Everybody hears of what is lost, also when it was lost on the way.
        for n in 0..4 {
            host.send(json!(n)).unwrap();
        }
        for expected in [dropped(2), json!(2), json!(3)] {
            assert_eq!(mai.recv().await.unwrap().value, expected);
        }
        drop(host);
        passing.await.unwrap();
    }
}
