//! How full the conversation is: what its last answer was read with, and what
//! Claude Code's own `/context` said about it. No number is made up here: a
//! limit that Claude Code has not told stays unknown.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use serde::{Serialize, Serializer};
use serde_json::Value;

use super::super::ClaudeHost;
use super::super::history::clean_text;
use super::teammates;
use super::text::{inside, short};

const MAX_PARTS: usize = 40;
const MAX_LISTS: usize = 12;
const MAX_ITEMS: usize = 60;

/// Something that takes room in the context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContextPart {
    pub name: String,
    /// Where it comes from, such as the path of a memory file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    pub tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContextList {
    pub name: String,
    pub items: Vec<ContextPart>,
}

/// What `/context` said.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContextReport {
    pub at_ms: i64,
    pub model: String,
    pub used: u64,
    pub limit: u64,
    /// In its order, the free space and the buffer among them.
    pub parts: Vec<ContextPart>,
    pub lists: Vec<ContextList>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ContextUse {
    /// `None` before the first answer, and after the conversation was
    /// compacted until the next one.
    pub used: Option<u64>,
    /// Where Claude Code compacts, as it said itself for this model.
    pub limit: Option<u64>,
    /// When Claude Code last told all of it.
    pub reported_at_ms: Option<i64>,
    /// Only when it is new to the one who gets this.
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "as_is")]
    pub report: Option<Arc<ContextReport>>,
}

fn as_is<S: Serializer>(report: &Option<Arc<ContextReport>>, to: S) -> Result<S::Ok, S::Error> {
    report.as_deref().serialize(to)
}

impl ContextUse {
    /// The same for somebody who has seen `sent`. Events come many times a
    /// second, and the report is long.
    pub(super) fn since(&self, sent: Option<&Self>) -> Self {
        let known = sent.is_some_and(|sent| sent.reported_at_ms == self.reported_at_ms);
        let report = self.report.clone().filter(|_| !known);
        Self {
            report,
            ..self.clone()
        }
    }
}

/// What a line of the transcript says about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Told {
    Report(Arc<ContextReport>),
    /// The limit is another one from then on: `/autocompact` was used.
    Moved {
        at_ms: i64,
        limit: Option<u64>,
    },
}

impl Told {
    pub(super) fn report(&self) -> Option<&Arc<ContextReport>> {
        match self {
            Self::Report(report) => Some(report),
            Self::Moved { .. } => None,
        }
    }
}

/// What the line `row` of the transcript tells, one that is no answer.
pub(super) fn told(row: &Value, at_ms: i64) -> Option<Told> {
    let text = match row["content"].as_str() {
        Some(text) => text,
        None => teammates::first_text(&row["message"]["content"]),
    };
    if row["isMeta"] == true {
        return read_report(text, at_ms).map(|report| Told::Report(Arc::new(report)));
    }
    // `Auto-compact window for Opus 5.6 set to 500k tokens`
    let said = inside(text, "local-command-stdout")?.trim();
    let said = said.strip_prefix("Auto-compact window ")?;
    let limit = said.split_once("set to ").and_then(|(_, to)| {
        let (count, rest) = to.split_once(' ')?;
        tokens(count).filter(|_| rest.starts_with("tokens"))
    });
    Some(Told::Moved { at_ms, limit })
}

/// Whether the line is what `/context all` printed in the terminal. The app
/// asks for it, and shows it in a panel instead of the chat.
pub(super) fn is_printed(row: &Value) -> bool {
    let run = &row["commandRun"];
    run["command"] == "context" && run["args"] == "all"
}

/// The tokens that an answer was read with. Claude Code counts the same way.
pub(super) fn used(usage: &Value) -> Option<u64> {
    let part = |key: &str| usage[key].as_u64();
    let read = part("input_tokens")?;
    let cached = ["cache_creation_input_tokens", "cache_read_input_tokens"];
    let used = cached.iter().filter_map(|key| part(key)).sum::<u64>() + read;
    (used > 0).then_some(used)
}

/// The Markdown that `/context` leaves for Claude.
pub(super) fn read_report(text: &str, at_ms: i64) -> Option<ContextReport> {
    let text = text.trim_start();
    if !text.starts_with("## Context Usage") {
        return None;
    }
    let field = |name: &str| {
        let start = format!("**{name}:**");
        let line = text.lines().find_map(|line| line.strip_prefix(&*start));
        line.map(str::trim)
    };
    let (used, rest) = field("Tokens")?.split_once('/')?;
    let limit = rest.split('(').next()?;
    let mut report = ContextReport {
        at_ms,
        model: short(field("Model")?),
        used: tokens(used)?,
        limit: tokens(limit).filter(|limit| *limit > 0)?,
        parts: Vec::new(),
        lists: Vec::new(),
    };
    for section in text.split("\n### ").skip(1) {
        let (name, rows) = section.split_once('\n')?;
        let rows = rows.lines().filter_map(cells);
        if name.contains("by category") {
            // Name, tokens, percentage.
            let parts = rows.filter_map(|row| part(row.first()?, None, row.get(1)?));
            report.parts = parts.take(MAX_PARTS).collect();
        } else if report.lists.len() < MAX_LISTS {
            // Name, where it is from, tokens.
            let items = rows.filter_map(|row| match row.as_slice() {
                [name, about, .., tokens] => part(name, Some(about), tokens),
                [name, tokens] => part(name, None, tokens),
                _ => None,
            });
            let items: Vec<_> = items.take(MAX_ITEMS).collect();
            if !items.is_empty() {
                let name = short(name.trim());
                report.lists.push(ContextList { name, items });
            }
        }
    }
    Some(report)
}

fn cells(line: &str) -> Option<Vec<&str>> {
    let line = line.trim().strip_prefix('|')?.strip_suffix('|')?;
    Some(line.split('|').map(str::trim).collect())
}

/// `None` for the head of a table, which has no number.
fn part(name: &str, about: Option<&str>, count: &str) -> Option<ContextPart> {
    let about = about.map(clean_text);
    Some(ContextPart {
        tokens: tokens(count)?,
        name: short(name),
        about: about.filter(|about| !about.is_empty()),
    })
}

/// `~480`, `2.1k`, `43k`, `1M`.
fn tokens(text: &str) -> Option<u64> {
    let text = text.trim().trim_start_matches('~').replace(',', "");
    let (number, times) = match text.chars().last()?.to_ascii_lowercase() {
        'k' => (&text[..text.len() - 1], 1e3),
        'm' => (&text[..text.len() - 1], 1e6),
        _ => (&*text, 1.0),
    };
    let number: f64 = number.parse().ok()?;
    (0.0..1e9)
        .contains(&number)
        .then(|| (number * times).round() as u64)
}

/// The limits that Claude Code told, by the folder it works in and the model:
/// the settings are the same for all sessions there. They are kept, or each
/// start of the app would have to ask again.
#[derive(Debug, Default)]
pub(super) struct Limits {
    known: HashMap<String, Known>,
    loaded: bool,
    changed: bool,
}

/// When it was told, and the limit. `None` once it is another one.
type Known = (i64, Option<u64>);

/// More folders and models than anybody works with.
const MAX_LIMITS: usize = 300;
const SAVED_AS: &str = "claude_context_limits";

impl Limits {
    /// May block.
    pub(super) fn load(&mut self, host: &dyn ClaudeHost) {
        if std::mem::replace(&mut self.loaded, true) {
            return;
        }
        let saved = host.open_db().ok();
        let saved = saved.and_then(|db| db.get_app_setting(SAVED_AS).ok()?);
        let saved = saved.and_then(|json| serde_json::from_str(&json).ok());
        let saved: HashMap<String, Known> = saved.unwrap_or_default();
        for (key, known) in saved {
            self.known.entry(key).or_insert(known);
        }
    }

    /// May block. Does nothing while nothing is new.
    pub(super) fn save(&mut self, host: &dyn ClaudeHost) {
        if !std::mem::take(&mut self.changed) {
            return;
        }
        let saved = serde_json::to_string(&self.known).map_err(|e| e.to_string());
        let saved = saved.and_then(|json| {
            let db = host.open_db()?;
            db.set_app_setting(SAVED_AS, &json)
                .map_err(|e| e.to_string())
        });
        if let Err(e) = saved {
            tracing::debug!(target: "owlroom::pty", "context limits: {e}");
        }
    }

    /// Take what this session was told, and return the limit for `model`.
    pub(super) fn of(
        &mut self,
        folder: &Path,
        model: Option<&str>,
        told: Option<&Told>,
    ) -> Option<u64> {
        match told {
            Some(Told::Report(r)) => self.learn(key(folder, &r.model), r.at_ms, Some(r.limit)),
            // It is saved for this person: the other folders have it, too.
            Some(Told::Moved { at_ms, limit }) => {
                let model = model?;
                let here = key(folder, model);
                let ending = format!("|{model}");
                let others = self.known.keys().filter(|key| key.ends_with(&ending));
                let others: Vec<_> = others.filter(|key| **key != here).cloned().collect();
                for other in others {
                    self.learn(other, *at_ms, None);
                }
                self.learn(here, *at_ms, *limit);
            }
            None => {}
        }
        self.known.get(&key(folder, model?))?.1
    }

    fn learn(&mut self, key: String, at_ms: i64, limit: Option<u64>) {
        let news = (at_ms, limit);
        match self.known.get(&key) {
            Some(known) if known.0 > at_ms || *known == news => return,
            None if self.known.len() >= MAX_LIMITS => self.known.clear(),
            _ => {}
        }
        self.known.insert(key, news);
        self.changed = true;
    }
}

fn key(folder: &Path, model: &str) -> String {
    format!("{}|{model}", folder.display())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// From Claude Code 2.1.354.
    const REPORT: &str = "## Context Usage\n\n**Model:** claude-opus-5-6  \n\
        **Tokens:** 43k / 400k (11%)\n\n### Estimated usage by category\n\n\
        | Category | Tokens | Percentage |\n|----------|--------|------------|\n\
        | System prompt | 100 | 0.0% |\n| Skills | 2.1k | 0.5% |\n| Messages | 40.7k | 10.2% |\n\
        | Free space | 324k | 81.0% |\n\n### Memory Files\n\n| Type | Path | Tokens |\n\
        |------|------|--------|\n| Project | /a/CLAUDE.md | 1.2k |\n\n### Skills\n\n\
        | Skill | Source | Tokens |\n|-------|--------|--------|\n| dataviz | Built-in | ~480 |\n\
        | and 3 more |  | ~120 |\n\n";

    #[test]
    fn reads_what_context_leaves() {
        let report = read_report(REPORT, 7).unwrap();
        assert_eq!((report.used, report.limit), (43_000, 400_000));
        assert_eq!(report.model, "claude-opus-5-6");
        let parts: Vec<_> = report.parts.iter().map(|p| (&*p.name, p.tokens)).collect();
        let expected = [
            ("System prompt", 100),
            ("Skills", 2_100),
            ("Messages", 40_700),
            ("Free space", 324_000),
        ];
        assert_eq!(parts, expected);
        let lists = serde_json::to_value(&report.lists).unwrap();
        let memory = json!({"name": "Project", "about": "/a/CLAUDE.md", "tokens": 1200});
        assert_eq!(lists[0], json!({"name": "Memory Files", "items": [memory]}));
        assert_eq!(
            lists[1]["items"][1],
            json!({"name": "and 3 more", "tokens": 120})
        );
    }

    #[test]
    fn anything_else_is_no_report() {
        for text in [
            "Say hello",
            "## Context Usage\n\nof our app",
            "## Context Usage\n\n**Model:** m\n**Tokens:** many / 400k (1%)",
        ] {
            assert_eq!(read_report(text, 0), None, "{text}");
        }
        assert_eq!(tokens("1M"), Some(1_000_000));
        assert_eq!(tokens("1,200"), Some(1200));
        assert_eq!(tokens("--------"), None);
        assert_eq!(tokens(""), None);
    }

    #[test]
    fn counts_as_claude_code_does() {
        let usage = json!({"input_tokens": 3, "cache_creation_input_tokens": 2000,
            "cache_read_input_tokens": 41000, "output_tokens": 50});
        assert_eq!(used(&usage), Some(43_003));
        assert_eq!(used(&json!({"input_tokens": 0})), None);
        assert_eq!(used(&Value::Null), None);
    }

    #[test]
    fn a_limit_counts_for_its_folder_and_model_until_it_is_moved() {
        let mut limits = Limits::default();
        let mut of = |folder: &str, model: &str, told: Option<Told>| {
            limits.of(Path::new(folder), Some(model), told.as_ref())
        };
        let mut told = read_report(REPORT, 7).unwrap();
        let opus = "claude-opus-5-6";
        assert_eq!(of("/a", opus, None), None);
        assert_eq!(
            of("/a", opus, Some(Told::Report(Arc::new(told.clone())))),
            Some(400_000)
        );
        assert_eq!(of("/a", opus, None), Some(400_000));
        assert_eq!(of("/a", "claude-haiku-5-5", None), None);
        assert_eq!(of("/b", opus, None), None);
        assert_eq!(
            of(
                "/a",
                opus,
                Some(Told::Moved {
                    at_ms: 9,
                    limit: None
                })
            ),
            None
        );
        // The report of another session, from before.
        assert_eq!(
            of("/a", opus, Some(Told::Report(Arc::new(told.clone())))),
            None
        );
        assert_eq!(
            of(
                "/b",
                opus,
                Some(Told::Moved {
                    at_ms: 9,
                    limit: Some(500_000)
                })
            ),
            Some(500_000)
        );
        told.at_ms = 10;
        assert_eq!(
            of("/a", opus, Some(Told::Report(Arc::new(told)))),
            Some(400_000)
        );
    }

    #[test]
    fn reads_what_autocompact_said() {
        let said = |text: &str| {
            let text = format!("<local-command-stdout>{text}</local-command-stdout>");
            told(&json!({"message": {"content": text}}), 5)
        };
        let moved = |limit| Some(Told::Moved { at_ms: 5, limit });
        let text = "Auto-compact window for Opus 5.6 set to 500k tokens";
        assert_eq!(said(text), moved(Some(500_000)));
        assert_eq!(
            said("Auto-compact window for Opus 5.6 is automatic again"),
            moved(None)
        );
        assert_eq!(said("Set effort level to high"), None);
        assert_eq!(told(&json!({"message": {"content": "Say hello"}}), 5), None);
    }
}
