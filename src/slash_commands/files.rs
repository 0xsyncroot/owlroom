//! The files of commands and skills, read the way Claude Code reads them.

use std::path::{Path, PathBuf};

/// Folders in folders, in case that a link leads back up.
const MAX_DEPTH: usize = 8;
const SKILL_FILE: &str = "SKILL.md";

/// One command or skill file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Found {
    /// After its file or folder, like `fe:page`. It always starts it.
    pub id: String,
    /// What it calls itself. Shown when nothing else has that name.
    pub called: Option<String>,
    pub description: String,
    /// Only Claude may start it: Claude Code refuses it when a person does.
    pub hidden: bool,
}

/// The commands in `dir`. A folder is part of the name, and one with a
/// `SKILL.md` is a command itself.
pub(super) fn commands_in(dir: &Path) -> Vec<Found> {
    let mut found = Vec::new();
    look_into(dir, "", MAX_DEPTH, &mut found);
    found
}

fn look_into(dir: &Path, prefix: &str, depth: usize, found: &mut Vec<Found>) {
    for path in entries(dir) {
        let one = if path.is_dir() {
            skill_at(&path)
        } else {
            command_at(&path)
        };
        match one {
            Some(one) => found.push(Found {
                id: format!("{prefix}{}", one.id),
                called: one.called.map(|name| format!("{prefix}{name}")),
                ..one
            }),
            None if depth > 0 && path.is_dir() => {
                let prefix = format!("{prefix}{}:", name_of(&path));
                look_into(&path, &prefix, depth - 1, found);
            }
            None => {}
        }
    }
}

/// The skills in `dir`: its folders that have a `SKILL.md`.
pub(super) fn skills_in(dir: &Path) -> Vec<Found> {
    entries(dir)
        .iter()
        .filter_map(|path| skill_at(path))
        .collect()
}

/// The skill whose own folder is `folder`.
pub(super) fn skill_at(folder: &Path) -> Option<Found> {
    let text = text_of(&folder.join(SKILL_FILE))?;
    Some(read(name_of(folder), &text))
}

/// The command that `file` is, if it is one.
pub(super) fn command_at(file: &Path) -> Option<Found> {
    if file.extension().is_none_or(|ext| ext != "md") {
        return None;
    }
    let id = file.file_stem()?.to_string_lossy().into_owned();
    Some(read(id, &text_of(file)?))
}

/// Sorted: which of two skills gets a name that both want must not change.
pub(super) fn entries(dir: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut paths: Vec<_> = entries.map(|entry| entry.path()).collect();
    paths.sort();
    paths
}

pub(super) fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// Editors on Windows still save in other encodings. Claude Code loads such a
/// file, with some signs wrong.
fn text_of(file: &Path) -> Option<String> {
    let bytes = std::fs::read(file).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

pub(super) fn read(id: String, text: &str) -> Found {
    let (fields, body) = front_matter(text);
    let field = |name: &str| {
        let value = fields.iter().find(|(key, _)| *key == name);
        value.map(|(_, value)| value.as_str())
    };
    let is_no = |value: &str| ["false", "no", "off", "n", "0"].contains(&value);
    Found {
        id,
        // With a space in it nobody could type it.
        called: field("name")
            .filter(|name| !name.is_empty() && !name.contains(char::is_whitespace))
            .map(str::to_string),
        description: description_of(&fields, body).replace(char::is_control, ""),
        hidden: field("user-invocable").is_some_and(|value| is_no(&value.to_ascii_lowercase())),
    }
}

/// The `description` of the front matter, else the first line of the text.
fn description_of(fields: &[(&str, String)], body: &str) -> String {
    let own = fields.iter().find(|(key, _)| *key == "description");
    if let Some((_, own)) = own.filter(|(_, own)| !own.is_empty()) {
        return own.clone();
    }
    let lines = body.lines();
    let mut lines = lines.map(|line| line.trim().trim_start_matches('#').trim());
    lines
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .to_string()
}

/// The top `key: value` pairs between the two `---`, and the text after them.
/// Only these simple ones matter here, so it takes no YAML reader.
fn front_matter(text: &str) -> (Vec<(&str, String)>, &str) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let inside = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"));
    let Some(inside) = inside else {
        return (Vec::new(), text);
    };
    let end = match inside.starts_with("---") {
        true => Some(0),
        false => inside.find("\n---").map(|at| at + 1),
    };
    let Some(end) = end else {
        return (Vec::new(), text);
    };
    let mut fields: Vec<(&str, String)> = Vec::new();
    for line in inside[..end].lines() {
        if line.starts_with([' ', '\t']) {
            // The value of the line above goes on.
            if let Some((_, value)) = fields.last_mut() {
                value.push(' ');
                value.push_str(line.trim());
            }
        } else if let Some((key, value)) = line.split_once(':') {
            fields.push((key.trim(), first_line(value.trim()).to_string()));
        }
    }
    for (_, value) in &mut fields {
        *value = value
            .trim()
            .trim_matches('"')
            .trim_matches('\'')
            .to_string();
    }
    (fields, &inside[end + 3..])
}

/// Without the sign for a value on the next lines, or a comment.
fn first_line(value: &str) -> &str {
    if let Some(quote) = value.chars().next().filter(|c| matches!(c, '"' | '\'')) {
        let end = value.rfind(&format!("{quote} #"));
        return end.map_or(value, |end| &value[..=end]);
    }
    let is_block = |mark: char| {
        let rest = value.strip_prefix(mark);
        rest.is_some_and(|rest| rest.chars().all(|c| matches!(c, '+' | '-' | '0'..='9')))
    };
    if value.starts_with('#') || is_block('>') || is_block('|') {
        return "";
    }
    value.split_once(" #").map_or(value, |(value, _)| value)
}
