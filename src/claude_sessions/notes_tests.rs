use super::*;

struct Place {
    dir: tempfile::TempDir,
}

impl Place {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        for folder in ["shop", "config"] {
            std::fs::create_dir(dir.path().join(folder)).unwrap();
        }
        Self { dir }
    }

    fn at(&self, path: &str) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join(path)
    }

    fn write(&self, path: &str, text: &str) -> PathBuf {
        let path = self.at(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }

    fn path_of(&self, whose: Whose) -> PathBuf {
        path_of(whose, &self.at("shop"), &self.at("config"))
    }

    fn notes_folder(&self, project: &str) -> PathBuf {
        notes_folder(&self.at(project), &self.at("config"))
    }
}

fn text_in(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn the_instructions_are_where_claude_reads_them() {
    let place = Place::new();
    assert_eq!(place.path_of(Whose::User), place.at("config/CLAUDE.md"));
    assert_eq!(
        place.path_of(Whose::Local),
        place.at("shop/CLAUDE.local.md")
    );
    assert_eq!(place.path_of(Whose::Project), place.at("shop/CLAUDE.md"));
    let inside = place.write("shop/.claude/CLAUDE.md", "x");
    assert_eq!(place.path_of(Whose::Project), inside);
    let at_top = place.write("shop/CLAUDE.md", "x");
    assert_eq!(place.path_of(Whose::Project), at_top);
}

#[test]
fn a_new_file_is_written_once_there_is_something_in_it() {
    let place = Place::new();
    let path = place.at("new/CLAUDE.md");
    let none = read(&path).unwrap();
    assert_eq!((none.text.as_str(), none.stamp.as_deref()), ("", None));
    assert!(!none.read_only);
    save(&path, " \n", None).unwrap();
    assert!(!path.exists());
    let saved = save(&path, "Use bun.\n", None).unwrap();
    assert_eq!(text_in(&path), "Use bun.\n");
    assert_eq!(saved, read(&path).unwrap());
}

#[test]
fn what_somebody_wrote_meanwhile_is_not_lost() {
    let place = Place::new();
    let path = place.write("shop/CLAUDE.md", "one");
    let seen = read(&path).unwrap();
    std::fs::write(&path, "two").unwrap();
    for stamp in [seen.stamp.as_deref(), None] {
        assert_eq!(save(&path, "mine", stamp).unwrap_err(), CHANGED_MEANWHILE);
    }
    assert_eq!(text_in(&path), "two");
    let seen = read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    let gone = save(&path, "mine", seen.stamp.as_deref());
    assert_eq!(gone.unwrap_err(), CHANGED_MEANWHILE);
}

/// A text box knows neither of them.
#[test]
fn line_ends_and_the_mark_of_the_file_stay() {
    let place = Place::new();
    let path = place.write("shop/CLAUDE.md", "\u{feff}one\r\ntwo\r\n");
    let seen = read(&path).unwrap();
    assert_eq!(seen.text, "one\ntwo\n");
    save(&path, "one\ntwo\nthree\n", seen.stamp.as_deref()).unwrap();
    assert_eq!(text_in(&path), "\u{feff}one\r\ntwo\r\nthree\r\n");
}

#[test]
fn a_file_that_is_no_text_can_only_be_read() {
    let place = Place::new();
    let path = place.at("shop/CLAUDE.md");
    std::fs::write(&path, b"caf\xe9").unwrap();
    let seen = read(&path).unwrap();
    assert!(seen.read_only);
    assert!(save(&path, "x", seen.stamp.as_deref()).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"caf\xe9");
    std::fs::write(&path, vec![b'a'; MAX_INSTRUCTIONS as usize + 1]).unwrap();
    assert!(read(&path).unwrap().read_only);
    assert!(read(&place.at("shop")).is_err(), "a folder");
}

#[cfg(unix)]
#[test]
fn a_link_stays_one_and_tells_when_it_leads_out() {
    let place = Place::new();
    let project = place.at("shop");
    let (inside, outside) = (
        place.write("shop/AGENTS.md", "in"),
        place.write("mine.md", "out"),
    );
    let link = place.at("shop/CLAUDE.md");
    std::os::unix::fs::symlink(&inside, &link).unwrap();
    assert!(!leads_out_of(&link, &project));
    let seen = read(&link).unwrap();
    save(&link, "changed", seen.stamp.as_deref()).unwrap();
    assert_eq!(text_in(&inside), "changed");
    assert!(link.symlink_metadata().unwrap().is_symlink());
    std::fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink(&outside, &link).unwrap();
    assert!(leads_out_of(&link, &project));
    assert!(!leads_out_of(&place.at("shop/none.md"), &project));
}

#[test]
fn notes_have_a_title_and_the_newest_is_first() {
    let place = Place::new();
    let folder = place.at("config/memory");
    let notes = [
        ("MEMORY.md", "- [One](one.md)\n", 4),
        (
            "one.md",
            "---\r\nname: one\r\ndescription: \"Says \\\"hi\\\"\"\r\n---\r\n\r\nBody\r\n---\r\nmore\r\n",
            1,
        ),
        (
            "deep/two.md",
            "---\nname: two\ndescription: >-\n  long\n---\nText",
            3,
        ),
        ("three.md", "\n## Three things\n\n1", 2),
        ("four.md", "just words", 0),
        ("no-note.txt", "x", 9),
    ];
    for (name, text, at) in notes {
        let path = place.write(&format!("config/memory/{name}"), text);
        let at = UNIX_EPOCH + std::time::Duration::from_secs(at);
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(at).unwrap();
    }
    let found = notes_in(&folder).notes;
    let titles: Vec<_> = found.iter().map(|note| note.title.as_str()).collect();
    assert_eq!(
        titles,
        ["two", "Three things", "Says \"hi\"", "four", "MEMORY"]
    );
    assert_eq!(found[2].text, "Body\n---\nmore");
    assert_eq!(found[2].saved_ms, Some(1000));
    assert!(found[4].is_index && !found[0].is_index);
    assert!(notes_in(&place.at("nowhere")).notes.is_empty());
}

#[test]
fn notes_are_in_the_folder_that_claude_uses() {
    let place = Place::new();
    let of = |project: &str| {
        let name = place.at(project).to_string_lossy().into_owned();
        claude_project_dir_in(&place.at("config"), &name).join("memory")
    };
    assert_eq!(place.notes_folder("shop"), of("shop"));
    // A folder in the repository, and another worktree of it.
    place.write("shop/.git/HEAD", "ref: refs/heads/main\n");
    place.write("shop/app/x", "");
    let linked = place.at("shop/.git/worktrees/copy");
    place.write("shop/.git/worktrees/copy/commondir", "../..\n");
    place.write("copy/.git", &format!("gitdir: {}\n", linked.display()));
    assert_eq!(place.notes_folder("shop/app"), of("shop"));
    assert_eq!(place.notes_folder("copy"), of("shop"));
    // Claude had its reasons to use another one.
    std::fs::create_dir_all(of("copy")).unwrap();
    assert_eq!(place.notes_folder("copy"), of("copy"));
}

#[test]
fn a_chosen_folder_of_notes_wins() {
    let place = Place::new();
    let user = place.write(
        "config/settings.json",
        r#"{"autoMemoryDirectory":"~/notes"}"#,
    );
    let home = dirs::home_dir().unwrap();
    assert_eq!(place.notes_folder("shop"), home.join("notes"));
    let own = place.at("own").to_string_lossy().replace('\\', "\\\\");
    let own = format!(r#"{{"autoMemoryDirectory":"{own}"}}"#);
    place.write("shop/.claude/settings.local.json", &own);
    assert_eq!(place.notes_folder("shop"), place.at("own"));
    std::fs::remove_file(place.at("shop/.claude/settings.local.json")).unwrap();
    std::fs::write(user, "{").unwrap();
    assert!(place.notes_folder("shop").starts_with(place.at("config")));
}
