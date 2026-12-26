//! While the model service fails, Claude Code tries again and again, for
//! minutes. Only its screen says so.

use serde::Serialize;

/// Longer than any reason that Claude Code gives in this line.
const LONGEST: usize = 200;

/// Claude can't reach its model service, and goes on trying.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Retry {
    /// In the words of Claude Code: `529 Overloaded`.
    pub why: String,
    /// `3/10`
    pub attempt: Option<String>,
}

/// `✻ 529 Overloaded · retrying in 2s · attempt 3/10`, above the input box.
pub(super) fn shown_in(rows: &[String]) -> Option<Retry> {
    rows.iter().rev().find_map(|row| {
        let mut parts = row.split(" · ");
        let (sign, why) = parts.next()?.split_once(' ')?;
        // Claude's own words stand behind a dot, or further right.
        let is_sign = sign.chars().count() == 1 && !sign.contains(['●', '❯', '⎿', '•']);
        if !is_sign || sign.is_ascii() || !parts.next()?.starts_with("retrying in ") {
            return None;
        }
        let attempt = parts.next().and_then(|part| part.strip_prefix("attempt "));
        Some(Retry {
            why: super::clean_name(why, LONGEST),
            attempt: attempt.map(|n| super::clean_name(n, LONGEST)),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(row: &str) -> Option<Retry> {
        let rows = ["❯ hello", row, "  ⎿  A tip", "─────", "❯", "─────"];
        shown_in(&rows.map(str::to_string))
    }

    /// As 2.1.354 writes it.
    #[test]
    fn it_is_read_from_the_line_above_the_box() {
        let retry = shown("✻ 529 Overloaded · retrying in 2s · attempt 3/10").unwrap();
        assert_eq!(retry.why, "529 Overloaded");
        assert_eq!(retry.attempt.as_deref(), Some("3/10"));
        let retry = shown("✢ API error · retrying in 1s").unwrap();
        assert_eq!((&*retry.why, retry.attempt), ("API error", None));
        for other in [
            "✻ Working… · 12s · esc to interrupt",
            "● API error · retrying in 1s · attempt 2/10",
            "❯ API error · retrying in 1s · attempt 2/10",
            "  API error · retrying in 1s · attempt 2/10",
        ] {
            assert_eq!(shown(other), None, "{other}");
        }
    }
}
