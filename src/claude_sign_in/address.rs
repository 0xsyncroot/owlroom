//! The address an API key is for.

use sha2::{Digest, Sha256};
use url::Url;

/// Where Claude Code goes without a base URL.
pub(super) const ANTHROPIC: &str = "https://api.anthropic.com";

/// Why something is no base URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Wrong {
    NoWeb,
    /// A name or password would be shown, and Claude can't use them.
    Login,
}

/// What was typed as a base URL, in one way of writing: `None` for nothing.
/// Claude Code adds `/v1/messages` itself, while people copy addresses with
/// it, or with `/v1`.
pub(super) fn clean(typed: &str) -> Result<Option<String>, Wrong> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Ok(None);
    }
    let mut url = Url::parse(typed).map_err(|_| Wrong::NoWeb)?;
    // `http:host` and `https:/host` are read as if the slashes were there.
    let lower = typed.to_ascii_lowercase();
    let is_web = lower.starts_with("http://") || lower.starts_with("https://");
    if !is_web || url.host_str().is_none() {
        return Err(Wrong::NoWeb);
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(Wrong::Login);
    }
    url.set_query(None);
    url.set_fragment(None);
    // Only the path: a host can have the name `messages` too.
    let path = url.path().trim_end_matches('/');
    let ends = ["/v1/messages", "/v1"];
    let cut = ends.iter().find_map(|end| path.strip_suffix(end));
    let path = cut.unwrap_or(path).to_string();
    url.set_path(&path);
    Ok(Some(url.as_str().trim_end_matches('/').to_string()))
}

/// Whether Claude Code goes to `address` when its variable for the base URL
/// says `value`.
pub(super) fn is_at(value: &str, address: &str) -> bool {
    value == address
        || match clean(value) {
            Ok(Some(cleaned)) => cleaned == address,
            Ok(None) => address == ANTHROPIC,
            Err(_) => false,
        }
}

/// The host, with a port that is not the usual one.
pub(super) fn host(address: &str) -> String {
    let url = Url::parse(address).ok();
    let host = url.as_ref().and_then(|url| {
        let host = url.host_str()?;
        Some(match url.port() {
            Some(port) => format!("{host}:{port}"),
            None => host.to_string(),
        })
    });
    host.unwrap_or_else(|| address.to_string())
}

/// Tells addresses apart in a command. It is short and no secret.
pub(super) fn mark(address: &str) -> String {
    hex::encode(&Sha256::digest(address.as_bytes())[..8])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_written_in_one_way() {
        let cleaned = |typed: &str| clean(typed).unwrap();
        assert_eq!(cleaned("  "), None);
        for typed in [
            "https://gw.example.com",
            " https://gw.example.com/ ",
            "https://GW.example.com//",
            "https://gw.example.com/v1",
            "https://gw.example.com/v1/",
            "https://gw.example.com/v1/messages",
            "https://gw.example.com/v1/messages/",
            "https://gw.example.com:443/?a=b#c",
        ] {
            assert_eq!(
                cleaned(typed).as_deref(),
                Some("https://gw.example.com"),
                "{typed}"
            );
        }
        let kept = "http://10.0.0.1:4000/team/anthropic";
        assert_eq!(cleaned(kept).as_deref(), Some(kept));
        assert_eq!(cleaned(&format!("{kept}/v1")).as_deref(), Some(kept));
        for host in ["http://messages", "http://v1", "http://v1/messages"] {
            assert_eq!(cleaned(host).as_deref(), Some(host));
            assert_eq!(cleaned(&format!("{host}/v1/")).as_deref(), Some(host));
        }
        assert_eq!(
            cleaned("https://gw.example.com/v1/v1").as_deref(),
            Some("https://gw.example.com/v1")
        );
    }

    #[test]
    fn an_address_is_known_in_every_way_of_writing() {
        let gateway = "https://gw.example.com";
        for value in [
            gateway,
            "https://gw.example.com/v1/",
            " https://GW.example.com",
        ] {
            assert!(is_at(value, gateway), "{value}");
        }
        for value in ["", "https://gw.example.org", "http://gw.example.com", "gw"] {
            assert!(!is_at(value, gateway), "{value}");
        }
        assert!(is_at("", ANTHROPIC));
        // As it was saved, though it can be cut once more.
        let twice = "https://gw.example.com/v1";
        assert!(is_at(twice, twice));
    }

    #[test]
    fn only_web_addresses_are_taken() {
        for typed in [
            "gw.example.com",
            "gw.example.com:8080",
            "localhost:4000",
            "ftp://gw.example.com",
            "file:///etc/passwd",
            "http:gw.example.com",
            "https:/gw.example.com",
            "https://",
            "https://gw example.com",
        ] {
            assert_eq!(clean(typed), Err(Wrong::NoWeb), "{typed}");
        }
        for typed in [
            "https://me:secret@gw.example.com",
            "http://me@gw.example.com/v1",
        ] {
            assert_eq!(clean(typed), Err(Wrong::Login), "{typed}");
        }
    }

    #[test]
    fn a_host_is_named_with_its_port() {
        assert_eq!(host(ANTHROPIC), "api.anthropic.com");
        assert_eq!(host("http://10.0.0.1:4000/team"), "10.0.0.1:4000");
        assert_eq!(host("http://[::1]:4000"), "[::1]:4000");
    }

    #[test]
    fn a_mark_belongs_to_one_address() {
        assert_eq!(mark(ANTHROPIC).len(), 16);
        assert_eq!(mark(ANTHROPIC), mark(ANTHROPIC));
        assert_ne!(mark(ANTHROPIC), mark("https://gw.example.com"));
        assert_ne!(
            mark("http://gw.example.com"),
            mark("https://gw.example.com")
        );
    }
}
