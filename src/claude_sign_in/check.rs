//! Try a key once, before it is saved.

use std::time::Duration;

use reqwest::header::{AUTHORIZATION, HeaderValue};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const WAIT: Duration = Duration::from_secs(10);
/// An error in the format of Claude's API is far shorter.
const MAX_REPLY: usize = 64 * 1024;

/// What the address said about a key that was saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Check {
    Accepted,
    /// It did not answer, has no Claude API or said something else.
    #[default]
    #[serde(other)]
    Unchecked,
}

/// `None` when the address refuses the key. The request names no model and
/// has no message, so it starts nothing that could be billed.
pub(super) async fn ask(address: &str, key: &str) -> Option<Check> {
    match reply(address, key).await {
        Some((status, body)) => read(status, &body),
        None => Some(Check::Unchecked),
    }
}

async fn reply(address: &str, key: &str) -> Option<(u16, Vec<u8>)> {
    let secret = |text: &str| {
        let mut value = HeaderValue::from_str(text).ok()?;
        value.set_sensitive(true);
        Some(value)
    };
    // The key is for this address, not for one that it sends us to.
    let client = reqwest::Client::builder()
        .timeout(WAIT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()?;
    let mut response = client
        .post(format!("{address}/v1/messages"))
        .header("x-api-key", secret(key)?)
        .header(AUTHORIZATION, secret(&format!("Bearer {key}"))?)
        .header("anthropic-version", "2023-06-01")
        .json(&serde_json::json!({}))
        .send()
        .await
        .ok()?;
    let status = response.status().as_u16();
    let mut body = Vec::new();
    while let Ok(Some(part)) = response.chunk().await {
        body.extend_from_slice(&part);
        if body.len() > MAX_REPLY {
            break;
        }
    }
    Some((status, body))
}

fn read(status: u16, body: &[u8]) -> Option<Check> {
    // `{"type":"error","error":{"type":"invalid_request_error",…}}`
    let body = serde_json::from_slice::<Value>(body).unwrap_or_default();
    let error = body["error"]["type"].as_str();
    let error = error.filter(|_| body["type"] == "error");
    match (status, error) {
        (401, _) | (403, Some("authentication_error" | "permission_error")) => None,
        (400, Some(_)) => Some(Check::Accepted),
        _ => Some(Check::Unchecked),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(kind: &str) -> String {
        format!(r#"{{"type":"error","error":{{"type":"{kind}","message":"x"}}}}"#)
    }

    #[test]
    fn only_an_address_that_says_so_refuses_a_key() {
        let said = |status, body: &str| read(status, body.as_bytes());
        assert_eq!(said(401, &error("authentication_error")), None);
        assert_eq!(said(401, "Unauthorized"), None);
        assert_eq!(said(403, &error("permission_error")), None);
        assert_eq!(said(403, &error("authentication_error")), None);
        // A firewall in between.
        assert_eq!(said(403, "<html>Blocked"), Some(Check::Unchecked));
        assert_eq!(said(403, &error("api_error")), Some(Check::Unchecked));
    }

    #[test]
    fn a_key_is_accepted_only_by_claudes_own_api() {
        let said = |status, body: &str| read(status, body.as_bytes()).unwrap();
        let invalid = error("invalid_request_error");
        assert_eq!(said(400, &invalid), Check::Accepted);
        // OpenAI's format has no `type` around the error.
        let other = r#"{"error":{"type":"invalid_request_error"}}"#;
        assert_eq!(said(400, other), Check::Unchecked);
        assert_eq!(said(400, "Bad Request"), Check::Unchecked);
        for status in [200, 301, 404, 405, 429, 500, 529] {
            assert_eq!(said(status, &invalid), Check::Unchecked, "{status}");
        }
    }

    #[test]
    fn a_result_of_a_newer_version_is_not_taken_for_a_yes() {
        let read = |text: &str| serde_json::from_str::<Check>(text).unwrap();
        assert_eq!(read(r#""accepted""#), Check::Accepted);
        assert_eq!(read(r#""expired""#), Check::Unchecked);
    }
}
