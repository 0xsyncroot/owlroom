use std::collections::{HashMap, VecDeque};
use std::io::Write as IoWrite;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use futures_util::{SinkExt, StreamExt};
use owlroom::agent::PersistentSession;
use owlroom::claude_help::ClaudeFlagDef;
use owlroom::claude_sessions::team::Personal;
use owlroom::claude_sessions::{OutSink, Viewer, out_channel, until_in_line};
use owlroom::env_provider::EnvCache;
use owlroom::env_provider::types::EnvMap;
use owlroom::model::Person;
use owlroom::plugin_runtime::PluginRegistry;
use owlroom::transport::MAX_REQUEST_BYTES;
use owlroom::transport::flow::Flow;
use owlroom::transport::heard::{Heard, Listening};
use owlroom::transport::parts;
use tokio::net::TcpStream;
use tokio::sync::{RwLock, broadcast, mpsc, oneshot};
use tokio::time::Instant;
use tokio_rustls::server::TlsStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{Message, Utf8Bytes};

use crate::auth::ServerConfig;
use crate::auth::{pairing_of, viewer};
use crate::connection::{
    Lanes, Opened, PtyGate, forward_claude_output, gives_a_file, is_claude_method,
    too_much_attached,
};
use crate::handler;
use crate::host::RpcHost;
use crate::limits::{Guarded, Known, Rooms};
use crate::liveness::{self, Liveness};
use crate::outgoing::{self, Events};
use crate::saving::Saving;

/// Server-side application state — mirrors src-tauri's AppState but without Tauri dependencies.
pub struct ServerState {
    pub db_path: PathBuf,
    pub worktree_base_dir: RwLock<PathBuf>,
    pub agents: RwLock<HashMap<String, AgentSessionState>>,
    pub ptys: RwLock<HashMap<u64, Arc<PtyHandle>>>,
    pub next_pty_id: AtomicU64,
    /// Plugin registry for env-provider (and SCM) dispatch. `None` when
    /// the host opted out of plugin discovery — the handler falls back to
    /// a no-op resolution path so existing tests (and bare deployments
    /// without bundled plugins) keep working.
    pub plugins: Option<RwLock<PluginRegistry>>,
    /// mtime-keyed env cache shared across all env-provider resolutions.
    /// Wrapped in an `Arc` to match the Tauri-side `AppState` shape and
    /// keep ownership cheap when the handler hands a reference into
    /// `resolve_with_registry`.
    pub env_cache: Arc<EnvCache>,
    /// Cached `claude --help` parse, populated lazily on the first
    /// `send_chat_message` call and reused on subsequent turns. Mirrors
    /// the Tauri `AppState::claude_flag_defs` cache; the server doesn't
    /// run an explicit boot-time discovery task because there's no UI
    /// surface here that needs the flags eagerly. `None` means "not yet
    /// attempted"; `Some(Ok(_))` / `Some(Err(_))` cache the result so
    /// repeated turns don't re-spawn `claude --help`.
    pub claude_flag_defs: RwLock<Option<Result<Vec<ClaudeFlagDef>, String>>>,
    /// Server-pushed events (`{"event", "payload"}` envelopes). Every
    /// authenticated connection subscribes, so activity started from one
    /// client (desktop, phone) is visible on all of them.
    pub events: broadcast::Sender<serde_json::Value>,
    /// `claude` in its terminals.
    pub claude: crate::claude_host::ServerClaude,
}

/// Capacity of [`ServerState::events`]. Agent streams are bursty; a
/// connection that falls further behind than this skips events (logged)
/// rather than stalling every other client.
const EVENT_CHANNEL_CAPACITY: usize = 4096;

pub struct AgentSessionState {
    /// The workspace this session belongs to.
    pub workspace_id: String,
    /// Claude CLI `--resume` UUID for this agent session. This is the CLI
    /// session ID; the `chat_sessions.id` that keys `ServerState.agents`
    /// is referred to as `chat_session_id` to keep the two distinct.
    pub session_id: String,
    pub turn_count: u32,
    pub active_pid: Option<u32>,
    pub custom_instructions: Option<String>,
    /// Env baked into the agent's spawn at the start of this session.
    /// Subsequent turns compare freshly-resolved env against this
    /// snapshot; on drift, the session is evicted so the next turn
    /// respawns with the new env. Mirrors `AppState::session_resolved_env`
    /// on the Tauri side.
    pub session_resolved_env: EnvMap,
    /// Long-lived Claude CLI subprocess. Established lazily on the first
    /// `send_chat_message` call and reused for every subsequent turn so the
    /// CLI's stdin stays open for `control_response` writes (which is what
    /// makes `AskUserQuestion` / `ExitPlanMode` answerable over WSS — a
    /// one-shot `claude --print` has `stdin = null` and can't be answered).
    /// `None` means "no live session yet" or "session torn down".
    pub persistent_session: Option<Arc<PersistentSession>>,
    /// Outstanding `can_use_tool` requests observed in the agent stream,
    /// keyed by `tool_use_id`. Filled when the CLI emits a `ControlRequest`,
    /// drained by `submit_agent_answer` / `submit_plan_approval` /
    /// `submit_agent_approval`. Mirrors the desktop's
    /// `AgentSessionState::pending_permissions`.
    pub pending_permissions: HashMap<String, PendingPermission>,
    /// Queue of additional user messages submitted while a turn is in flight.
    /// `steer_queued_chat_message` appends here; the head is dispatched as
    /// the next turn when the current one ends (`Result` / `ProcessExited`).
    pub pending_message_queue: VecDeque<QueuedMessage>,
    /// Spawn-time agent flags of `persistent_session` (see
    /// `handler::spawn_signature`); a change restarts the CLI.
    pub spawn_signature: String,
    /// Spawn-time allowed-tools list used by `build_permission_response` for
    /// non-interactive `can_use_tool` requests (including idle subagents).
    pub session_allowed_tools: Vec<String>,
    /// Spawn-time plan-mode flag for `build_permission_response`.
    pub session_plan_mode: bool,
    /// Set once `ExitPlanMode` is observed so subsequent tool calls in the
    /// same subprocess aren't denied as still in plan mode.
    pub session_exited_plan: bool,
}

/// Snapshot of a `can_use_tool` request waiting for a client response.
#[derive(Debug, Clone)]
pub struct PendingPermission {
    pub child_owned: bool,
    pub request_id: String,
    pub tool_name: String,
    pub original_input: serde_json::Value,
}

/// User message that arrived while a turn was in flight, waiting to be
/// dispatched as the next turn (or steered into the current one).
#[derive(Debug, Clone)]
pub struct QueuedMessage {
    pub content: String,
    /// Client's id for the message, so the persisted row matches its
    /// optimistic copy.
    pub message_id: Option<String>,
    pub mentioned_files: Vec<String>,
}

pub struct PtyHandle {
    pub writer: Mutex<Box<dyn IoWrite + Send>>,
    pub master: Mutex<Box<dyn portable_pty::MasterPty + Send>>,
    pub child: Mutex<Box<dyn portable_pty::Child + Send>>,
}

impl ServerState {
    /// Construct a `ServerState` without plugin discovery. Used by tests
    /// that don't exercise the env-provider path; production callers
    /// should use `new_with_plugins`.
    pub fn new(db_path: PathBuf, worktree_base_dir: PathBuf) -> Self {
        Self {
            db_path,
            worktree_base_dir: RwLock::new(worktree_base_dir),
            agents: RwLock::new(HashMap::new()),
            ptys: RwLock::new(HashMap::new()),
            next_pty_id: AtomicU64::new(1),
            plugins: None,
            env_cache: Arc::new(EnvCache::new()),
            claude_flag_defs: RwLock::new(None),
            events: broadcast::channel(EVENT_CHANNEL_CAPACITY).0,
            claude: Default::default(),
        }
    }

    /// Construct a `ServerState` with a discovered plugin registry, so
    /// agents launched via the remote server pick up `.envrc` / mise /
    /// dotenv / nix-devshell env activation the same way the Tauri path
    /// does.
    pub fn new_with_plugins(
        db_path: PathBuf,
        worktree_base_dir: PathBuf,
        plugins: PluginRegistry,
    ) -> Self {
        Self {
            db_path,
            worktree_base_dir: RwLock::new(worktree_base_dir),
            agents: RwLock::new(HashMap::new()),
            ptys: RwLock::new(HashMap::new()),
            next_pty_id: AtomicU64::new(1),
            plugins: Some(RwLock::new(plugins)),
            env_cache: Arc::new(EnvCache::new()),
            claude_flag_defs: RwLock::new(None),
            events: broadcast::channel(EVENT_CHANNEL_CAPACITY).0,
            claude: Default::default(),
        }
    }

    /// Broadcast an `{"event", "payload"}` envelope to every connected
    /// client. A send with no subscribers is not an error.
    pub fn emit(&self, envelope: serde_json::Value) {
        let _ = self.events.send(envelope);
    }

    pub fn next_pty_id(&self) -> u64 {
        self.next_pty_id.fetch_add(1, Ordering::Relaxed)
    }
}

/// Type alias for the writer half of a WebSocket connection.
type Socket = WebSocketStream<Guarded<TlsStream<Listening<TcpStream>>>>;
pub(crate) type Writer = tokio::sync::Mutex<futures_util::stream::SplitSink<Socket, Message>>;

pub(crate) async fn send_message(writer: &Writer, value: &serde_json::Value) {
    let text = serde_json::to_string(value).unwrap_or_default();
    send_text(writer, text.into()).await;
}

/// A send that takes this long holds up all others to the same client.
const SLOW_SEND: std::time::Duration = std::time::Duration::from_millis(500);

pub(crate) async fn send_text(writer: &Writer, text: Utf8Bytes) {
    let (asked, bytes) = (Instant::now(), text.len());
    let mut w = writer.lock().await;
    let waited = asked.elapsed();
    let _ = w.send(Message::Text(text)).await;
    drop(w);
    let all = asked.elapsed();
    if all >= SLOW_SEND {
        tracing::info!(
            target: "owlroom::latency",
            bytes,
            waited_ms = waited.as_millis() as u64,
            sent_ms = (all - waited).as_millis() as u64,
            "slow send"
        );
    }
}

async fn close_socket(writer: &Writer) {
    let mut w = writer.lock().await;
    let _ = w.send(Message::Close(None)).await;
    let _ = w.close().await;
}

/// Everything a connection task shares with the server that spawned it.
#[derive(Clone)]
pub struct ConnectionContext {
    pub host: Arc<dyn RpcHost>,
    pub(crate) events: Events,
    pub config: Arc<tokio::sync::Mutex<ServerConfig>>,
    pub(crate) saving: Arc<Saving>,
    /// Session tokens revoked on this server. Every connection listens so
    /// one revocation ends all connections authenticated with that token.
    pub revocations: broadcast::Sender<String>,
    pub shutdown: tokio::sync::watch::Receiver<bool>,
    pub liveness: Liveness,
}

/// How long a new connection gets to finish the TLS + WebSocket handshakes
/// and authenticate before it is dropped.
const AUTH_DEADLINE: std::time::Duration = std::time::Duration::from_secs(30);

const MAX_AUTH_ATTEMPTS: u32 = 3;

/// How long a client gets to take the goodbye.
const CLOSE_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

type Reader = futures_util::stream::SplitStream<Socket>;

/// Resolves once the server is told to stop (or its handle is dropped).
async fn stopped(shutdown: &mut tokio::sync::watch::Receiver<bool>) {
    // Map to `()` so the non-`Send` watch guard isn't held across awaits.
    let _ = shutdown.wait_for(|stop| *stop).await.map(|_| ());
}

/// Serve one TCP connection: TLS and WebSocket handshakes, authentication,
/// then the command loop. `replaced` resolves when others need its place
/// while it is not authenticated.
///
/// Shutdown is observed at every phase, not just after authentication. The
/// server waits for every connection task to end before
/// [`crate::ServerHandle::stop_and_wait`] returns, so once it does, no
/// connection still holds (and can save) the pre-stop pairing config.
pub async fn handle_connection(
    ctx: ConnectionContext,
    acceptor: tokio_rustls::TlsAcceptor,
    stream: TcpStream,
    addr: SocketAddr,
    mut replaced: oneshot::Receiver<()>,
) {
    let mut shutdown = ctx.shutdown.clone();
    let established = tokio::select! {
        // Whoever has just authenticated is not sent away.
        biased;
        result = tokio::time::timeout(AUTH_DEADLINE, establish(&ctx, acceptor, stream, addr)) => {
            match result {
                Ok(Some(established)) => established,
                Ok(None) => return,
                Err(_) => {
                    tracing::warn!(target: "owlroom::ws", peer = %addr, "authentication timed out");
                    return;
                }
            }
        }
        _ = stopped(&mut shutdown) => return,
        _ = &mut replaced => {
            tracing::warn!(target: "owlroom::ws", peer = %addr, "too many connections wait to authenticate, dropping this one");
            return;
        }
    };
    drop(replaced);
    serve_authenticated(ctx, established, addr).await;
}

struct Established {
    read: Reader,
    writer: Arc<Writer>,
    flow: Arc<Flow>,
    heard: Heard,
    /// The session token this connection authenticated as (or was issued),
    /// so `revoke_session` knows what to forget.
    session_token: String,
    /// Who is on the other end, for shared Claude sessions.
    viewer: Viewer,
}

/// Handshake and authenticate. `None` means the connection was dropped.
///
/// Cancellation-safe at every await: a change to the config and the request to
/// save it happen together under the lock, with no await in between. Nobody
/// waits for the disk here.
async fn establish(
    ctx: &ConnectionContext,
    acceptor: tokio_rustls::TlsAcceptor,
    stream: TcpStream,
    addr: SocketAddr,
) -> Option<Established> {
    let (stream, heard) = Listening::new(stream);
    let tls_stream = match acceptor.accept(stream).await {
        Ok(tls) => tls,
        Err(e) => {
            tracing::warn!(target: "owlroom::ws", peer = %addr, error = %e, "TLS handshake failed");
            return None;
        }
    };
    let known = Known::default();
    let tls_stream = Guarded::new(tls_stream, known.clone());
    // A client sends each request as one frame, or in parts that are smaller.
    let limits = WebSocketConfig::default()
        .max_message_size(Some(MAX_REQUEST_BYTES))
        .max_frame_size(Some(MAX_REQUEST_BYTES));
    let ws_stream = match tokio_tungstenite::accept_async_with_config(tls_stream, Some(limits))
        .await
    {
        Ok(ws) => ws,
        Err(e) => {
            tracing::warn!(target: "owlroom::ws", peer = %addr, error = %e, "WebSocket handshake failed");
            return None;
        }
    };

    tracing::info!(target: "owlroom::ws", peer = %addr, "new connection");

    let (write, mut read) = ws_stream.split();
    let writer = Arc::new(tokio::sync::Mutex::new(write));
    let flow = Arc::new(Flow::default());

    let mut auth_attempts = 0;
    while auth_attempts < MAX_AUTH_ATTEMPTS {
        let msg = match read.next().await {
            Some(Ok(Message::Text(text))) => text,
            Some(Ok(Message::Close(_))) | None => {
                tracing::info!(target: "owlroom::ws", peer = %addr, "connection closed during auth");
                return None;
            }
            Some(Err(e)) => {
                tracing::warn!(target: "owlroom::ws", peer = %addr, error = %e, "connection error during auth");
                return None;
            }
            Some(Ok(_)) => continue,
        };

        let request: serde_json::Value = match serde_json::from_str(&msg) {
            Ok(v) => v,
            Err(e) => {
                let err = serde_json::json!({
                    "id": null,
                    "error": {"code": -32700, "message": format!("Parse error: {e}")}
                });
                send_message(&writer, &err).await;
                continue;
            }
        };

        let id = request
            .get("id")
            .cloned()
            .unwrap_or(serde_json::Value::Null);
        let method = request.get("method").and_then(|m| m.as_str()).unwrap_or("");

        if method != "authenticate" {
            let err = serde_json::json!({
                "id": id,
                "error": {"code": -1, "message": "Must authenticate first"}
            });
            send_message(&writer, &err).await;
            auth_attempts += 1;
            continue;
        }

        let params = request.get("params").cloned().unwrap_or_default();

        let given = |key: &str| params.get(key).and_then(|value| value.as_str());
        let (given_name, given_role) = (given("client_name"), given("client_role"));
        let given_emoji = given("client_emoji");
        if params[parts::KEY] == true {
            flow.set_takes_parts();
        }

        // Try session token first, then pairing token.
        if let Some(session_token) = params.get("session_token").and_then(|t| t.as_str()) {
            let mut cfg = ctx.config.lock().await;
            if cfg.validate_session(session_token)
                && let Some(who) = cfg.identify(session_token, given_name, given_role, given_emoji)
            {
                ctx.saving.soon();
                let server_name = cfg.server.name.clone();
                drop(cfg);

                let resp = serde_json::json!({
                    "id": id,
                    "result": {"server_name": server_name, (parts::KEY): true}
                });
                known.set();
                send_message(&writer, &resp).await;
                return Some(Established {
                    read,
                    writer,
                    flow,
                    heard,
                    session_token: session_token.to_string(),
                    viewer: viewer(session_token, &who),
                });
            }
            drop(cfg);
        }

        if let Some(pairing_token) = params.get("pairing_token").and_then(|t| t.as_str()) {
            let name = given_name.unwrap_or_default();
            let role = given_role.unwrap_or_default();

            let mut cfg = ctx.config.lock().await;
            if let Some(session_token) = cfg.pair_as(pairing_token, name, role)
                && let Some(who) = cfg.identify(&session_token, None, None, given_emoji)
            {
                ctx.saving.soon();
                let server_name = cfg.server.name.clone();
                drop(cfg);

                let resp = serde_json::json!({
                    "id": id,
                    "result": {
                        "session_token": session_token,
                        "server_name": server_name,
                        (parts::KEY): true
                    }
                });
                known.set();
                send_message(&writer, &resp).await;
                return Some(Established {
                    read,
                    writer,
                    flow,
                    heard,
                    viewer: viewer(&session_token, &who),
                    session_token,
                });
            }
            drop(cfg);
        }

        auth_attempts += 1;
        let err = serde_json::json!({
            "id": id,
            "error": {
                "code": -2,
                "message": format!(
                    "Authentication failed ({}/{})",
                    auth_attempts, MAX_AUTH_ATTEMPTS
                )
            }
        });
        send_message(&writer, &err).await;
    }

    tracing::warn!(
        target: "owlroom::ws",
        peer = %addr,
        attempts = MAX_AUTH_ATTEMPTS,
        "auth failed, dropping connection"
    );
    None
}

/// The command loop for an authenticated connection.
async fn serve_authenticated(ctx: ConnectionContext, established: Established, addr: SocketAddr) {
    let ConnectionContext {
        host,
        events,
        config,
        saving,
        revocations,
        mut shutdown,
        liveness,
    } = ctx;
    let Established {
        read,
        writer,
        flow,
        heard,
        session_token,
        viewer,
    } = established;

    tracing::info!(target: "owlroom::ws", peer = %addr, "authenticated connection");

    // Phase 2: Command loop. Subscribe before reading the first request so
    // no event emitted by that request can slip past this connection.
    let mut events = events.subscribe();
    let mut revoked = revocations.subscribe();
    // A revocation that landed between authenticating and subscribing
    // would otherwise be missed.
    if !config.lock().await.has_session(&session_token) {
        return;
    }
    let mut ptys = PtyGate::default();
    let mut lanes = Lanes::default();
    // Answers of `spawn_pty`: this loop sends them, so that the terminal's
    // output follows its id.
    let (spawned, mut spawns) = mpsc::unbounded_channel::<Spawned>();
    let (claude_out, claude_output) = out_channel();
    let (opened, openings) = mpsc::unbounded_channel();
    let forwarding = tokio::spawn(forward_claude_output(
        Arc::clone(&writer),
        claude_output,
        openings,
    ));
    let ended = Arc::new(AtomicBool::new(false));
    // What this person sent must not be typed once the connection is over.
    let viewer = host.viewer_joined(viewer.while_connected(Arc::clone(&ended)));
    let rooms = Rooms::default();
    let mut requests = liveness::listen(read, Arc::clone(&flow));
    // The client itself ends its pairing and still gets the answer.
    let leaving = AtomicBool::new(false);
    let serving = async {
        loop {
            let (text, came) = tokio::select! {
                Some((id, result)) = spawns.recv() => {
                    let held = ptys.spawned(pty_id_of(&result));
                    send_message(&writer, &handler::rpc_envelope_with_data(id, result)).await;
                    for envelope in held {
                        send_message(&writer, &envelope).await;
                    }
                    continue;
                }
                text = requests.recv() => match text {
                    Some(request) => request,
                    None => break,
                },
                event = events.recv() => {
                    match event {
                        Ok(event) => {
                            if ptys.lets(&event.value) {
                                match host.personal(&viewer, &event.value) {
                                    Personal::AsItIs => send_text(&writer, event.text()).await,
                                    Personal::Changed(own) => send_message(&writer, &own).await,
                                    Personal::No => {}
                                }
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(skipped)) => {
                            tracing::warn!(
                                target: "owlroom::ws",
                                peer = %addr,
                                skipped,
                                "client fell behind; events dropped"
                            );
                            // Tell the client so it can resync from snapshots.
                            send_message(&writer, &outgoing::dropped(skipped)).await;
                        }
                        Err(broadcast::error::RecvError::Closed) => break,
                    }
                    continue;
                }
            };
            let request: serde_json::Value = match serde_json::from_str(&text) {
                Ok(v) => v,
                Err(e) => {
                    let err = serde_json::json!({
                        "id": null,
                        "error": {"code": -32700, "message": format!("Parse error: {e}")}
                    });
                    send_message(&writer, &err).await;
                    continue;
                }
            };

            // Connection-level: a client un-pairing itself. Handled here because
            // it touches auth state, not the host.
            if request.get("method").and_then(|m| m.as_str()) == Some("revoke_session") {
                let id = request
                    .get("id")
                    .cloned()
                    .unwrap_or(serde_json::Value::Null);
                leaving.store(true, Ordering::SeqCst);
                let revoked = config.lock().await.revoke_session(&session_token);
                // End every other connection still using this token.
                let _ = revocations.send(session_token.clone());
                host.pairing_removed(&pairing_of(&session_token)).await;
                // Only then is it also gone after a restart.
                saving.done().await;
                send_message(
                    &writer,
                    &handler::rpc_envelope(id, Ok(serde_json::json!({ "revoked": revoked }))),
                )
                .await;
                tracing::info!(target: "owlroom::ws", peer = %addr, "client revoked its session");
                break;
            }

            // What the person there is called, from now on.
            if request.get("method").and_then(|m| m.as_str()) == Some("set_my_identity") {
                let id = request.get("id").cloned().unwrap_or_default();
                let params = request.get("params").cloned().unwrap_or_default();
                let now: Option<Person> = serde_json::from_value(params).ok();
                let mut cfg = config.lock().await;
                let now = now.and_then(|now| cfg.call_oneself(&session_token, &now));
                drop(cfg);
                let answer = match now {
                    Some(now) => {
                        saving.soon();
                        let shown = host.person_renamed(&pairing_of(&session_token), &now);
                        Ok(serde_json::json!(shown.unwrap_or(now)))
                    }
                    None => Err("Missing name".to_string()),
                };
                send_message(&writer, &handler::rpc_envelope(id, answer)).await;
                continue;
            }

            // Whether they are at their computer.
            if request.get("method").and_then(|m| m.as_str()) == Some("set_my_presence") {
                let id = request.get("id").cloned().unwrap_or_default();
                let answer = match request["params"]["idle"].as_bool() {
                    Some(is_idle) => {
                        host.person_idle(&viewer.id, is_idle);
                        Ok(serde_json::Value::Null)
                    }
                    None => Err("Missing idle".to_string()),
                };
                send_message(&writer, &handler::rpc_envelope(id, answer)).await;
                continue;
            }

            // They stay paired, and nobody waits for them any more.
            if request.get("method").and_then(|m| m.as_str()) == Some("leave_team") {
                let id = request.get("id").cloned().unwrap_or_default();
                config.lock().await.went(&session_token, true);
                saving.soon();
                host.person_left(&pairing_of(&session_token));
                let done = Ok(serde_json::Value::Null);
                send_message(&writer, &handler::rpc_envelope(id, done)).await;
                break;
            }

            let id = request
                .get("id")
                .cloned()
                .unwrap_or(serde_json::Value::Null);
            let method = request
                .get("method")
                .and_then(|m| m.as_str())
                .unwrap_or("")
                .to_string();
            let params = request.get("params").cloned().unwrap_or_default();
            if let Some(refused) = ptys.refuse(&method, &params) {
                send_message(&writer, &handler::rpc_envelope(id, refused)).await;
                continue;
            }
            let place = match too_much_attached(&params) {
                Some(refused) => Err(refused),
                None => rooms.take(&method, text.len()),
            };
            let place = match place {
                Ok(place) => place,
                Err(refused) => {
                    send_message(&writer, &handler::rpc_envelope(id, Err(refused))).await;
                    continue;
                }
            };
            let host = Arc::clone(&host);
            if method == "spawn_pty" {
                ptys.spawning();
                let spawned = spawned.clone();
                tokio::spawn(async move {
                    let _place = place;
                    let result = host.dispatch_rpc(&method, params).await;
                    if let Err(mpsc::error::SendError((_, result))) = spawned.send((id, result)) {
                        // The connection ended first.
                        close_pty(host.as_ref(), pty_id_of(&result)).await;
                    }
                });
                continue;
            }
            let mut turn = lanes.enter(&method, &params);
            let message = (method == "send_chat_message").then(|| {
                let session = owlroom::rpc::chat_session_id(&params).map(str::to_string);
                (id.as_u64(), session)
            });
            let call = Call {
                host,
                writer: Arc::clone(&writer),
                flow: Arc::clone(&flow),
                viewer: viewer.clone(),
                claude_out: claude_out.clone(),
                opened: opened.clone(),
                ended: Arc::clone(&ended),
            };
            tokio::spawn(async move {
                turn.wait().await;
                let lane = came.elapsed();
                // Nobody waits for it any more, or may ask for it.
                if !call.ended.load(Ordering::SeqCst) {
                    let place = Arc::new(place);
                    let kept = gives_a_file(&method).then(|| Arc::clone(&place));
                    let (writer, flow) = (Arc::clone(&call.writer), Arc::clone(&call.flow));
                    // A message may have to wait for long, in a line of its own.
                    let run = until_in_line((place, turn), call.run(id, &method, params));
                    if let Some(file) = run.await {
                        // The next in its lane doesn't wait for this.
                        let _ = flow.send(&writer, file).await;
                    }
                    drop(kept);
                }
                if let Some((request, session)) = message {
                    tracing::info!(
                        target: "owlroom::latency",
                        peer = %addr,
                        request,
                        chat_session_id = session.as_deref(),
                        lane_ms = lane.as_millis() as u64,
                        answered_ms = came.elapsed().as_millis() as u64,
                        "message from another machine"
                    );
                }
            });
        }
    };
    let revoked = async {
        loop {
            let still_valid = match revoked.recv().await {
                Ok(token) => token != session_token,
                // Missed some: ask the config directly.
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    config.lock().await.has_session(&session_token)
                }
                Err(broadcast::error::RecvError::Closed) => return std::future::pending().await,
            };
            if !still_valid && !leaving.load(Ordering::SeqCst) {
                return;
            }
        }
    };
    // Whatever `serving` is busy with, also with a client that takes nothing.
    let sent_away = tokio::select! {
        biased;
        _ = stopped(&mut shutdown) => true,
        () = revoked => {
            tracing::info!(target: "owlroom::ws", peer = %addr, "session revoked; closing connection");
            true
        }
        () = liveness::gone(&heard, liveness, &writer, &flow) => {
            tracing::info!(target: "owlroom::ws", peer = %addr, "client is silent; closing connection");
            false
        }
        () = serving => false,
    };

    // First of all: calls that wait for their turn no longer run, and an open
    // that finishes later sees it and leaves.
    ended.store(true, Ordering::SeqCst);
    flow.end();
    drop(requests);
    forwarding.abort();
    host.viewer_left(&viewer.id).await;
    config.lock().await.went(&session_token, false);
    saving.soon();
    if sent_away {
        let _ = tokio::time::timeout(CLOSE_WAIT, close_socket(&writer)).await;
    }

    // Shells this client opened would otherwise outlive it: after a drop or
    // reconnect the client has forgotten their IDs and can't close them.
    spawns.close();
    let mut leftover = ptys.into_owned();
    while let Some((_, result)) = spawns.recv().await {
        leftover.extend(pty_id_of(&result));
    }
    for pty_id in leftover {
        close_pty(host.as_ref(), Some(pty_id)).await;
    }

    tracing::info!(target: "owlroom::ws", peer = %addr, "disconnected");
}

type RpcResult = Result<serde_json::Value, owlroom::rpc::RpcError>;

/// The request id and the result of a `spawn_pty`.
type Spawned = (serde_json::Value, RpcResult);

fn pty_id_of(spawned: &RpcResult) -> Option<u64> {
    spawned.as_ref().ok()?.get("pty_id")?.as_u64()
}

async fn close_pty(host: &dyn RpcHost, pty_id: Option<u64>) {
    if let Some(pty_id) = pty_id {
        let params = serde_json::json!({ "pty_id": pty_id });
        let _ = host.dispatch("close_pty", params).await;
    }
}

/// What one request needs of its connection.
struct Call {
    host: Arc<dyn RpcHost>,
    writer: Arc<Writer>,
    flow: Arc<Flow>,
    viewer: Viewer,
    claude_out: OutSink,
    opened: mpsc::UnboundedSender<Opened>,
    ended: Arc<AtomicBool>,
}

impl Call {
    /// Returns an answer that has to go in parts, and sends any other.
    async fn run(
        self,
        id: serde_json::Value,
        method: &str,
        params: serde_json::Value,
    ) -> Option<Utf8Bytes> {
        let host = &self.host;
        let mut opened = None;
        let result = if matches!(method, "open_claude_session" | "open_claude_chat") {
            let asked = params.clone();
            let (viewer, out) = (self.viewer.clone(), self.claude_out.clone());
            let result = host.claude_call(method, params, viewer, out).await;
            if self.ended.load(Ordering::SeqCst) {
                host.viewer_left(&self.viewer.id).await;
                return None;
            }
            opened = result
                .as_ref()
                .ok()
                .and_then(|reply| Opened::from_call(&asked, reply));
            result
        } else if is_claude_method(method) {
            host.claude_call(method, params, self.viewer.clone(), self.claude_out.clone())
                .await
        } else {
            host.dispatch_as(method, params, self.viewer.clone()).await
        };
        let answer = handler::rpc_envelope_with_data(id, result).to_string();
        if gives_a_file(method) && self.flow.is_for(&answer) {
            return Some(answer.into());
        }
        send_text(&self.writer, answer.into()).await;
        // After the answer, which names the terminal.
        if let Some(opened) = opened {
            let _ = self.opened.send(opened);
        }
        None
    }
}
