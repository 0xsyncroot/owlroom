//! The picture somebody picks for themself comes from another machine and is
//! drawn beside their name, so only one that is an emoji gets through.

/// A family of four with skin colours has eleven.
const MOST_CHARS: usize = 12;

/// `raw` when it is one emoji, else nothing.
pub fn clean_emoji(raw: &str) -> String {
    let raw = raw.trim();
    let is_one = raw.chars().count() <= MOST_CHARS
        && raw.chars().any(is_picture)
        && raw.chars().all(|c| is_picture(c) || joins(c))
        && pictures(raw) == 1;
    if is_one {
        raw.to_string()
    } else {
        String::new()
    }
}

fn is_picture(c: char) -> bool {
    matches!(u32::from(c),
        0x203c | 0x2049 | 0x2122 | 0x2139 | 0x2190..=0x21ff | 0x2300..=0x23ff | 0x25a0..=0x27bf
        | 0x2900..=0x297f | 0x2b00..=0x2bff | 0x1f000..=0x1faff)
}

/// Joiner, emoji form, and the letters of a region's flag.
fn joins(c: char) -> bool {
    matches!(u32::from(c), 0x200d | 0xfe0f | 0xe0020..=0xe007f)
}

/// How many stand next to each other.
fn pictures(raw: &str) -> usize {
    let (mut count, mut joined, mut half_flag) = (0, false, false);
    for c in raw.chars() {
        let code = u32::from(c);
        let is_flag = (0x1f1e6..=0x1f1ff).contains(&code);
        let is_skin = (0x1f3fb..=0x1f3ff).contains(&code);
        if code == 0x200d {
            joined = true;
        } else if !joins(c) {
            let belongs = joined || (is_flag && half_flag) || (is_skin && count > 0);
            count += usize::from(!belongs);
            half_flag = is_flag && !half_flag;
            joined = false;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_emoji_gets_through_and_nothing_else() {
        for one in ["🦊", "☕", "❤️", "👩🏽‍💻", "👨‍👩‍👧‍👦", "🇻🇳", "🏴󠁧󠁢󠁥󠁮󠁧󠁿", "👍🏿", "⭐"]
        {
            assert_eq!(clean_emoji(one), one);
        }
        assert_eq!(clean_emoji(" 🦊\n"), "🦊");
        let family = "👨‍👩‍👧‍👦".repeat(9);
        for none in [
            "",
            " ",
            "M",
            "Mai",
            "1",
            "🦊🐙",
            "🦊 Mai",
            "🇻🇳🇯🇵",
            "\u{200d}",
            "\u{202e}🦊",
            &family,
        ] {
            assert_eq!(clean_emoji(none), "", "{none:?}");
        }
    }
}
