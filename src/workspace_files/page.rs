//! Web pages of a project, shown beside the chat.
//!
//! A page runs its own scripts, so it is kept away from the app: it has a
//! scheme and an origin of its own (`sandbox` without `allow-same-origin`),
//! can't read the answers of that scheme, and reaches the app only with the
//! links that people press (`page_frame.js`). The files beside it, like its
//! styles and pictures, come the same way.

use percent_encoding::percent_decode_str;

pub const SCHEME: &str = "owlroom-page";
/// As WebView2 calls it. The handler still gets the scheme.
const WINDOWS_ORIGIN: &str = "http://owlroom-page.localhost";
/// Below no project: a file of it always has a machine and a workspace first.
pub(super) const SCRIPT_PATH: &str = "~page_frame.js";
const SCRIPT: &str = include_str!("page_frame.js");

/// One file that a page, or the app for a page, asks for.
#[derive(Debug, PartialEq, Eq)]
pub struct Asked {
    /// Only the app knows it, and gives it to the pages that it shows. An
    /// agent's document in another frame can't open one.
    pub key: String,
    /// The paired machine that has it. None for this one.
    pub connection: Option<String>,
    pub workspace: String,
    /// As in a listing.
    pub path: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Script,
    File(Asked),
}

/// `<scheme>://localhost/<key>/<machine or ->/<workspace>/<path>`.
pub fn request(uri: &str) -> Option<Request> {
    let rest = match uri.strip_prefix(SCHEME) {
        Some(rest) => rest.strip_prefix("://localhost/")?,
        None => uri.strip_prefix(WINDOWS_ORIGIN)?.strip_prefix('/')?,
    };
    let mut parts = names(rest)?.into_iter();
    if parts.as_slice() == [SCRIPT_PATH] {
        return Some(Request::Script);
    }
    let (key, connection, workspace) = (parts.next()?, parts.next()?, parts.next()?);
    let path = parts.collect::<Vec<_>>().join("/");
    (!path.is_empty()).then_some(Request::File(Asked {
        key,
        connection: (connection != "-").then_some(connection),
        workspace,
        path,
    }))
}

/// The parts of the path of an address, none of which leads out of a folder.
pub(super) fn names(address: &str) -> Option<Vec<String>> {
    let path = address.split(['?', '#']).next()?;
    let parts = path.split('/').map(|part| {
        let part = percent_decode_str(part).decode_utf8().ok()?;
        let is_name = !matches!(&*part, "" | "." | "..") && !part.contains(['/', '\\', '\0']);
        is_name.then(|| part.into_owned())
    });
    parts.collect()
}

pub struct Answer {
    pub content_type: String,
    pub body: Vec<u8>,
}

pub fn script() -> Answer {
    Answer {
        content_type: "text/javascript; charset=utf-8".into(),
        body: SCRIPT.into(),
    }
}

pub(super) fn text(text: &str) -> Answer {
    Answer {
        content_type: "text/plain; charset=utf-8".into(),
        body: text.into(),
    }
}

/// The file at `path` as a browser wants it.
pub fn file(path: &str, bytes: Vec<u8>) -> Answer {
    let is_code = || !bytes.contains(&0) && std::str::from_utf8(&bytes).is_ok();
    let kind = match kind_of(path) {
        UNKNOWN if is_code() => "text/plain",
        kind => kind,
    };
    let is_page = kind == "text/html";
    // Said here, because the script moves the page's own word for it down.
    let is_text = kind.starts_with("text/") || kind == "application/json";
    let charset = match is_text && std::str::from_utf8(&bytes).is_ok() {
        true => "; charset=utf-8",
        false => "",
    };
    Answer {
        content_type: format!("{kind}{charset}"),
        body: if is_page { with_script(bytes) } else { bytes },
    }
}

/// What a page may load: its own files, and what it names on the web. It
/// never gets a window of the app, nor an origin.
pub fn policy(app_origins: &[String]) -> String {
    let own = format!("{SCHEME}: {WINDOWS_ORIGIN}");
    format!(
        "default-src {own} https: data: blob: 'unsafe-inline' 'unsafe-eval'; frame-src {own}; \
         object-src 'none'; form-action 'none'; sandbox allow-scripts allow-forms allow-modals; \
         frame-ancestors {}",
        app_origins.join(" ")
    )
}

/// First thing in the page, but after its `<!doctype>`: a page without one
/// in front is laid out as twenty years ago.
fn with_script(mut page: Vec<u8>) -> Vec<u8> {
    let start = page.iter().take(4096).copied();
    let start: Vec<u8> = start.map(|byte| byte.to_ascii_lowercase()).collect();
    let end_of = |tag: &[u8]| {
        let mut places = start.windows(tag.len() + 1).enumerate();
        let ends_name = |byte: u8| byte == b'>' || byte.is_ascii_whitespace();
        let (at, _) =
            places.find(|(_, here)| here.starts_with(tag) && ends_name(here[tag.len()]))?;
        let length = start[at..].iter().position(|&byte| byte == b'>')?;
        Some(at + length + 1)
    };
    let at = [&b"<head"[..], b"<html", b"<!doctype"];
    let at = at.into_iter().find_map(end_of).unwrap_or(0);
    let tag = format!("<script src=\"/{SCRIPT_PATH}\"></script>");
    page.splice(at..at, tag.into_bytes());
    page
}

const UNKNOWN: &str = "application/octet-stream";

fn kind_of(path: &str) -> &'static str {
    let ending = path.rsplit_once('.').map_or("", |(_, ending)| ending);
    match ending.to_ascii_lowercase().as_str() {
        "html" | "htm" | "xhtml" => "text/html",
        "css" => "text/css",
        "js" | "mjs" | "cjs" => "text/javascript",
        "json" | "map" | "webmanifest" => "application/json",
        "txt" | "md" | "csv" => "text/plain",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "wasm" => "application/wasm",
        "pdf" => "application/pdf",
        _ => UNKNOWN,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(connection: Option<&str>, path: &str) -> Option<Request> {
        Some(Request::File(Asked {
            key: "k".into(),
            connection: connection.map(str::to_string),
            workspace: "w1".into(),
            path: path.into(),
        }))
    }

    #[test]
    fn a_page_asks_for_files_of_its_project_only() {
        let here = |path: &str| request(&format!("owlroom-page://localhost/k/-/w1/{path}"));
        assert_eq!(
            here("docs/a%20b.html?v=2#top"),
            asked(None, "docs/a b.html")
        );
        assert_eq!(
            request("http://owlroom-page.localhost/k/c1/w1/b%C3%A1o.html"),
            asked(Some("c1"), "báo.html")
        );
        for path in ["", "a/../b", "%2e%2e/b", "a%2Fb", "a%5Cb", "a//b", "%ff"] {
            assert_eq!(here(path), None, "{path}");
        }
        for other in [
            "https://x/k/-/w1/a",
            "owlroom-page://x/k/-/w1/a",
            "owlroom-pages://localhost/k/-/w1/a",
        ] {
            assert_eq!(request(other), None, "{other}");
        }
        assert_eq!(
            request("owlroom-page://localhost/~page_frame.js"),
            Some(Request::Script)
        );
    }

    #[test]
    fn the_script_comes_first_but_after_the_doctype() {
        let tag = "<script src=\"/~page_frame.js\"></script>";
        for (before, after) in [
            (
                "<!DOCTYPE html><html lang=\"vi\"><HEAD class=a>",
                "<title>x</title>",
            ),
            ("<!doctype html><html>", "<header>x</header>"),
            ("<!doctype html>", "<p>x"),
            ("", "<p>x"),
        ] {
            let page = file("a.html", format!("{before}{after}").into_bytes());
            assert_eq!(page.content_type, "text/html; charset=utf-8");
            assert_eq!(
                String::from_utf8(page.body).unwrap(),
                format!("{before}{tag}{after}")
            );
        }
        // Not UTF-8: the browser finds out by itself, as with any page.
        assert_eq!(file("a.html", vec![0xE9]).content_type, "text/html");
        let picture = file("a.PNG", vec![1, 2]);
        assert_eq!(
            (&*picture.content_type, &*picture.body),
            ("image/png", &[1, 2][..])
        );
    }

    #[test]
    fn a_page_gets_no_origin_and_no_window_of_the_app() {
        let policy = policy(&["tauri://localhost".to_string()]);
        assert!(policy.contains("sandbox allow-scripts allow-forms allow-modals;"));
        assert!(!policy.contains("allow-same-origin"));
        assert!(!policy.contains("ipc"));
        assert!(policy.ends_with("frame-ancestors tauri://localhost"));
    }
}
