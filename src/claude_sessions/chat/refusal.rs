//! What a person said when they refused something in the terminal. No hook
//! tells it, only the transcript.

use serde::Deserialize;

use super::lines::{Backward, Line, complete_end};
use super::place::Transcript;

/// More than one turn writes between a refusal and its end.
const MAX_LINES: usize = 5_000;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Refusal {
    prompt_id: Option<String>,
    user_feedback: Option<String>,
}

/// The words of the last refusal in the turn that began with `prompt_id`.
/// May block.
pub(in super::super) fn words(transcript: &Transcript, prompt_id: &str) -> Option<String> {
    let file = transcript.open().ok()??;
    let mut lines = Backward::new(&file, complete_end(&file).ok()?);
    for _ in 0..MAX_LINES {
        let Line::Text(_, line) = lines.next().ok()?? else {
            continue;
        };
        let Ok(row) = serde_json::from_slice::<Refusal>(&line) else {
            continue;
        };
        if row.prompt_id.is_some_and(|id| id != prompt_id) {
            return None;
        }
        if row.user_feedback.is_some() {
            return row.user_feedback;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_are_those_of_this_turn() {
        let file = tempfile::NamedTempFile::new().unwrap();
        // As Claude Code 2.1.354 writes them.
        let lines = [
            r#"{"promptId":"p1","type":"user","toolDenialKind":"user-rejected","userFeedback":"use a file"}"#,
            r#"{"type":"assistant","message":{"content":[]}}"#,
            r#"{"promptId":"p2","type":"user","message":{"content":"two"}}"#,
            r#"{"type":"assistant","userFeedback":7}"#,
        ];
        let said = |count: usize, prompt: &str| {
            std::fs::write(file.path(), lines[..count].join("\n") + "\n").unwrap();
            words(&Transcript::at(file.path()), prompt)
        };
        assert_eq!(said(2, "p1").as_deref(), Some("use a file"));
        assert_eq!(said(4, "p2"), None);
        assert_eq!(said(4, "p1"), None);
        assert_eq!(said(0, "p1"), None);
    }
}
