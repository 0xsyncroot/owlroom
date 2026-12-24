use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Default)]
struct Notes {
    seen: Mutex<Vec<Value>>,
    asks: Mutex<Vec<oneshot::Sender<Value>>>,
    gone: Arc<AtomicUsize>,
}

impl Receiver for Notes {
    fn receive(&self, note: Value) -> Reply {
        let asks = note["ask"] == true;
        self.seen.lock().unwrap().push(note);
        if !asks {
            return Reply::Now;
        }
        let (reply, answer) = oneshot::channel();
        self.asks.lock().unwrap().push(reply);
        let gone = self.gone.clone();
        let gone = Box::new(move || {
            gone.fetch_add(1, Ordering::SeqCst);
        });
        Reply::Later { answer, gone }
    }
}

fn session() -> (Arc<Notes>, Pass, u16) {
    let notes = Arc::new(Notes::default());
    let pass = Pass::new(PATH, notes.clone());
    (notes, pass, port().unwrap())
}

async fn connect(port: u16, request: &str) -> TcpStream {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    stream
}

async fn rest(mut stream: TcpStream) -> String {
    let mut reply = Vec::new();
    // A refused request may end with a reset; what was said before counts.
    let _ = timeout(Duration::from_secs(9), stream.read_to_end(&mut reply))
        .await
        .expect("the connection ends");
    String::from_utf8(reply).unwrap()
}

fn request(port: u16, token: &str, body: &str) -> String {
    format!(
        "POST {PATH} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

#[tokio::test]
async fn a_note_with_the_token_is_answered_at_once() {
    let (notes, pass, port) = session();
    let reply = rest(connect(port, &request(port, &pass.token, r#"{"a":"ệ"}"#)).await).await;
    assert!(reply.starts_with("HTTP/1.1 200 OK\r\n"), "{reply}");
    assert!(reply.ends_with("\r\n\r\n{}"), "{reply}");
    assert_eq!(*notes.seen.lock().unwrap(), [json!({ "a": "ệ" })]);

    // The token ends with the run.
    let token = pass.token.clone();
    drop(pass);
    let reply = rest(connect(port, &request(port, &token, "{}")).await).await;
    assert!(reply.starts_with("HTTP/1.1 401"), "{reply}");
    assert!(!reply.contains(&token));
}

#[tokio::test]
async fn nothing_else_gets_in() {
    let (notes, pass, port) = session();
    let good = request(port, &pass.token, "{}");
    let change = |from: &str, to: &str| {
        assert!(good.contains(from), "{from}");
        good.replace(from, to)
    };
    let host = format!("Host: 127.0.0.1:{port}");
    let auth = format!("Authorization: Bearer {}", pass.token);
    let length = "Content-Length: 2";
    let cases = [
        ("401", change(&pass.token, "wrong")),
        ("401", change(&auth, "X: y")),
        ("401", change("Bearer ", "Basic ")),
        (
            "403",
            change("Content-Type", "Origin: null\r\nContent-Type"),
        ),
        (
            "403",
            change("Content-Type", "ORIGIN: https://evil.example\r\nA"),
        ),
        ("403", change(&host, "Host: evil.example")),
        ("403", change(&host, &format!("Host: evil.example:{port}"))),
        ("403", change(&host, "X: y")),
        ("400", change(&host, &format!("{host}\r\n{host}"))),
        ("405", change("POST", "GET")),
        ("405", change("POST", "OPTIONS")),
        ("404", change(PATH, "/")),
        ("404", change(PATH, "/claude-hook/")),
        ("404", change(PATH, "/claude-hook?x=1")),
        ("404", change(PATH, "http://127.0.0.1/claude-hook")),
        ("400", change("HTTP/1.1", "HTTP/2.0")),
        ("411", change(length, "X: y")),
        ("411", change(length, "Transfer-Encoding: chunked")),
        ("400", change(length, "Content-Length: +2")),
        ("400", change(length, &format!("{length}\r\n{length}"))),
        ("413", change(length, "Content-Length: 8388609")),
        (
            "413",
            change(length, "Content-Length: 99999999999999999999999"),
        ),
        ("400", change("Content-Type:", " folded:")),
        ("400", change("Content-Type:", "nothing\r\nContent-Type:")),
        (
            "431",
            change(
                "Content-Type:",
                &format!("X: {}\r\nA:", "x".repeat(MAX_HEAD)),
            ),
        ),
        ("400", change("\r\n\r\n{}", "\r\n\r\n{]")),
        ("400", change("\r\n\r\n{}", "\r\n\r\n{}{}")),
    ];
    for (status, request) in cases {
        let reply = rest(connect(port, &request).await).await;
        assert!(
            reply.starts_with(&format!("HTTP/1.1 {status} ")),
            "{status} expected, got {reply:?} for {request:.300}"
        );
        assert!(!reply.contains("Access-Control"), "{reply}");
    }
    assert!(notes.seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_answer_goes_to_the_one_who_waits() {
    let (notes, pass, port) = session();
    let ask = request(port, &pass.token, r#"{"ask":true}"#);
    let (first, second) = (connect(port, &ask).await, connect(port, &ask).await);
    while notes.asks.lock().unwrap().len() < 2 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    // One is answered in the terminal: Claude ends the connection.
    drop(first);
    while notes.gone.load(Ordering::SeqCst) == 0 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let asks = std::mem::take(&mut *notes.asks.lock().unwrap());
    let sent = asks.into_iter().map(|ask| ask.send(json!({ "yes": 1 })));
    assert_eq!(sent.filter(Result::is_ok).count(), 1);
    assert!(rest(second).await.ends_with(r#"{"yes":1}"#));
}

#[tokio::test]
async fn an_ask_that_ends_leaves_the_question_to_claude() {
    let (notes, pass, port) = session();
    let ask = connect(port, &request(port, &pass.token, r#"{"ask":true}"#)).await;
    while notes.asks.lock().unwrap().is_empty() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    notes.asks.lock().unwrap().clear();
    assert!(rest(ask).await.ends_with("\r\n\r\n{}"));
}

/// Somebody who opens connections and says nothing.
#[tokio::test]
async fn silent_connections_do_not_pile_up() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(serve(listener, port));
    // Questions that wait have nothing to do with them.
    let (notes, pass, _) = session();
    let ask = request(port, &pass.token, r#"{"ask":true}"#);
    let mut asks = Vec::new();
    for _ in 0..MAX_OF_SESSION {
        asks.push(connect(port, &ask).await);
    }
    while notes.asks.lock().unwrap().len() < MAX_OF_SESSION {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let full = rest(connect(port, &ask).await).await;
    assert!(full.starts_with("HTTP/1.1 503"), "{full}");

    let mut silent = Vec::new();
    for _ in 0..MAX_STRANGERS {
        silent.push(connect(port, "POST ").await);
    }
    // Another session waits until they run out of time.
    let (_, other, _) = session();
    let request = request(port, &other.token, "{}");
    let started = std::time::Instant::now();
    let waits = connect(port, &request).await;
    let first = rest(silent.remove(0)).await;
    assert!(first.starts_with("HTTP/1.1 408"), "{first}");
    let reply = rest(waits).await;
    assert!(reply.starts_with("HTTP/1.1 200"), "{reply}");
    assert!(started.elapsed() < HEAD_WAIT + Duration::from_secs(3));
    assert_eq!(notes.gone.load(Ordering::SeqCst), 0, "they all still wait");
}

#[tokio::test]
async fn the_tool_of_a_lead_is_apart_from_the_hooks() {
    struct Tool;
    impl Receiver for Tool {
        fn receive(&self, message: Value) -> Reply {
            match message.get("id") {
                Some(id) => Reply::With(json!({ "id": id, "result": {} })),
                None => Reply::Noted,
            }
        }
    }
    let (notes, hooks, port) = session();
    let tool = Pass::new(LEAD_PATH, Arc::new(Tool));
    let to = |path: &str, token: &str, body: &str| {
        let request = request(port, token, body).replace(PATH, path);
        async move { rest(connect(port, &request).await).await }
    };
    let asked = to(LEAD_PATH, &tool.token, r#"{"id":7}"#).await;
    assert!(asked.starts_with("HTTP/1.1 200 OK\r\n"), "{asked}");
    let (_, body) = asked.split_once("\r\n\r\n").unwrap();
    let body: Value = serde_json::from_str(body).unwrap();
    assert_eq!(body, json!({ "id": 7, "result": {} }));
    let noted = to(
        LEAD_PATH,
        &tool.token,
        r#"{"method":"notifications/initialized"}"#,
    )
    .await;
    assert!(noted.starts_with("HTTP/1.1 202 "), "{noted}");
    assert!(noted.ends_with("\r\n\r\n"), "{noted}");

    // A token opens its own door only.
    for (path, token) in [(LEAD_PATH, &hooks.token), (PATH, &tool.token)] {
        let refused = to(path, token, "{}").await;
        assert!(refused.starts_with("HTTP/1.1 401"), "{refused}");
    }
    assert!(notes.seen.lock().unwrap().is_empty());
}
