//! What an agent is told that takes a session over: the part of the
//! conversation that it has not seen.

use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::path::Path;

use serde_json::Value;

use super::super::by_whom;
use super::super::history::{clean_prompt, is_from_a_person};
use super::SessionAgent;
use super::chain::Chain;
use super::talk::{HOOK_SAID, marked};

/// All of it, in bytes. About 10,000 tokens.
const MAX_TEXT: usize = 40_000;
/// Of these, for the summary that Claude wrote when it compacted.
const MAX_SUMMARY: usize = 14_000;
/// Of one message.
const MAX_MESSAGE: usize = 8_000;
const MAX_COMMAND: usize = 300;
const MAX_RESULT: usize = 200;

#[derive(Debug)]
enum Piece {
    User(String),
    /// Who sent it, or who decided something.
    ByWhom(String),
    Agent(String),
    /// What it did, and the call it was.
    Did(String, String),
}

/// `None` when `agent` has seen all of it, or there is nothing. `knows`: it
/// goes on with its own conversation, where it was in this session before.
pub(super) fn for_agent(
    record: &Path,
    agent: SessionAgent,
    knows: bool,
) -> io::Result<Option<String>> {
    let file = match File::open(record) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let unseen = Unseen::read(&file, agent, knows)?;
    if unseen.parts.is_empty() && unseen.summary.is_none() {
        return Ok(None);
    }
    Ok(Some(unseen.text(record)))
}

#[derive(Default)]
struct Unseen {
    /// The newest first.
    parts: Vec<(SessionAgent, Piece)>,
    summary: Option<String>,
    /// By call: whether it failed, and how the answer begins.
    answers: HashMap<String, (bool, String)>,
    /// The agent was here before, and knows what came earlier.
    knows_more: bool,
}

impl Unseen {
    fn read(file: &File, agent: SessionAgent, knows: bool) -> io::Result<Self> {
        let mut unseen = Self::default();
        let mut chain = Chain::new(file)?;
        let mut segment: Vec<Piece> = Vec::new();
        while let Some(line) = chain.next()? {
            let row = line.row;
            unseen.note_answers(&row);
            if !line.on_chain {
                continue;
            }
            if let Some(holder) = marked(&row) {
                if knows && holder == agent && !segment.is_empty() {
                    unseen.knows_more = true;
                    return Ok(unseen);
                }
                unseen.belongs_to(holder, &mut segment);
            } else if row["isCompactSummary"] == true {
                unseen.belongs_to(SessionAgent::Claude, &mut segment);
                unseen.summary = Some(text_of(&row["message"]["content"]));
                break;
            } else {
                pieces(&row, &mut segment);
            }
        }
        unseen.belongs_to(SessionAgent::Claude, &mut segment);
        Ok(unseen)
    }

    fn belongs_to(&mut self, holder: SessionAgent, segment: &mut Vec<Piece>) {
        let pieces = segment.drain(..).map(|piece| (holder, piece));
        self.parts.extend(pieces);
    }

    fn note_answers(&mut self, row: &Value) {
        for block in row["message"]["content"].as_array().into_iter().flatten() {
            if let Some(call) = block["tool_use_id"].as_str() {
                let text = match block["content"].as_str() {
                    Some(text) => text.to_string(),
                    None => text_of(&block["content"]),
                };
                let first = text.trim().lines().next().unwrap_or_default();
                let answer = (block["is_error"] == true, cut(first, MAX_RESULT));
                self.answers.insert(call.to_string(), answer);
            }
        }
    }

    fn say(&self, holder: SessionAgent, piece: &Piece) -> String {
        let name = holder.name();
        match piece {
            Piece::User(text) => format!("User: {}", cut(text, MAX_MESSAGE)),
            Piece::ByWhom(note) => format!("[{note}]"),
            Piece::Agent(text) => format!("{name}: {}", cut(text, MAX_MESSAGE)),
            Piece::Did(what, call) => {
                let answer = match self.answers.get(call) {
                    Some((true, why)) => format!(" (failed: {why})"),
                    Some((false, said)) if !said.is_empty() => format!(" (gave: {said})"),
                    _ => String::new(),
                };
                format!("[{name} used {what}{answer}]")
            }
        }
    }

    fn text(&self, record: &Path) -> String {
        let summary = self.summary.as_deref().unwrap_or_default().trim();
        let summary = cut(summary, MAX_SUMMARY);
        let mut room = MAX_TEXT - summary.len();
        let mut said = Vec::new();
        for (holder, piece) in &self.parts {
            let text = self.say(*holder, piece);
            let Some(left) = room.checked_sub(text.len() + 2) else {
                break;
            };
            room = left;
            said.push(text);
        }
        let is_cut = said.len() < self.parts.len();
        said.reverse();
        let which = match self.knows_more {
            true => "what happened in it since your last answer",
            false => "the conversation so far",
        };
        let mut text = format!(
            "You take over a session that another coding agent worked on, in the same folder. \
             Below is {which}. Take it as your own memory of the session: go on from it when the \
             user writes, and do not do again what is done. Files may have changed since you \
             last read them. Every message and result in full, one JSON object per line: {}\n",
            record.display()
        );
        if !summary.is_empty() {
            text.push_str("\n<summary_of_the_earlier_part>\n");
            text.push_str(&summary);
            text.push_str("\n</summary_of_the_earlier_part>\n");
        }
        text.push_str("\n<conversation>\n");
        if is_cut {
            text.push_str("[Older messages are left out here. The file above has them.]\n\n");
        }
        text.push_str(&said.join("\n\n"));
        text.push_str("\n</conversation>\n");
        text
    }
}

/// What stands in one line, the last first.
fn pieces(row: &Value, to: &mut Vec<Piece>) {
    let content = &row["message"]["content"];
    let mut found = Vec::new();
    match row["type"].as_str().unwrap_or_default() {
        "assistant" if row["isApiErrorMessage"] != true => {
            for block in content.as_array().into_iter().flatten() {
                let text = |key: &str| block[key].as_str().unwrap_or_default();
                match text("type") {
                    "text" if !text("text").trim().is_empty() => {
                        found.push(Piece::Agent(text("text").trim().to_string()));
                    }
                    "tool_use" => {
                        let what = did(text("name"), &block["input"]);
                        found.push(Piece::Did(what, text("id").to_string()));
                    }
                    _ => {}
                }
            }
        }
        "user" if row["isMeta"] != true => found.extend(by_a_person(content)),
        "attachment" if row["attachment"]["type"] == "queued_command" => {
            found.extend(by_a_person(&row["attachment"]["prompt"]));
        }
        "attachment" if row["attachment"]["type"] == HOOK_SAID => {
            let said = row["attachment"]["content"]
                .as_array()
                .into_iter()
                .flatten();
            let notes = said.filter_map(Value::as_str);
            let notes = notes.filter(|text| by_whom::is_note(text));
            found.extend(notes.map(|text| Piece::ByWhom(text.to_string())));
        }
        _ => {}
    }
    to.extend(found.into_iter().rev());
}

fn by_a_person(content: &Value) -> Option<Piece> {
    let is_answer = |block: &Value| block["type"] == "tool_result";
    if content
        .as_array()
        .is_some_and(|all| all.iter().any(is_answer))
    {
        return None;
    }
    let text = clean_prompt(&text_of(content));
    // Claude Code writes these itself, in the place of a person.
    let own = [
        "[Request interrupted by user",
        "<command-",
        "<local-command-",
        "<bash-",
        "<system-reminder>",
    ];
    let is_own = own.iter().any(|start| text.starts_with(start));
    (!is_own && is_from_a_person(&text)).then_some(Piece::User(text))
}

fn text_of(content: &Value) -> String {
    if let Some(text) = content.as_str() {
        return text.to_string();
    }
    let part = |block: &Value| match block["type"].as_str() {
        Some("image") => Some("[Image]".to_string()),
        _ => block["text"].as_str().map(str::to_string),
    };
    let parts = content.as_array().into_iter().flatten().filter_map(part);
    parts.collect::<Vec<_>>().join("\n")
}

fn did(tool: &str, input: &Value) -> String {
    let keys = [
        "command",
        "file_path",
        "notebook_path",
        "path",
        "pattern",
        "query",
        "url",
        "description",
        "prompt",
    ];
    let about = keys.iter().find_map(|key| input[*key].as_str());
    match about.map(|about| about.split_whitespace().collect::<Vec<_>>().join(" ")) {
        Some(about) if !about.is_empty() => format!("{tool}: {}", cut(&about, MAX_COMMAND)),
        _ => tool.to_string(),
    }
}

/// The start of a longer text, and a little of its end.
fn cut(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let start = text.floor_char_boundary(max * 3 / 4);
    let end = text.ceil_char_boundary(text.len() - max / 5);
    format!("{} … {}", &text[..start], &text[end..])
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::record::Record;
    use super::super::talk::{self, Line, Said, Talk};
    use super::*;

    struct Session {
        _dir: tempfile::TempDir,
        record: Record,
        talk: Talk,
    }

    impl Session {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let record = Record::at(dir.path().join("r.jsonl"), "r".into());
            record.begin(None).unwrap();
            let talk = record.hand_to(SessionAgent::Claude, "/w").unwrap();
            Self {
                _dir: dir,
                record,
                talk,
            }
        }

        fn say(&mut self, said: Said) {
            let at = talk::now();
            self.record.add(&self.talk.take(Line { said, at })).unwrap();
        }

        fn hand_to(&mut self, agent: SessionAgent) {
            self.talk = self.record.hand_to(agent, "/w").unwrap();
        }

        fn told(&self, agent: SessionAgent) -> Option<String> {
            for_agent(&self.record.path, agent, true).unwrap()
        }
    }

    fn prompt(text: &str) -> Said {
        Said::Prompt(text.into())
    }

    fn text(text: &str) -> Said {
        Said::Text(text.into())
    }

    use SessionAgent::{Antigravity, Claude, Codex};

    #[test]
    fn an_agent_is_told_only_what_it_has_not_seen() {
        let mut session = Session::new();
        assert_eq!(session.told(Codex), None);
        session.say(prompt("The code is HERON-42."));
        session.say(text("Noted."));
        let told = session.told(Codex).unwrap();
        assert!(told.contains("User: The code is HERON-42.\n\nClaude: Noted."));
        assert!(told.contains("the conversation so far"));

        // Opened, but never asked: it still has to hear all of it.
        session.hand_to(Codex);
        assert_eq!(session.told(Codex).unwrap(), told);
        session.say(prompt("Run the tests"));
        session.say(Said::Call {
            id: "c".into(),
            name: "Bash".into(),
            input: json!({"command": "npm  test"}),
        });
        session.say(Said::Answer {
            id: "c".into(),
            text: "2 failed\nmore".into(),
            failed: true,
        });
        assert_eq!(session.told(Codex), None);

        session.hand_to(Antigravity);
        let told = session.told(Antigravity).unwrap();
        assert!(told.contains("HERON-42"));
        assert!(
            told.contains("[Codex used Bash: npm test (failed: 2 failed)]"),
            "{told}"
        );
        session.say(prompt("Fix them"));
        session.say(text("Fixed."));
        // Codex knows what came before it left.
        let told = session.told(Codex).unwrap();
        assert!(told.contains("since your last answer"));
        assert!(told.contains("User: Fix them\n\nAntigravity: Fixed."));
        assert!(!told.contains("HERON-42") && !told.contains("npm test"));
        assert!(session.told(Claude).is_some());
        // Unless its own conversation is gone.
        let told = for_agent(&session.record.path, Codex, false)
            .unwrap()
            .unwrap();
        assert!(told.contains("HERON-42") && told.contains("Antigravity: Fixed."));
    }

    #[test]
    fn who_said_what_is_handed_over_too() {
        let mut session = Session::new();
        session.say(prompt("Use Postgres"));
        let note = "Owlroom: the message \"Use Postgres\" was sent by Mai (BA).";
        session.say(Said::Note(note.into()));
        // Of another hook of the person.
        session.say(Said::Note("It is Monday.".into()));
        session.say(text("Noted."));
        let told = session.told(Codex).unwrap();
        let said = format!("User: Use Postgres\n\n[{note}]\n\nClaude: Noted.");
        assert!(told.contains(&said), "{told}");
        assert!(!told.contains("Monday"));
    }

    #[test]
    fn a_long_conversation_loses_its_oldest_part() {
        let mut session = Session::new();
        for n in 0..60 {
            session.say(prompt(&format!("message {n} {}", "ư".repeat(600))));
        }
        let told = session.told(Codex).unwrap();
        assert!(told.len() < MAX_TEXT + 1_500, "{}", told.len());
        assert!(told.contains("Older messages are left out"));
        assert!(told.contains("message 59 ") && !told.contains("message 0 "));
    }

    #[test]
    fn a_compacted_conversation_begins_with_its_summary() {
        let mut session = Session::new();
        session.say(prompt("before"));
        let row = |kind: &str, uuid: &str, parent: Value, more: Value| {
            let mut row = json!({"type": kind, "uuid": uuid, "parentUuid": parent,
                "isSidechain": false});
            row.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            row
        };
        let summary = json!({"isCompactSummary": true, "message": {"content": "They want X."}});
        let after = json!({"message": {"role": "user", "content": "after"}});
        let undone = json!({"message": {"role": "user", "content": "taken back"}});
        let rows = [
            row(
                "system",
                "b",
                Value::Null,
                json!({"subtype": "compact_boundary"}),
            ),
            row("user", "s", json!("b"), summary),
            row("user", "x", json!("s"), undone),
            row("user", "u", json!("s"), after),
        ];
        session.record.add(&rows).unwrap();
        let told = session.told(Codex).unwrap();
        assert!(told.contains("They want X.") && told.contains("User: after"));
        assert!(!told.contains("before") && !told.contains("taken back"));
    }
}
