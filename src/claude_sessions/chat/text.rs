//! Texts of the transcript, short enough and safe to show.

use serde_json::Value;

use super::super::hook::clean_detail;

/// Longest tool input and result, in bytes.
pub(super) const MAX_TOOL_TEXT: usize = 16 * 1024;
pub(super) const MAX_TOOL_NAME: usize = 200;

/// What is between `<tag>` and `</tag>`.
pub(super) fn inside<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let after = &text[text.find(&format!("<{tag}>"))? + tag.len() + 2..];
    Some(&after[..after.find(&format!("</{tag}>")).unwrap_or(after.len())])
}

/// What a tool answered, and whether something of it is missing.
pub(super) fn result_text(content: &Value) -> (String, bool) {
    const OPEN: &str = "<system-reminder>";
    const CLOSE: &str = "</system-reminder>";
    let raw = match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => {
            let parts = blocks.iter().map(|block| match block["type"].as_str() {
                Some("text") => block["text"].as_str().unwrap_or_default().to_string(),
                Some("web_search_result") => {
                    let text = |key: &str| block[key].as_str().unwrap_or_default();
                    format!("{}\n{}", text("title"), text("url"))
                }
                Some(kind) => format!("[{kind}]"),
                None => String::new(),
            });
            parts.collect::<Vec<_>>().join("\n")
        }
        _ => String::new(),
    };
    // Notes for Claude, not a part of what the tool said.
    let mut text = String::with_capacity(raw.len());
    let mut rest = raw.as_str();
    while let Some((before, after)) = rest.split_once(OPEN) {
        let Some((_, after)) = after.split_once(CLOSE) else {
            break;
        };
        text.push_str(before);
        rest = after;
    }
    text.push_str(rest);
    let text = without_escapes(&text);
    let text = match text.starts_with("<tool_use_error>") {
        true => inside(&text, "tool_use_error").unwrap_or(&text),
        false => &text,
    };
    cap(text.trim_end(), MAX_TOOL_TEXT)
}

/// Without colours and other terminal codes.
pub(super) fn without_escapes(text: &str) -> String {
    if !text.contains(['\u{1b}', '\r']) {
        return text.to_string();
    }
    let mut shown = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' if chars.next_if_eq(&'[').is_some() => {
                while chars.next().is_some_and(|c| !('@'..='~').contains(&c)) {}
            }
            '\u{1b}' if chars.next_if_eq(&']').is_some() => {
                while let Some(c) = chars.next() {
                    if c == '\u{7}' || (c == '\u{1b}' && chars.next_if_eq(&'\\').is_some()) {
                        break;
                    }
                }
            }
            '\u{1b}' => {}
            '\r' if chars.peek() == Some(&'\n') => {}
            c => shown.push(c),
        }
    }
    shown
}

/// Claude's names of models and its ids are shorter.
const MAX_NAME_CHARS: usize = 100;
pub(super) const MAX_ID: usize = 200;

/// The name of a model or an effort.
pub(super) fn short(name: &str) -> String {
    name.chars().take(MAX_NAME_CHARS).collect()
}

/// At most `max` bytes, and whether something is missing.
pub(super) fn cap(text: &str, max: usize) -> (String, bool) {
    if text.len() <= max {
        return (text.to_string(), false);
    }
    let mut end = max - '…'.len_utf8();
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (format!("{}…", &text[..end]), true)
}

/// `value` as JSON, with long texts in it shortened until it has at most
/// `max` bytes. It stays JSON that way.
pub(super) fn shorten_json(value: &Value, max: usize) -> (String, bool) {
    let whole = value.to_string();
    if whole.len() <= max {
        return (whole, false);
    }
    for part in [2, 8, 32, 256] {
        let mut short = value.clone();
        shorten_texts(&mut short, max / part);
        let short = short.to_string();
        if short.len() <= max {
            return (short, true);
        }
    }
    ("{}".to_string(), true)
}

fn shorten_texts(value: &mut Value, longest: usize) {
    match value {
        Value::String(text) => *text = cap(text, longest).0,
        Value::Array(items) => {
            for item in items {
                shorten_texts(item, longest);
            }
        }
        Value::Object(fields) => {
            for (_, field) in fields {
                shorten_texts(field, longest);
            }
        }
        _ => {}
    }
}

/// What a tool call is about, in a few words.
pub(super) fn title(tool: &str, input: &Value) -> String {
    let text = |key: &str| input[key].as_str().filter(|text| !text.trim().is_empty());
    let line = |text: &str| text.trim().lines().next().unwrap_or_default().to_string();
    let title = match tool {
        "SendMessage" => text("to").map(|to| format!("Message to {to}")),
        "AskUserQuestion" => input["questions"][0]["question"]
            .as_str()
            .map(str::to_string),
        "ExitPlanMode" => {
            text("plan").map(|plan| line(plan).trim_start_matches(['#', ' ']).to_string())
        }
        "TodoWrite" => input["todos"]
            .as_array()
            .map(|todos| format!("{} items", todos.len())),
        _ => text("file_path")
            .or_else(|| text("notebook_path"))
            .and_then(|path| path.rsplit(['/', '\\']).find(|part| !part.is_empty()))
            .map(str::to_string)
            .or_else(|| {
                let keys = [
                    "description",
                    "command",
                    "query",
                    "pattern",
                    "url",
                    "skill",
                    "path",
                    "subject",
                    "prompt",
                ];
                keys.into_iter().find_map(text).map(line)
            }),
    };
    let title = title.as_deref().and_then(clean_detail);
    title.unwrap_or_else(|| match tool.strip_prefix("mcp__") {
        Some(tool) => tool.replacen("__", ": ", 1),
        None => tool.to_string(),
    })
}
