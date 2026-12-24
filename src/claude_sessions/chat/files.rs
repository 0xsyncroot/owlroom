//! The files that went with a prompt, as the transcript has them.

use std::io;

use serde_json::Value;

use super::super::attachments::{as_typed, in_place_of_words};
use super::super::history::clean_text;
use super::lines::Line;
use super::place::Transcript;
use super::row::{blocks, read_id};
use super::text::short;
use super::transcript::line_at;
use super::{ChatFile, FileKind, Picture};

pub(super) const GONE: &str = "This picture is no longer in the conversation";
/// The pictures Claude takes. Nothing else is handed out as one.
const PICTURES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];
/// More than anybody attaches.
const MAX_FILES: usize = 100;

/// Those with their content in the message `content`. `numbers` are of its
/// pictures, one after the other.
pub(super) fn in_message(content: &Value, numbers: &Value) -> Vec<ChatFile> {
    let images = blocks(content).iter().filter(|b| b["type"] == "image");
    let numbers = numbers.as_array().map(Vec::as_slice).unwrap_or_default();
    // Otherwise nobody knows which one is meant.
    let is_whole = numbers.len() == images.count();
    let mut numbers = numbers.iter().filter(|_| is_whole);
    let files = blocks(content).iter().filter(|block| is_file(block));
    let made = files.take(MAX_FILES).enumerate().map(|(index, block)| {
        let media_type = block["source"]["media_type"].as_str().unwrap_or_default();
        let is_picture = PICTURES.contains(&media_type);
        let ending = media_type.rsplit_once('/').map(|(_, kind)| kind);
        let name = if is_picture { "image" } else { "file" };
        let number = index + 1;
        ChatFile {
            index,
            name: match ending.filter(|_| is_picture) {
                Some(ending) => format!("{name}-{number}.{ending}"),
                None => format!("{name}-{number}"),
            },
            kind: match is_picture {
                true => FileKind::Image,
                false => FileKind::File,
            },
            media_type: Some(short(media_type)),
            number: match block["type"] == "image" {
                true => numbers.next().and_then(Value::as_u64),
                false => None,
            },
        }
    });
    made.collect()
}

fn is_file(block: &Value) -> bool {
    matches!(block["type"].as_str(), Some("image" | "document"))
}

/// What the person typed of the prompt `raw`, and `in_message` together with
/// the files that `raw` only names.
pub(super) fn of_prompt(raw: &str, mut in_message: Vec<ChatFile>) -> (String, Vec<ChatFile>) {
    let typed = as_typed(raw);
    let has_pictures = !in_message.is_empty();
    for name in typed.files.into_iter().take(MAX_FILES) {
        in_message.push(ChatFile {
            index: in_message.len(),
            name: clean_text(name),
            kind: FileKind::File,
            media_type: None,
            number: None,
        });
    }
    // Without a picture the mark is a word like any other.
    let is_word = typed.has_pictures && !has_pictures;
    let text = if is_word { raw } else { typed.text };
    (clean_text(text), in_message)
}

/// The text of a prompt as the history has it, see
/// [`clean_prompt`](super::super::history::clean_prompt).
pub(super) fn as_kept(text: &str, files: &[ChatFile]) -> String {
    if !text.trim().is_empty() || files.is_empty() {
        return text.to_string();
    }
    let has_pictures = files.iter().any(|file| file.media_type.is_some());
    let named = files.iter().filter(|file| file.media_type.is_none());
    let names: Vec<_> = named.map(|file| file.name.as_str()).collect();
    clean_text(&in_place_of_words(has_pictures, &names))
}

/// The picture `index` of the message `entry`. Only what is in the message
/// itself: a path in it leads nowhere.
pub(super) fn load(path: &Transcript, entry: &str, index: u64) -> io::Result<Option<Picture>> {
    let (Some((offset, _, uuid)), Some(file)) = (read_id(entry), path.open()?) else {
        return Ok(None);
    };
    let Some(Line::Text(_, line)) = line_at(&file, offset)? else {
        return Ok(None);
    };
    Ok(picture(&line, uuid, index))
}

fn picture(line: &[u8], uuid: &str, index: u64) -> Option<Picture> {
    let row: Value = serde_json::from_slice(line).ok()?;
    if row["uuid"] != uuid || row["isSidechain"] == true || row["isMeta"] == true {
        return None;
    }
    let content = match row["type"].as_str()? {
        "user" => &row["message"]["content"],
        "attachment" if row["attachment"]["type"] == "queued_command" => {
            &row["attachment"]["prompt"]
        }
        _ => return None,
    };
    let mut files = blocks(content).iter().filter(|block| is_file(block));
    let source = &files.nth(usize::try_from(index).ok()?)?["source"];
    let media_type = source["media_type"].as_str()?;
    PICTURES.contains(&media_type).then_some(())?;
    Some(Picture {
        media_type: media_type.to_string(),
        data_base64: source["data"].as_str()?.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::row::{Item, parse};
    use super::super::{Body, FileKind};
    use super::*;

    const NOTES: &str = "@\"C:\\d\\attachments\\s1\\0a1b2c3d-my notes.md\"";

    fn block(kind: &str, media_type: &str) -> Value {
        json!({"type": kind, "source": {"type": "base64", "media_type": media_type, "data": "QUJD"}})
    }

    fn prompt(line: &Value) -> (String, u32, Vec<ChatFile>) {
        let row = parse(line.to_string().as_bytes(), 0).unwrap();
        let Some(Item::Entry(entry)) = row.items.into_iter().next() else {
            panic!("no entry");
        };
        match entry.body {
            Body::Prompt {
                text,
                images,
                files,
                ..
            } => (text, images, files),
            _ => panic!("no prompt"),
        }
    }

    /// As 2.1.354 writes them.
    #[test]
    fn a_message_shows_its_files_and_not_how_they_got_there() {
        let content = json!([
            {"type": "text", "text": format!("[Image #3] [Image #4] What is this? {NOTES}")},
            block("image", "image/png"),
            block("document", "application/pdf"),
        ]);
        let user =
            json!({"type": "user", "uuid": "u1", "message": {"role": "user", "content": content}});
        let queued = json!({"type": "attachment", "uuid": "u1", "attachment": {
            "type": "queued_command", "prompt": content, "origin": {"kind": "human"}}});
        for line in [user, queued] {
            let (text, images, files) = prompt(&line);
            assert_eq!((text.as_str(), images), ("What is this?", 2));
            let names: Vec<_> = files
                .iter()
                .map(|f| (f.index, f.name.as_str(), f.kind))
                .collect();
            let expected = [
                (0, "image-1.png", FileKind::Image),
                (1, "file-2", FileKind::File),
                (2, "my notes.md", FileKind::File),
            ];
            assert_eq!(names, expected);
            let line = line.to_string();
            let load = |uuid, index| picture(line.as_bytes(), uuid, index);
            assert_eq!(load("u1", 0).unwrap().data_base64, "QUJD");
            assert_eq!(load("u1", 1), None, "not a picture");
            assert_eq!(load("u1", 2), None, "only its name");
            assert_eq!(load("u2", 0), None);
        }
    }

    #[test]
    fn a_picture_has_the_number_of_its_mark() {
        let content = json!([
            {"type": "text", "text": "[Image #3] and [Image #5]"},
            block("image", "image/png"),
            block("document", "application/pdf"),
            block("image", "image/png"),
        ]);
        let numbers = |ids: Value| {
            let user = json!({"type": "user", "uuid": "u1", "message": {"content": content},
                              "imagePasteIds": ids});
            let queued = json!({"type": "attachment", "uuid": "u1", "attachment":
                {"type": "queued_command", "prompt": content, "imagePasteIds": ids}});
            let [user, queued] = [user, queued].map(|line| {
                let files = prompt(&line).2;
                files.iter().map(|file| file.number).collect::<Vec<_>>()
            });
            assert_eq!(user, queued);
            user
        };
        assert_eq!(numbers(json!([3, 5])), [Some(3), None, Some(5)]);
        assert_eq!(numbers(json!([3])), [None, None, None]);
        assert_eq!(numbers(json!(null)), [None, None, None]);
    }

    #[test]
    fn nothing_else_is_a_picture() {
        let content = json!([block("image", "image/svg+xml"), block("image", "text/html")]);
        let line = |more: Value| {
            let mut line = json!({"type": "user", "uuid": "u1", "message": {"content": content}});
            line.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            line.to_string()
        };
        for index in 0..3 {
            assert_eq!(picture(line(json!({})).as_bytes(), "u1", index), None);
        }
        let tool = json!({"type": "user", "uuid": "u1", "message": {"content": [
            {"type": "tool_result", "content": [block("image", "image/png")]}]}});
        assert_eq!(picture(tool.to_string().as_bytes(), "u1", 0), None);
    }

    #[test]
    fn a_mark_without_a_picture_is_a_word() {
        let line =
            json!({"type": "user", "uuid": "u1", "message": {"content": "[Image #1] is a mark"}});
        assert_eq!(prompt(&line).0, "[Image #1] is a mark");
    }

    #[test]
    fn the_history_finds_a_message_without_words() {
        use super::super::super::history::clean_prompt;
        for raw in ["[Image #3]", NOTES, &format!("[Image #3] {NOTES}"), "words"] {
            let pictures = if raw.starts_with('[') {
                in_message(&json!([block("image", "image/png")]), &Value::Null)
            } else {
                Vec::new()
            };
            let (text, files) = of_prompt(raw, pictures);
            assert_eq!(as_kept(&text, &files), clean_prompt(raw));
        }
    }
}
