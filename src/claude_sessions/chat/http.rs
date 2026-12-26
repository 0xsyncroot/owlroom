//! Where Claude's HTTP hooks arrive: one listener on this machine's loopback
//! address for the whole app.
//!
//! It is as small as it can be, because every program on this machine and
//! every website in its browser can reach it. It answers exactly one kind of
//! request, `POST` on one of two paths with a token that a running session has
//! for that path, and has a limit for everything. The token is given to Claude in its environment
//! only.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpSocket, TcpStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};
use tokio::time::timeout;

use super::super::hook::Hook;

/// Holds the session's token in Claude's environment.
pub(super) const ENV_AUTH: &str = "OWLROOM_CHAT_HOOK_AUTH";
/// Where the hooks of a chat arrive.
pub(super) const PATH: &str = "/claude-hook";
/// Where the tool of a lead is.
pub(in super::super) const LEAD_PATH: &str = "/lead";
const PATHS: [&str; 2] = [PATH, LEAD_PATH];
const MAX_HEAD: usize = 16 * 1024;
const MAX_BODY: usize = 8 << 20;
/// Connections at once that have not shown a token yet. The next one waits
/// until one of them has, or runs out of time.
const MAX_STRANGERS: usize = 32;
/// Connections of one session. An open question holds one.
const MAX_OF_SESSION: usize = 64;
const HEAD_WAIT: Duration = Duration::from_secs(5);
const BODY_WAIT: Duration = Duration::from_secs(10);

/// What a session does with its hooks.
pub(in super::super) trait Receiver: Send + Sync {
    /// Must return quickly: Claude waits.
    fn receive(&self, note: Value) -> Reply;
}

pub(in super::super) enum Reply {
    /// Nothing to say to a hook.
    Now,
    With(Value),
    /// Nothing to say to a message that asks nothing.
    Noted,
    /// Once somebody has answered.
    Later {
        answer: oneshot::Receiver<Value>,
        /// Claude hung up before.
        gone: Box<dyn FnOnce() + Send>,
    },
}

#[derive(Clone)]
struct Session {
    path: &'static str,
    receiver: Arc<dyn Receiver>,
    places: Arc<Semaphore>,
}

type Receivers = HashMap<[u8; 32], Session>;

fn receivers() -> MutexGuard<'static, Receivers> {
    static RECEIVERS: OnceLock<Mutex<Receivers>> = OnceLock::new();
    let receivers = RECEIVERS.get_or_init(Mutex::default);
    receivers.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Looked up by its hash, so the time it takes says nothing about it.
fn key_of(token: &[u8]) -> [u8; 32] {
    Sha256::digest(token).into()
}

/// The token of one run. It is good until this is dropped.
pub(in super::super) struct Pass {
    pub token: String,
}

impl Pass {
    /// Good for `path` only.
    pub(in super::super) fn new(path: &'static str, receiver: Arc<dyn Receiver>) -> Self {
        let token = hex::encode(rand::random::<[u8; 32]>());
        let session = Session {
            path,
            receiver,
            places: Arc::new(Semaphore::new(MAX_OF_SESSION)),
        };
        receivers().insert(key_of(token.as_bytes()), session);
        Self { token }
    }
}

impl Drop for Pass {
    fn drop(&mut self) {
        let receiver = receivers().remove(&key_of(self.token.as_bytes()));
        // Not under the lock: it may own more than we know.
        drop(receiver);
    }
}

/// The port of the listener, which starts with the first call. `None` when
/// it can't: the chat then works from the transcript alone.
pub(in super::super) fn port() -> Option<u16> {
    static PORT: OnceLock<Option<u16>> = OnceLock::new();
    *PORT.get_or_init(|| match start() {
        Ok(port) => Some(port),
        Err(e) => {
            tracing::warn!(target: "owlroom::pty", "no live chat: {e}");
            None
        }
    })
}

/// Claude waits this long for an answer to a question: 23 days. A timer of
/// its can't do more than 24.8, and its question in the terminal stays.
const ASK_WAIT_SECS: u64 = 23 * 24 * 60 * 60;
/// The text on the screen must not wait for us.
const SHOW_WAIT_SECS: u64 = 2;
/// Longer than a session that rests needs to begin again.
const WAKE_WAIT_SECS: u64 = 60;
const MESSAGE_TOOL: &str = "SendMessage";

/// The hooks for `--settings`. None when nothing would hear them.
pub(in super::super) fn hooks() -> Vec<Hook> {
    let Some(port) = port() else {
        return Vec::new();
    };
    let on = |event, secs| Hook {
        event,
        tools: None,
        run: hook(port, secs),
    };
    vec![
        on("MessageDisplay", SHOW_WAIT_SECS),
        on("PermissionRequest", ASK_WAIT_SECS),
        on("PostToolUse", SHOW_WAIT_SECS),
        on("PostToolUseFailure", SHOW_WAIT_SECS),
        Hook {
            event: "PreToolUse",
            tools: Some(MESSAGE_TOOL.to_string()),
            run: hook(port, WAKE_WAIT_SECS),
        },
    ]
}

/// Whether [`hooks`] are in these arguments.
pub(super) fn is_in(args: &[std::ffi::OsString]) -> bool {
    args.iter()
        .any(|arg| arg.to_string_lossy().contains(ENV_AUTH))
}

fn hook(port: u16, timeout_secs: u64) -> Value {
    json!({
        "type": "http",
        "url": format!("http://127.0.0.1:{port}{PATH}"),
        "headers": { "Authorization": format!("Bearer ${ENV_AUTH}") },
        "allowedEnvVars": [ENV_AUTH],
        "timeout": timeout_secs,
    })
}

/// On a thread of its own: it outlives any one runtime.
fn start() -> std::io::Result<u16> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let listener = {
        let _in = runtime.enter();
        listen()?
    };
    let port = listener.local_addr()?.port();
    std::thread::Builder::new()
        .name("claude-chat-hooks".into())
        .spawn(move || {
            runtime.block_on(serve(listener, port));
        })?;
    Ok(port)
}

fn listen() -> std::io::Result<TcpListener> {
    let socket = TcpSocket::new_v4()?;
    #[cfg(windows)]
    keep_port(&socket)?;
    socket.bind(([127, 0, 0, 1], 0).into())?;
    socket.listen(128)
}

/// On Windows another program could listen on the same port and get the
/// tokens.
#[cfg(windows)]
fn keep_port(socket: &TcpSocket) -> std::io::Result<()> {
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::Networking::WinSock::{SO_EXCLUSIVEADDRUSE, SOL_SOCKET, setsockopt};
    let on = 1i32.to_ne_bytes();
    // SAFETY: the socket is open, and `on` is as long as we say.
    let failed = unsafe {
        setsockopt(
            socket.as_raw_socket() as usize,
            SOL_SOCKET,
            SO_EXCLUSIVEADDRUSE,
            on.as_ptr(),
            on.len() as i32,
        )
    };
    match failed {
        0 => Ok(()),
        _ => Err(std::io::Error::last_os_error()),
    }
}

async fn serve(listener: TcpListener, port: u16) {
    let strangers = Arc::new(Semaphore::new(MAX_STRANGERS));
    loop {
        let Ok(place) = strangers.clone().acquire_owned().await else {
            return;
        };
        let Ok((stream, _)) = listener.accept().await else {
            // Such as too many open files.
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        tokio::spawn(answer(stream, port, place));
    }
}

/// `None`: the connection broke.
async fn answer(mut stream: TcpStream, port: u16, place: OwnedSemaphorePermit) -> Option<()> {
    let (head, body) = match read_head(&mut stream, port).await? {
        Ok(head) => head,
        Err(status) => return respond(&mut stream, status, None).await,
    };
    let Ok(_place) = head.session.places.try_acquire_owned() else {
        return respond(&mut stream, "503 Service Unavailable", None).await;
    };
    drop(place);
    let reply = match read_note(&mut stream, head.length, body).await? {
        Ok(note) => head.session.receiver.receive(note),
        Err(status) => return respond(&mut stream, status, None).await,
    };
    let body = match reply {
        Reply::Now => json!({}),
        Reply::With(body) => body,
        Reply::Noted => return respond(&mut stream, "202 Accepted", None).await,
        Reply::Later { answer, gone } => {
            tokio::select! {
                biased;
                // Without an answer Claude's own question stays.
                body = answer => body.unwrap_or_else(|_| json!({})),
                () = hung_up(&mut stream) => {
                    gone();
                    return None;
                }
            }
        }
    };
    respond(&mut stream, "200 OK", Some(body)).await
}

/// Claude sends nothing more on this connection until it ends it.
async fn hung_up(stream: &mut TcpStream) {
    let _ = stream.read(&mut [0; 16]).await;
}

async fn respond(stream: &mut TcpStream, status: &str, body: Option<Value>) -> Option<()> {
    let body = body.map(|body| body.to_string()).unwrap_or_default();
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    let write = async {
        stream.write_all((head + &body).as_bytes()).await?;
        stream.shutdown().await
    };
    timeout(BODY_WAIT, write).await.ok()?.ok()
}

const BAD: &str = "400 Bad Request";
const TOO_SLOW: &str = "408 Request Timeout";
const TOO_LARGE: &str = "413 Content Too Large";

/// The head, and what came behind it already.
async fn read_head(
    stream: &mut TcpStream,
    port: u16,
) -> Option<Result<(Head, Vec<u8>), &'static str>> {
    let (head, body) = match timeout(HEAD_WAIT, read_to_empty_line(stream)).await {
        Ok(head) => match head? {
            Some(head) => head,
            None => return Some(Err("431 Request Header Fields Too Large")),
        },
        Err(_) => return Some(Err(TOO_SLOW)),
    };
    Some(check_head(&head, port).map(|head| (head, body)))
}

async fn read_note(
    stream: &mut TcpStream,
    length: usize,
    mut body: Vec<u8>,
) -> Option<Result<Value, &'static str>> {
    if length > MAX_BODY {
        return Some(Err(TOO_LARGE));
    }
    let Some(missing) = length.checked_sub(body.len()) else {
        return Some(Err(BAD));
    };
    let mut rest = vec![0; missing];
    match timeout(BODY_WAIT, stream.read_exact(&mut rest)).await {
        Ok(read) => read.ok()?,
        Err(_) => return Some(Err(TOO_SLOW)),
    };
    body.append(&mut rest);
    Some(serde_json::from_slice(&body).map_err(|_| BAD))
}

/// Everything up to the empty line, and what came behind it already.
/// `Some(None)` when it is too long.
async fn read_to_empty_line(stream: &mut TcpStream) -> Option<Option<(Vec<u8>, Vec<u8>)>> {
    const END: &[u8] = b"\r\n\r\n";
    let mut head: Vec<u8> = Vec::with_capacity(1024);
    loop {
        let known = head.len().saturating_sub(END.len() - 1);
        if stream.read_buf(&mut head).await.ok()? == 0 {
            return None;
        }
        let found = head[known..].windows(END.len()).position(|w| w == END);
        let end = found.map(|at| known + at);
        if end.unwrap_or(head.len()) > MAX_HEAD {
            return Some(None);
        }
        if let Some(end) = end {
            let body = head.split_off(end + END.len());
            head.truncate(end);
            return Some(Some((head, body)));
        }
    }
}

struct Head {
    session: Session,
    length: usize,
}

fn check_head(head: &[u8], port: u16) -> Result<Head, &'static str> {
    let head = std::str::from_utf8(head).map_err(|_| BAD)?;
    let mut lines = head.split("\r\n");
    let first = lines.next().unwrap_or_default();
    let path = match first.split(' ').collect::<Vec<_>>()[..] {
        ["POST", path, "HTTP/1.1" | "HTTP/1.0"] if PATHS.contains(&path) => path,
        ["POST", _, "HTTP/1.1" | "HTTP/1.0"] => return Err("404 Not Found"),
        [_, _, "HTTP/1.1" | "HTTP/1.0"] => return Err("405 Method Not Allowed"),
        _ => return Err(BAD),
    };
    let (mut host, mut token, mut length) = (None, None, None);
    for line in lines {
        let (name, value) = line.split_once(':').ok_or(BAD)?;
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(BAD);
        }
        let value = value.trim_matches([' ', '\t']);
        let twice = match name.to_ascii_lowercase().as_str() {
            // Only a browser sends it.
            "origin" => return Err("403 Forbidden"),
            "transfer-encoding" => return Err("411 Length Required"),
            "host" => host.replace(value),
            "authorization" => token.replace(value),
            "content-length" => length.replace(value),
            _ => None,
        };
        if twice.is_some() {
            return Err(BAD);
        }
    }
    // A website may have its own name point here.
    let here = format!(":{port}");
    let name = host.and_then(|host| host.strip_suffix(&here));
    if !matches!(name, Some("127.0.0.1" | "localhost")) {
        return Err("403 Forbidden");
    }
    let token = token.and_then(|token| token.strip_prefix("Bearer "));
    let key = key_of(token.unwrap_or_default().as_bytes());
    let session = receivers().get(&key).cloned();
    let session = session.filter(|session| session.path == path);
    let session = session.ok_or("401 Unauthorized")?;
    let length = length.ok_or("411 Length Required")?;
    if length.is_empty() || !length.bytes().all(|b| b.is_ascii_digit()) {
        return Err(BAD);
    }
    Ok(Head {
        session,
        length: length.parse().map_err(|_| TOO_LARGE)?,
    })
}

#[cfg(test)]
#[path = "http_tests.rs"]
mod tests;
