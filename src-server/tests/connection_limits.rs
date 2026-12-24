//! What ends with a connection, when one ends that nobody closed, and how
//! much one client may ask for at once.

mod common;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use claudette::claude_sessions::{OutSink, Viewer};
use claudette::rpc::RpcError;
use claudette::transport::Transport;
use claudette::transport::ws::{Timeouts, WebSocketTransport};
use claudette_server::Liveness;
use claudette_server::host::RpcHost;
use common::{Server, call, request};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, broadcast};

/// Holds every call until it is let through.
struct SlowHost {
    calls: Mutex<Vec<String>>,
    left: Mutex<Vec<String>>,
    open: Semaphore,
    events: broadcast::Sender<Value>,
}

impl SlowHost {
    fn new(open: usize) -> Arc<Self> {
        Arc::new(Self {
            calls: Mutex::default(),
            left: Mutex::default(),
            open: Semaphore::new(open),
            events: broadcast::channel(16).0,
        })
    }

    fn calls(&self) -> usize {
        self.calls.lock().unwrap().len()
    }

    fn left(&self) -> usize {
        self.left.lock().unwrap().len()
    }

    async fn call(&self, method: &str) -> Result<Value, RpcError> {
        self.calls.lock().unwrap().push(method.to_string());
        self.open.acquire().await.unwrap().forget();
        Ok(json!(method))
    }
}

#[async_trait::async_trait]
impl RpcHost for SlowHost {
    async fn dispatch(&self, method: &str, _: Value) -> Result<Value, String> {
        Ok(json!(method))
    }

    async fn dispatch_as(&self, method: &str, _: Value, _: Viewer) -> Result<Value, RpcError> {
        self.call(method).await
    }

    async fn claude_call(
        &self,
        method: &str,
        _: Value,
        _: Viewer,
        _: OutSink,
    ) -> Result<Value, RpcError> {
        self.call(method).await
    }

    async fn viewer_left(&self, viewer_id: &str) {
        self.left.lock().unwrap().push(viewer_id.to_string());
    }

    fn subscribe(&self) -> broadcast::Receiver<Value> {
        self.events.subscribe()
    }
}

async fn until(what: &str, ready: impl Fn() -> bool) {
    let wait = async {
        while !ready() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    let waited = tokio::time::timeout(Duration::from_secs(10), wait).await;
    waited.unwrap_or_else(|_| panic!("never: {what}"));
}

/// Three calls that run one after the other; the first one is running.
async fn queue(host: &SlowHost, client: &Arc<WebSocketTransport>) {
    for _ in 0..3 {
        let client = client.clone();
        tokio::spawn(async move {
            let params = json!({"chat_session_id": "a", "data": "x"});
            let _ = client
                .send(json!({"method": "write_claude_session", "params": params}))
                .await;
        });
    }
    until("first call", || host.calls() == 1).await;
    // So that the others are waiting for their turn.
    tokio::time::sleep(Duration::from_millis(200)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_that_waited_runs_after_the_connection_ended() {
    let host = SlowHost::new(0);
    let server = Server::start(host.clone()).await;
    let client = server.connect().await;
    let auth = client.authenticate_pairing(&server.pairing_token, "laptop");
    let token = auth.await.unwrap().session_token.unwrap();

    // The person quits.
    let client = Arc::new(client);
    queue(&host, &client).await;
    client.close().await.unwrap();
    until("end", || host.left() == 1).await;
    host.open.add_permits(10);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(host.calls(), 1);

    // The pairing ends, from another connection.
    host.open.forget_permits(100);
    host.calls.lock().unwrap().clear();
    let first = Arc::new(server.connect().await);
    first.authenticate_session(&token).await.unwrap();
    let second = server.connect().await;
    second.authenticate_session(&token).await.unwrap();
    queue(&host, &first).await;
    let answer = call(&second, "revoke_session", json!({})).await;
    assert_eq!(answer, json!({"revoked": true}));
    until("end", || host.left() == 3).await;
    host.open.add_permits(10);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(host.calls(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_so_many_requests_wait_at_once() {
    let host = SlowHost::new(0);
    let server = Server::start(host.clone()).await;
    let client = Arc::new(server.pair("laptop").await);
    let mut asked = tokio::task::JoinSet::new();
    for _ in 0..300 {
        let client = client.clone();
        asked.spawn(async move { request(&client, "list_repositories", json!({})).await });
    }
    // Those above the limit are answered at once, the rest go on.
    for _ in 0..300 - 256 {
        let answer = tokio::time::timeout(Duration::from_secs(5), asked.join_next()).await;
        let refused = answer.expect("nothing is refused").unwrap().unwrap();
        assert_eq!(refused.unwrap_err(), "Too many requests at once");
    }
    until("calls", || host.calls() == 256).await;
    host.open.add_permits(1000);
    while let Some(answer) = asked.join_next().await {
        assert_eq!(answer.unwrap(), Ok(json!("list_repositories")));
    }
    call(&client, "list_repositories", json!({})).await;
}

/// A refused key would be missing in the middle of what was typed.
#[tokio::test(flavor = "multi_thread")]
async fn no_key_is_refused_while_a_session_opens() {
    let host = SlowHost::new(0);
    let server = Server::start(host.clone()).await;
    let client = Arc::new(server.pair("laptop").await);
    let mut asked = tokio::task::JoinSet::new();
    for _ in 0..1000 {
        let client = client.clone();
        let session = json!({"chat_session_id": "a"});
        asked.spawn(async move { request(&client, "write_claude_session", session).await });
    }
    until("a key", || host.calls() == 1).await;
    host.open.add_permits(1000);
    while let Some(answer) = asked.join_next().await {
        answer.unwrap().unwrap();
    }
    assert_eq!(host.calls(), 1000);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_prompt_takes_the_largest_file_but_not_any_number() {
    let host = SlowHost::new(1000);
    let server = Server::start(host.clone()).await;
    let client = server.pair("laptop").await;
    let send = async |files: usize, bytes: usize| {
        let file = json!({"filename": "a.pdf", "data_base64": "A".repeat(bytes / 3 * 4)});
        let params = json!({"chat_session_id": "a", "attachments": vec![file; files]});
        request(&client, "send_chat_message", params).await
    };
    // What the app lets a person attach.
    send(1, 20 << 20).await.unwrap();
    send(5, 1 << 20).await.unwrap();
    let refused = send(11, 3).await.unwrap_err();
    assert_eq!(refused, "Attach at most 10 files with 45 MB in all");
    assert_eq!(host.calls(), 2);
    // Larger than any request: told here, and the connection stays.
    let params = json!({"data": "A".repeat(65 << 20)});
    let sent = client.send(json!({"method": "x", "params": params})).await;
    assert!(sent.unwrap_err().starts_with("Too large to send"));
    send(1, 3).await.unwrap();
    assert_eq!(host.calls(), 3);
}

/// Before it is known who is there, a request has no reason to be large.
#[tokio::test(flavor = "multi_thread")]
async fn a_stranger_sends_little() {
    let host = SlowHost::new(1000);
    let server = Server::start(host.clone()).await;
    let ask = async |client: &WebSocketTransport, bytes: usize| {
        let params = json!({"data": "A".repeat(bytes)});
        client.send(json!({"method": "x", "params": params})).await
    };
    let stranger = server.connect().await;
    let told = ask(&stranger, 1000).await.unwrap();
    assert_eq!(told["error"]["message"], "Must authenticate first");
    // Nobody reads it, so nobody answers.
    let answer = tokio::time::timeout(Duration::from_secs(20), ask(&stranger, 1 << 20)).await;
    let answer = answer
        .expect("still there")
        .map(|a| a["error"]["message"].to_string());
    let closed = |why: &String| why.contains("Connection closed");
    assert!(
        answer.as_ref().is_ok_and(closed) || answer.is_err(),
        "{answer:?}"
    );
    // It is no limit on what is said afterwards.
    let client = server.pair("laptop").await;
    for _ in 0..3 {
        ask(&client, 1 << 20).await.unwrap();
    }
}

/// Whether the server has closed `stream`, on which nothing was sent.
async fn is_closed(stream: &mut TcpStream) -> bool {
    let mut byte = [0];
    let read = tokio::time::timeout(Duration::from_millis(1), stream.read(&mut byte));
    matches!(read.await, Ok(Ok(0) | Err(_)))
}

/// Whoever says nothing does not take the place of those who belong here.
#[tokio::test(flavor = "multi_thread")]
async fn strangers_do_not_use_up_the_connections() {
    let host = SlowHost::new(1000);
    let server = Server::start(host.clone()).await;
    let member = server.pair("laptop").await;
    let mut strangers = Vec::new();
    for _ in 0..300 {
        let stream = TcpStream::connect(("127.0.0.1", server.handle.port)).await;
        strangers.push(stream.unwrap());
    }
    // Well before their time to authenticate is over.
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let open = loop {
        let mut open = Vec::new();
        for stream in &mut strangers {
            open.push(!is_closed(stream).await);
        }
        let count = open.iter().filter(|open| **open).count();
        if count == 128 {
            break open;
        }
        assert!(std::time::Instant::now() < deadline, "{count} are open");
    };
    // Those that waited longest had to go.
    assert!(open[300 - 128..].iter().all(|open| *open));

    // Somebody new still gets in, and nobody who was in is out.
    let new = tokio::time::timeout(Duration::from_secs(5), server.pair("new"));
    let new = new.await.expect("there is no room");
    call(&new, "list_repositories", json!({})).await;
    call(&member, "list_repositories", json!({})).await;
}

/// An office behind one address, at nine o'clock.
#[tokio::test(flavor = "multi_thread")]
async fn a_whole_office_joins_in_the_same_second() {
    let server = Arc::new(Server::start(SlowHost::new(10_000)).await);
    let mut joining = tokio::task::JoinSet::new();
    for person in 0..50 {
        let server = server.clone();
        joining.spawn(async move { server.pair(&format!("person {person}")).await });
    }
    let mut members = Vec::new();
    while let Some(joined) = joining.join_next().await {
        members.push(joined.expect("somebody was left out"));
    }
    // More than there is room for, had they not said who they are.
    let mut more = Vec::new();
    for person in 0..150 {
        more.push(server.pair(&format!("later {person}")).await);
    }
    members.append(&mut more);
    for member in &members {
        call(member, "list_repositories", json!({})).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn keys_and_sizes_are_small() {
    let host = SlowHost::new(1000);
    let server = Server::start(host.clone()).await;
    let client = server.pair("laptop").await;
    let send = async |method: &str, bytes: usize| {
        let params = json!({"chat_session_id": "a", "data": "A".repeat(bytes)});
        request(&client, method, params).await
    };
    // A long text that somebody pastes is one key.
    send("write_claude_session", 1 << 20).await.unwrap();
    let refused = Err("Too much at once".to_string());
    assert_eq!(send("write_claude_session", 3 << 20).await, refused);
    assert_eq!(send("resize_claude_session", 1 << 16).await, refused);
    assert_eq!(send("resize_pty", 1 << 16).await, refused);
    assert_eq!(host.calls(), 1);
}

/// Passes bytes on until the network is "lost": then nothing arrives and
/// nothing is closed.
async fn network(port: u16, lost: Arc<AtomicBool>) -> u16 {
    network_with(port, lost, Arc::default()).await
}

/// `pause` milliseconds after each 16 KB.
async fn network_with(port: u16, lost: Arc<AtomicBool>, pause: Arc<AtomicU64>) -> u16 {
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

#[tokio::test(flavor = "multi_thread")]
async fn a_client_that_vanished_does_not_stay_a_viewer() {
    let limits = Liveness {
        ask_after: Duration::from_millis(200),
        close_after: Duration::from_millis(800),
    };
    let host = SlowHost::new(1000);
    let server = Server::start_with(host.clone(), limits).await;
    let lost = Arc::new(AtomicBool::new(false));
    let port = network(server.handle.port, lost.clone()).await;
    // Never pings, like a client from before that.
    let quiet = Timeouts {
        heartbeat: Duration::from_secs(3600),
        liveness: Duration::from_secs(3600),
        ..Timeouts::default()
    };
    let client = WebSocketTransport::connect_with("127.0.0.1", port, None, quiet).await;
    let client = client.unwrap().transport;
    let auth = client.authenticate_pairing(&server.pairing_token, "laptop");
    auth.await.unwrap();
    // It is there, only silent.
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(host.left(), 0);
    call(&client, "list_repositories", json!({})).await;

    lost.store(true, Ordering::SeqCst);
    // Also while the server has more for it than the network holds.
    for _ in 0..16 {
        let event = json!({"event": "x", "payload": "x".repeat(1 << 20)});
        host.events.send(event).unwrap();
    }
    until("gone", || host.left() == 1).await;
}

/// One request that takes much longer than either end may be silent.
#[tokio::test(flavor = "multi_thread")]
async fn a_large_request_over_a_slow_link_arrives() {
    let silent = Duration::from_millis(2500);
    let limits = Liveness {
        ask_after: Duration::from_secs(1),
        close_after: silent,
    };
    let host = SlowHost::new(1000);
    let server = Server::start_with(host.clone(), limits).await;
    let pause = Arc::new(AtomicU64::new(0));
    let port = network_with(server.handle.port, Arc::default(), pause.clone()).await;
    let timeouts = Timeouts {
        heartbeat: Duration::from_millis(500),
        liveness: silent,
        ..Timeouts::default()
    };
    let client = WebSocketTransport::connect_with("127.0.0.1", port, None, timeouts).await;
    let client = client.unwrap().transport;
    let auth = client.authenticate_pairing(&server.pairing_token, "laptop");
    auth.await.unwrap();
    pause.store(10, Ordering::SeqCst);
    let start = std::time::Instant::now();
    let params = json!({"data": "A".repeat(12 << 20)});
    let answer = client.send(json!({"method": "x", "params": params})).await;
    let answer = answer.unwrap();
    assert_eq!(answer["result"], "x", "{answer}");
    assert!(start.elapsed() > silent * 2, "{:?}", start.elapsed());
}
