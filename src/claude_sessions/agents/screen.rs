//! The screens of Codex and Antigravity.
//!
//! Both draw their input box as Claude does, between two lines, only with
//! another mark. So it is read as Claude's once the mark is changed. All else
//! on their screens is their own.

use super::super::grid::Screen;
use super::super::input_box::is_line;
use super::SessionAgent;

/// What Codex shows in place of a long paste.
const CODEX_PASTE: &str = "[Pasted Content ";

impl SessionAgent {
    /// What stands before the text in its input box, and before the marked
    /// one of several choices.
    fn mark(self) -> char {
        match self {
            Self::Claude => '❯',
            Self::Codex => '›',
            Self::Antigravity => '>',
        }
    }

    /// A text that stands in the empty box. Not every console shows it in a
    /// fainter colour.
    fn is_hint(self, text: &str) -> bool {
        match self {
            Self::Claude => false,
            Self::Codex => text.starts_with("Ask Codex to do anything"),
            Self::Antigravity => text.ends_with("(shift+tab to cycle)"),
        }
    }
}

/// `screen` with an input box as Claude draws it.
pub(in super::super) fn as_claudes(agent: SessionAgent, mut screen: Screen) -> Screen {
    if agent.is_claude() || is_starting(agent, &screen.rows) {
        return screen;
    }
    if let Some(row) = box_row(agent, &screen.rows) {
        let text = |row: &str| row.trim_start_matches(agent.mark()).trim().to_string();
        let is_hint = agent.is_hint(&text(&screen.rows[row]));
        for rows in [&mut screen.rows, &mut screen.bright] {
            let Some(row) = rows.get_mut(row) else {
                continue;
            };
            let text = match is_hint {
                true => String::new(),
                false => with_claudes_paste_mark(row.strip_prefix(agent.mark()).unwrap_or(row)),
            };
            *row = format!("❯{text}");
        }
    }
    screen
}

/// Where its input box begins. It is below everything that was said.
fn box_row(agent: SessionAgent, rows: &[String]) -> Option<usize> {
    // It may have Claude's mark already.
    let begins =
        |row: &usize| rows[*row].starts_with([agent.mark(), '❯']) && is_line(&rows[row - 1]);
    let row = (1..rows.len()).rev().find(begins)?;
    rows[row..].iter().any(|row| is_line(row)).then_some(row)
}

/// Codex draws its box at once, seconds before it asks whether the folder can
/// be trusted. What is typed until then could answer that. Once it takes
/// messages, its model stands below the box.
fn is_starting(agent: SessionAgent, rows: &[String]) -> bool {
    let Some(row) = box_row(agent, rows).filter(|_| agent == SessionAgent::Codex) else {
        return false;
    };
    let below = rows[row..].iter().skip_while(|row| !is_line(row)).skip(1);
    let below: Vec<_> = below
        .map(|row| row.trim())
        .filter(|row| !row.is_empty())
        .collect();
    below == ["? for shortcuts"]
}

fn with_claudes_paste_mark(text: &str) -> String {
    let mut parts = text.split(CODEX_PASTE);
    let mut clean = parts.next().unwrap_or_default().to_string();
    for (n, part) in parts.enumerate() {
        match part.split_once(" chars]") {
            Some((count, rest)) if count.bytes().all(|b| b.is_ascii_digit()) => {
                clean.push_str(&format!("[Pasted text #{} +{count} lines]", n + 1));
                clean.push_str(rest);
            }
            _ => {
                clean.push_str(CODEX_PASTE);
                clean.push_str(part);
            }
        }
    }
    clean
}

/// What it asks a person: choices stand where its input box was.
pub(in super::super) fn asks(agent: SessionAgent, rows: &[String]) -> Option<String> {
    if agent.is_claude() || box_row(agent, rows).is_some() {
        return None;
    }
    let is_marked = |row: &String| {
        let row = row.trim_start();
        let rest = row.strip_prefix(agent.mark());
        rest.is_some_and(|rest| rest.starts_with(' ') && !rest.trim().is_empty())
    };
    let at = rows.iter().rposition(is_marked)?;
    let above = || rows[..at].iter().rev().map(|row| row.trim());
    let question = above().find_map(|row| Some(format!("{}?", row.split_once('?')?.0)));
    let title = || above().find(|row| !row.is_empty()).map(str::to_string);
    Some(question.or_else(title).unwrap_or_else(|| "…".into()))
}

/// Whether Antigravity says that it works. No hook tells when a person stops
/// it.
pub(in super::super) fn says_working(rows: &[String]) -> bool {
    rows.iter().any(|row| row.starts_with("esc to cancel"))
}

#[cfg(test)]
mod tests {
    use super::super::super::input_box::InputBox;
    use super::super::super::message::Message;
    use super::*;

    const LINE: &str = "────────────────────";

    fn rows(rows: &[&str]) -> Vec<String> {
        rows.iter().map(|row| row.to_string()).collect()
    }

    fn shown(agent: SessionAgent, inside: &[&str]) -> Option<InputBox> {
        let all = [&["● Hi", LINE], inside, &[LINE, "  below"]].concat();
        let rows = rows(&all);
        let screen = Screen {
            bright: rows.clone(),
            marks: vec![None; rows.len()],
            rows,
        };
        InputBox::read(&as_claudes(agent, screen))
    }

    use SessionAgent::{Antigravity, Codex};

    /// As Codex 0.180 begins: the box of the first two seconds is no box yet.
    #[test]
    fn codex_takes_nothing_until_it_shows_its_model() {
        let shows = |below: &[&str]| {
            let rows = rows(&[&[LINE, "› Ask Codex to do anything", LINE][..], below].concat());
            let screen = Screen {
                bright: rows.clone(),
                marks: vec![None; rows.len()],
                rows,
            };
            assert_eq!(asks(Codex, &screen.rows), None);
            InputBox::read(&as_claudes(Codex, screen)).is_some()
        };
        assert!(!shows(&["  ? for shortcuts", ""]));
        assert!(shows(&[
            "  GPT-6.3 Astra high · /tmp/a",
            "  ← for agents · ? for shortcuts"
        ]));
        assert!(shows(&["  ← for agents · ? for shortcuts"]));
    }

    /// As 0.180 and 1.6.4 draw them.
    #[test]
    fn their_boxes_are_read_as_claudes() {
        let holds = |agent, inside: &[&str], text: &str| {
            shown(agent, inside).unwrap().holds(&Message::new(text))
        };
        assert!(
            shown(Codex, &["› Ask Codex to do anything"])
                .unwrap()
                .is_empty()
        );
        let hint = "> Auto mode: edits & safe commands auto-approved (shift+tab to cycle)";
        assert!(shown(Antigravity, &[hint]).unwrap().is_empty());
        assert!(shown(Antigravity, &[">"]).unwrap().is_empty());
        assert!(holds(Codex, &["› one", "  two"], "one\ntwo"));
        assert!(holds(Antigravity, &["> one"], "one"));
        assert!(holds(Codex, &["› [Pasted Content 2059 chars]"], "a\nb"));
        assert!(!holds(
            Codex,
            &["› old [Pasted Content 2059 chars]"],
            "a\nb"
        ));
        assert!(holds(
            Antigravity,
            &["> [Pasted text #1 +90 lines]"],
            "a\nb"
        ));
        assert!(shown(Codex, &["  Watch now"]).is_none());
    }

    #[test]
    fn a_question_is_told_from_the_input_box() {
        let trust = rows(&[
            "  Folder access",
            "  Trust this folder? Codex can read, edit, and run files here",
            "",
            "› 1. Trust and continue",
            "  2. Back",
        ]);
        assert_eq!(asks(Codex, &trust).as_deref(), Some("Trust this folder?"));
        let allow = rows(&[
            "  Would you like to run the following command?",
            "",
            "  $ touch x",
            "",
            "› 1. Yes, proceed (y)",
        ]);
        let asked = "Would you like to run the following command?";
        assert_eq!(asks(Codex, &allow).as_deref(), Some(asked));
        let signs_in = rows(&["  Welcome", "", "> Sign in", "  Leave"]);
        assert_eq!(asks(Antigravity, &signs_in).as_deref(), Some("Welcome"));
        // A notice above the box asks nothing that is in the way.
        let notice = rows(&["› Watch now", "", LINE, "› hello", LINE]);
        assert_eq!(asks(Codex, &notice), None);
        assert_eq!(asks(Codex, &rows(&["  Starting"])), None);
    }
}
