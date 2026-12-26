use super::*;

const LINE: &str = "▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔";

fn rows(below: &str) -> Vec<String> {
    let screen = format!("❯ hello\n\n● PONG\n\n{LINE}\n{below}\n\n\n");
    screen.lines().map(str::to_string).collect()
}

fn read_below(below: &str) -> Option<SideQuestion> {
    read(&rows(below))
}

/// As 2.1.354 draws them, 60 columns wide.
#[test]
fn the_panel_is_read_from_the_screen() {
    let side = read_below(
        "  /btw how long does the build of this program take when no…

    The build has two parts, and each of them can be started
    by hand.

    - First the core, that takes a while and says what it is
      doing
    - Then the app

    make build
    make check

  c to copy · f to fork · esc to close",
    )
    .unwrap();
    assert_eq!(
        side.question,
        "how long does the build of this program take when no…"
    );
    assert_eq!(
        side.answer,
        "The build has two parts, and each of them can be started by hand.\n\n\
         - First the core, that takes a while and says what it is doing\n- Then the app\n\n\
         make build\nmake check"
    );
    assert!(side.open && !side.answering && !side.cut);

    let begun = read_below(
        "  /btw how long does the build of this program take when no…

    ✶ Answering…

  esc to close",
    )
    .unwrap();
    assert!(begun.answering && begun.answer.is_empty());
    // The chat takes it for the same one.
    assert_eq!(begun.id, side.id);
}

#[test]
fn earlier_questions_and_the_rest_of_a_long_answer_are_not_shown() {
    let hint = LINE.replacen("▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔", " wheel sends arrows ", 1);
    let hint = format!("▔▔▔▔▔{}", hint.chars().skip(5).collect::<String>());
    let up = format!("{:<59}↑", "    Paragraph 35 is about the code.");
    let down = format!("{:>60}", "↓");
    let mut all = rows(&format!(
        "  /btw what
  /btw second

{up}

    Paragraph 36 is about the code.
{down}

  ↑/↓ to scroll · tab to browse · c to copy · f to fork · x to
  clear history · esc to close"
    ));
    let top = all.iter().position(|row| row == LINE).unwrap();
    all[top] = hint;
    let side = read(&all).unwrap();
    assert_eq!(side.question, "second");
    assert_eq!(
        side.answer,
        "Paragraph 35 is about the code.\n\nParagraph 36 is about the code."
    );
    assert!(side.cut && !side.answering);
}

#[test]
fn nothing_else_is_taken_for_it() {
    // Other panels have the same line and may be closed with the same key.
    assert_eq!(
        read_below("  Settings\n\n    Theme\n\n  esc to close"),
        None
    );
    assert_eq!(read_below("  /btwice\n\n    Theme\n\n  esc to close"), None);
    assert_eq!(read_below("  /btw what\n\n    An answer"), None);
    assert_eq!(read_below("  /btw what"), None);
    assert_eq!(read(&[]), None);
}

#[test]
fn a_screen_that_is_half_drawn_changes_nothing() {
    let panel = rows("  /btw what\n\n    That.\n\n  c to copy · esc to close");
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    let mut side = Side::default();
    side.drew("no line here".as_bytes(), at(0));
    assert!(!side.is_busy());
    side.drew(LINE.as_bytes(), at(0));
    assert!(!side.is_due(at(50)) && side.is_due(at(100)));
    side.saw(&panel, at(100));
    assert_eq!(side.now().unwrap().answer, "That.");

    side.drew(b"anything", at(110));
    assert!(side.is_due(at(210)));
    side.saw(&[], at(210));
    assert!(side.now().is_some());
    assert!(side.is_due(at(310)));
    side.saw(&panel, at(310));
    // It stands there since the first look.
    assert!(side.left_open(false, at(399)).is_none());
    assert!(side.left_open(true, at(500)).is_none());
    let (id, may_be_read) = side.left_open(false, at(500)).unwrap();
    assert_eq!((id, may_be_read), (side.now().unwrap().id, false));
    assert!(side.left_open(false, at(600)).is_none());

    // Twice: somebody has closed it.
    side.saw(&[], at(700));
    assert!(side.is_due(at(800)));
    side.saw(&[], at(800));
    assert!(side.now().is_none() && !side.is_busy());
}
