//! A server on a free port, and clients paired with it.
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use owlroom::transport::ws::WebSocketTransport;
use owlroom::transport::{ServerEvent, Transport};
use owlroom_server::host::RpcHost;
use owlroom_server::{Liveness, ServerHandle, ServerOptions};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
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

/// A way to the server on `port` that loses everything while `lost`, and takes
/// `pause` milliseconds for each 16 KB.
pub async fn network_with(port: u16, lost: Arc<AtomicBool>, pause: Arc<AtomicU64>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let own = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((near, _)) = listener.accept().await {
            let far = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            let ((near_in, near_out), (far_in, far_out)) = (near.into_split(), far.into_split());
            tokio::spawn(pass(near_in, far_out, lost.clone(), pause.clone()));
            tokio::spawn(pass(far_in, near_out, lost.clone(), pause.clone()));
        }
    });
    own
}

async fn pass(
    mut from: tokio::net::tcp::OwnedReadHalf,
    mut to: tokio::net::tcp::OwnedWriteHalf,
    lost: Arc<AtomicBool>,
    pause: Arc<AtomicU64>,
) {
    let mut bytes = vec![0; 16 * 1024];
    while let Ok(n @ 1..) = from.read(&mut bytes).await {
        while lost.load(Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tokio::time::sleep(Duration::from_millis(pause.load(Ordering::SeqCst))).await;
        if to.write_all(&bytes[..n]).await.is_err() {
            return;
        }
    }
}

/// A connection without what this version of the client does on its own.
pub async fn plain_socket(
    server: &Server,
) -> tokio_tungstenite::WebSocketStream<tokio_rustls::client::TlsStream<TcpStream>> {
    let cert = server.config_path.with_file_name("cert.pem");
    let cert = std::fs::read(cert).unwrap();
    let mut known = rustls::RootCertStore::empty();
    for cert in rustls_pemfile::certs(&mut &cert[..]) {
        known.add(cert.unwrap()).unwrap();
    }
    let config = rustls::ClientConfig::builder()
        .with_root_certificates(known)
        .with_no_client_auth();
    let connector = tokio_rustls::TlsConnector::from(Arc::new(config));
    let stream = TcpStream::connect(("127.0.0.1", server.handle.port)).await;
    let name = "localhost".try_into().unwrap();
    let stream = connector.connect(name, stream.unwrap()).await.unwrap();
    let socket = tokio_tungstenite::client_async("wss://localhost", stream).await;
    socket.unwrap().0
}
