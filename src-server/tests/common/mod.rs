//! A server on a free port, and clients paired with it.
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use owlroom::transport::ws::WebSocketTransport;
use owlroom::transport::{ServerEvent, Transport};
use owlroom_server::host::RpcHost;
use owlroom_server::{Liveness, ServerHandle, ServerOptions};
use serde_json::{Value, json};
use tokio::sync::broadcast;

pub struct Server {
    pub handle: ServerHandle,
    pub pairing_token: String,
    pub config_path: PathBuf,
    _config: tempfile::TempDir,
}

impl Server {
    pub async fn start(host: Arc<dyn RpcHost>) -> Self {
        Self::start_with(host, Liveness::default()).await
    }

    pub async fn start_with(host: Arc<dyn RpcHost>, liveness: Liveness) -> Self {
        let config = tempfile::tempdir().unwrap();
        let config_path = config.path().join("server.toml");
        let options = ServerOptions {
            port: 0,
            bind: "127.0.0.1".into(),
            name: Some("test-server".into()),
            no_mdns: true,
            config_path: Some(config_path.clone()),
            tls_dir: Some(config.path().to_path_buf()),
        };
        let handle = owlroom_server::start_with(options, host, liveness)
            .await
            .unwrap();
        let pairing_token = handle.connection_string.rsplit('/').next().unwrap();
        Self {
            pairing_token: pairing_token.to_string(),
            handle,
            config_path,
            _config: config,
        }
    }

    /// Another server with the same list of paired people.
    pub async fn start_again(&self, host: Arc<dyn RpcHost>) -> ServerHandle {
        let options = ServerOptions {
            port: 0,
            bind: "127.0.0.1".into(),
            name: Some("test-server".into()),
            no_mdns: true,
            config_path: Some(self.config_path.clone()),
            tls_dir: self.config_path.parent().map(PathBuf::from),
        };
        owlroom_server::start(options, host).await.unwrap()
    }

    pub async fn connect(&self) -> WebSocketTransport {
        WebSocketTransport::connect("127.0.0.1", self.handle.port, None)
            .await
            .unwrap()
            .transport
    }

    /// Pair the way every released client does.
    pub async fn pair(&self, name: &str) -> WebSocketTransport {
        let client = self.connect().await;
        client
            .authenticate_pairing(&self.pairing_token, name)
            .await
            .unwrap();
        client
    }
}

pub async fn request(t: &WebSocketTransport, method: &str, params: Value) -> Result<Value, String> {
    let response = t
        .send(json!({"method": method, "params": params}))
        .await
        .unwrap();
    match response.get("error") {
        Some(error) => Err(error["message"].as_str().unwrap_or_default().to_string()),
        None => Ok(response["result"].clone()),
    }
}

pub async fn call(t: &WebSocketTransport, method: &str, params: Value) -> Value {
    let result = request(t, method, params).await;
    result.unwrap_or_else(|e| panic!("{method} failed: {e}"))
}

/// The next event that `wanted` accepts.
pub async fn event(
    events: &mut broadcast::Receiver<ServerEvent>,
    mut wanted: impl FnMut(&ServerEvent) -> bool,
) -> ServerEvent {
    let wait = async {
        loop {
            let event = events.recv().await.unwrap();
            if wanted(&event) {
                return event;
            }
        }
    };
    let found = tokio::time::timeout(Duration::from_secs(10), wait).await;
    found.expect("the event never came")
}

/// The bytes of a `pty-output` event in either encoding.
pub fn output_bytes(payload: &Value) -> Vec<u8> {
    use base64::Engine;
    if let Some(text) = payload["b64"].as_str() {
        let engine = base64::engine::general_purpose::STANDARD;
        return engine.decode(text).unwrap();
    }
    let data = payload["data"].as_array().into_iter().flatten();
    data.map(|b| b.as_u64().unwrap() as u8).collect()
}

/// Read a terminal until it has shown `text`.
pub async fn see(events: &mut broadcast::Receiver<ServerEvent>, pty_id: u64, text: &str) {
    let mut shown = Vec::new();
    event(events, |e| {
        if e.event == "pty-output" && e.payload["pty_id"] == pty_id {
            shown.extend(output_bytes(&e.payload));
        }
        String::from_utf8_lossy(&shown).contains(text)
    })
    .await;
}

pub async fn until(what: &str, ready: impl Fn() -> bool) {
    let wait = async {
        while !ready() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    let waited = tokio::time::timeout(Duration::from_secs(10), wait).await;
    waited.unwrap_or_else(|_| panic!("never: {what}"));
}
