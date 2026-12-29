//! Asks Codex about itself, without opening it.

use std::process::Stdio;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

use super::super::offers;

/// It answers within a second, and much later on a busy computer.
const ANSWER_WAIT: Duration = Duration::from_secs(20);

/// The answers to `asks`, each a method and its parameters. Null for one that
/// this version of Codex doesn't know. `cmd` is its `app-server`, which ends
/// with this.
pub(in super::super) async fn codex<const N: usize>(
    mut cmd: Command,
    asks: [(&str, Value); N],
) -> Result<[Value; N], String> {
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let asked = async {
        let mut input = child.stdin.take()?;
        let mut output = BufReader::new(child.stdout.take()?).lines();
        let me =
            json!({"name": "owlroom", "title": "Owlroom", "version": env!("CARGO_PKG_VERSION")});
        let hello = json!({"clientInfo": me, "capabilities": {"experimentalApi": true}});
        let mut lines = vec![
            json!({"id": 0, "method": "initialize", "params": hello}),
            json!({"method": "initialized"}),
        ];
        let numbered = asks.into_iter().enumerate();
        lines.extend(
            numbered.map(
                |(n, (method, params))| json!({"id": n + 1, "method": method, "params": params}),
            ),
        );
        for line in &lines {
            input.write_all(format!("{line}\n").as_bytes()).await.ok()?;
        }
        let mut answers = std::array::from_fn(|_| Value::Null);
        let mut open = N + 1;
        while open > 0 {
            let line = output.next_line().await.ok()??;
            let Ok(mut said) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            // It asks things itself, with numbers of its own.
            let id = said["id"].as_u64().filter(|_| said["method"].is_null());
            let Some(id) = id.and_then(|id| usize::try_from(id).ok()) else {
                continue;
            };
            if let Some(answer) = id.checked_sub(1).and_then(|n| answers.get_mut(n)) {
                *answer = said["result"].take();
            }
            open -= 1;
        }
        Some(answers)
    };
    // What it was asked with closes here, which ends it. Nobody waits for that.
    let answers = tokio::time::timeout(ANSWER_WAIT, asked).await;
    tokio::spawn(offers::end(child));
    answers
        .map_err(|_| "no answer in time".to_string())?
        .ok_or_else(|| "it ended".to_string())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn says(script: &str) -> Command {
        let mut cmd = crate::process::command("sh");
        cmd.args(["-c", script]);
        cmd
    }

    #[tokio::test]
    async fn answers_come_in_the_order_of_the_questions() {
        let script = r#"
            read -r hello; read -r ready; read -r one; read -r two
            echo 'a line that is no JSON'
            echo '{"id":0,"result":{}}'
            echo '{"id":1,"method":"it/asks","params":{}}'
            echo '{"id":2,"error":{"code":-32601}}'
            echo "{\"id\":1,\"result\":$one}"
            read -r more"#;
        let asks = [
            ("skills/list", json!({"cwds": ["/w"]})),
            ("new/one", json!({})),
        ];
        let [first, second] = codex(says(script), asks).await.unwrap();
        assert_eq!(first["method"], "skills/list");
        assert_eq!(first["params"]["cwds"][0], "/w");
        assert!(second.is_null());
    }

    #[tokio::test]
    async fn one_that_ends_has_no_answer() {
        let ended = codex(says("exit 1"), [("a", json!({}))]).await;
        assert!(ended.is_err());
    }
}
