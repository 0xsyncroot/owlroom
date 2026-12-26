use std::path::Path;
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::*;

const KEY: &str = "sk-ant-api03-abcdef-9Kd2";

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("owlroom").join(FILE));
    (dir, store)
}

fn kept(in_use: bool, base_url: Option<&str>) -> Kept {
    Kept {
        in_use,
        key: KEY.into(),
        base_url: base_url.map(str::to_string),
        check: Check::Accepted,
    }
}

/// An address that answers every request with `reply`, and what it was asked.
async fn server(reply: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = Vec::new();
            // The body is `{}`, and nothing follows it.
            while !request.ends_with(b"\r\n\r\n{}") {
                let mut part = [0; 1024];
                match stream.read(&mut part).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => request.extend_from_slice(&part[..n]),
                }
            }
            let request = String::from_utf8_lossy(&request).into_owned();
            seen.lock().unwrap().push(request);
            let _ = stream.write_all(reply.as_bytes()).await;
        }
    });
    (address, asked)
}

const REFUSES: &str = "HTTP/1.1 401 Unauthorized\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
const NOT_FOUND: &str = "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
const ACCEPTS: &str = "HTTP/1.1 400 Bad Request\r\ncontent-type: application/json\r\n\
     content-length: 86\r\nconnection: close\r\n\r\n\
     {\"type\":\"error\",\"error\":{\"type\":\"invalid_request_error\",\"message\":\"model: required\"}}";

#[test]
fn nothing_saved_is_nothing_in_use() {
    let (_dir, store) = store();
    assert_eq!(store.status(), Status::default());
    assert_eq!(store.use_key(true).unwrap(), Status::default());
    assert_eq!(store.remove().unwrap(), Status::default());
    assert!(!store.path.exists());
    assert_eq!(SignIn::from(&store, true).key, Ok(None));
}

#[tokio::test]
async fn a_key_is_asked_for_once_and_saved() {
    let (_dir, store) = store();
    let (address, asked) = server(ACCEPTS).await;
    let typed = format!(" {address}/v1/ ");
    let saving = store
        .save(&format!(" {KEY}\n"), &typed, true)
        .await
        .unwrap();
    assert_eq!(saving.outcome, Outcome::Saved);
    assert_eq!(saving.host.as_deref(), address.strip_prefix("http://"));

    let saved = saving.status.saved.clone().unwrap();
    assert_eq!(saved.last4.as_deref(), Some("9Kd2"));
    assert_eq!(saved.base_url.as_deref(), Some(address.as_str()));
    assert_eq!(saved.check, Check::Accepted);
    assert!(saving.status.in_use);
    assert_eq!(store.status(), saving.status);

    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 1);
    assert!(asked[0].starts_with("POST /v1/messages HTTP/1.1\r\n"));
    assert!(asked[0].contains(&format!("x-api-key: {KEY}\r\n")));
    assert!(asked[0].contains(&format!("authorization: Bearer {KEY}\r\n")));

    let key = SignIn::from(&store, true).key.unwrap().unwrap();
    assert_eq!((key.address, key.file), (address, store.path.clone()));
}

#[tokio::test]
async fn a_key_that_is_refused_changes_nothing() {
    let (_dir, store) = store();
    let (address, _) = server(REFUSES).await;
    let saving = store.save(KEY, &address, true).await.unwrap();
    assert_eq!(saving.outcome, Outcome::Refused);
    assert_eq!(saving.host.as_deref(), address.strip_prefix("http://"));
    assert!(!store.path.exists());

    store.write(&kept(true, None)).unwrap();
    let before = store.status();
    let saving = store.save("sk-another-key-0001", &address, true).await;
    assert_eq!(saving.unwrap().status, before);
    assert_eq!(store.load().unwrap(), Some(kept(true, None)));
}

#[tokio::test]
async fn a_key_without_a_clear_answer_is_saved_as_unchecked() {
    let (_dir, store) = store();
    let (no_api, _) = server(NOT_FOUND).await;
    let gone = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let nobody = format!("http://{}", gone.local_addr().unwrap());
    drop(gone);
    for address in [no_api, nobody] {
        let saving = store.save(KEY, &address, true).await.unwrap();
        assert_eq!(saving.outcome, Outcome::Saved, "{address}");
        assert_eq!(saving.status.saved.unwrap().check, Check::Unchecked);
    }
}

#[tokio::test]
async fn the_key_does_not_follow_to_another_address() {
    let (_dir, store) = store();
    let (other, asked) = server(ACCEPTS).await;
    let to = format!(
        "HTTP/1.1 307 Temporary Redirect\r\nlocation: {other}/v1/messages\r\n\
         content-length: 0\r\nconnection: close\r\n\r\n"
    );
    let (address, first) = server(to.leak()).await;
    let saving = store.save(KEY, &address, true).await.unwrap();
    assert_eq!(saving.status.saved.unwrap().check, Check::Unchecked);
    assert_eq!(first.lock().unwrap().len(), 1);
    assert!(asked.lock().unwrap().is_empty());
}

#[tokio::test]
async fn what_can_not_work_is_said_and_not_sent() {
    let (_dir, store) = store();
    let (address, asked) = server(ACCEPTS).await;
    let with_login = address.replace("http://", "http://me:pw@");
    for (key, base_url, outcome) in [
        ("", address.as_str(), Outcome::EmptyKey),
        (" \n ", &address, Outcome::EmptyKey),
        ("sk-ant abc", &address, Outcome::NotAKey),
        ("khóa", &address, Outcome::NotAKey),
        (KEY, "gw.example.com", Outcome::BadUrl),
        (KEY, "ftp://gw.example.com", Outcome::BadUrl),
        (KEY, &with_login, Outcome::UrlLogin),
    ] {
        let saving = store.save(key, base_url, true).await.unwrap();
        assert_eq!(saving.outcome, outcome, "{key:?} {base_url}");
        assert_eq!((saving.host, saving.status), (None, Status::default()));
    }
    assert!(asked.lock().unwrap().is_empty());
    assert!(!store.path.exists());
}

#[tokio::test]
async fn changing_the_key_keeps_the_choice() {
    let (_dir, store) = store();
    let (address, _) = server(ACCEPTS).await;
    for on in [false, true] {
        store.write(&kept(on, None)).unwrap();
        let saving = store.save(KEY, &address, false).await.unwrap();
        assert_eq!(saving.status.in_use, on);
    }
    store.use_key(false).unwrap();
    let saving = store.save(KEY, &address, true).await.unwrap();
    assert!(saving.status.in_use);
}

#[test]
fn a_key_can_be_switched_off_and_removed() {
    let (_dir, store) = store();
    store
        .write(&kept(true, Some("https://gw.example.com")))
        .unwrap();
    let off = store.use_key(false).unwrap();
    assert!(!off.in_use && off.saved.is_some());
    assert_eq!(SignIn::from(&store, true).key, Ok(None));
    assert!(store.use_key(true).unwrap().in_use);
    assert_eq!(store.remove().unwrap(), Status::default());
    assert!(!store.path.exists());
}

/// Settings show it as no key, and saving one again helps.
#[tokio::test]
async fn a_damaged_file_is_named_and_not_quoted() {
    let (_dir, store) = store();
    std::fs::create_dir_all(store.path.parent().unwrap()).unwrap();
    for text in [
        "",
        r#"{"in_use":true,"key":"sk-secret-0001""#,
        r#"{"in_use":"sk-secret-0001","key":"sk-secret-0001"}"#,
        r#"{"in_use":true,"key":"sk-secret 0001"}"#,
        r#"{"in_use":true,"key":"sk-secret-0001","base_url":"nowhere"}"#,
    ] {
        std::fs::write(&store.path, text).unwrap();
        let error = SignIn::from(&store, true).key.unwrap_err();
        assert!(error.contains(&store.path.display().to_string()), "{error}");
        assert!(!error.contains("secret"), "{error}");
        assert_eq!(store.status(), Status::default());
    }
    let (address, _) = server(ACCEPTS).await;
    store.save(KEY, &address, true).await.unwrap();
    assert!(SignIn::from(&store, true).key.unwrap().is_some());
}

/// A file that a later version wrote.
#[test]
fn unknown_parts_of_the_file_do_no_harm() {
    let (_dir, store) = store();
    std::fs::create_dir_all(store.path.parent().unwrap()).unwrap();
    let text = r#"{"in_use":true,"key":"sk-ant-0123456789","check":"later","more":1}"#;
    std::fs::write(&store.path, text).unwrap();
    let saved = store.status().saved.unwrap();
    assert_eq!(saved.check, Check::Unchecked);
    assert_eq!(saved.host, "api.anthropic.com");
}

#[cfg(unix)]
#[test]
fn the_file_belongs_to_this_person_alone() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, store) = store();
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    store.write(&kept(true, None)).unwrap();
    assert_eq!(mode(&store.path), 0o600);
    // Also where an earlier one was open to others.
    std::fs::set_permissions(&store.path, std::fs::Permissions::from_mode(0o644)).unwrap();
    store.write(&kept(false, None)).unwrap();
    assert_eq!(mode(&store.path), 0o600);
    let files = std::fs::read_dir(store.path.parent().unwrap()).unwrap();
    assert_eq!(files.count(), 1, "nothing is left behind");
}

#[test]
fn people_see_the_end_of_a_long_key_only() {
    let short = Kept {
        key: "short-key-1".into(),
        ..kept(true, None)
    };
    assert_eq!(Status::from(&short).saved.unwrap().last4, None);
    let long = kept(true, Some("https://gw.example.com:8443/api"));
    let status = Status::from(&long);
    assert_eq!(status.saved.as_ref().unwrap().host, "gw.example.com:8443");
    let shown = serde_json::to_string(&status).unwrap() + &format!("{long:?} {status:?}");
    assert!(!shown.contains("sk-ant"), "{shown}");
    assert!(shown.contains("9Kd2"));
}
