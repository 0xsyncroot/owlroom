//! What the lists find on the disk. Every name in here is what the real
//! `claude` 2.1.354 lists for such files.

use std::path::{Path, PathBuf};

use super::*;

fn write(dir: &Path, name: &str, text: impl AsRef<[u8]>) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A command or skill file, with more lines in its front matter.
fn file(dir: &Path, name: &str, more: &str) {
    write(
        dir,
        name,
        format!("---\ndescription: {name}\n{more}---\nDo\n"),
    );
}

fn names(commands: &[SlashCommand]) -> Vec<&str> {
    let mut names: Vec<_> = commands.iter().map(|one| one.name.as_str()).collect();
    names.sort_unstable();
    names
}

fn plugin_in(dir: &Path) -> PathBuf {
    dir.join("cache/market/docs/69c0b1")
}

fn parse_description(text: &str) -> String {
    files::read(String::new(), text).description
}

fn commands_of(root: &Path) -> Vec<SlashCommand> {
    let mut found = Vec::new();
    let plugin = EnabledPlugin::in_folder(root.into());
    collect(plugin_files::commands(&plugin), "plugin", &mut found);
    collect(plugin_files::skills(&plugin), "plugin", &mut found);
    found
}

#[test]
fn commands_in_subfolders_have_the_folder_in_their_name() {
    let dir = tempfile::tempdir().unwrap();
    file(dir.path(), "plain.md", "");
    file(dir.path(), "fe/page.md", "");
    file(dir.path(), "deep/er/x.md", "");
    // A folder with a SKILL.md is one command, whatever else is in it.
    file(dir.path(), "grp/one/SKILL.md", "");
    file(dir.path(), "grp/one/notes.md", "");
    write(dir.path(), "fe/picture.png", "");
    let mut found = Vec::new();
    collect_commands_from_dir(dir.path(), "user", &mut found);
    assert_eq!(names(&found), ["deep:er:x", "fe:page", "grp:one", "plain"]);
}

#[test]
fn a_file_in_another_encoding_is_listed() {
    let dir = tempfile::tempdir().unwrap();
    let text = b"---\ndescription: caf\xe9 list\n---\nDo\n";
    write(dir.path(), "skills/ansi/SKILL.md", text);
    write(dir.path(), "commands/ansi-too.md", text);
    let mut found = Vec::new();
    collect_skills_from_dir(&dir.path().join("skills"), "user", &mut found);
    collect_commands_from_dir(&dir.path().join("commands"), "user", &mut found);
    assert_eq!(names(&found), ["ansi", "ansi-too"]);
    assert!(found.iter().all(|one| one.description.ends_with("list")));
    // As the `>` of Windows PowerShell writes it. Claude Code can only read
    // the name of its folder.
    let wide = "\u{feff}---\r\n".encode_utf16().flat_map(u16::to_le_bytes);
    write(dir.path(), "skills/wide/SKILL.md", wide.collect::<Vec<_>>());
    let mut found = Vec::new();
    collect_skills_from_dir(&dir.path().join("skills"), "user", &mut found);
    assert_eq!(names(&found), ["ansi", "wide"]);
    assert!(
        !found
            .iter()
            .any(|one| one.description.contains(char::is_control))
    );
}

#[test]
fn a_description_may_follow_a_mark_or_take_more_lines() {
    let with_mark = "\u{feff}---\r\ndescription: Draws\r\n---\r\nDo\r\n";
    assert_eq!(parse_description(with_mark), "Draws");
    for start in [">", "|", ">-", "", "First"] {
        let text =
            format!("---\nname: a\ndescription: {start}\n  line one\n  line two\nx: y\n---\n");
        let expected = match start {
            "First" => "First line one line two",
            _ => "line one line two",
        };
        assert_eq!(parse_description(&text), expected, "{start}");
    }
}

#[test]
fn what_only_claude_may_run_is_not_offered() {
    let dir = tempfile::tempdir().unwrap();
    for no in ["false", "False", "no", "off", "0", "\"false\""] {
        let more = format!("user-invocable: {no}\n");
        file(dir.path(), "skills/hidden/SKILL.md", &more);
        file(dir.path(), "commands/hidden.md", &more);
        let mut found = Vec::new();
        collect_skills_from_dir(&dir.path().join("skills"), "user", &mut found);
        collect_commands_from_dir(&dir.path().join("commands"), "user", &mut found);
        assert_eq!(names(&found), [""; 0], "{no}");
    }
    // Claude itself may not start this one, a person may.
    file(
        dir.path(),
        "skills/mine/SKILL.md",
        "disable-model-invocation: true\n",
    );
    let mut found = Vec::new();
    collect_skills_from_dir(&dir.path().join("skills"), "user", &mut found);
    assert_eq!(names(&found), ["mine"]);
}

#[test]
fn folders_that_a_plugin_names_are_not_part_of_the_names() {
    let dir = tempfile::tempdir().unwrap();
    let root = plugin_in(dir.path());
    let manifest =
        r#"{"name": "docs", "skills": ["./custom/skills", "./one"], "commands": "./mine"}"#;
    write(&root, ".claude-plugin/plugin.json", manifest);
    file(&root, "custom/skills/draw/SKILL.md", "");
    file(&root, "one/SKILL.md", "");
    file(&root, "skills/usual/SKILL.md", "");
    // Claude Code does not look into the groups of a plugin.
    file(&root, "skills/group/deep/SKILL.md", "");
    write(&root, "skills/README.md", "no skill");
    file(&root, "mine/go.md", "");
    file(&root, "mine/sub/on.md", "");
    // The plugin's own list stands for this folder.
    file(&root, "commands/left-out.md", "");
    let expected = [
        "docs:draw",
        "docs:go",
        "docs:one",
        "docs:sub:on",
        "docs:usual",
    ];
    assert_eq!(names(&commands_of(&root)), expected);
}

#[test]
fn a_skill_right_in_the_plugin_counts_when_there_is_no_folder_of_them() {
    let dir = tempfile::tempdir().unwrap();
    let root = plugin_in(dir.path());
    write(&root, ".claude-plugin/plugin.json", r#"{"name": "docs"}"#);
    file(&root, "SKILL.md", "");
    assert_eq!(names(&commands_of(&root)), ["docs:69c0b1"]);
    file(&root, "skills/draw/SKILL.md", "");
    assert_eq!(names(&commands_of(&root)), ["docs:draw"]);
}
