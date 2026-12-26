//! Files of a project on another machine, opened in this person's own browser.
//!
//! They are fetched as the browser asks for them, so nothing is left on the
//! disk, and a page finds its styles and pictures. The listener is on the
//! loopback address, where every program and every website in the browser can
//! reach it: it only reads, and only with a key that stands for one project.
//! A page gets no origin, so its scripts can't read the other files.

use std::collections::HashMap;
use std::future::Future;
use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio::time::timeout;

use super::page;

const MAX_HEAD: usize = 16 * 1024;
const MAX_AT_ONCE: usize = 64;
const HEAD_WAIT: Duration = Duration::from_secs(5);
const WRITE_WAIT: Duration = Duration::from_secs(60);
const NOT_THERE: &str = "This file can't be shown. It is not there any more, it is too large, \
                         or its project is no longer shared with you.";
const PLAIN: AsciiSet = NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

/// A project on a paired machine.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Place {
    pub connection: String,
    pub workspace: String,
}

pub struct Browser {
    port: u16,
    keys: Arc<Mutex<HashMap<Place, String>>>,
}

impl Browser {
    /// `read` gets a file of a project, by its path as in a listing.
    pub async fn start<F, R>(read: F) -> io::Result<Self>
    where
        F: Fn(Place, String) -> R + Clone + Send + 'static,
        R: Future<Output = Option<Vec<u8>>> + Send,
    {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let port = listener.local_addr()?.port();
        let keys: Arc<Mutex<HashMap<Place, String>>> = Arc::default();
        let known = keys.clone();
        tokio::spawn(async move {
            let places = Arc::new(Semaphore::new(MAX_AT_ONCE));
            while let Ok(place) = places.clone().acquire_owned().await {
                let Ok((stream, _)) = listener.accept().await else {
                    // Out of handles, for example.
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                };
                let (read, known) = (read.clone(), known.clone());
                tokio::spawn(async move {
                    let _ = answer(stream, port, &known, read).await;
                    drop(place);
                });
            }
        });
        Ok(Self { port, keys })
    }

    /// Where the browser finds the file at `path`.
    pub fn address(&self, place: Place, path: &str) -> String {
        let mut keys = self.keys.lock().unwrap_or_else(PoisonError::into_inner);
        let key = keys
            .entry(place)
            .or_insert_with(|| hex::encode(rand::random::<[u8; 32]>()));
        let names = path
            .split('/')
            .map(|name| utf8_percent_encode(name, &PLAIN).to_string());
        let path = names.collect::<Vec<_>>().join("/");
        format!("http://127.0.0.1:{}/{key}/{path}", self.port)
    }
}

async fn answer<F, R>(
    mut stream: TcpStream,
    port: u16,
    keys: &Mutex<HashMap<Place, String>>,
    read: F,
) -> io::Result<()>
where
    F: Fn(Place, String) -> R,
    R: Future<Output = Option<Vec<u8>>>,
{
    let Ok(Some(head)) = timeout(HEAD_WAIT, head_of(&mut stream)).await else {
        return Ok(());
    };
    let Some((is_get, target)) = asked(&head, port) else {
        return Ok(());
    };
    let found = match page::names(&target) {
        Some(names) if names.join("/") == page::SCRIPT_PATH => Some(page::script()),
        Some(names) => match place_of(keys, &names[0]) {
            Some(place) if names.len() > 1 => {
                let path = names[1..].join("/");
                let bytes = read(place, path.clone()).await;
                bytes.map(|bytes| page::file(&path, bytes))
            }
            _ => None,
        },
        None => None,
    };
    let (status, found) = match found {
        Some(found) => ("200 OK", found),
        None => ("404 Not Found", page::text(NOT_THERE)),
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {}\r\nContent-Length: {}\r\n{}\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n",
        found.content_type,
        found.body.len(),
        policy(&found.content_type, port),
    );
    let write = async {
        stream.write_all(head.as_bytes()).await?;
        if is_get {
            stream.write_all(&found.body).await?;
        }
        stream.shutdown().await
    };
    timeout(WRITE_WAIT, write).await.unwrap_or(Ok(()))
}

fn place_of(keys: &Mutex<HashMap<Place, String>>, key: &str) -> Option<Place> {
    let keys = keys.lock().unwrap_or_else(PoisonError::into_inner);
    let mut places = keys.iter().filter(|(_, known)| *known == key);
    places.next().map(|(place, _)| place.clone())
}

/// For what can run scripts. A browser's own viewer, as for a PDF, doesn't
/// work in a sandbox.
fn policy(content_type: &str, port: u16) -> String {
    if !content_type.starts_with("text/html") && !content_type.starts_with("image/svg") {
        return String::new();
    }
    let own = format!("http://127.0.0.1:{port}");
    format!(
        "Content-Security-Policy: default-src {own} https: data: blob: 'unsafe-inline' \
         'unsafe-eval'; object-src 'none'; form-action 'none'; sandbox allow-scripts allow-forms \
         allow-modals allow-popups allow-popups-to-escape-sandbox allow-downloads\r\n"
    )
}

/// None when somebody hangs up, or says too much.
async fn head_of(stream: &mut TcpStream) -> Option<String> {
    let mut head = Vec::new();
    let mut part = [0; 2048];
    while !head.windows(4).any(|end| end == b"\r\n\r\n") {
        let read = stream.read(&mut part).await.ok()?;
        if read == 0 || head.len() + read > MAX_HEAD {
            return None;
        }
        head.extend_from_slice(&part[..read]);
    }
    String::from_utf8(head).ok()
}

/// Whether it wants the body, and the path. Another name for this machine is a
/// website that had its own changed to this address.
fn asked(head: &str, port: u16) -> Option<(bool, String)> {
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let is_get = match first.next()? {
        "GET" => true,
        "HEAD" => false,
        _ => return None,
    };
    let target = first.next()?.strip_prefix('/')?;
    let mut hosts = lines.filter_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("host").then(|| value.trim())
    });
    let own = format!("127.0.0.1:{port}");
    (hosts.next() == Some(&own) && hosts.next().is_none()).then(|| (is_get, target.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn ask(port: u16, request: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut answer = Vec::new();
        let _ = stream.read_to_end(&mut answer).await;
        String::from_utf8_lossy(&answer).into_owned()
    }

    async fn browser() -> Browser {
        let read = |place: Place, path: String| async move {
            match (&*place.workspace, &*path) {
                ("w1", "docs/a b.html") => Some(b"<!doctype html><p>Hi</p>".to_vec()),
                ("w1", "docs/look.css") => Some(b"p{}".to_vec()),
                ("w1", "src/main.rs") => Some(b"fn main() {}".to_vec()),
                ("w1", "a.zip") => Some(vec![0, 159, 146, 150]),
                ("w2", "secret.txt") => Some(b"other".to_vec()),
                _ => None,
            }
        };
        Browser::start(read).await.unwrap()
    }

    fn place(workspace: &str) -> Place {
        Place {
            connection: "c1".into(),
            workspace: workspace.into(),
        }
    }

    #[tokio::test]
    async fn a_page_comes_with_the_files_beside_it() {
        let browser = browser().await;
        let (port, own) = (browser.port, format!("127.0.0.1:{}", browser.port));
        let url = browser.address(place("w1"), "docs/a b.html");
        let path = url.strip_prefix(&format!("http://{own}")).unwrap();
        assert!(path.ends_with("/docs/a%20b.html"), "{path}");
        let get = |path: String| {
            let request = format!("GET {path} HTTP/1.1\r\nHost: {own}\r\n\r\n");
            async move { ask(port, &request).await }
        };
        let page = get(path.to_string()).await;
        assert!(page.starts_with("HTTP/1.1 200 OK\r\n"), "{page}");
        assert!(page.contains("<p>Hi</p>") && page.contains("; sandbox allow-scripts"));
        assert!(!page.contains("allow-same-origin"));
        let beside = |name: &str| path.replace("docs/a%20b.html", name);
        assert!(get(beside("docs/look.css")).await.contains("text/css"));
        let code = get(beside("src/main.rs")).await;
        assert!(
            code.contains("Content-Type: text/plain; charset=utf-8"),
            "{code}"
        );
        assert!(
            get(beside("a.zip"))
                .await
                .contains("application/octet-stream")
        );
        assert!(
            get("/~page_frame.js".into())
                .await
                .contains("text/javascript")
        );
        assert!(get(beside("gone.html")).await.starts_with("HTTP/1.1 404"));
        // The same key every time, so that a page can be loaded again.
        assert_eq!(url, browser.address(place("w1"), "docs/a b.html"));
    }

    #[tokio::test]
    async fn a_key_is_good_for_one_project_and_one_address() {
        let browser = browser().await;
        let (port, own) = (browser.port, format!("127.0.0.1:{}", browser.port));
        let start = format!("http://{own}/");
        let key = |workspace: &str| {
            let url = browser.address(place(workspace), "x");
            let key = url.strip_prefix(&start).unwrap().strip_suffix("/x");
            key.unwrap().to_string()
        };
        let (one, two) = (key("w1"), key("w2"));
        assert_ne!(one, two);
        let get = |path: String| format!("GET {path} HTTP/1.1\r\nHost: {own}\r\n\r\n");
        assert!(
            ask(port, &get(format!("/{two}/secret.txt")))
                .await
                .ends_with("other")
        );
        for path in ["secret.txt", "../w2/secret.txt", "%2e%2e/secret.txt", ""] {
            let answer = ask(port, &get(format!("/{one}/{path}"))).await;
            assert!(answer.starts_with("HTTP/1.1 404"), "{path}: {answer}");
        }
        let guess = ask(port, &get(format!("/{}/secret.txt", "0".repeat(64)))).await;
        assert!(guess.starts_with("HTTP/1.1 404"), "{guess}");
        for wrong in [
            format!("GET /{two}/secret.txt HTTP/1.1\r\nHost: evil.example:{port}\r\n\r\n"),
            format!("GET /{two}/secret.txt HTTP/1.1\r\n\r\n"),
            format!("POST /{two}/secret.txt HTTP/1.1\r\nHost: {own}\r\n\r\n"),
        ] {
            assert_eq!(ask(port, &wrong).await, "", "{wrong}");
        }
    }
}
