//! Plain terminals over the wire: order of keys, and who sees them.
#![cfg(unix)]

mod common;

use std::sync::Arc;
use std::time::Duration;

use claudette::transport::Transport;
use claudette_server::StandaloneHost;
use claudette_server::ws::ServerState;
use common::{Server, call, event, request, see};
use serde_json::{Value, json};

struct Rig {
    server: Server,
    dir: tempfile::TempDir,
}

async fn rig() -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("test.db");
    claudette::db::Database::open(&db_path).unwrap();
    let state = Arc::new(ServerState::new(db_path, dir.path().join("workspaces")));
    let server = Server::start(Arc::new(StandaloneHost { state })).await;
    Rig { server, dir }
}

impl Rig {
    fn shell(&self) -> Value {
        json!({"workspace_id": "w1", "cwd": self.dir.path()})
    }
}

fn key(pty_id: u64, byte: u8) -> Value {
    json!({"pty_id": pty_id, "data": [byte]})
}

/// Fast typing sends each key without waiting for the last one.
#[tokio::test(flavor = "multi_thread")]
async fn keys_arrive_in_the_order_they_were_sent() {
    let rig = rig().await;
    let client = rig.server.pair("client").await;
    let mut events = client.event_stream();
    let pty_id = call(&client, "spawn_pty", rig.shell()).await["pty_id"]
        .as_u64()
        .unwrap();
    let command = "exec sh -c \"stty raw -echo; printf RE; echo ADY; exec cat > keys\"\n";
    let params = json!({"pty_id": pty_id, "data": command.as_bytes()});
    call(&client, "write_pty", params).await;
    see(&mut events, pty_id, "READY").await;

    let sent: Vec<u8> = (0..600).map(|i| b'a' + (i % 26) as u8).collect();
    let writes = sent
        .iter()
        .map(|byte| client.send(json!({"method": "write_pty", "params": key(pty_id, *byte)})));
    // Without tokio's budget, which would let some requests overtake others
    // before they are sent.
    let all = tokio::task::unconstrained(futures_util::future::join_all(writes));
    for response in all.await {
        assert!(response.unwrap().get("error").is_none());
    }
    let file = rig.dir.path().join("keys");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    let got = loop {
        let got = std::fs::read(&file).unwrap_or_default();
        if got.len() >= sent.len() {
            break got;
        }
        assert!(tokio::time::Instant::now() < deadline, "keys are missing");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    let wrong = got.iter().zip(&sent).filter(|(a, b)| a != b).count();
    assert_eq!(
        wrong,
        0,
        "{wrong} of {} keys in the wrong place",
        sent.len()
    );
}

/// Another connection can't see the terminal's output, type into it or
/// close it. It ends with the connection that opened it.
#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_belongs_to_the_connection_that_opened_it() {
    let rig = rig().await;
    let (owner, other) = (rig.server.pair("a").await, rig.server.pair("b").await);
    let (mut seen, mut others) = (owner.event_stream(), other.event_stream());
    let pty_id = call(&owner, "spawn_pty", rig.shell()).await["pty_id"]
        .as_u64()
        .unwrap();
    for (method, params) in [
        ("write_pty", key(pty_id, b'x')),
        (
            "resize_pty",
            json!({"pty_id": pty_id, "cols": 10, "rows": 10}),
        ),
    ] {
        let refused = request(&other, method, params).await;
        assert_eq!(refused.unwrap_err(), "PTY not found", "{method}");
    }
    let closed = request(&other, "close_pty", json!({"pty_id": pty_id})).await;
    assert_eq!(closed, Ok(Value::Null));

    let params = json!({"pty_id": pty_id, "data": b"echo still-\"\"here\n"});
    call(&owner, "write_pty", params).await;
    see(&mut seen, pty_id, "still-here").await;
    call(&owner, "close_pty", json!({"pty_id": pty_id})).await;
    event(&mut seen, |e| e.event == "pty-exit").await;
    // Anything meant for the other one would have come by now.
    call(&other, "list_workspaces", json!({})).await;
    while let Ok(event) = others.try_recv() {
        assert!(!event.event.starts_with("pty-"), "{event:?}");
    }
}
