//! What Claude said last, in one line, for a notice on the desktop.

/// The first line may be as short as "Done:". More lines follow until there
/// is this much to read.
const ENOUGH: usize = 60;
/// A notice shows about this much.
const MOST: usize = 200;

/// The beginning of `text` as plain words, or `None` when it has none.
/// Headings only count when there is nothing else.
pub(super) fn of(text: &str) -> Option<String> {
    let (mut said, mut heading) = (String::new(), None);
    let mut in_code = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with("```") || line.starts_with("~~~") {
            in_code = !in_code;
            continue;
        }
        let is_table = line.starts_with('|');
        if in_code || is_table || !line.chars().any(char::is_alphanumeric) {
            continue;
        }
        if line.starts_with('#') {
            heading.get_or_insert_with(|| plain(line));
            continue;
        }
        if !said.is_empty() {
            said.push(' ');
        }
        said.push_str(&plain(line));
        if said.chars().count() >= ENOUGH {
            break;
        }
    }
    let said = Some(said).filter(|said| !said.is_empty()).or(heading)?;
    let said = super::printable(&said);
    let mut short: String = said.chars().take(MOST).collect();
    if short.len() < said.len() {
        short.pop();
        short.push('…');
    }
    Some(short)
}

/// Without the signs of Markdown.
fn plain(line: &str) -> String {
    let line = line.trim_start_matches(['#', '>', '-', '*', '+', ' ']);
    let line = line.replace("**", "").replace("__", "").replace('`', "");
    let mut out = String::with_capacity(line.len());
    let mut rest = line.as_str();
    // [words](address) → words
    while let Some((before, after)) = rest.split_once('[') {
        out.push_str(before);
        let link = after
            .split_once("](")
            .and_then(|(words, more)| Some((words, more.split_once(')')?.1)))
            .filter(|(words, _)| !words.contains(['[', ']']));
        match link {
            Some((words, more)) => {
                out.push_str(words);
                rest = more;
            }
            None => {
                out.push('[');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_words_without_markdown() {
        let gist = |text: &str| of(text).unwrap();
        assert_eq!(gist("Bạn chọn trà."), "Bạn chọn trà.");
        assert_eq!(
            gist("## Result\n\n**All** `12` tests pass, see [the log](https://x/y)."),
            "All 12 tests pass, see the log."
        );
        assert_eq!(gist("Done:\n- one\n- two"), "Done: one two");
        assert_eq!(gist("## Only a heading"), "Only a heading");
        assert_eq!(gist("```\ncode\n```\n| a | b |\n---\nWords."), "Words.");
        assert_eq!(gist("a [b] c [d](e"), "a [b] c [d](e");
        let long = gist(&"ệ word ".repeat(100));
        assert_eq!(long.chars().count(), MOST);
        assert!(long.ends_with('…'));
        for none in ["", "\n---\n", "```\ncode\n```"] {
            assert_eq!(of(none), None, "{none:?}");
        }
    }

    #[test]
    fn one_line_is_enough_when_it_is_long() {
        let first = "This sentence already says what has happened, and it is long enough.";
        assert_eq!(of(&format!("{first}\nMore.")).unwrap(), first);
    }
}
