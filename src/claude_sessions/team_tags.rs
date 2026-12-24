//! `@Mai` in what people and Claude write.
//!
//! Claude Code reads `@` in its input line as a file or another session, and
//! Enter then accepts its suggestion instead of sending. So a person's tag
//! reaches Claude as `+Mai`, which Claude Code leaves alone. People see `@`
//! in the app, and can type either.

use std::ops::Range;

use icu_normalizer::ComposingNormalizerBorrowed;

use crate::text_fold::is_mark;

pub const FOR_PEOPLE: char = '@';
pub const FOR_CLAUDE: char = '+';

/// The people of `names` tagged in `text`, in order: where the tag stands
/// (with its mark) and the index in `names`. Not in code.
pub fn find_tags(text: &str, names: &[&str]) -> Vec<(Range<usize>, usize)> {
    let spelled = names.iter().map(|name| spell(name));
    let mut longest_first: Vec<(usize, String)> = spelled.enumerate().collect();
    longest_first.retain(|(_, name)| !name.is_empty());
    longest_first.sort_by_key(|(_, name)| std::cmp::Reverse(name.len()));
    let Some(longest) = longest_first.first().map(|(_, name)| name.len()) else {
        return Vec::new();
    };
    let mut code = code_ranges(text).into_iter().peekable();
    let mut tags = Vec::new();
    let mut before = None;
    for (at, c) in text.char_indices() {
        // An accent belongs to its letter.
        if is_mark(c) {
            continue;
        }
        let starts_word = !before
            .replace(c)
            .is_some_and(|b: char| b.is_alphanumeric() || is_tag(b));
        if !is_tag(c) || !starts_word {
            continue;
        }
        while code.next_if(|range| range.end <= at).is_some() {}
        if code.peek().is_some_and(|range| range.start <= at) {
            continue;
        }
        let from = at + c.len_utf8();
        let (word, ends) = first_letters(&text[from..], longest);
        let length_of = |name: &str| {
            if !word.starts_with(name) {
                return None;
            }
            let letter = ends.binary_search_by_key(&name.len(), |(spelled, _)| *spelled);
            let end = from + ends[letter.ok()?].1;
            ends_word(&text[end..]).then_some(end)
        };
        let mut tagged = longest_first.iter();
        if let Some((end, who)) = tagged.find_map(|(i, name)| Some((length_of(name)?, *i))) {
            tags.push((at..end, who));
        }
    }
    tags
}

/// The same for each way to write it: upper or lower case, accents in one
/// character with their letter or after it.
fn spell(text: &str) -> String {
    let composed = ComposingNormalizerBorrowed::new_nfc().normalize(text);
    composed.chars().flat_map(char::to_lowercase).collect()
}

/// The start of `text` as [`spell`] writes it, at least `enough` bytes. After
/// each letter how long that is, and how long `text` is up to there.
fn first_letters(text: &str, enough: usize) -> (String, Vec<(usize, usize)>) {
    let (mut word, mut ends) = (String::new(), Vec::new());
    let mut chars = text.char_indices().peekable();
    while word.len() < enough
        && let Some((at, c)) = chars.next()
    {
        while chars.next_if(|(_, c)| is_mark(*c)).is_some() {}
        let end = chars.peek().map_or(text.len(), |(next, _)| *next);
        if c.is_ascii() && end == at + 1 {
            word.push(c.to_ascii_lowercase());
        } else {
            word.push_str(&spell(&text[at..end]));
        }
        ends.push((word.len(), end));
    }
    (word, ends)
}

/// `text` as Claude gets it.
pub fn for_claude(text: &str, names: &[&str]) -> String {
    with_mark(text, names, FOR_CLAUDE)
}

/// `text` as people see it.
pub fn for_people(text: &str, names: &[&str]) -> String {
    with_mark(text, names, FOR_PEOPLE)
}

fn with_mark(text: &str, names: &[&str], mark: char) -> String {
    let mut out = text.to_string();
    for (tag, _) in find_tags(text, names) {
        // Both marks take one byte, so the other tags stay where they are.
        out.replace_range(tag.start..tag.start + 1, mark.encode_utf8(&mut [0; 4]));
    }
    out
}

fn is_tag(c: char) -> bool {
    matches!(c, FOR_PEOPLE | FOR_CLAUDE)
}

/// `@Mai.` ends a sentence, `@Mai.md` and `@Mai-notes` are files.
fn ends_word(after: &str) -> bool {
    let mut chars = after.chars();
    match chars.next() {
        None => true,
        Some('.' | '-' | '/' | '\\' | ':') => !chars.next().is_some_and(char::is_alphanumeric),
        Some(c) => !c.is_alphanumeric() && c != '_',
    }
}

/// Fenced blocks and `inline code`. An unclosed fence reaches the end; an
/// unclosed backtick is only a backtick.
pub(super) fn code_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut from = 0;
    while let Some(open) = text[from..].find('`').map(|i| from + i) {
        let ticks = text[open..].bytes().take_while(|b| *b == b'`').count();
        let inside = open + ticks;
        let fence = ticks >= 3;
        let close = text[inside..]
            .find(&text[open..inside])
            .map(|i| inside + i + ticks);
        match close {
            Some(end) if fence || !text[inside..end].contains('\n') => {
                ranges.push(open..end);
                from = end;
            }
            None if fence => {
                ranges.push(open..text.len());
                return ranges;
            }
            _ => from = inside,
        }
    }
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEAM: [&str; 4] = ["Mai", "Mai Anh", "Hiếu", "LVPHUOC"];

    fn who(text: &str) -> Vec<&'static str> {
        find_tags(text, &TEAM)
            .iter()
            .map(|(_, i)| TEAM[*i])
            .collect()
    }

    #[test]
    fn finds_people_by_their_whole_name() {
        assert_eq!(who("@Mai answers, @hiếu too."), ["Mai", "Hiếu"]);
        assert_eq!(who("ask @Mai Anh first"), ["Mai Anh"]);
        assert_eq!(who("ask @Mai Another"), ["Mai"]);
        assert_eq!(who("(@lvphuoc) and +Mai: which one?"), ["LVPHUOC", "Mai"]);
        assert_eq!(who("It is up to @Mai."), ["Mai"]);
        assert_eq!(who("@Hiếu\n@Mai"), ["Hiếu", "Mai"]);
    }

    #[test]
    fn accents_may_be_typed_in_two_ways() {
        assert_eq!(who("ask @Hie\u{302}\u{301}u, please"), ["Hiếu"]);
        let decomposed = "Hie\u{302}\u{301}u";
        assert_eq!(for_claude("ask @hiếu", &[decomposed]), "ask +hiếu");
        assert_eq!(who("@Mai\u{301}"), [""; 0], "another letter");
        assert_eq!(who("e\u{301}@Mai"), [""; 0], "an address");
        assert_eq!(who("\u{2764}\u{fe0f}@Mai"), ["Mai"]);
    }

    /// Longer texts are refused, see `MAX_PROMPT_BYTES`.
    #[test]
    fn the_longest_message_takes_a_moment() {
        let names: Vec<String> = (0..50).map(|n| format!("Mai {n}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        for part in ["`a` @Mai x ", "@ ", "@Mai", "`"] {
            let text = part.repeat(1_000_000 / part.len());
            let since = super::super::work_done();
            assert!(find_tags(&text, &names).is_empty());
            let took = super::super::work_done() - since;
            assert!(took.as_secs() < 5, "{part}: {took:?}");
        }
    }

    #[test]
    fn leaves_files_addresses_and_code_alone() {
        for text in [
            "@Mai.md",
            "@Mai-notes",
            "@Mai/src",
            "@Mai_1",
            "@Maibe",
            "a@Mai",
            "me@mai.vn",
            "@",
            "Mai",
            "C++Mai",
            "3+Mai",
            "+ Mai",
            "+Mai.md",
            "`@Mai`",
            "```\n@Mai\n```",
            "```\n@Mai",
            "@Hie",
        ] {
            assert_eq!(who(text), [""; 0], "{text}");
        }
        assert_eq!(who("a ` b @Mai"), ["Mai"]);
        assert_eq!(who("`x` @Mai ```y``` @Hiếu"), ["Mai", "Hiếu"]);
    }

    #[test]
    fn only_a_persons_tag_changes_for_claude() {
        let text = "@Mai: read @README.md and `@Mai`, then ask @Hiếu";
        let sent = for_claude(text, &TEAM);
        assert_eq!(sent, "+Mai: read @README.md and `@Mai`, then ask +Hiếu");
        assert_eq!(for_people(&sent, &TEAM), text);
        assert_eq!(for_claude(&sent, &TEAM), sent);
        assert_eq!(for_claude("no tag", &TEAM), "no tag");
        assert_eq!(for_claude("@Mai", &[""]), "@Mai");
    }
}
