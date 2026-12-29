//! What Claude Code says after `/model` and `/effort`. Its answers and hooks
//! name the new ones only with the next message.

use serde_json::Value;

use super::teammates;
use super::text::{inside, short};

/// The model and the effort that somebody chose, and when.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Chosen {
    pub model: Option<(i64, String)>,
    pub effort: Option<(i64, String)>,
}

impl Chosen {
    /// `newer` came after this.
    pub(super) fn then(self, newer: Self) -> Self {
        Self {
            model: newer.model.or(self.model),
            effort: newer.effort.or(self.effort),
        }
    }
}

/// The newest: what was chosen, or what Claude has named since. `named` is
/// from a hook, `written` the last one in the transcript.
pub(super) fn newest(
    chosen: Option<&(i64, String)>,
    named: Option<(i64, &String)>,
    written: Option<&String>,
) -> Option<String> {
    let chosen = chosen.filter(|(at_ms, _)| named.is_none_or(|(named_ms, _)| named_ms < *at_ms));
    let Some((_, chosen)) = chosen else {
        return named.map(|(_, name)| name).or(written).cloned();
    };
    // An answer leaves out the end of `claude-opus-5-6[1m]`.
    let other = written.filter(|name| !chosen.starts_with(name.as_str()));
    Some(other.unwrap_or(chosen).clone())
}

/// What the line `row` of the transcript says about it.
pub(super) fn chosen(row: &Value, at_ms: i64) -> Chosen {
    let text = match row["content"].as_str() {
        Some(text) => text,
        None => teammates::first_text(&row["message"]["content"]),
    };
    let Some(said) = inside(text, "local-command-stdout") else {
        return Chosen::default();
    };
    let said = said.trim();
    let level = ["Set effort level to ", "Effort level set to "];
    let level = level.iter().find_map(|words| said.strip_prefix(words));
    let level = level.and_then(|rest| rest.split([' ', ':']).next());
    let level = level.filter(|level| level.chars().all(|c| c.is_ascii_lowercase()));
    let level = level.filter(|level| !level.is_empty());
    Chosen {
        model: model_in(said).map(|id| (at_ms, id)),
        effort: level.map(|level| (at_ms, short(level))),
    }
}

/// ``Set model to `Sonnet 5.6` and saved …``, as the id `claude-sonnet-5-6`.
/// Any other name waits for the next answer.
fn model_in(said: &str) -> Option<String> {
    let name = said.strip_prefix("Set model to ")?.strip_prefix('`')?;
    let (name, _) = name.split_once('`')?;
    if name.starts_with("claude-") {
        return Some(short(name));
    }
    let (name, long) = match name.strip_suffix(" (1M context)") {
        Some(name) => (name, "[1m]"),
        None => (name, ""),
    };
    let (family, version) = name.split_once(' ')?;
    let is_family = family.chars().all(|c| c.is_ascii_alphabetic());
    let is_version = version.split('.').all(|part| part.parse::<u32>().is_ok());
    let (family, version) = (family.to_lowercase(), version.replace('.', "-"));
    (is_family && is_version).then(|| format!("claude-{family}-{version}{long}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn said(text: &str) -> Chosen {
        let text = format!("<local-command-stdout>{text}</local-command-stdout>");
        chosen(&json!({"message": {"content": text}}), 7)
    }

    #[test]
    fn the_model_is_known_before_the_next_answer() {
        let model = |text: &str| said(text).model.map(|(_, id)| id);
        for (name, id) in [
            ("Sonnet 5.6", "claude-sonnet-5-6"),
            ("Opus 5.6 (1M context)", "claude-opus-5-6[1m]"),
            ("Fable 5", "claude-fable-5"),
            ("claude-opus-4-8", "claude-opus-4-8"),
        ] {
            let text = format!("Set model to `{name}` and saved as your default for new sessions");
            assert_eq!(model(&text).as_deref(), Some(id));
        }
        for other in [
            "Kept model as `Opus 5.6`",
            "Set model to `Default (recommended)`",
            "Set model to Opus",
        ] {
            assert_eq!(said(other), Chosen::default(), "{other}");
        }
        assert_eq!(
            chosen(&json!({"message": {"content": "Hi"}}), 7),
            Chosen::default()
        );
    }

    #[test]
    fn the_effort_is_known_too() {
        let high = said("Set effort level to high (saved as your default for new sessions): Much");
        assert_eq!(high.effort, Some((7, "high".to_string())));
        assert_eq!(high.model, None);
        let auto = said("Effort level set to auto").effort;
        assert_eq!(auto, Some((7, "auto".to_string())));
        assert_eq!(
            said("Not applied: CLAUDE_CODE_EFFORT_LEVEL=low"),
            Chosen::default()
        );
    }

    #[test]
    fn a_hook_after_it_knows_better() {
        let [chosen, hook] = ["chosen", "hook"].map(str::to_string);
        let at = (5, chosen.clone());
        let of = |ms: i64| newest(Some(&at), Some((ms, &hook)), Some(&chosen));
        assert_eq!(of(4).as_ref(), Some(&chosen));
        assert_eq!(of(6).as_ref(), Some(&hook));
        // An answer since then is the last one in the transcript.
        let answer = "answer".to_string();
        assert_eq!(newest(Some(&at), None, Some(&answer)), Some(answer.clone()));
        assert_eq!(newest(None, Some((1, &hook)), Some(&answer)), Some(hook));
        let long = (5, "claude-opus-5-6[1m]".to_string());
        let answer = "claude-opus-5-6".to_string();
        let now = newest(Some(&long), None, Some(&answer));
        assert_eq!(now, Some(long.1.clone()));
    }
}
