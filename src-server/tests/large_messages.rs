//! A large file on its way holds up nobody else on the same connection.

mod common;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{Server, call, event, network_with, request, until};
use futures_util::{SinkExt, StreamExt};
use owlroom::claude_sessions::{OutSink, Viewer};
use owlroom::rpc::RpcError;
use owlroom::transport::Transport;
use owlroom::transport::ws::WebSocketTransport;
use owlroom_server::host::RpcHost;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, mpsc};

/// Every byte counts: these are two and three bytes long.
const PIECE: &str = "a file ẞé\"\\\n";

struct Files {
    text: String,
    messages: Mutex<Vec<(String, usize)>>,
    events: broadcast::Sender<Value>,
}

impl Files {
    fn of(bytes: usize) -> Arc<Self> {
        Arc::new(Self {
            text: PIECE.repeat(bytes / PIECE.len()),
            messages: Mutex::default(),
            events: broadcast::channel(16).0,
        })
    }

    fn messages(&self) -> Vec<(String, usize)> {
        self.messages.lock().unwrap().clone()
    }
}

#[async_trait::async_trait]
impl RpcHost for Files {
    async fn dispatch(&self, method: &str, _: Value) -> Result<Value, String> {
        Ok(match method {
            "read_workspace_file" => json!(self.text),
            _ => json!(method),
        })
    }

    async fn dispatch_as(&self, method: &str, params: Value, _: Viewer) -> Result<Value, RpcError> {
        if method == "send_chat_message" {
            let session = params["chat_session_id"].as_str().unwrap().to_string();
            let bytes = params["content"].as_str().unwrap().len();
            self.messages.lock().unwrap().push((session, bytes));
        }
        self.dispatch_rpc(method, params).await
    }

    async fn claude_call(
        &self,
        method: &str,
        _: Value,
        _: Viewer,
        _: OutSink,
    ) -> Result<Value, RpcError> {
        Ok(match method {
            "load_claude_chat_file" => json!(self.text),
            _ => json!(method),
        })
    }

    fn subscribe(&self) -> broadcast::Receiver<Value> {
        self.events.subscribe()
    }
}

/// Somebody who is paired, over a link that takes 16 KB in 10 ms.
async fn far_away(server: &Server) -> Arc<WebSocketTransport> {
    let pause = Arc::new(AtomicU64::new(0));
    let port = network_with(server.handle.port, Arc::default(), pause.clone()).await;
    let client = WebSocketTransport::connect("127.0.0.1", port, None).await;
    let client = client.unwrap().transport;
    let auth = client.authenticate_pairing(&server.pairing_token, "laptop");
    auth.await.unwrap();
    pause.store(10, Ordering::SeqCst);
    Arc::new(client)
}

fn message(session: &str, content: &str) -> Value {
    json!({ "chat_session_id": session, "content": content })
}

/// The longest that one of a few messages takes meanwhile.
async fn slowest_message(client: &WebSocketTransport) -> Duration {
    let mut slowest = Duration::ZERO;
    for _ in 0..5 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let asked = Instant::now();
        call(client, "send_chat_message", message("other", "hi")).await;
        slowest = slowest.max(asked.elapsed());
    }
    slowest
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_is_read_does_not_hold_up_a_message() {
    let host = Files::of(5 << 20);
    let server = Server::start(host.clone()).await;
    let client = far_away(&server).await;
    let start = Instant::now();
    let reads = client.clone();
    let reading = tokio::spawn(async move { call(&reads, "read_workspace_file", json!({})).await });
    let slowest = slowest_message(&client).await;
    let is_over = reading.is_finished();
    assert_eq!(reading.await.unwrap(), json!(host.text));
    println!("read: message {slowest:?}, file {:?}", start.elapsed());
    assert!(!is_over, "the messages waited for the file");
    assert!(slowest < Duration::from_millis(700), "{slowest:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_is_sent_does_not_hold_up_other_sessions() {
    let host = Files::of(5 << 20);
    let server = Server::start(host.clone()).await;
    let client = far_away(&server).await;
    let start = Instant::now();
    let send = |content: String| {
        let client = client.clone();
        tokio::spawn(async move {
            call(&client, "send_chat_message", message("one", &content)).await;
        })
    };
    let large = send(host.text.clone());
    tokio::time::sleep(Duration::from_millis(100)).await;
    // What is about the file has to come after it.
    let next = send("look at it".to_string());
    let slowest = slowest_message(&client).await;
    let is_over = large.is_finished();
    large.await.unwrap();
    println!("sent: message {slowest:?}, file {:?}", start.elapsed());
    assert!(!is_over, "the messages waited for the file");
    next.await.unwrap();
    let mut in_one = host.messages();
    in_one.retain(|(session, _)| session == "one");
    let sizes: Vec<_> = in_one.into_iter().map(|(_, bytes)| bytes).collect();
    assert_eq!(sizes, [host.text.len(), 10]);
    assert!(slowest < Duration::from_millis(700), "{slowest:?}");
}

/// Neither what happens there, nor the rest of the same chat.
#[tokio::test(flavor = "multi_thread")]
async fn a_picture_of_a_chat_holds_up_nothing_else() {
    let host = Files::of(3 << 20);
    let server = Server::start(host.clone()).await;
    let client = far_away(&server).await;
    let mut events = client.event_stream();
    let of = json!({ "chat_session_id": "one" });
    let (reads, chat) = (client.clone(), of.clone());
    let picture = tokio::spawn(async move { call(&reads, "load_claude_chat_file", chat).await });
    tokio::time::sleep(Duration::from_millis(500)).await;

    let asked = Instant::now();
    let told = json!({ "event": "told", "payload": {} });
    host.events.send(told).unwrap();
    event(&mut events, |e| e.event == "told").await;
    let heard = asked.elapsed();
    call(&client, "load_claude_chat", of).await;
    println!("event {heard:?}, chat {:?}", asked.elapsed());
    assert!(asked.elapsed() < Duration::from_millis(1000));
    assert!(!picture.is_finished(), "they waited for the picture");
    assert_eq!(picture.await.unwrap(), json!(host.text));
}

/// Several at once are more than the other end would keep in parts.
#[tokio::test(flavor = "multi_thread")]
async fn many_large_messages_at_once_all_arrive() {
    let host = Files::of(18 << 20);
    let server = Server::start(host.clone()).await;
    let client = server.pair("laptop").await;
    let send = |session: String| {
        let (client, text) = (&client, &host.text);
        async move { request(client, "send_chat_message", message(&session, text)).await }
    };
    let sent = futures_util::future::join_all((0..4).map(|n| send(n.to_string()))).await;
    assert!(client.is_connected());
    // Some may be refused, for that is more than the server works on at once.
    let taken = sent.iter().filter(|sent| sent.is_ok()).count();
    assert_eq!(host.messages().len(), taken);
    assert!(taken >= 1, "{sent:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_ends_with_its_connection() {
    let host = Files::of(5 << 20);
    let mut server = Server::start(host.clone()).await;
    let client = far_away(&server).await;
    let sending = {
        let (client, text) = (client.clone(), host.text.clone());
        let params = message("one", &text);
        let request = json!({ "method": "send_chat_message", "params": params });
        tokio::spawn(async move { client.send(request).await })
    };
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(!sending.is_finished());
    server.handle.stop_and_wait().await;
    let ended = tokio::time::timeout(Duration::from_secs(10), sending).await;
    let answer = ended.expect("it goes on without a server").unwrap();
    assert!(answer.map_or(true, |answer| answer["error"].is_object()));
    assert!(host.messages().is_empty());
}

/// An app that says nothing of parts gets the file as one text.
#[tokio::test(flavor = "multi_thread")]
async fn an_older_app_gets_the_file_whole() {
    let host = Files::of(1 << 20);
    let server = Server::start(host.clone()).await;
    let mut socket = common::plain_socket(&server).await;
    let mut ask = async |request: Value| {
        socket.send(request.to_string().into()).await.unwrap();
        let answer = loop {
            let message = socket.next().await.unwrap().unwrap();
            if !message.is_ping() {
                break message;
            }
        };
        assert!(answer.is_text());
        serde_json::from_str::<Value>(answer.to_text().unwrap()).unwrap()
    };
    let who = json!({ "pairing_token": server.pairing_token, "client_name": "old" });
    let paired = ask(json!({ "id": 1, "method": "authenticate", "params": who })).await;
    assert_eq!(paired["result"]["server_name"], "test-server");
    let file = ask(json!({ "id": 2, "method": "read_workspace_file", "params": {} })).await;
    assert_eq!(file["result"], json!(host.text));
}

/// Passes on what comes after 50 ms, each way, however much it is.
async fn from_overseas(port: u16) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let own = listener.local_addr().unwrap().port();
    let pass = |mut from: OwnedReadHalf, mut to: OwnedWriteHalf| {
        let (sent, mut arrives) = mpsc::unbounded_channel::<(Instant, Vec<u8>)>();
        tokio::spawn(async move {
            let mut bytes = vec![0; 64 << 10];
            while let Ok(n @ 1..) = from.read(&mut bytes).await {
                let at = Instant::now() + Duration::from_millis(50);
                let _ = sent.send((at, bytes[..n].to_vec()));
            }
        });
        tokio::spawn(async move {
            while let Some((at, bytes)) = arrives.recv().await {
                tokio::time::sleep_until(at.into()).await;
                let _ = to.write_all(&bytes).await;
            }
        });
    };
    tokio::spawn(async move {
        while let Ok((near, _)) = listener.accept().await {
            let far = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            let ((near_in, near_out), (far_in, far_out)) = (near.into_split(), far.into_split());
            pass(near_in, far_out);
            pass(far_in, near_out);
        }
    });
    own
}

/// The parts don't wait for each other where there is no queue.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_from_far_away_takes_a_few_ways() {
    let host = Files::of(12 << 20);
    let server = Server::start(host.clone()).await;
    let port = from_overseas(server.handle.port).await;
    let client = WebSocketTransport::connect("127.0.0.1", port, None).await;
    let client = client.unwrap().transport;
    let auth = client.authenticate_pairing(&server.pairing_token, "laptop");
    auth.await.unwrap();
    let start = Instant::now();
    let file = call(&client, "read_workspace_file", json!({})).await;
    println!("from far away {:?}", start.elapsed());
    assert_eq!(file, json!(host.text));
    assert!(start.elapsed() < Duration::from_secs(5));
}

/// Without anything in the way it is as fast as the machine.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_over_a_fast_link_is_there_at_once() {
    let host = Files::of(12 << 20);
    let server = Server::start(host.clone()).await;
    let client = server.pair("laptop").await;
    for _ in 0..3 {
        let start = Instant::now();
        let file = call(&client, "read_workspace_file", json!({})).await;
        let read = start.elapsed();
        assert_eq!(file.as_str().map(str::len), Some(host.text.len()));
        let start = Instant::now();
        call(&client, "send_chat_message", message("one", &host.text)).await;
        println!("read {read:?}, sent {:?}", start.elapsed());
        assert!(read < Duration::from_secs(5), "{read:?}");
    }
    until("all messages", || host.messages().len() == 3).await;
}
