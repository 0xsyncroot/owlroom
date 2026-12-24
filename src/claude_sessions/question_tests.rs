use super::*;

const TRUST: &str = "────────────────────────────────────────────────────────────
 Trust this folder?

 │ /home/mai/shop

 Files here can run code without asking. Learn more:
 https://code.claude.com/docs/en/permissions

 ❯ No, exit
   Yes, I trust this folder

 enter to confirm · esc to cancel
";

fn read(screen: &str) -> Option<Shown> {
    read_in(screen, "/home/mai/shop")
}

fn read_in(screen: &str, folder: &str) -> Option<Shown> {
    let rows: Vec<_> = screen.lines().map(str::to_string).collect();
    Shown::read(&rows, folder)
}

/// As 2.1.354 draws them.
#[test]
fn the_questions_at_the_start_are_read() {
    let trust = read(TRUST).unwrap();
    assert_eq!(trust.at, 0);
    let ClaudeQuestion {
        id,
        kind,
        title,
        lines,
        path,
        options,
    } = trust.question;
    assert_eq!(kind, QuestionKind::Trust);
    assert_eq!(title, "Trust this folder?");
    let link = "https://code.claude.com/docs/en/permissions";
    let about = format!("Files here can run code without asking. Learn more: {link}");
    assert_eq!(lines, [about]);
    assert_eq!(path.as_deref(), Some("/home/mai/shop"));
    assert_eq!(options, ["No, exit", "Yes, I trust this folder"]);

    // The same question while the mark moves, another one for another folder.
    let moved = TRUST.replace("❯ No", "  No").replace("  Yes", "❯ Yes");
    let moved = read(&moved).unwrap();
    assert_eq!((moved.at, &moved.question.id), (1, &id));
    let other = read(&TRUST.replace("shop", "shed")).unwrap();
    assert_ne!(other.question.id, id);

    let bypass = "old output\n──────────────────────────────────────────────────
  WARNING: Claude Code running in Bypass Permissions mode

  By proceeding, you accept all responsibility.

    No, exit
  ❯ Yes, I accept

  Enter to confirm · Esc to cancel\n\n\n";
    let bypass = read(bypass).unwrap();
    assert_eq!(bypass.question.kind, QuestionKind::Trust);
    assert_eq!(bypass.question.path, None);
    assert_eq!(bypass.question.options, ["No, exit", "Yes, I accept"]);
}

/// As 2.1.358 draws it on Windows, and `/add-dir` below a conversation.
#[test]
fn other_words_and_other_lines_are_read_too() {
    let repository = "────────────────────────────────────────────────────────────
 Trust this repository?

 │ C:\\Users\\mai\\my shop

 Opened from C:\\Users\\mai\\w\\blue-fox

 ❯ No, exit
   Yes, I trust this repository

 enter to confirm · esc to cancel";
    let shown = read(repository).unwrap().question;
    assert_eq!(shown.path.as_deref(), Some("C:\\Users\\mai\\my shop"));
    assert_eq!(shown.lines, ["Opened from C:\\Users\\mai\\w\\blue-fox"]);
    let added = "❯ hello\n\n● Hi.\n▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔
   Adding a new directory:

   /home/mai/other

   Is this one you trust?

   ❯ No, leave it out
     Yes, add it

   enter to confirm · esc to cancel";
    let shown = read(added).unwrap().question;
    assert_eq!(shown.kind, QuestionKind::Trust);
    assert_eq!(shown.path.as_deref(), Some("/home/mai/other"));
    assert_eq!(shown.lines, ["Is this one you trust?"]);
}

#[test]
fn a_question_about_nothing_on_this_computer_is_told_apart() {
    let theme = "──────────────────────────────
 Choose a theme

 ❯ Dark
   Light

 enter to confirm · esc to cancel";
    assert_eq!(read(theme).unwrap().question.kind, QuestionKind::Other);
}

#[test]
fn a_folder_in_two_rows_is_joined_when_it_is_the_one_claude_runs_in() {
    let folder = "/home/mai/work/a long name";
    for cut in [folder.len() - 4, folder.len() - 6] {
        let (start, end) = folder.split_at(cut);
        let rows = format!("{}\n │ {}", start.trim_end(), end.trim_start());
        let shown = read_in(&TRUST.replace("/home/mai/shop", &rows), folder).unwrap();
        assert_eq!(shown.question.path.as_deref(), Some(folder));
    }
    let gone = read(&TRUST.replace("/home/mai/shop", "/no/such\n │ folder")).unwrap();
    assert_eq!(gone.question.path, None);
    assert!(gone.question.lines[0].contains("/no/such"));
}

#[test]
fn what_is_not_sure_is_not_a_question() {
    let with_box = format!("{TRUST}──────\n❯ \n──────");
    let long = "x".repeat(60);
    for unsure in [
        with_box,
        TRUST.replace("enter to confirm · ", ""),
        TRUST.replace("❯ ", "  "),
        TRUST.replace("   Yes", " ❯ Yes"),
        TRUST.replace("   Yes", "  Yes"),
        TRUST.replace("   Yes, I trust this folder", "   No, exit"),
        TRUST.replace("   Yes, I trust this folder\n", ""),
        TRUST.replace("I trust", &long),
        TRUST.replace("shop", "sh\u{202e}op"),
        TRUST.replace("────────", "text"),
        String::new(),
    ] {
        assert_eq!(read(&unsure), None, "{unsure}");
    }
}
