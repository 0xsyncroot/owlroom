//! Files that go with a prompt. They are saved, and Claude gets them the way
//! a person hands them over in its terminal: the path of a picture is pasted
//! alone, and any other file is named as `@"path"`.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::agent::FileAttachment;

/// Saved files older than this are removed.
const KEEP: Duration = Duration::from_secs(30 * 24 * 60 * 60);
const MAX_NAME: usize = 80;
/// Characters in front of a saved name.
const UNIQUE: usize = 8;

const FOLDER: &str = "attachments";
/// The pictures that Claude takes by their path.
const PICTURES: [&str; 5] = [".png", ".jpg", ".jpeg", ".gif", ".webp"];
/// What is said about a prompt without words.
const ONLY_PICTURES: &str = "[Image]";

/// What goes into Claude's input box.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Prompt {
    pub text: String,
    /// Saved pictures, to be pasted one by one before the text.
    pub pictures: Vec<PathBuf>,
}

impl From<&str> for Prompt {
    fn from(text: &str) -> Self {
        Self {
            text: text.to_string(),
            pictures: Vec::new(),
        }
    }
}

#[cfg(feature = "native-pty")]
impl Prompt {
    /// The pictures named like the other files, for when Claude does not take
    /// them the first way.
    pub(super) fn all_named(&self) -> String {
        naming(&self.text, &self.pictures)
    }
}

/// `prompt` together with `files`. Blocks.
pub fn with_files(
    chat_session_id: &str,
    prompt: &str,
    files: &[FileAttachment],
) -> Result<Prompt, String> {
    if files.is_empty() {
        return Ok(prompt.into());
    }
    let root = crate::path::data_dir().join(FOLDER);
    prune(&root);
    let paths = save(&root.join(file_name(chat_session_id)), files)
        .map_err(|e| format!("Could not save the attachments: {e}"))?;
    let (pictures, others): (Vec<_>, Vec<_>) = paths
        .into_iter()
        .partition(|path| is_picture(&path.to_string_lossy()));
    Ok(Prompt {
        text: naming(prompt, &others),
        pictures,
    })
}

pub(super) fn is_picture(path: &str) -> bool {
    let path = path.to_lowercase();
    PICTURES.iter().any(|end| path.ends_with(end))
}

/// Before the list of files in a prompt, as the version before wrote it.
pub(super) const HEADING: &str = "Attached files:";

fn naming(prompt: &str, paths: &[PathBuf]) -> String {
    if paths.is_empty() {
        return prompt.to_string();
    }
    let mut prompt = prompt.trim_end().to_string();
    for path in paths {
        prompt.push_str(&format!(" @\"{}\"", path.display()));
    }
    prompt.trim_start().to_string()
}

/// A prompt as Claude has it, taken apart again.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Typed<'a> {
    /// What the person wrote.
    pub text: &'a str,
    /// The names of the files that were sent along. Pictures that Claude took
    /// have none.
    pub files: Vec<&'a str>,
    /// Claude's marks for pictures were in front of it.
    pub has_pictures: bool,
}

pub(super) fn as_typed(prompt: &str) -> Typed<'_> {
    let mut rest = prompt;
    while let Some(after) = without_mark(rest.trim_start()) {
        rest = after.trim_start();
    }
    let has_pictures = rest.len() < prompt.len() && prompt.trim_start().starts_with("[Image");
    let mut files = Vec::new();
    loop {
        let trimmed = rest.trim_end();
        let Some((before, name)) = last_named(trimmed).or_else(|| last_listed(trimmed)) else {
            break;
        };
        files.push(name);
        let before = before.trim_end();
        rest = before.strip_suffix(HEADING).map_or(before, str::trim_end);
    }
    files.reverse();
    Typed {
        text: rest,
        files,
        has_pictures,
    }
}

/// `text` behind `[Image #3]`.
pub(super) fn without_mark(text: &str) -> Option<&str> {
    let (number, after) = text.strip_prefix("[Image #")?.split_once(']')?;
    let is_number = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
    is_number.then_some(after)
}

/// For a prompt without words, so that it can be told from none.
pub(super) fn in_place_of_words(has_pictures: bool, files: &[&str]) -> String {
    let pictures = has_pictures.then_some(ONLY_PICTURES);
    let all: Vec<_> = pictures.into_iter().chain(files.iter().copied()).collect();
    all.join(", ")
}

/// `… @"<path>"`, when the app saved that file.
fn last_named(text: &str) -> Option<(&str, &str)> {
    let (before, path) = text.strip_suffix('"')?.rsplit_once("@\"")?;
    saved_name(path).map(|name| (before, name))
}

/// `…\n- <path>`
fn last_listed(text: &str) -> Option<(&str, &str)> {
    let (before, line) = text.rsplit_once('\n')?;
    let name = saved_name(line.strip_prefix("- ")?)?;
    Some((before, name))
}

/// The name a file had before [`save`] gave it its own.
fn saved_name(path: &str) -> Option<&str> {
    let mut parts = path.rsplit(['/', '\\']);
    let (name, _session, folder) = (parts.next()?, parts.next()?, parts.next()?);
    let (unique, name) = name.split_once('-')?;
    let is_ours =
        folder == FOLDER && unique.len() == UNIQUE && unique.bytes().all(|b| b.is_ascii_hexdigit());
    (is_ours && !name.is_empty()).then_some(name)
}

fn save(dir: &Path, files: &[FileAttachment]) -> io::Result<Vec<PathBuf>> {
    std::fs::create_dir_all(dir)?;
    let save_one = |file: &FileAttachment| {
        let data = crate::base64_decode(&file.data_base64).map_err(io::Error::other)?;
        let mut name = file_name(file.filename.as_deref().unwrap_or("file"));
        if let Some(kind) = file.media_type.strip_prefix("image/")
            && !is_picture(&name)
            && PICTURES
                .iter()
                .any(|end| end[1..].eq_ignore_ascii_case(kind))
        {
            // Claude goes by the ending.
            name = format!("{name}.{kind}");
        }
        // Unique, so a second `image.png` leaves the first alone.
        let unique = uuid::Uuid::new_v4().simple().to_string();
        let path = dir.join(format!("{}-{name}", &unique[..UNIQUE]));
        std::fs::write(&path, data)?;
        Ok(path)
    };
    files.iter().map(save_one).collect()
}

/// `raw` as one safe path component on every platform.
fn file_name(raw: &str) -> String {
    let safe = |c: char| c.is_alphanumeric() || "._-".contains(c);
    let replaced: String = raw.chars().map(|c| if safe(c) { c } else { '_' }).collect();
    let chars: Vec<char> = replaced.trim_matches('.').chars().collect();
    // The end carries the extension.
    let kept: String = chars[chars.len().saturating_sub(MAX_NAME)..]
        .iter()
        .collect();
    if kept.is_empty() { "file".into() } else { kept }
}

fn prune(root: &Path) {
    let entries = |dir: &Path| std::fs::read_dir(dir).into_iter().flatten().flatten();
    for session in entries(root) {
        for file in entries(&session.path()) {
            let changed = file.metadata().and_then(|meta| meta.modified());
            let age = changed.map(|at| SystemTime::now().duration_since(at).unwrap_or_default());
            if age.is_ok_and(|age| age > KEEP) {
                let _ = std::fs::remove_file(file.path());
            }
        }
        // Only succeeds once it is empty.
        let _ = std::fs::remove_dir(session.path());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, data: &str) -> FileAttachment {
        FileAttachment {
            media_type: "text/plain".into(),
            data_base64: data.into(),
            text_content: None,
            filename: Some(name.into()),
        }
    }

    #[test]
    fn files_stay_inside_their_folder_and_keep_their_extension() {
        let dir = tempfile::tempdir().unwrap();
        let data = crate::base64_encode(b"hi");
        let names = ["../../etc/x y.txt", "a.txt", "a.txt"];
        let paths = save(dir.path(), &names.map(|name| file(name, &data))).unwrap();
        assert_ne!(paths[1], paths[2]);
        for path in &paths {
            assert_eq!(path.parent(), Some(dir.path()));
            assert_eq!(std::fs::read(path).unwrap(), b"hi");
        }
        assert!(paths[0].to_string_lossy().ends_with("etc_x_y.txt"));
        assert_eq!(file_name("..\\.."), "_");
        assert_eq!(file_name("..."), "file");
        assert!(save(dir.path(), &[file("a", "not base64!")]).is_err());
    }

    #[test]
    fn the_prompt_names_every_file() {
        let paths = [PathBuf::from("/d/a.png"), PathBuf::from("/d/b.txt")];
        assert_eq!(naming("Look\n", &paths), "Look @\"/d/a.png\" @\"/d/b.txt\"");
        assert_eq!(naming("", &paths[..1]), "@\"/d/a.png\"");
        let without = with_files("s1", "as is \n", &[]).unwrap();
        assert_eq!(without, "as is \n".into());
    }

    #[test]
    fn a_picture_without_an_ending_gets_one() {
        let dir = tempfile::tempdir().unwrap();
        let data = crate::base64_encode(b"hi");
        let mut files = ["pasted", "shot.JPG"].map(|name| file(name, &data));
        for file in &mut files {
            file.media_type = "image/png".into();
        }
        let paths = save(dir.path(), &files).unwrap();
        assert!(paths[0].to_string_lossy().ends_with("-pasted.png"));
        assert!(paths[1].to_string_lossy().ends_with("-shot.JPG"));
        files[0].media_type = "image/svg+xml".into();
        let paths = save(dir.path(), &files[..1]).unwrap();
        assert!(paths[0].to_string_lossy().ends_with("-pasted"));
    }

    #[test]
    fn a_prompt_is_taken_apart_again() {
        let typed = |text, files: &[&'static str], has_pictures| Typed {
            text,
            files: files.to_vec(),
            has_pictures,
        };
        assert_eq!(as_typed(" as is \n"), typed(" as is \n", &[], false));
        let both = "[Image #1] [Image #12] Look\nhere @\"/home/a b/attachments/s1/0a1b2c3d-my-notes.md\" @\"C:\\d\\attachments\\s1\\ffffffff-b.txt\" ";
        let expected = typed("Look\nhere", &["my-notes.md", "b.txt"], true);
        assert_eq!(as_typed(both), expected);
        let old = "Look\n\nAttached files:\n- /d/attachments/s1/0a1b2c3d-a.png\n- /d/attachments/s1/0a1b2c3d-b.txt";
        assert_eq!(as_typed(old), typed("Look", &["a.png", "b.txt"], false));
        // Written by the person.
        for own in [
            "see @\"src/a b.rs\"",
            "see @\"/x/attachments/s1/notes-b.txt\"",
            "a list\n- one\n- /two",
            "what does [Image #1] mean",
            "[Image #] x",
        ] {
            assert_eq!(as_typed(own), typed(own, &[], false));
        }
        assert_eq!(as_typed("[Image #3]"), typed("", &[], true));
        assert_eq!(in_place_of_words(true, &["a.md"]), "[Image], a.md");
    }

    /// What a client says about the kind is no part of a path.
    #[test]
    fn the_kind_of_a_picture_never_leaves_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let data = crate::base64_encode(b"hi");
        for kind in [
            r"x\..\..\a.png",
            "x/../../a.png",
            "/a.png",
            "x:a.png",
            "..png",
        ] {
            let mut sent = file("pasted", &data);
            sent.media_type = format!("image/{kind}");
            let paths = save(dir.path(), &[sent]).unwrap();
            assert_eq!(paths[0].parent(), Some(dir.path()), "{kind}");
            let name = paths[0].file_name().unwrap().to_string_lossy();
            assert_eq!(&name[UNIQUE..], "-pasted", "{kind}");
        }
        let mut sent = file("pasted", &data);
        sent.media_type = "image/JPEG".into();
        let paths = save(dir.path(), &[sent]).unwrap();
        assert!(paths[0].to_string_lossy().ends_with("-pasted.JPEG"));
    }
}
