use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::flow::Flow;
use super::heard::{Heard, Listening};
use super::lane::Leaving;
use super::parts::{self, Parts};
use futures_util::{SinkExt, StreamExt};
use sha2::{Digest, Sha256};
use tokio::sync::{Mutex, broadcast, oneshot, watch};
use tokio_tungstenite::tungstenite::Message;

use super::{ServerEvent, Transport};
use crate::model::Person;

/// Deadlines that keep a silently broken link from looking connected.
#[derive(Debug, Clone, Copy)]
pub struct Timeouts {
    /// Limit on the TCP + TLS + WebSocket handshake.
    pub connect: Duration,
    /// Backstop on waiting for a response from a server that is alive (it
    /// answers pings) but never replies. Generous because some requests
    /// legitimately run long (`create_workspace` runs the setup script), and
    /// none for a message, which waits until Claude can take it; a
    /// dead link is caught by `liveness` instead. On expiry the request's
    /// outcome is unknown, so callers get an error saying so and nothing is
    /// retried automatically.
    pub request: Duration,
    /// How often the connection pings the server.
    pub heartbeat: Duration,
    /// A connection that has received nothing (not even a pong) for this
    /// long is treated as dead, so sleep or a network change can't leave
    /// it "connected" with requests hanging.
    pub liveness: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(15),
            request: Duration::from_secs(10 * 60),
            heartbeat: Duration::from_secs(15),
            liveness: Duration::from_secs(45),
        }
    }
}

/// Events a subscriber may fall behind by. Terminal output comes as many
/// small events, and one that is skipped leaves a hole on the screen.
const EVENT_CHANNEL_CAPACITY: usize = 4096;

/// WebSocket transport connecting to a remote owlroom-server over WSS.
pub struct WebSocketTransport {
    writer: Arc<Writer>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<serde_json::Value>>>>,
    next_id: AtomicU64,
    request_timeout: Duration,
    event_tx: broadcast::Sender<ServerEvent>,
    connected: Arc<AtomicBool>,
    /// Flips to `true` once the reader task observes the socket closing.
    /// Lets owners react to a dropped connection without polling.
    closed_rx: watch::Receiver<bool>,
    flow: Arc<Flow>,
    leaving: Leaving,
    _reader_task: tokio::task::JoinHandle<()>,
    heartbeat_task: tokio::task::JoinHandle<()>,
}

impl Drop for WebSocketTransport {
    fn drop(&mut self) {
        self.heartbeat_task.abort();
        self.flow.end();
    }
}

/// Certificate fingerprint (SHA-256 hex) obtained during connection.
pub struct ConnectionResult {
    pub transport: WebSocketTransport,
    pub cert_fingerprint: String,
}

/// `params`, and who it is.
fn introduced(mut params: serde_json::Value, me: &Person) -> serde_json::Value {
    params["client_name"] = me.name.as_str().into();
    params["client_role"] = me.role.as_str().into();
    if !me.emoji.is_empty() {
        params["client_emoji"] = me.emoji.as_str().into();
    }
    params
}

impl WebSocketTransport {
    /// Connect to a remote owlroom-server.
    ///
    /// If `expected_fingerprint` is Some, the server's certificate fingerprint is verified.
    /// Returns the transport and the server's certificate fingerprint.
    pub async fn connect(
        host: &str,
        port: u16,
        expected_fingerprint: Option<&str>,
    ) -> Result<ConnectionResult, String> {
        Self::connect_with(host, port, expected_fingerprint, Timeouts::default()).await
    }

    /// [`Self::connect`] with explicit [`Timeouts`].
    pub async fn connect_with(
        host: &str,
        port: u16,
        expected_fingerprint: Option<&str>,
        timeouts: Timeouts,
    ) -> Result<ConnectionResult, String> {
        let url = format!("wss://{host}:{port}");

        // Shared slot to capture the cert fingerprint from the TLS verifier callback.
        let fingerprint_slot: Arc<std::sync::Mutex<Option<String>>> =
            Arc::new(std::sync::Mutex::new(None));

        // Build a TLS config that accepts self-signed certificates.
        // We do our own fingerprint verification (TOFU).
        let tls_config = rustls::ClientConfig::builder()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(FingerprintCapturingVerifier::new(
                Arc::clone(&fingerprint_slot),
            )))
            .with_no_client_auth();

        let connector = tokio_tungstenite::Connector::Rustls(Arc::new(tls_config));

        let (ws_stream, heard) = tokio::time::timeout(timeouts.connect, async {
            let (tcp, heard) = Listening::new(super::dial::dial(host, port).await?);
            let connecting =
                tokio_tungstenite::client_async_tls_with_config(&url, tcp, None, Some(connector));
            connecting
                .await
                .map(|(ws_stream, _response)| (ws_stream, heard))
        })
        .await
        .map_err(|_| format!("WebSocket connection failed: timed out connecting to {url}"))?
        .map_err(|e| format!("WebSocket connection failed: {e}"))?;

        // Read the fingerprint captured during the TLS handshake.
        let cert_fingerprint = fingerprint_slot
            .lock()
            .ok()
            .and_then(|slot| slot.clone())
            .ok_or_else(|| "Failed to capture server certificate fingerprint".to_string())?;

        // Verify fingerprint if expected (TOFU).
        if let Some(expected) = expected_fingerprint
            && cert_fingerprint != expected
        {
            return Err(format!(
                "Certificate fingerprint mismatch! Expected {expected}, got {cert_fingerprint}. \
                 The server's certificate may have changed."
            ));
        }

        let (write, read) = ws_stream.split();
        let writer = Arc::new(Mutex::new(write));
        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<serde_json::Value>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let (event_tx, _) = broadcast::channel(EVENT_CHANNEL_CAPACITY);
        let connected = Arc::new(AtomicBool::new(true));
        let (closed_tx, closed_rx) = watch::channel(false);
        let flow = Arc::new(Flow::default());

        // Spawn reader task.
        let pending_clone = Arc::clone(&pending);
        let event_tx_clone = event_tx.clone();
        let connected_clone = Arc::clone(&connected);
        let sending = flow.clone();
        let reader_task = tokio::spawn(async move {
            let mut read = read;
            let mut parts = Parts::default();
            loop {
                let msg_result = tokio::select! {
                    msg = read.next() => match msg {
                        Some(msg) => msg,
                        None => break,
                    },
                    _ = silent_for(&heard, timeouts.liveness) => {
                        tracing::warn!(
                            target: "owlroom::transport",
                            "no traffic from server within the liveness timeout; closing"
                        );
                        break;
                    }
                };
                let text = match msg_result {
                    Ok(Message::Text(text)) => text,
                    Ok(Message::Binary(part)) => match parts.add(&part) {
                        Ok(Some(text)) => text,
                        Ok(None) => continue,
                        Err(why) => {
                            tracing::warn!(target: "owlroom::transport", "{why}; closing");
                            break;
                        }
                    },
                    // Pings are answered by tungstenite.
                    Ok(Message::Pong(stamp)) => {
                        sending.is_back(&stamp);
                        continue;
                    }
                    Ok(Message::Close(_)) | Err(_) => break,
                    Ok(_) => continue,
                };
                if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                    if value.get("id").is_some_and(|v| !v.is_null()) {
                        // Response to a request.
                        if let Some(id) = value.get("id").and_then(|v| v.as_u64()) {
                            let mut pending = pending_clone.lock().await;
                            if let Some(tx) = pending.remove(&id) {
                                let _ = tx.send(value);
                            }
                        }
                    } else if value.get("event").is_some() {
                        // Unsolicited event.
                        if let Ok(event) = serde_json::from_value::<ServerEvent>(value) {
                            let _ = event_tx_clone.send(event);
                        }
                    }
                }
            }
            connected_clone.store(false, Ordering::Relaxed);
            sending.end();

            // Drain all pending requests so callers get an error instead of hanging.
            let mut pending = pending_clone.lock().await;
            for (_, tx) in pending.drain() {
                let _ = tx.send(serde_json::json!({
                    "error": {
                        "code": -3,
                        "message": "Connection closed before the server responded; \
                                    the request may still have completed"
                    }
                }));
            }
            drop(pending);
            let _ = closed_tx.send(true);
        });

        let heartbeat_task = tokio::spawn(heartbeat(
            Arc::clone(&writer),
            Arc::clone(&connected),
            Arc::clone(&flow),
            timeouts.heartbeat,
        ));

        Ok(ConnectionResult {
            transport: WebSocketTransport {
                writer,
                pending,
                next_id: AtomicU64::new(1),
                request_timeout: timeouts.request,
                event_tx,
                connected,
                closed_rx,
                flow,
                leaving: Leaving::default(),
                _reader_task: reader_task,
                heartbeat_task,
            },
            cert_fingerprint,
        })
    }

    /// Authenticate with the remote server.
    pub async fn authenticate_pairing(
        &self,
        pairing_token: &str,
        client_name: &str,
    ) -> Result<AuthResult, String> {
        self.authenticate(serde_json::json!({
            "pairing_token": pairing_token,
            "client_name": client_name,
        }))
        .await
    }

    /// [`Self::authenticate_pairing`] as a person with a name and a role,
    /// which others in a shared session see. Older servers ignore the role.
    pub async fn authenticate_pairing_as(
        &self,
        pairing_token: &str,
        me: &Person,
    ) -> Result<AuthResult, String> {
        let token = serde_json::json!({ "pairing_token": pairing_token });
        self.authenticate(introduced(token, me)).await
    }

    /// [`Self::authenticate_pairing_as`] for somebody who was paired before.
    /// While the server still knows `session_token` they stay the same person
    /// to it, and it issues no new one.
    pub async fn authenticate_pairing_again(
        &self,
        session_token: &str,
        pairing_token: &str,
        me: &Person,
    ) -> Result<AuthResult, String> {
        let tokens = serde_json::json!({
            "session_token": session_token,
            "pairing_token": pairing_token,
        });
        self.authenticate(introduced(tokens, me)).await
    }

    /// Authenticate with a saved session token.
    pub async fn authenticate_session(&self, session_token: &str) -> Result<AuthResult, String> {
        self.authenticate(serde_json::json!({ "session_token": session_token }))
            .await
    }

    /// [`Self::authenticate_session`], and tell the server the person's
    /// current name, role and emoji. Older servers ignore them.
    pub async fn authenticate_session_as(
        &self,
        session_token: &str,
        me: &Person,
    ) -> Result<AuthResult, String> {
        let token = serde_json::json!({ "session_token": session_token });
        self.authenticate(introduced(token, me)).await
    }

    /// How long the way to the server and back took the last time, and each
    /// time it is measured anew. `None` before the first time.
    pub fn latency(&self) -> watch::Receiver<Option<Duration>> {
        self.flow.latency().watch()
    }

    async fn authenticate(&self, mut params: serde_json::Value) -> Result<AuthResult, String> {
        params[parts::KEY] = true.into();
        let asked = Instant::now();
        let resp = self
            .send(serde_json::json!({ "id": 0, "method": "authenticate", "params": params }))
            .await?;
        // The server has next to nothing to do for it, and the first ping is
        // still to come.
        self.flow.latency().took(asked.elapsed());

        if let Some(error) = resp.get("error") {
            return Err(error
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("Authentication failed")
                .to_string());
        }

        let result = resp.get("result").ok_or("No result in response")?;
        if result[parts::KEY] == true {
            self.flow.set_takes_parts();
        }
        Ok(AuthResult {
            // Only pairing issues one.
            session_token: result
                .get("session_token")
                .and_then(|t| t.as_str())
                .map(String::from),
            server_name: result
                .get("server_name")
                .and_then(|n| n.as_str())
                .unwrap_or("Unknown")
                .to_string(),
        })
    }
}

type Writer = Mutex<
    futures_util::stream::SplitSink<
        tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<Listening<tokio::net::TcpStream>>,
        >,
        Message,
    >,
>;

/// Returns once nothing was heard for `limit`.
async fn silent_for(heard: &Heard, limit: Duration) {
    while heard.last().elapsed() < limit {
        tokio::time::sleep_until(heard.last() + limit).await;
    }
}

/// Ping the server every `period` so the reader hears back (a pong) at
/// least that often while the link is alive.
async fn heartbeat(
    writer: Arc<Writer>,
    connected: Arc<AtomicBool>,
    flow: Arc<Flow>,
    period: Duration,
) {
    let mut interval = tokio::time::interval(period);
    interval.tick().await;
    loop {
        interval.tick().await;
        if !connected.load(Ordering::Relaxed) {
            break;
        }
        let mut writer = writer.lock().await;
        // Not before it is our turn: this is about the way, not the wait.
        if writer.send(flow.ping()).await.is_err() {
            break;
        }
    }
}

pub struct AuthResult {
    pub session_token: Option<String>,
    pub server_name: String,
}

#[async_trait::async_trait]
impl Transport for WebSocketTransport {
    async fn send(&self, request: serde_json::Value) -> Result<serde_json::Value, String> {
        let asked = Instant::now();
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let is_message = request["method"] == "send_chat_message";
        let session = is_message
            .then(|| crate::rpc::chat_session_id(&request["params"]).map(str::to_string))
            .flatten();
        let mut req = request;
        // Before the text is made, which takes longer for a large one.
        let method = req["method"].as_str().unwrap_or_default();
        let turn = self.leaving.turn(method, &req["params"]).await;
        if let Some(obj) = req.as_object_mut() {
            obj.insert("id".to_string(), serde_json::json!(id));
        }

        let text = serde_json::to_string(&req).map_err(|e| e.to_string())?;
        // The server would end the connection.
        if text.len() > super::MAX_REQUEST_BYTES {
            let megabytes = super::MAX_REQUEST_BYTES >> 20;
            return Err(format!("Too large to send: at most {megabytes} MB at once"));
        }

        let (tx, rx) = oneshot::channel();
        {
            let mut pending = self.pending.lock().await;
            // Checked under the `pending` lock: the reader task drains
            // `pending` under the same lock after clearing `connected`, so a
            // request inserted here is either drained or rejected — never
            // parked forever on a dead socket.
            if !self.connected.load(Ordering::Relaxed) {
                return Err("Connection closed".to_string());
            }
            pending.insert(id, tx);
        }

        let sent = if self.flow.is_for(&text) {
            let (flow, writer) = (self.flow.clone(), self.writer.clone());
            // To its end, also when the caller is gone: the server keeps the
            // parts it has.
            let sending = tokio::spawn(async move {
                let _turn = turn;
                flow.send(&writer, text.into()).await
            });
            sending.await.map_err(|e| e.to_string())
        } else {
            let sent = self
                .writer
                .lock()
                .await
                .send(Message::Text(text.into()))
                .await;
            drop(turn);
            Ok(sent)
        };
        if let Err(e) = sent.and_then(|sent| sent.map_err(|e| e.to_string())) {
            self.pending.lock().await.remove(&id);
            return Err(format!("Failed to send: {e}"));
        }
        let sent = asked.elapsed();

        let answer = async {
            match is_message {
                true => Ok(rx.await),
                false => tokio::time::timeout(self.request_timeout, rx).await,
            }
        };
        let answer = answer.await;
        if is_message {
            // The time until the answer holds that of the other machine,
            // which writes down its own part.
            tracing::info!(
                target: "owlroom::latency",
                request = id,
                chat_session_id = session.as_deref(),
                sent_ms = sent.as_millis() as u64,
                answered_ms = asked.elapsed().as_millis() as u64,
                network_ms = self.flow.latency().last().map(|way| way.as_millis() as u64),
                "message to another machine"
            );
        }
        match answer {
            Ok(response) => response.map_err(|_| "Response channel closed".to_string()),
            Err(_) => {
                self.pending.lock().await.remove(&id);
                Err(format!(
                    "No response from the server within {}s; it may still have \
                     completed the request",
                    self.request_timeout.as_secs()
                ))
            }
        }
    }

    fn event_stream(&self) -> broadcast::Receiver<ServerEvent> {
        self.event_tx.subscribe()
    }

    async fn close(&self) -> Result<(), String> {
        let mut writer = self.writer.lock().await;
        writer
            .send(Message::Close(None))
            .await
            .map_err(|e| format!("Failed to close: {e}"))?;
        self.flow.end();
        self.connected.store(false, Ordering::Relaxed);
        Ok(())
    }

    fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    fn closed(&self) -> watch::Receiver<bool> {
        self.closed_rx.clone()
    }
}

/// TLS certificate verifier that accepts any certificate (servers are
/// self-signed) but captures its SHA-256 fingerprint for TOFU pinning.
///
/// Handshake signatures are still verified against the presented
/// certificate's public key. Without that, a peer could present a copy of
/// the pinned certificate while holding a different private key and the
/// fingerprint check would pass.
#[derive(Debug)]
struct FingerprintCapturingVerifier {
    fingerprint: Arc<std::sync::Mutex<Option<String>>>,
    /// Explicit rather than `CryptoProvider::get_default()`: clients never
    /// install a process default (only the embedded server does).
    algorithms: rustls::crypto::WebPkiSupportedAlgorithms,
}

impl FingerprintCapturingVerifier {
    fn new(fingerprint: Arc<std::sync::Mutex<Option<String>>>) -> Self {
        Self {
            fingerprint,
            algorithms: rustls::crypto::aws_lc_rs::default_provider()
                .signature_verification_algorithms,
        }
    }
}

impl rustls::client::danger::ServerCertVerifier for FingerprintCapturingVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &rustls::pki_types::CertificateDer<'_>,
        _intermediates: &[rustls::pki_types::CertificateDer<'_>],
        _server_name: &rustls::pki_types::ServerName<'_>,
        _ocsp_response: &[u8],
        _now: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        let mut hasher = Sha256::new();
        hasher.update(end_entity.as_ref());
        let fp = hex::encode(hasher.finalize());
        if let Ok(mut slot) = self.fingerprint.lock() {
            *slot = Some(fp);
        }
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}
