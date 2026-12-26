//! What is on a session's screen right now, as text. Colours are left out.
//!
//! Claude draws only the cells that change, so the output alone doesn't say
//! what a person sees. This knows the sequences that Claude Code and
//! Windows' ConPTY draw with; where it is wrong about one, whoever reads the
//! screen finds nothing and does without.

use super::screen::Piece;
use crate::text_fold::{JOINER, is_mark};

/// A character, perhaps drawn faintly or marked.
type Cell = u32;
const BLANK: Cell = ' ' as Cell;
/// The second half of a wide character.
const WIDE: Cell = 0;
const FAINT: Cell = 1 << 31;
/// Drawn the other way round, or on a colour of its own. That is how Claude
/// draws its cursor, and what an old Windows console makes of it.
const MARKED: Cell = 1 << 30;
/// The size a terminal can have here, whatever a program or a person says.
const MAX_SIDE: usize = 1000;

type Row = Vec<Cell>;

/// The rows from the top, without the spaces at their ends.
pub(super) struct Screen {
    pub(super) rows: Vec<String>,
    /// Without what is drawn faintly, such as a hint in an empty box.
    pub(super) bright: Vec<String>,
    /// Where a row has exactly one marked character: how many stand before it.
    /// A marked space doesn't count.
    pub(super) marks: Vec<Option<usize>>,
}

#[derive(Clone, Copy, Default)]
struct Place {
    row: usize,
    col: usize,
}

pub(super) struct Grid {
    cols: usize,
    rows: Vec<Row>,
    at: Place,
    saved: Place,
    /// The rows that scroll, the last one included.
    scrolls: (usize, usize),
    /// The next character starts a new row.
    full: bool,
    faint: bool,
    inverse: bool,
    /// The background is not the usual one.
    filled: bool,
    /// The character before joins the next one to it.
    joins: bool,
    /// The main screen while the other one shows.
    main: Option<(Vec<Row>, Place)>,
    /// The start of a character that was cut in two.
    partial: Vec<u8>,
    /// The rows are without the spaces at their ends.
    packed: bool,
}

fn only_mark(row: &Row) -> Option<usize> {
    let cells = row.iter().filter(|cell| **cell != WIDE).enumerate();
    let mut marks = cells.filter(|(_, cell)| *cell & MARKED != 0);
    let (at, _) = marks.next()?;
    marks.next().is_none().then_some(at)
}

fn trim(rows: &mut [Row]) {
    for row in rows {
        let len = row.iter().rposition(|c| *c != BLANK).map_or(0, |at| at + 1);
        row.truncate(len);
        row.shrink_to_fit();
    }
}

impl Grid {
    pub(super) fn new(cols: u16, rows: u16) -> Self {
        let (cols, rows) = side(cols, rows);
        Self {
            cols,
            rows: vec![vec![BLANK; cols]; rows],
            at: Place::default(),
            saved: Place::default(),
            scrolls: (0, rows - 1),
            full: false,
            faint: false,
            inverse: false,
            filled: false,
            joins: false,
            main: None,
            partial: Vec::new(),
            packed: false,
        }
    }

    /// Take little memory until something is drawn again.
    pub(super) fn pack(&mut self) {
        trim(&mut self.rows);
        self.packed = true;
    }

    fn unpack(&mut self) {
        if std::mem::take(&mut self.packed) {
            for row in &mut self.rows {
                row.resize(self.cols, BLANK);
            }
        }
    }

    /// The rows from the top, without the spaces at their ends.
    pub(super) fn lines(&self) -> Vec<String> {
        self.text_of(|_| true)
    }

    pub(super) fn screen(&self) -> Screen {
        Screen {
            rows: self.lines(),
            bright: self.text_of(|cell| cell & FAINT == 0),
            marks: self.rows.iter().map(only_mark).collect(),
        }
    }

    fn text_of(&self, shows: impl Fn(Cell) -> bool) -> Vec<String> {
        let line = |row: &Row| {
            let cells = row.iter().filter(|cell| **cell != WIDE && shows(**cell));
            let text: String = cells
                .filter_map(|c| char::from_u32(c & !(FAINT | MARKED)))
                .collect();
            text.trim_end().to_string()
        };
        self.rows.iter().map(line).collect()
    }

    /// Programs draw anew after this, so what doesn't fit is let go.
    pub(super) fn resize(&mut self, cols: u16, rows: u16) {
        let (cols, rows) = side(cols, rows);
        if (cols, rows) == (self.cols, self.rows.len()) {
            return;
        }
        self.unpack();
        let fit = |lines: &mut Vec<Row>, at: &mut Place| {
            // What is above the cursor moves out first.
            let above = (at.row + 1).saturating_sub(rows);
            lines.drain(..above.min(lines.len()));
            at.row -= above;
            lines.resize(rows, vec![BLANK; cols]);
            for line in lines {
                line.resize(cols, BLANK);
            }
            at.col = at.col.min(cols - 1);
        };
        fit(&mut self.rows, &mut self.at);
        if let Some((lines, at)) = &mut self.main {
            fit(lines, at);
            trim(lines);
        }
        self.cols = cols;
        self.scrolls = (0, rows - 1);
        self.full = false;
    }

    pub(super) fn apply(&mut self, piece: &Piece<'_>) {
        self.unpack();
        match piece {
            Piece::Plain(bytes) => self.text(bytes),
            Piece::Csi(content) => self.csi(content),
            Piece::Esc(b'7') => self.saved = self.at,
            Piece::Esc(b'8') => self.go(self.saved.row, self.saved.col),
            Piece::Esc(b'D') => self.line_feed(),
            Piece::Esc(b'E') => {
                self.line_feed();
                self.go(self.at.row, 0);
            }
            Piece::Esc(b'M') if self.at.row == self.scrolls.0 => self.scroll_down(self.at.row, 1),
            Piece::Esc(b'M') => self.go(self.at.row.saturating_sub(1), self.at.col),
            Piece::Esc(b'c') => *self = Self::new(self.cols as u16, self.rows.len() as u16),
            _ => {}
        }
    }

    fn text(&mut self, bytes: &[u8]) {
        let joined;
        let mut rest = bytes;
        if !self.partial.is_empty() {
            self.partial.extend_from_slice(bytes);
            joined = std::mem::take(&mut self.partial);
            rest = &joined;
        }
        while !rest.is_empty() {
            let (text, bad) = match std::str::from_utf8(rest) {
                Ok(text) => (text, None),
                Err(e) => {
                    let good = std::str::from_utf8(&rest[..e.valid_up_to()]);
                    (good.unwrap_or_default(), Some(e.error_len()))
                }
            };
            for c in text.chars() {
                self.put(c);
            }
            rest = &rest[text.len()..];
            match bad {
                None => {}
                Some(Some(len)) => rest = &rest[len..],
                Some(None) => {
                    self.partial = rest.to_vec();
                    return;
                }
            }
        }
    }

    fn put(&mut self, c: char) {
        match c {
            '\r' => self.go(self.at.row, 0),
            '\n' | '\x0b' | '\x0c' => self.line_feed(),
            '\x08' => self.go(self.at.row, self.at.col.saturating_sub(1)),
            '\t' => self.go(self.at.row, (self.at.col / 8 + 1) * 8),
            c if c.is_control() => {}
            c => {
                // One emoji of several is as wide as the first.
                let joined = std::mem::replace(&mut self.joins, c == JOINER);
                let width = width(c);
                if width == 0 || joined {
                    return;
                }
                if self.full || self.at.col + width > self.cols {
                    self.line_feed();
                    self.at.col = 0;
                    self.full = false;
                }
                let (row, col) = (self.at.row, self.at.col);
                self.erase(row, col, col + width);
                let faint = if self.faint { FAINT } else { 0 };
                let is_marked = (self.inverse || self.filled) && c != ' ';
                let marked = if is_marked { MARKED } else { 0 };
                self.rows[row][col] = c as Cell | faint | marked;
                if width == 2 && col + 1 < self.cols {
                    self.rows[row][col + 1] = WIDE;
                }
                self.full = col + width >= self.cols;
                self.at.col = (col + width).min(self.cols - 1);
            }
        }
    }

    fn csi(&mut self, content: &[u8]) {
        let Some((kind, params)) = content.split_last() else {
            return;
        };
        if let Some(modes) = params.strip_prefix(b"?") {
            let other = |mode: &[u8]| matches!(mode, b"47" | b"1047" | b"1049");
            if matches!(kind, b'h' | b'l') && modes.split(|b| *b == b';').any(other) {
                self.show_other(*kind == b'h');
            }
            return;
        }
        // `ESC [ > 4 m`, `ESC [ ! p` and the like draw nothing.
        if !params.iter().all(|b| b.is_ascii_digit() || *b == b';') {
            return;
        }
        let number = |index: usize| {
            let text = params.split(|b| *b == b';').nth(index);
            let text = text.and_then(|text| std::str::from_utf8(text).ok());
            text.and_then(|text| text.parse::<usize>().ok())
        };
        // Missing and 0 both mean 1.
        let count = number(0).unwrap_or(1).clamp(1, MAX_SIDE);
        let place = |index: usize| number(index).unwrap_or(1).clamp(1, MAX_SIDE) - 1;
        let Place { row, col } = self.at;
        let (cols, last) = (self.cols, self.rows.len() - 1);
        match kind {
            b'A' => self.go(row.saturating_sub(count), col),
            b'B' | b'e' => self.go(row + count, col),
            b'C' | b'a' => self.go(row, col + count),
            b'D' => self.go(row, col.saturating_sub(count)),
            b'E' => self.go(row + count, 0),
            b'F' => self.go(row.saturating_sub(count), 0),
            b'G' | b'`' => self.go(row, place(0)),
            b'd' => self.go(place(0), col),
            b'H' | b'f' => self.go(place(0), place(1)),
            b'J' | b'K' => {
                let (above, below) = match number(0).unwrap_or(0) {
                    0 => (false, true),
                    1 => (true, false),
                    2 => (true, true),
                    _ => return,
                };
                let start = if above { 0 } else { col };
                self.erase(row, start, if below { cols } else { col + 1 });
                if *kind == b'J' {
                    let above = if above { 0..row } else { 0..0 };
                    let below = if below { row + 1..last + 1 } else { 0..0 };
                    for row in above.chain(below) {
                        self.erase(row, 0, cols);
                    }
                }
            }
            b'X' => self.erase(row, col, col + count),
            b'P' => {
                let count = count.min(cols - col);
                self.rows[row][col..].rotate_left(count);
                self.erase(row, cols - count, cols);
            }
            b'@' => {
                let count = count.min(cols - col);
                self.rows[row][col..].rotate_right(count);
                self.erase(row, col, col + count);
            }
            b'L' if self.is_scrolled(row) => self.scroll_down(row, count),
            b'M' if self.is_scrolled(row) => self.scroll_up(row, count),
            b'S' => self.scroll_up(self.scrolls.0, count),
            b'T' => self.scroll_down(self.scrolls.0, count),
            b'r' => {
                let end = number(1).filter(|end| *end > 0).map_or(last, |end| end - 1);
                if place(0) < end.min(last) {
                    self.scrolls = (place(0), end.min(last));
                    self.go(0, 0);
                }
            }
            b'm' => self.style(params),
            b's' => self.saved = self.at,
            b'u' => self.go(self.saved.row, self.saved.col),
            _ => {}
        }
    }

    fn style(&mut self, params: &[u8]) {
        let mut codes = params.split(|b| *b == b';');
        while let Some(code) = codes.next() {
            match code {
                b"" | b"0" => (self.faint, self.inverse, self.filled) = (false, false, false),
                b"22" => self.faint = false,
                b"2" => self.faint = true,
                b"7" => self.inverse = true,
                b"27" => self.inverse = false,
                b"49" => self.filled = false,
                [b'4', b'0'..=b'7'] | [b'1', b'0', b'0'..=b'7'] => self.filled = true,
                // A colour, with numbers of its own.
                b"38" | b"48" | b"58" => {
                    self.filled |= code == b"48";
                    let more = if codes.next() == Some(b"2") { 3 } else { 1 };
                    codes.by_ref().take(more).for_each(drop);
                }
                _ => {}
            }
        }
    }

    fn go(&mut self, row: usize, col: usize) {
        self.at.row = row.min(self.rows.len() - 1);
        self.at.col = col.min(self.cols - 1);
        self.full = false;
    }

    /// From `start` up to `end`, and the other halves of wide characters.
    fn erase(&mut self, row: usize, start: usize, end: usize) {
        let row = &mut self.rows[row];
        let end = end.min(row.len());
        if start >= end {
            return;
        }
        if row[start] == WIDE && start > 0 {
            row[start - 1] = BLANK;
        }
        if row.get(end) == Some(&WIDE) {
            row[end] = BLANK;
        }
        row[start..end].fill(BLANK);
    }

    fn is_scrolled(&self, row: usize) -> bool {
        (self.scrolls.0..=self.scrolls.1).contains(&row)
    }

    fn line_feed(&mut self) {
        self.full = false;
        if self.at.row == self.scrolls.1 {
            self.scroll_up(self.scrolls.0, 1);
        } else if self.at.row + 1 < self.rows.len() {
            self.at.row += 1;
        }
    }

    fn scroll_up(&mut self, from: usize, count: usize) {
        let moved = &mut self.rows[from..=self.scrolls.1];
        let count = count.min(moved.len());
        moved.rotate_left(count);
        let kept = moved.len() - count;
        moved[kept..].iter_mut().for_each(|row| row.fill(BLANK));
    }

    fn scroll_down(&mut self, from: usize, count: usize) {
        let moved = &mut self.rows[from..=self.scrolls.1];
        let count = count.min(moved.len());
        moved.rotate_right(count);
        moved[..count].iter_mut().for_each(|row| row.fill(BLANK));
    }

    fn show_other(&mut self, other: bool) {
        if other && self.main.is_none() {
            let empty = vec![vec![BLANK; self.cols]; self.rows.len()];
            let mut main = std::mem::replace(&mut self.rows, empty);
            trim(&mut main);
            self.main = Some((main, self.at));
        } else if !other && let Some((rows, at)) = self.main.take() {
            self.rows = rows;
            self.packed = true;
            self.unpack();
            self.go(at.row, at.col);
        }
    }
}

fn side(cols: u16, rows: u16) -> (usize, usize) {
    let side = |len: u16| usize::from(len).clamp(1, MAX_SIDE);
    (side(cols), side(rows))
}

/// How many cells a character takes, as far as it matters here: marks take
/// none, East Asian characters and most emoji take two.
fn width(c: char) -> usize {
    match c as u32 {
        0..=0x2ff => 1,
        _ if is_mark(c) => 0,
        0x1100..=0x115f
        | 0x2e80..=0x303e
        | 0x3041..=0xa4cf
        | 0xa960..=0xa97f
        | 0xac00..=0xd7a3
        | 0xf900..=0xfaff
        | 0xfe30..=0xfe6f
        | 0xff00..=0xff60
        | 0xffe0..=0xffe6
        | 0x1f300..=0x1f64f
        | 0x1f680..=0x1f6ff
        | 0x1f900..=0x1f9ff
        | 0x1fa70..=0x1faff
        | 0x20000..=0x3fffd => 2,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::super::screen::Scanner;
    use super::*;

    fn draw(grid: &mut Grid, chunks: &[&[u8]]) {
        let mut scanner = Scanner::default();
        for chunk in chunks {
            scanner.feed(chunk, |piece| grid.apply(&piece));
        }
    }

    fn shown(cols: u16, rows: u16, output: &str) -> Vec<String> {
        let mut grid = Grid::new(cols, rows);
        draw(&mut grid, &[output.as_bytes()]);
        grid.lines()
    }

    #[test]
    fn only_the_cells_that_change_are_drawn() {
        let first = "\x1b[H\r\x1b[2C\x1b[1Bnote\x1b[8G0\x1b[10Gfrom\x1b[15Gperson\x1b[22G0\x1b[7m ";
        let next = "\x1b[H\x1b[7C\x1b[1B1\x1b[22G1";
        let lines = shown(30, 3, &format!("{first}{next}"));
        assert_eq!(lines, ["", "  note 1 from person 1", ""]);
    }

    #[test]
    fn rows_wrap_scroll_and_go() {
        assert_eq!(shown(3, 2, "abcdef\r\ng"), ["def", "g"]);
        // A full row waits for the next character.
        assert_eq!(shown(3, 2, "abc\rx\ny"), ["xbc", " y"]);
        assert_eq!(
            shown(4, 3, "a\r\nb\r\nc\x1b[2;3r\x1b[3;1H\nd"),
            ["a", "c", "d"]
        );
        assert_eq!(shown(4, 3, "a\r\nb\r\nc\x1b[2;1H\x1b[L"), ["a", "", "b"]);
        assert_eq!(shown(4, 3, "a\r\nb\r\nc\x1b[1;1H\x1b[2M"), ["c", "", ""]);
        assert_eq!(
            shown(4, 2, "abcd\x1b[1;2H\x1b[P\x1b[2;1Habcd\x1b[2D\x1b[@"),
            ["acd", "a bc"]
        );
        assert_eq!(
            shown(4, 3, "a\r\nbcd\r\ne\x1b[2;2H\x1b[1J"),
            ["", "  d", "e"]
        );
        assert_eq!(shown(4, 2, "abcd\x1b[1;3H\x1b[K\x1b[2;9Hx"), ["ab", "   x"]);
    }

    /// As 2.1.354 draws the hint of an empty box.
    #[test]
    fn faint_text_is_told_apart() {
        let mut grid = Grid::new(20, 2);
        let output = "❯\u{a0}\x1b[39m\x1b[7mP\x1b[27m\x1b[2mress up\x1b[22m now\r\n\x1b[38;5;2ma\x1b[38;2;2;2;2mb";
        draw(&mut grid, &[output.as_bytes()]);
        let screen = grid.screen();
        assert_eq!(screen.rows, ["❯\u{a0}Press up now", "ab"]);
        assert_eq!(screen.bright, ["❯\u{a0}P now", "ab"]);
        assert_eq!(screen.marks, [Some(2), None]);
        assert_eq!(shown(9, 1, "👨\u{200d}👩\u{200d}👧 ok"), ["👨 ok"]);
    }

    /// Claude's cursor, and what a console makes of it that knows neither faint
    /// nor inverse text to pass on.
    #[test]
    fn a_single_marked_character_is_found() {
        let marks = |output: &str| {
            let mut grid = Grid::new(20, 1);
            draw(&mut grid, &[output.as_bytes()]);
            grid.screen().marks[0]
        };
        assert_eq!(marks("❯ \x1b[7mP\x1b[27mress"), Some(2));
        assert_eq!(marks("❯ \x1b[30m\x1b[47mP\x1b[mress"), Some(2));
        assert_eq!(marks("❯ \x1b[38;2;0;0;0;48;2;9;9;9mP\x1b[49mress"), Some(2));
        assert_eq!(marks("漢字\x1b[107mP\x1b[0mress"), Some(2));
        assert_eq!(marks("❯ typed\x1b[7m \x1b[27m"), None);
        assert_eq!(marks("\x1b[48;5;237m❯ hello\x1b[49m"), None);
        assert_eq!(marks("\x1b[38;5;47m❯ hello"), None);
    }

    #[test]
    fn characters_come_in_all_sizes_and_pieces() {
        let mut grid = Grid::new(8, 2);
        let text = "né\u{301}漢字".as_bytes();
        draw(&mut grid, &[&text[..2], &text[2..6], &text[6..]]);
        assert_eq!(grid.lines()[0], "né漢字");
        // Over the second half of one of them.
        draw(&mut grid, &[b"\x1b[1;4Hx\xff"]);
        assert_eq!(grid.lines()[0], "né x字");
    }

    #[test]
    fn a_full_screen_program_leaves_the_other_one_alone() {
        let mut grid = Grid::new(10, 3);
        draw(&mut grid, &[b"shell\x1b[?1049h\x1b[2J\x1b[Hclaude"]);
        assert_eq!(grid.lines()[0], "claude");
        draw(&mut grid, &[b"\x1b[?1049l$"]);
        assert_eq!(grid.lines()[0], "shell$");
    }

    #[test]
    fn packing_changes_nothing() {
        let pieces: [&[u8]; 6] = [
            b"shell\r\n$ \x1b[?1049h\x1b[H",
            "漢字 one\r\n\r\n  two".as_bytes(),
            b"\x1b[1;9HX\x1b[3;2H\x1b[1K\x1b[2;4Hmid",
            b"\x1b[2P\x1b[1@\x1b[S",
            b"\x1b[?1049l>",
            b"\r\nend",
        ];
        let (mut grid, mut packed) = (Grid::new(12, 4), Grid::new(12, 4));
        for piece in pieces {
            draw(&mut grid, &[piece]);
            draw(&mut packed, &[piece]);
            packed.pack();
            assert_eq!(packed.lines(), grid.lines());
        }
        for (cols, rows) in [(20, 5), (6, 2)] {
            grid.resize(cols, rows);
            packed.resize(cols, rows);
            packed.pack();
            assert_eq!(packed.lines(), grid.lines());
        }
    }

    #[test]
    fn any_size_and_any_output_is_fine() {
        let mut grid = Grid::new(0, 0);
        for (cols, rows) in [(1, 1), (5, 4), (200, 1), (2, 60), (u16::MAX, 3), (3, 2)] {
            grid.resize(cols, rows);
            for kind in 0x40..=0x7e_u8 {
                for params in ["", "0", "7;9", "99999999999999999999", "?1049", ";"] {
                    let output = format!("é漢x\x1b[{params}{}漢\r\n", kind as char);
                    draw(&mut grid, &[output.as_bytes()]);
                }
            }
        }
        let mut grid = Grid::new(5, 3);
        draw(&mut grid, &[b"a\r\nb\r\nc"]);
        grid.resize(4, 2);
        assert_eq!(grid.lines(), ["b", "c"]);
    }
}
