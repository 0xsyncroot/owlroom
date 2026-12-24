//! Names and colours that no two share.

/// Colours a theme has for people. More people than that get one of them
/// again, which the UI marks with a ring.
pub const COLORS: u32 = 12;

/// `wanted`, or `wanted 2`, `wanted 3` … when it is taken, whatever the case.
pub fn unique_name<'a>(wanted: &str, taken: impl IntoIterator<Item = &'a str>) -> String {
    let taken: std::collections::HashSet<String> =
        taken.into_iter().map(str::to_lowercase).collect();
    let mut name = wanted.to_string();
    let mut next = 2;
    while taken.contains(&name.to_lowercase()) {
        name = format!("{wanted} {next}");
        next += 1;
    }
    name
}

/// The colour for someone who comes in: the lowest one nobody has now,
/// preferably one that nobody had before either, so that it doesn't
/// change hands while its first owner may come back.
pub fn free_color(connected: &[u32], away: &[u32]) -> u32 {
    let free = |c: &u32| !connected.contains(c);
    (0..COLORS)
        .filter(free)
        .find(|c| !away.contains(c))
        .or_else(|| (0..).find(free))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taken_name_gets_a_number() {
        assert_eq!(unique_name("Analysis", []), "Analysis");
        assert_eq!(unique_name("Analysis", ["analysis"]), "Analysis 2");
        assert_eq!(
            unique_name("Phân tích", ["PHÂN TÍCH", "phân tích 2"]),
            "Phân tích 3"
        );
    }

    #[test]
    fn nobody_connected_shares_a_color() {
        assert_eq!(free_color(&[], &[]), 0);
        assert_eq!(free_color(&[0, 1], &[2]), 3);
        let all_but_4: Vec<u32> = (0..COLORS).filter(|c| *c != 4).collect();
        assert_eq!(free_color(&all_but_4, &[4]), 4);
        let all: Vec<u32> = (0..COLORS).collect();
        assert_eq!(free_color(&all, &[]), COLORS);
    }
}
