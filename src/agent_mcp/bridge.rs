//! Parent-side listener for the Claudette MCP grandchild.
//!
//! Each persistent agent session owns one [`McpBridgeSession`], which:
//! - Binds a per-session local socket (Unix domain socket / Windows named pipe).
//! - Issues two bearer credentials: the full token (env var
//!   `CLAUDETTE_MCP_TOKEN`, given only to the MCP grandchild through its
//!   `--mcp-config` env block) and a hook credential (env var
//!   `CLAUDETTE_HOOK_TOKEN`, on the agent process env so hook commands can
//!   reach the bridge). Every child of the agent inherits the hook credential,
//!   so the listener accepts it for [`BridgePayload::HookEvent`] only.
//! - Spawns a tokio task that accepts grandchild connections and routes their
//!   [`BridgePayload`]s through a [`Sink`] to the Tauri app (DB writes, event
//!   emission).
//! - Releases the listener and unlinks the socket file on `Drop` — RAII so
//!   teardown is guaranteed even on panic.

use std::future::Future;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;

use interprocess::local_socket::tokio::{Stream, prelude::*};
use interprocess::local_socket::{GenericFilePath, GenericNamespaced, ListenerOptions, Name};
use rand::RngCore;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use crate::agent_mcp::protocol::{BridgePayload, BridgeRequest, BridgeResponse};

// Suppress unused-import warning on platforms where one branch of `name_for`
// isn't taken. The underscored `_` const consumes the imported type without
// keeping it visible (and stays out of any test-module-ordering lint).
#[cfg(unix)]
const _UNUSED_ON_UNIX: Option<GenericNamespaced> = None;
#[cfg(windows)]
const _UNUSED_ON_WINDOWS: Option<GenericFilePath> = None;

/// Implemented by the Tauri-side glue. The bridge listener calls this for
/// every authenticated request so the lib stays Tauri-free and unit-testable
/// against a mock implementation.
///
/// Boxed-future return rather than `async fn in trait` so generic listener
/// code can name the `Send` bound on the returned future without depending
/// on RPITIT-stable Send inference.
pub trait Sink: Send + Sync + 'static {
    fn handle(
        &self,
        payload: BridgePayload,
    ) -> Pin<Box<dyn Future<Output = BridgeResponse> + Send + '_>>;
}

/// Parameters used to launch the grandchild MCP server. The bridge owns the
/// socket address + credentials; the caller feeds `socket_addr` + `token` into
/// the `--mcp-config` env block so the Claude CLI passes them to the
/// grandchild, and `hook_token` into the agent process env for hook commands.
#[derive(Clone)]
pub struct BridgeHandle {
    /// Filesystem path (Unix) or namespaced name (Windows) of the local
    /// socket the grandchild should connect to.
    pub socket_addr: String,
    /// One-time bearer token that authenticates the grandchild for every
    /// payload kind. Never put it in a process env that tools inherit.
    pub token: String,
    /// One-time credential the bridge accepts only for
    /// [`BridgePayload::HookEvent`]. Safe to leave in the agent's env.
    pub hook_token: String,
}

impl std::fmt::Debug for BridgeHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BridgeHandle")
            .field("socket_addr", &self.socket_addr)
            .finish_non_exhaustive()
    }
}

/// A live MCP bridge listener. Drop to tear down.
pub struct McpBridgeSession {
    handle: BridgeHandle,
    cancel_tx: Option<oneshot::Sender<()>>,
    listener_task: Option<JoinHandle<()>>,
    /// On Unix we created a socket file we want to clean up. On Windows the
    /// named pipe disappears with the listener handle, so this is `None`.
    socket_file_path: Option<PathBuf>,
}

impl McpBridgeSession {
    pub fn handle(&self) -> &BridgeHandle {
        &self.handle
    }

    /// Spin up a listener bound to a fresh per-session socket and return a
    /// session handle. The `sink` is shared across all incoming connections.
    pub async fn start<S: Sink>(sink: Arc<S>) -> Result<Self, String> {
        let session_uuid = uuid::Uuid::new_v4().to_string();
        let token = generate_token();
        let hook_token = generate_token();
        let (socket_addr, socket_file_path) = make_socket_address(&session_uuid)?;
        let name = name_for(&socket_addr)?;

        let listener = ListenerOptions::new()
            .name(name)
            .create_tokio()
            .map_err(|e| format!("bind socket {socket_addr}: {e}"))?;

        let (cancel_tx, cancel_rx) = oneshot::channel::<()>();
        let credentials = Arc::new(Credentials {
            full: token.clone(),
            hook: hook_token.clone(),
        });
        let task_sink = Arc::clone(&sink);
        let listener_task = tokio::spawn(async move {
            run_listener(listener, credentials, task_sink, cancel_rx).await;
        });

        Ok(Self {
            handle: BridgeHandle {
                socket_addr,
                token,
                hook_token,
            },
            cancel_tx: Some(cancel_tx),
            listener_task: Some(listener_task),
            socket_file_path,
        })
    }
}

impl Drop for McpBridgeSession {
    fn drop(&mut self) {
        if let Some(tx) = self.cancel_tx.take() {
            let _ = tx.send(());
        }
        if let Some(task) = self.listener_task.take() {
            task.abort();
        }
        if let Some(path) = self.socket_file_path.take() {
            let _ = std::fs::remove_file(&path);
        }
    }
}

// ---------------------------------------------------------------------------
// Internals
// ---------------------------------------------------------------------------

fn generate_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Decide where to put the per-session socket. Unix: a short file in the
/// folder of [`socket_path`]. Windows: a namespaced pipe name (no fs entry).
fn make_socket_address(session_uuid: &str) -> Result<(String, Option<PathBuf>), String> {
    #[cfg(unix)]
    {
        let path = socket_path(&std::env::temp_dir(), session_uuid);
        if let Some(dir) = path.parent() {
            make_own_dir(dir).map_err(|e| format!("mkdir {}: {e}", dir.display()))?;
        }
        // Pre-clean any stale file (e.g. from a crashed parent).
        let _ = std::fs::remove_file(&path);
        let path_str = path
            .to_str()
            .ok_or_else(|| "socket path is not valid UTF-8".to_string())?
            .to_string();
        Ok((path_str, Some(path)))
    }
    #[cfg(windows)]
    {
        let name = format!("claudette-mcp-{session_uuid}");
        Ok((name, None))
    }
}

/// macOS takes 103 bytes for the path of a socket, Linux 107.
#[cfg(unix)]
const MAX_SOCKET_PATH: usize = 100;

/// `<temp>/cmcp-<uid>/<id>.sock`, or the same in `/tmp` when that is too long
/// for a socket. The folder and the first 8 characters of the UUID (32 bits
/// of randomness, plenty for per-process uniqueness) are short for the same
/// reason. Each user has a folder: `<temp>` may be shared by all of them.
#[cfg(unix)]
fn socket_path(temp: &Path, session_uuid: &str) -> PathBuf {
    // SAFETY: geteuid has no preconditions and cannot fail.
    let uid = unsafe { libc::geteuid() };
    let short_id: String = session_uuid.chars().take(8).collect();
    let name = format!("cmcp-{uid}/{short_id}.sock");
    let path = temp.join(&name);
    if path.as_os_str().len() > MAX_SOCKET_PATH {
        return Path::new("/tmp").join(name);
    }
    path
}

/// Create `dir` for its owner alone, or check that it is such a folder: in a
/// shared one like `/tmp` somebody else may have made it first. As
/// `documents::export` does for its own.
#[cfg(unix)]
fn make_own_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    let mut builder = std::fs::DirBuilder::new();
    let created = builder.recursive(true).mode(0o700).create(dir);
    // Not through a link.
    let meta = match std::fs::symlink_metadata(dir) {
        Ok(meta) => meta,
        Err(e) => return Err(created.err().unwrap_or(e)),
    };
    let refuse = |why| {
        Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            why,
        ))
    };
    if !meta.file_type().is_dir() {
        return refuse("not a plain folder");
    }
    // SAFETY: geteuid has no preconditions and cannot fail.
    if meta.uid() != unsafe { libc::geteuid() } {
        return refuse("owned by another user");
    }
    if meta.mode() & 0o777 != 0o700 {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Build a `Name` we can pass to listener / connect APIs.
fn name_for(addr: &str) -> Result<Name<'static>, String> {
    let owned = addr.to_string();
    #[cfg(unix)]
    {
        owned
            .to_fs_name::<GenericFilePath>()
            .map_err(|e| format!("fs name {addr}: {e}"))
    }
    #[cfg(windows)]
    {
        owned
            .to_ns_name::<GenericNamespaced>()
            .map_err(|e| format!("ns name {addr}: {e}"))
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = owned;
        Err("unsupported platform".into())
    }
}

/// The two credentials one bridge accepts.
struct Credentials {
    full: String,
    hook: String,
}

impl Credentials {
    /// Whether `token` may deliver `payload`. The full token may send
    /// anything. The hook credential may send only what the hook command
    /// sends; new payload kinds are denied to it until listed here.
    fn allows(&self, token: &str, payload: &BridgePayload) -> bool {
        if constant_time_eq(token, &self.full) {
            return true;
        }
        constant_time_eq(token, &self.hook) && matches!(payload, BridgePayload::HookEvent { .. })
    }

    /// Whether a line begins with one of the two. [`BridgeRequest`] has the
    /// token as its first field.
    fn begin(&self, line: &[u8]) -> bool {
        [&self.full, &self.hook].into_iter().any(|token| {
            let start = format!("{{\"token\":\"{token}\"");
            line.starts_with(start.as_bytes())
        })
    }
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

async fn run_listener<S: Sink>(
    listener: interprocess::local_socket::tokio::Listener,
    credentials: Arc<Credentials>,
    sink: Arc<S>,
    mut cancel_rx: oneshot::Receiver<()>,
) {
    loop {
        let conn = tokio::select! {
            _ = &mut cancel_rx => return,
            res = listener.accept() => match res {
                Ok(c) => c,
                Err(_) => return,
            },
        };
        let credentials = Arc::clone(&credentials);
        let sink = Arc::clone(&sink);
        tokio::spawn(async move {
            let _ = handle_connection(conn, &credentials, sink).await;
        });
    }
}

/// The longest request line of somebody who has not shown a token, as for
/// the socket of the CLI.
const MAX_LINE_BYTES: u64 = 1024 * 1024;
/// The same behind a token. A document has up to 5 MB, a character of it
/// takes up to six bytes in JSON, and an edit may carry the old and the new.
const MAX_LINE_BYTES_WITH_TOKEN: u64 = 64 * 1024 * 1024;

/// Read a request into `line`. `Ok(false)` when it is too long.
async fn read_line<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    line: &mut Vec<u8>,
    credentials: &Credentials,
) -> std::io::Result<bool> {
    line.clear();
    for most in [MAX_LINE_BYTES, MAX_LINE_BYTES_WITH_TOKEN] {
        let room = most - line.len() as u64;
        let read = (&mut *reader).take(room).read_until(b'\n', line).await?;
        if line.ends_with(b"\n") || (read as u64) < room {
            return Ok(true);
        }
        if !credentials.begin(line) {
            return Ok(false);
        }
    }
    Ok(false)
}

async fn handle_connection<S: Sink>(
    conn: Stream,
    credentials: &Credentials,
    sink: Arc<S>,
) -> std::io::Result<()> {
    let mut reader = BufReader::new(&conn);
    let mut writer = &conn;
    let mut line = Vec::new();

    loop {
        if !read_line(&mut reader, &mut line, credentials).await? {
            // What is left of it is not read, so nothing can follow.
            tracing::warn!(target: "claudette::mcp", "a request that is too long was refused");
            return Ok(());
        }
        if line.is_empty() {
            return Ok(()); // peer closed
        }

        let response = match serde_json::from_slice::<BridgeRequest>(&line) {
            Err(e) => BridgeResponse::err(format!("bad request: {e}")),
            Ok(req) if !credentials.allows(&req.token, &req.payload) => {
                BridgeResponse::err("unauthorized")
            }
            Ok(req) => sink.handle(req.payload).await,
        };

        let mut bytes = serde_json::to_vec(&response).unwrap_or_else(|_| b"{}".to_vec());
        bytes.push(b'\n');
        writer.write_all(&bytes).await?;
        writer.flush().await?;
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    struct CountingSink {
        count: AtomicU32,
        last_payload: tokio::sync::Mutex<Option<BridgePayload>>,
    }

    impl Sink for CountingSink {
        fn handle(
            &self,
            payload: BridgePayload,
        ) -> Pin<Box<dyn Future<Output = BridgeResponse> + Send + '_>> {
            Box::pin(async move {
                self.count.fetch_add(1, Ordering::SeqCst);
                *self.last_payload.lock().await = Some(payload);
                BridgeResponse::ok("att-test")
            })
        }
    }

    async fn connect_and_send(addr: &str, req: &BridgeRequest) -> BridgeResponse {
        let name = name_for(addr).unwrap();
        let conn = Stream::connect(name).await.expect("connect");
        let mut reader = BufReader::new(&conn);
        let mut writer = &conn;
        let mut bytes = serde_json::to_vec(req).unwrap();
        bytes.push(b'\n');
        writer.write_all(&bytes).await.unwrap();
        writer.flush().await.unwrap();

        let mut line = String::new();
        reader.read_line(&mut line).await.unwrap();
        serde_json::from_str(line.trim()).unwrap()
    }

    #[tokio::test]
    async fn bridge_round_trip_with_valid_token() {
        let sink = Arc::new(CountingSink {
            count: AtomicU32::new(0),
            last_payload: tokio::sync::Mutex::new(None),
        });
        let session = McpBridgeSession::start(Arc::clone(&sink)).await.unwrap();
        let handle = session.handle().clone();

        let req = BridgeRequest {
            token: handle.token.clone(),
            payload: BridgePayload::SendAttachment {
                file_path: "/tmp/x.png".into(),
                media_type: "image/png".into(),
                caption: None,
            },
        };
        let resp = connect_and_send(&handle.socket_addr, &req).await;
        assert!(resp.ok, "{resp:?}");
        assert_eq!(resp.attachment_id.as_deref(), Some("att-test"));
        assert_eq!(sink.count.load(Ordering::SeqCst), 1);

        let path_opt = session.socket_file_path.clone();
        drop(session);
        if let Some(p) = path_opt {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            assert!(!p.exists(), "socket file should be unlinked on Drop");
        }
    }

    #[tokio::test]
    async fn bridge_rejects_bad_token() {
        let sink = Arc::new(CountingSink {
            count: AtomicU32::new(0),
            last_payload: tokio::sync::Mutex::new(None),
        });
        let session = McpBridgeSession::start(Arc::clone(&sink)).await.unwrap();
        let handle = session.handle().clone();

        let req = BridgeRequest {
            token: "wrong-token".into(),
            payload: BridgePayload::SendAttachment {
                file_path: "/tmp/x.png".into(),
                media_type: "image/png".into(),
                caption: None,
            },
        };
        let resp = connect_and_send(&handle.socket_addr, &req).await;
        assert!(!resp.ok);
        assert_eq!(resp.error.as_deref(), Some("unauthorized"));
        assert_eq!(sink.count.load(Ordering::SeqCst), 0);
    }

    fn counting_sink() -> Arc<CountingSink> {
        Arc::new(CountingSink {
            count: AtomicU32::new(0),
            last_payload: tokio::sync::Mutex::new(None),
        })
    }

    /// One sample of every payload kind except `HookEvent`. The exhaustive
    /// match makes a new variant fail to compile here until someone decides
    /// whether the hook credential may send it.
    fn non_hook_payloads() -> Vec<BridgePayload> {
        use crate::agent_mcp::tools::documents::{
            DocCreateArgs, DocEditArgs, DocGetArgs, DocReplaceArgs, DocSearchArgs,
            DocUpdateMetaArgs, DocVersionsArgs,
        };
        use crate::agent_mcp::tools::progress::{ProgressReport, ReportKind};
        let all = vec![
            BridgePayload::SendAttachment {
                file_path: "/tmp/x.png".into(),
                media_type: "image/png".into(),
                caption: None,
            },
            BridgePayload::ScheduleWakeup {
                delay_seconds: Some(60),
                fire_at: None,
                prompt: "p".into(),
                reason: None,
            },
            BridgePayload::CronCreate {
                name: None,
                cron_expr: "* * * * *".into(),
                prompt: "p".into(),
                recurring: true,
            },
            BridgePayload::CronList,
            BridgePayload::CronDelete { id: "r".into() },
            BridgePayload::Monitor {
                task_id: "t".into(),
                until: None,
            },
            BridgePayload::ReportAgentProgress {
                report: ProgressReport {
                    run_id: "r".into(),
                    kind: ReportKind::Result,
                    summary: "s".into(),
                },
            },
            BridgePayload::AskUser {
                questions: serde_json::json!([]),
            },
            BridgePayload::RequestReview {
                summary: "s".into(),
                detail: None,
                options: None,
            },
            BridgePayload::PresentConclusion {
                title: None,
                summary: "s".into(),
                artifacts: None,
            },
            BridgePayload::DocSearch(DocSearchArgs::default()),
            BridgePayload::DocGuide,
            BridgePayload::DocCreate(DocCreateArgs {
                title: "t".into(),
                html: "<p>x</p>".into(),
                description: None,
                tags: vec![],
            }),
            BridgePayload::DocEdit(DocEditArgs {
                id: "d".into(),
                base_version: 1,
                edits: vec![],
                change_summary: "s".into(),
            }),
            BridgePayload::DocReplace(DocReplaceArgs {
                id: "d".into(),
                base_version: 1,
                html: "<p>y</p>".into(),
                change_summary: "s".into(),
            }),
            BridgePayload::DocGet(DocGetArgs {
                id: "d".into(),
                version: None,
                offset: None,
                max_bytes: None,
            }),
            BridgePayload::DocVersions(DocVersionsArgs { id: "d".into() }),
            BridgePayload::DocUpdateMeta(DocUpdateMetaArgs {
                id: "d".into(),
                title: None,
                description: None,
                tags: None,
                ..Default::default()
            }),
            BridgePayload::FactoryToolList,
            BridgePayload::ProposeFactory {
                arguments: serde_json::json!({}),
            },
            BridgePayload::FactoryTool {
                name: "task_list".into(),
                arguments: serde_json::json!({}),
            },
        ];
        for payload in &all {
            match payload {
                BridgePayload::HookEvent { .. } => unreachable!("hook payload in non-hook list"),
                BridgePayload::SendAttachment { .. }
                | BridgePayload::ScheduleWakeup { .. }
                | BridgePayload::CronCreate { .. }
                | BridgePayload::CronList
                | BridgePayload::CronDelete { .. }
                | BridgePayload::Monitor { .. }
                | BridgePayload::ReportAgentProgress { .. }
                | BridgePayload::AskUser { .. }
                | BridgePayload::RequestReview { .. }
                | BridgePayload::PresentConclusion { .. }
                | BridgePayload::DocSearch(_)
                | BridgePayload::DocGuide
                | BridgePayload::DocCreate(_)
                | BridgePayload::DocEdit(_)
                | BridgePayload::DocReplace(_)
                | BridgePayload::DocGet(_)
                | BridgePayload::DocVersions(_)
                | BridgePayload::DocUpdateMeta(_)
                | BridgePayload::FactoryToolList
                | BridgePayload::ProposeFactory { .. }
                | BridgePayload::FactoryTool { .. } => {}
            }
        }
        all
    }

    fn kind(payload: &BridgePayload) -> String {
        serde_json::to_value(payload).unwrap()["kind"]
            .as_str()
            .unwrap()
            .to_string()
    }

    #[tokio::test]
    async fn hook_credential_is_rejected_for_every_non_hook_payload() {
        let sink = counting_sink();
        let session = McpBridgeSession::start(Arc::clone(&sink)).await.unwrap();
        let handle = session.handle().clone();
        let payloads = non_hook_payloads();
        assert_eq!(payloads.len(), 21);

        for payload in payloads {
            let kind = kind(&payload);
            let req = BridgeRequest {
                token: handle.hook_token.clone(),
                payload,
            };
            let resp = connect_and_send(&handle.socket_addr, &req).await;
            assert!(!resp.ok, "hook credential sent {kind}");
            assert_eq!(resp.error.as_deref(), Some("unauthorized"), "{kind}");
        }
        assert_eq!(sink.count.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn hook_credential_delivers_hook_events() {
        let sink = counting_sink();
        let session = McpBridgeSession::start(Arc::clone(&sink)).await.unwrap();
        let handle = session.handle().clone();

        let req = BridgeRequest {
            token: handle.hook_token.clone(),
            payload: BridgePayload::HookEvent {
                input: serde_json::json!({"hook_event_name": "SubagentStart", "agent_id": "a"}),
            },
        };
        let resp = connect_and_send(&handle.socket_addr, &req).await;
        assert!(resp.ok, "{resp:?}");
        assert_eq!(sink.count.load(Ordering::SeqCst), 1);
        assert!(matches!(
            sink.last_payload.lock().await.as_ref(),
            Some(BridgePayload::HookEvent { .. })
        ));
    }

    #[tokio::test]
    async fn full_token_delivers_every_payload_kind() {
        let sink = counting_sink();
        let session = McpBridgeSession::start(Arc::clone(&sink)).await.unwrap();
        let handle = session.handle().clone();
        assert_ne!(handle.token, handle.hook_token);

        let mut payloads = non_hook_payloads();
        payloads.push(BridgePayload::HookEvent {
            input: serde_json::json!({}),
        });
        let sent = payloads.len() as u32;
        for payload in payloads {
            let kind = kind(&payload);
            let req = BridgeRequest {
                token: handle.token.clone(),
                payload,
            };
            let resp = connect_and_send(&handle.socket_addr, &req).await;
            assert!(resp.ok, "full token refused {kind}: {resp:?}");
        }
        assert_eq!(sink.count.load(Ordering::SeqCst), sent);
    }

    #[test]
    fn constant_time_eq_matches_only_identical_strings() {
        assert!(constant_time_eq("abc", "abc"));
        assert!(!constant_time_eq("abc", "abd"));
        assert!(!constant_time_eq("abc", "ab"));
        assert!(!constant_time_eq("", "a"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn the_socket_is_in_a_folder_of_its_owner() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let session = McpBridgeSession::start(counting_sink()).await.unwrap();
        let path = session.socket_file_path.clone().unwrap();
        let meta = std::fs::symlink_metadata(path.parent().unwrap()).unwrap();
        assert_eq!(meta.permissions().mode() & 0o777, 0o700);
        // SAFETY: geteuid has no preconditions and cannot fail.
        assert_eq!(meta.uid(), unsafe { libc::geteuid() });
        assert!(path.as_os_str().len() <= 100, "{}", path.display());
    }

    #[cfg(unix)]
    #[test]
    fn the_path_of_a_socket_is_never_too_long() {
        let id = uuid::Uuid::new_v4().to_string();
        let mac = "/var/folders/zz/zyxvpxvq6csfxvn_n0000000000000/T/";
        let path = socket_path(Path::new(mac), &id);
        assert!(path.starts_with(mac) && path.as_os_str().len() <= 100);
        let long = format!("/var/{}/T", "a-long-name/".repeat(8));
        let path = socket_path(Path::new(&long), &id);
        assert!(path.starts_with("/tmp"), "{}", path.display());
        assert!(path.as_os_str().len() <= 100);
    }

    #[cfg(unix)]
    #[test]
    fn only_a_folder_of_its_own_is_used() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let mode = |dir: &Path| std::fs::metadata(dir).unwrap().permissions().mode() & 0o777;
        let dir = temp.path().join("new");
        make_own_dir(&dir).unwrap();
        assert_eq!(mode(&dir), 0o700);
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
        make_own_dir(&dir).unwrap();
        assert_eq!(mode(&dir), 0o700);

        let link = temp.path().join("link");
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        assert!(make_own_dir(&link).is_err());
        let file = temp.path().join("file");
        std::fs::write(&file, "").unwrap();
        assert!(make_own_dir(&file).is_err());
        // SAFETY: geteuid has no preconditions and cannot fail.
        if unsafe { libc::geteuid() } != 0 {
            assert!(make_own_dir(Path::new("/")).is_err());
        }
    }

    /// Nobody knows yet whether it may send at all.
    #[tokio::test]
    async fn an_endless_line_without_the_token_is_cut_off() {
        let sink = counting_sink();
        let session = McpBridgeSession::start(Arc::clone(&sink)).await.unwrap();
        let addr = session.handle().socket_addr.clone();
        let soon = std::time::Duration::from_secs(5);
        for start in ["", "{\"token\":\"wrong\",\"payload\":\""] {
            let conn = Stream::connect(name_for(&addr).unwrap()).await.unwrap();
            let (mut reader, mut writer) = (BufReader::new(&conn), &conn);
            let send = async {
                writer.write_all(start.as_bytes()).await?;
                writer.write_all(&vec![b'x'; 3 << 20]).await?;
                writer.flush().await
            };
            // It may be closed while this is still written.
            let _ = tokio::time::timeout(soon, send).await.expect("stuck");
            let mut answer = String::new();
            let read = tokio::time::timeout(soon, reader.read_line(&mut answer));
            let _ = read.await.expect("it waits for the end of the line");
        }
        assert_eq!(sink.count.load(Ordering::SeqCst), 0);
    }

    /// Documents and the results of tools are large.
    #[tokio::test]
    async fn a_large_request_with_a_token_arrives() {
        let sink = counting_sink();
        let session = McpBridgeSession::start(Arc::clone(&sink)).await.unwrap();
        let handle = session.handle().clone();
        for token in [&handle.token, &handle.hook_token] {
            let req = BridgeRequest {
                token: token.clone(),
                payload: BridgePayload::HookEvent {
                    input: serde_json::json!({ "tool_response": "\n".repeat(5 << 20) }),
                },
            };
            let resp = connect_and_send(&handle.socket_addr, &req).await;
            assert!(resp.ok, "{resp:?}");
        }
        assert_eq!(sink.count.load(Ordering::SeqCst), 2);
    }
}
