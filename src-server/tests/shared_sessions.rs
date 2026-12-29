//! What the transport adds to a shared Claude session: who the other person
//! is, the encoding of the output, and the end of a connection.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{Server, call, event, output_bytes, request, until};
use futures_util::{SinkExt, StreamExt};
use owlroom::claude_sessions::{OutSink, PtyOut, Viewer};
use owlroom::model::Person;
use owlroom::rpc::RpcError;
use owlroom::transport::Transport;
use owlroom::transport::ws::WebSocketTransport;
use owlroom_server::host::RpcHost;
use serde_json::{Value, json};
use tokio::sync::broadcast;

/// Records who calls. Opening `slow` takes a while.
struct FakeHost {
    calls: Mutex<Vec<(String, Viewer)>>,
    left: Mutex<Vec<String>>,
    removed: Mutex<Vec<String>>,
    /// Who disconnected on purpose, by pairing.
    gone: Mutex<Vec<String>>,
    /// Who may come back, when a server begins.
    expected: Mutex<Vec<(String, String)>>,
    events: broadcast::Sender<Value>,
}

impl FakeHost {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            calls: Mutex::default(),
            left: Mutex::default(),
            removed: Mutex::default(),
            gone: Mutex::default(),
            expected: Mutex::default(),
            events: broadcast::channel(16).0,
        })
    }

    fn viewers(&self) -> Vec<Viewer> {
        let calls = self.calls.lock().unwrap();
        calls.iter().map(|(_, viewer)| viewer.clone()).collect()
    }

    fn left(&self) -> Vec<String> {
        self.left.lock().unwrap().clone()
    }

    fn record(&self, method: &str, viewer: &Viewer) {
        let mut calls = self.calls.lock().unwrap();
        calls.push((method.to_string(), viewer.clone()));
    }
}

#[async_trait::async_trait]
impl RpcHost for FakeHost {
    async fn dispatch(&self, method: &str, _: Value) -> Result<Value, String> {
        Ok(json!(method))
    }

    async fn dispatch_as(
        &self,
        method: &str,
        params: Value,
        sender: Viewer,
    ) -> Result<Value, RpcError> {
        self.record(method, &sender);
        self.dispatch_rpc(method, params).await
    }

    async fn claude_call(
        &self,
        method: &str,
        params: Value,
        viewer: Viewer,
        out: OutSink,
    ) -> Result<Value, RpcError> {
        if params["chat_session_id"] == "slow" {
            tokio::time::sleep(Duration::from_millis(400)).await;
        }
        self.record(method, &viewer);
        if method != "open_claude_session" {
            return Ok(Value::Null);
        }
        // The screen is on its way before the answer is.
        let snapshot = PtyOut::Snapshot {
            pty_id: 77,
            offset: 2,
            bytes: Arc::from(&b"hi"[..]),
            reset: false,
        };
        // Fails once the connection is gone.
        let _ = out.send(snapshot).await;
        let late = params["chat_session_id"] == "late answer";
        let wait = if late { 250 } else { 50 };
        tokio::time::sleep(Duration::from_millis(wait)).await;
        Ok(json!({"session": {"pty_id": 77}, "reused": false, "viewer_id": viewer.id}))
    }

    async fn viewer_left(&self, viewer_id: &str) {
        self.left.lock().unwrap().push(viewer_id.to_string());
    }

    async fn pairing_removed(&self, pairing: &str) {
        self.removed.lock().unwrap().push(pairing.to_string());
    }

    fn person_left(&self, pairing: &str) {
        self.gone.lock().unwrap().push(pairing.to_string());
    }

    fn expect_people(&self, people: Vec<(Viewer, String)>) {
        let people = people.into_iter();
        let people = people.map(|(who, _)| (who.name.clone(), who.pairing().to_string()));
        *self.expected.lock().unwrap() = people.collect();
    }

    fn subscribe(&self) -> broadcast::Receiver<Value> {
        self.events.subscribe()
    }
}

fn person(viewer: &Viewer) -> (&str, &str) {
    (&viewer.name, &viewer.role)
}

/// So that nothing it left behind goes on, such as a scheduled prompt.
#[tokio::test(flavor = "multi_thread")]
async fn the_host_learns_which_pairing_was_given_up() {
    let host = FakeHost::new();
    let server = Server::start(host.clone()).await;
    let (one, other) = (server.pair("a").await, server.pair("b").await);
    for client in [&one, &other] {
        call(client, "list_claude_sessions", json!({})).await;
    }
    let pairings: Vec<_> = host.viewers().iter().map(|v| v.pairing().into()).collect();
    let [first, second]: [String; 2] = pairings.try_into().unwrap();
    assert!(!first.is_empty() && first != second);
    call(&one, "revoke_session", json!({})).await;
    assert_eq!(*host.removed.lock().unwrap(), [first]);
}

/// Who disconnects leaves, everybody else is waited for.
#[tokio::test(flavor = "multi_thread")]
async fn the_next_server_expects_those_who_did_not_leave() {
    let host = FakeHost::new();
    let mut server = Server::start(host.clone()).await;
    assert!(host.expected.lock().unwrap().is_empty());
    let clients = [server.pair("Mai").await, server.pair("Hieu").await];
    // A client that says no name.
    let unnamed = server.pair("").await;
    let mut pairings = Vec::new();
    for client in &clients {
        call(client, "list_claude_sessions", json!({})).await;
        pairings.push(host.viewers().last().unwrap().pairing().to_string());
    }
    call(&clients[1], "leave_team", json!({})).await;
    assert_eq!(*host.gone.lock().unwrap(), pairings[1..]);
    // Still paired, and the connection is over.
    until("it ended", || !clients[1].is_connected()).await;
    drop(unnamed);
    server.handle.stop_and_wait().await;

    let expected = async || {
        let host = FakeHost::new();
        let mut again = server.start_again(host.clone()).await;
        again.stop_and_wait().await;
        host.expected.lock().unwrap().clone()
    };
    assert_eq!(expected().await, [("Mai".to_string(), pairings[0].clone())]);

    // Whoever connects again is back.
    let config = std::fs::read_to_string(&server.config_path).unwrap();
    assert_eq!(config.matches("left = true").count(), 1);
    let host = FakeHost::new();
    let mut again = server.start_again(host.clone()).await;
    let client = WebSocketTransport::connect("127.0.0.1", again.port, None).await;
    let client = client.unwrap().transport;
    let config: owlroom_server::auth::ServerConfig = toml::from_str(&config).unwrap();
    let token = &config.sessions[1].token;
    // With the link of the invitation, as the same person.
    let hieu = Person::new("Hieu", "SA");
    let auth = client.authenticate_pairing_again(token, &server.pairing_token, &hieu);
    assert_eq!(auth.await.unwrap().session_token, None);
    call(&client, "list_claude_sessions", json!({})).await;
    assert_eq!(host.viewers()[0].pairing(), pairings[1]);
    again.stop_and_wait().await;
    assert_eq!(expected().await.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_host_learns_who_the_other_person_is() {
    let host = FakeHost::new();
    let server = Server::start(host.clone()).await;
    let list = async |client: &WebSocketTransport| {
        // An identity in the call itself means nothing.
        let params = json!({"viewer": {"id": "local", "name": "Boss"}, "viewer_id": "local"});
        call(client, "list_claude_sessions", params).await;
        host.viewers().pop().unwrap()
    };

    // A client from before roles: the name it paired with.
    let old = server.connect().await;
    let auth = old
        .authenticate_pairing(&server.pairing_token, "phone")
        .await
        .unwrap();
    let first = list(&old).await;
    assert_eq!(person(&first), ("phone", ""));
    let token = auth.session_token.unwrap();
    let old = server.connect().await;
    old.authenticate_session(&token).await.unwrap();
    let second = list(&old).await;
    assert_eq!(person(&second), ("phone", ""));
    assert_ne!(first.id, second.id);
    assert!(!first.is_local() && !second.is_local());

    // A new client, with a name that tries things.
    let new = server.connect().await;
    let name = format!("  Bach\n\u{1b}[31m\u{202e}{}", "x".repeat(300));
    let auth = new
        .authenticate_pairing_as(&server.pairing_token, &Person::new(&name, "Dev\r\n"))
        .await
        .unwrap();
    let viewer = list(&new).await;
    assert!(viewer.name.starts_with("Bach [31mxxx"), "{viewer:?}");
    assert_eq!(viewer.name.chars().count(), 40);
    assert_eq!(viewer.role, "Dev");

    // It takes a new name and role along when it reconnects.
    let token = auth.session_token.unwrap();
    let again = server.connect().await;
    let auth = again
        .authenticate_session_as(&token, &Person::new("Bách", "BA"))
        .await;
    assert!(auth.unwrap().session_token.is_none());
    assert_eq!(person(&list(&again).await), ("Bách", "BA"));
    let later = server.connect().await;
    later.authenticate_session(&token).await.unwrap();
    assert_eq!(person(&list(&later).await), ("Bách", "BA"));
    // Written down while the server goes on.
    let saved = || std::fs::read_to_string(&server.config_path).unwrap_or_default();
    until("the role is saved", || saved().contains("role = \"BA\"")).await;

    // Prompts are sent in the person's name too.
    call(&later, "send_chat_message", json!({"chat_session_id": "a"})).await;
    let (method, sender) = host.calls.lock().unwrap().last().cloned().unwrap();
    assert_eq!(method, "send_chat_message");
    assert_eq!(person(&sender), ("Bách", "BA"));
}

/// The host calls somebody otherwise, and it lasts.
#[tokio::test(flavor = "multi_thread")]
async fn the_name_the_host_gives_stays_until_they_change_it() {
    let host = FakeHost::new();
    let server = Server::start(host.clone()).await;
    let client = server.connect().await;
    let me = Person::new("vdi-7", "");
    let auth = client.authenticate_pairing_as(&server.pairing_token, &me);
    let token = auth.await.unwrap().session_token.unwrap();
    let seen = async |client: &WebSocketTransport| {
        call(client, "list_claude_sessions", json!({})).await;
        host.viewers().pop().unwrap()
    };
    let pairing = seen(&client).await.pairing().to_string();

    let people = server.handle.people();
    let given = Person::new("Mai", "BA").with_emoji("🦊");
    assert_eq!(people.call(&pairing, &given).await.unwrap(), given);
    assert!(people.call("nobody", &given).await.is_err());
    let again = server.connect().await;
    again.authenticate_session_as(&token, &me).await.unwrap();
    let mai = seen(&again).await;
    assert_eq!((&*mai.name, mai.emoji.as_deref()), ("Mai", Some("🦊")));

    let own = Person::new("Bach", "SA");
    call(&again, "set_my_identity", json!(own)).await;
    let later = server.connect().await;
    later.authenticate_session_as(&token, &own).await.unwrap();
    let bach = seen(&later).await;
    assert_eq!((&*bach.name, bach.emoji), ("Bach", None));
}

/// What a server from before roles reads, and what an old client sent.
#[tokio::test(flavor = "multi_thread")]
async fn the_fields_of_older_versions_stay_as_they_were() {
    use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let key = rcgen::KeyPair::generate().unwrap();
    let names = vec!["localhost".to_string()];
    let cert = rcgen::CertificateParams::new(names).unwrap();
    let cert = cert.self_signed(&key).unwrap();
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der()));
    let config = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(vec![cert.der().clone()], key)
        .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let old_server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let tls = acceptor.accept(stream).await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(tls).await.unwrap();
        let mut seen = Vec::new();
        while seen.len() < 5 {
            let message = ws.next().await.unwrap().unwrap();
            assert!(message.is_text(), "it knows no parts");
            let text = message.into_text().unwrap();
            let request: Value = serde_json::from_str(&text).unwrap();
            let params = request["params"].clone();
            let result = match params.get("session_token") {
                Some(_) => json!({"server_name": "old"}),
                None => json!({"server_name": "old", "session_token": "t"}),
            };
            let answer = json!({"id": request["id"], "result": result}).to_string();
            ws.send(answer.into()).await.unwrap();
            seen.push(params);
        }
        seen
    });
    let t = WebSocketTransport::connect("127.0.0.1", port, None).await;
    let t = t.unwrap().transport;
    t.authenticate_pairing("p", "n").await.unwrap();
    t.authenticate_session("t").await.unwrap();
    let paired = t
        .authenticate_pairing_as("p", &Person::new("n", "r"))
        .await
        .unwrap();
    assert_eq!(paired.session_token.as_deref(), Some("t"));
    assert_eq!(paired.server_name, "old");
    t.authenticate_session_as("t", &Person::new("n", "r"))
        .await
        .unwrap();
    // However large.
    let file = json!({"content": "A".repeat(1 << 20)});
    let request = json!({"method": "send_chat_message", "params": file});
    t.send(request).await.unwrap();
    assert_eq!(
        old_server.await.unwrap(),
        [
            json!({"pairing_token": "p", "client_name": "n", "parts": true}),
            json!({"session_token": "t", "parts": true}),
            json!({"pairing_token": "p", "client_name": "n", "client_role": "r", "parts": true}),
            json!({"session_token": "t", "client_name": "n", "client_role": "r", "parts": true}),
            file,
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn output_follows_the_answer_in_the_encoding_that_was_asked_for() {
    let server = Server::start(FakeHost::new()).await;
    for encoding in ["base64", "none"] {
        let client = server.pair("a").await;
        let mut events = client.event_stream();
        let params = json!({"chat_session_id": "late answer", "encoding": encoding});
        let opening = call(&client, "open_claude_session", params);
        let early = async {
            // The host has shown something and not answered yet.
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert!(events.try_recv().is_err());
        };
        let (reply, ()) = tokio::join!(opening, early);
        assert_eq!(reply["session"]["pty_id"], 77);
        let shown = event(&mut events, |e| e.event == "pty-output")
            .await
            .payload;
        assert_eq!(output_bytes(&shown), b"hi");
        assert_eq!(shown.get("b64").is_some(), encoding == "base64");
        assert_eq!(shown.get("snapshot").is_some(), encoding == "base64");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_open_does_not_hold_up_other_sessions() {
    let server = Server::start(FakeHost::new()).await;
    let client = server.pair("a").await;
    let slow = request(
        &client,
        "open_claude_session",
        json!({"chat_session_id": "slow"}),
    );
    let key = async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let start = std::time::Instant::now();
        call(
            &client,
            "write_claude_session",
            json!({"chat_session_id": "b"}),
        )
        .await;
        start.elapsed()
    };
    let (slow, key) = tokio::join!(slow, key);
    slow.unwrap();
    assert!(key < Duration::from_millis(200), "waited {key:?}");
}

/// The host hears of the end, also from an open that finishes after it.
#[tokio::test(flavor = "multi_thread")]
async fn a_viewer_leaves_with_its_connection() {
    let host = FakeHost::new();
    let server = Server::start(host.clone()).await;
    let client = server.pair("a").await;
    call(&client, "list_claude_sessions", json!({})).await;
    let id = host.viewers()[0].id.clone();
    let slow = client.send(json!({
        "method": "open_claude_session",
        "params": {"chat_session_id": "slow"},
    }));
    let closing = async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        client.close().await.unwrap();
    };
    let _ = tokio::join!(slow, closing);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while host.left().len() < 2 {
        assert!(tokio::time::Instant::now() < deadline, "{:?}", host.left());
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(host.left(), [id.clone(), id]);
}
