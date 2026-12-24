//! Reads terminal output: its sequences, the modes in effect, and the window
//! title.

use std::collections::BTreeMap;

/// Longest escape sequence content worth keeping.
const MAX_SEQUENCE: usize = 4096;

const ESC: u8 = 0x1b;
const BEL: u8 = 0x07;

#[derive(Clone, Copy, PartialEq)]
enum State {
    Ground,
    Esc,
    Csi,
    Osc,
    OscEsc,
    /// DCS, SOS, PM or APC: runs to `ESC \`.
    Text,
    TextEsc,
}

/// A piece of terminal output.
pub(super) enum Piece<'a> {
    /// Plain bytes, control characters included.
    Plain(&'a [u8]),
    /// `ESC [ … final`; the content without the introducer.
    Csi(&'a [u8]),
    /// `ESC ] …`; the content without introducer and terminator.
    Osc(&'a [u8]),
    /// DCS, SOS, PM or APC content.
    Text,
    /// A two-character escape such as `ESC c`.
    Esc(u8),
}

/// Splits output into [`Piece`]s, across any chunk boundary.
pub(super) struct Scanner {
    state: State,
    held: Vec<u8>,
}

impl Default for Scanner {
    fn default() -> Self {
        Self {
            state: State::Ground,
            held: Vec::new(),
        }
    }
}

impl Scanner {
    pub(super) fn at_ground(&self) -> bool {
        self.state == State::Ground
    }

    fn hold(&mut self, byte: u8) {
        if self.held.len() < MAX_SEQUENCE {
            self.held.push(byte);
        }
    }

    pub(super) fn feed(&mut self, bytes: &[u8], mut on: impl FnMut(Piece<'_>)) {
        let mut at = 0;
        while at < bytes.len() {
            if self.state == State::Ground {
                let rest = &bytes[at..];
                let plain = rest.iter().position(|b| *b == ESC).unwrap_or(rest.len());
                if plain > 0 {
                    on(Piece::Plain(&rest[..plain]));
                }
                at += plain;
                if at < bytes.len() {
                    self.state = State::Esc;
                    self.held.clear();
                    at += 1;
                }
                continue;
            }
            let byte = bytes[at];
            at += 1;
            match self.state {
                State::Ground => {}
                State::Esc => {
                    self.state = match byte {
                        b'[' => State::Csi,
                        b']' => State::Osc,
                        b'P' | b'X' | b'^' | b'_' => State::Text,
                        ESC => State::Esc,
                        // Intermediates such as `ESC ( B`.
                        0x20..=0x2f => State::Esc,
                        _ => {
                            on(Piece::Esc(byte));
                            State::Ground
                        }
                    }
                }
                State::Csi => match byte {
                    ESC => {
                        self.held.clear();
                        self.state = State::Esc;
                    }
                    // Cancelled.
                    0x18 | 0x1a => self.state = State::Ground,
                    0x40..=0x7e => {
                        self.hold(byte);
                        on(Piece::Csi(&self.held));
                        self.state = State::Ground;
                    }
                    _ => self.hold(byte),
                },
                State::Osc | State::OscEsc => match byte {
                    BEL => {
                        on(Piece::Osc(&self.held));
                        self.state = State::Ground;
                    }
                    b'\\' if self.state == State::OscEsc => {
                        on(Piece::Osc(&self.held));
                        self.state = State::Ground;
                    }
                    ESC => self.state = State::OscEsc,
                    0x18 | 0x1a => self.state = State::Ground,
                    _ => {
                        self.state = State::Osc;
                        self.hold(byte);
                    }
                },
                State::Text | State::TextEsc => match byte {
                    b'\\' if self.state == State::TextEsc => {
                        on(Piece::Text);
                        self.state = State::Ground;
                    }
                    ESC => self.state = State::TextEsc,
                    0x18 | 0x1a => self.state = State::Ground,
                    _ => self.state = State::Text,
                },
            }
        }
    }
}

/// DEC private modes (`ESC [ ? n h/l`) a program has set or cleared.
#[derive(Default)]
pub(super) struct Modes(BTreeMap<u16, bool>);

impl Modes {
    pub(super) fn apply(&mut self, piece: &Piece<'_>) {
        match piece {
            Piece::Csi(content) => {
                let [b'?', params @ .., last @ (b'h' | b'l')] = content else {
                    return;
                };
                for param in params.split(|b| *b == b';') {
                    let mode = std::str::from_utf8(param).ok().and_then(|p| p.parse().ok());
                    // 2026 brackets one redraw; replaying it alone would
                    // freeze the viewer's screen.
                    if let Some(mode) = mode.filter(|m| *m != 2026) {
                        self.0.insert(mode, *last == b'h');
                    }
                }
            }
            // Full reset.
            Piece::Esc(b'c') => self.0.clear(),
            _ => {}
        }
    }

    pub(super) fn is_on(&self, mode: u16) -> bool {
        self.0.get(&mode).copied().unwrap_or(false)
    }

    pub(super) fn write_to(&self, out: &mut Vec<u8>) {
        for (mode, on) in &self.0 {
            let end = if *on { 'h' } else { 'l' };
            out.extend_from_slice(format!("\x1b[?{mode}{end}").as_bytes());
        }
    }
}

/// The window title an OSC sets, if it sets one.
pub(super) fn title_of(content: &[u8]) -> Option<String> {
    let title = content
        .strip_prefix(b"0;")
        .or_else(|| content.strip_prefix(b"2;"))?;
    Some(String::from_utf8_lossy(title).into_owned())
}

/// Claude puts a turning glyph in front of its title while it works (`◐`, or
/// a braille pattern in older versions), and a still star when it waits.
/// `None` for a title without a glyph, which says nothing.
pub(super) fn title_says_working(title: &str) -> Option<bool> {
    let glyph = title.chars().next()?;
    if glyph == '✳' {
        return Some(false);
    }
    (!glyph.is_ascii() && !glyph.is_alphanumeric()).then_some(true)
}

/// Output as text: no escape sequences, control characters or whitespace.
/// The terminal places words with cursor moves as often as with spaces.
pub(super) fn dense_text(output: &[u8]) -> String {
    let mut plain = Vec::new();
    Scanner::default().feed(output, |piece| {
        if let Piece::Plain(bytes) = piece {
            plain.extend_from_slice(bytes);
        }
    });
    dense(&String::from_utf8_lossy(&plain))
}

pub(super) fn dense(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace() && !c.is_control())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_read_across_chunks() {
        let mut scanner = Scanner::default();
        let mut titles = Vec::new();
        for chunk in ["\x1b]0;\u{2802} wor".as_bytes(), b"king\x1b", b"\\rest"] {
            scanner.feed(chunk, |piece| {
                if let Piece::Osc(content) = piece {
                    titles.extend(title_of(content));
                }
            });
        }
        assert_eq!(titles, ["\u{2802} working"]);
        for (title, working) in [
            (titles[0].as_str(), Some(true)),
            ("◐ Reading", Some(true)),
            ("✳ Claude Code", Some(false)),
            ("Đọc file", None),
            ("~/project", None),
            ("", None),
        ] {
            assert_eq!(title_says_working(title), working, "{title}");
        }
    }
}
