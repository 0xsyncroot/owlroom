use super::*;

fn page(screen: &str) -> Option<Page> {
    let rows: Vec<_> = screen.lines().map(str::to_string).collect();
    Page::read(&rows)
}

fn marked(text: &str) -> Option<Page> {
    let marked = Some(text.to_string());
    Some(Page::List { marked })
}

/// As 2.1.358 draws them.
const LIST: &str = "❯ Rewind
● Pong
▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔
  Rewind

  Restore the code and/or conversation to the point before…

    ↑ 2 more
    Rewind
    No code changes

  ❯ EDIT now
    a.txt +2

    (current)

  ↑/↓ to navigate · enter to continue · esc to cancel
";

#[test]
fn the_list_is_read_with_its_mark() {
    assert_eq!(page(LIST), marked("EDIT now"));
    let narrow = LIST.replace("conversation to the", "conversation to\n  the");
    assert_eq!(page(&narrow), marked("EDIT now"));
    let drawing = LIST.replace("❯ EDIT", "  EDIT");
    assert_eq!(page(&drawing), Some(Page::List { marked: None }));
    assert_eq!(page("❯ Rewind\n● to the point before…, he said"), None);
    assert_eq!(page("  Rewind\n────────\n❯ \n────────"), None);
}

#[test]
fn what_can_be_done_is_read_with_its_keys() {
    let newer = "  Rewind

  Restore to the point before you sent this message:

  │ EDIT now
  │ (9s ago)

  The code will be restored -2 in a.txt.

  ❯ 1. Restore code and conversation
    2. Restore conversation
    3. Restore code
  ↓ 4. Summarize from here

  enter to confirm · esc to go back";
    // As 2.1.312 says it.
    let older = newer.replace("Restore to the", "Confirm you want to restore to the");
    for screen in [newer, &older] {
        let Some(Page::Choice { message, options }) = page(screen) else {
            panic!("{screen}");
        };
        assert_eq!(message, "EDIT now");
        let names: Vec<_> = options.iter().map(|(key, name)| (*key, &**name)).collect();
        let first = ('1', "Restore code and conversation");
        let rest = [('2', "Restore conversation"), ('3', "Restore code")];
        assert_eq!(names[..3], [first, rest[0], rest[1]]);
    }
}

#[test]
fn a_row_shows_the_start_of_a_message() {
    let long = "Dòng một nói về giá\nDòng hai";
    assert!(is_row_of("Dòng một nói về giá…", long));
    assert!(is_row_of("Dòng một nói…", long));
    assert!(!is_row_of("Dòng một nói", long));
    assert!(is_row_of("[Image #2] look here", "look here"));
    assert!(is_row_of("!  echo hi", "!echo hi"));
    assert!(is_row_of("well…", "well…"));
    assert!(!is_row_of("…", long));
    assert!(!is_row_of("(current)", long));
}
