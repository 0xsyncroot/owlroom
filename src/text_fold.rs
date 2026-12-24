//! Text without the marks on its letters.

use icu_normalizer::DecomposingNormalizerBorrowed;

pub const JOINER: char = '\u{200d}';

/// The characters that take a place on a screen. A letter and its marks are
/// one character or several, so the marks are left out; so is everything that
/// an emoji is joined with.
pub fn visible(text: &str) -> String {
    let mut joined = false;
    let mut takes_a_place = |c: &char| {
        let is_joined = std::mem::replace(&mut joined, *c == JOINER);
        !is_joined && !is_mark(*c)
    };
    let letters = DecomposingNormalizerBorrowed::new_nfd().normalize_iter(text.chars());
    letters.filter(|c| takes_a_place(c)).collect()
}

/// Marks that are drawn onto the character before them, and characters that
/// draw nothing, as far as they matter here.
pub fn is_mark(c: char) -> bool {
    matches!(c as u32,
        0x300..=0x36f | 0x1ab0..=0x1aff | 0x1dc0..=0x1dff | 0x20d0..=0x20ff
        | 0x200b..=0x200f | 0x2060..=0x2064 | 0xfe00..=0xfe0f | 0xfe20..=0xfe2f | 0xfeff
        | 0x1f3fb..=0x1f3ff | 0xe0000..=0xe01ef)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_letter_in_two_ways_is_the_same() {
        assert_eq!(visible("Tiê\u{301}ng Vi\u{1ec7}t"), "Tieng Viet");
        assert_eq!(visible("a👨\u{200d}👩\u{200d}👧b"), "a👨b");
        assert_eq!(visible("👍🏽 ⚠\u{fe0f}"), "👍 ⚠");
        assert_eq!(visible("한"), visible("\u{1112}\u{1161}\u{11ab}"));
    }
}
