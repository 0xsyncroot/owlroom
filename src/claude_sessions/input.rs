//! Reads what a person types, only to show who is typing and who sent last.
//! The bytes themselves go to the terminal untouched.

use super::senders::Key;

const ESC: u8 = 0x1b;

#[derive(Clone, Copy, PartialEq)]
enum State {
    Ground,
    Esc,
    Csi,
    /// `ESC O` plus one character.
    Ss3,
    /// Three raw bytes after `ESC [ M`, an old style mouse report.
    Mouse(u8),
    /// A terminal's answer to an OSC or DCS question.
    Answer,
    AnswerEsc,
}

/// What a chunk of input contained.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct Input {
    /// Text, backspace or a paste. Not arrows, focus or mouse reports, nor
    /// the answers a terminal gives by itself.
    pub typed: bool,
    /// Enter outside a paste.
    pub sent: bool,
    /// Text after the last Enter, so the person is still typing.
    pub typed_after_send: bool,
}

/// Whether `data` is nothing but what a terminal says by itself: answers to
/// questions of the program, and that it got or lost the focus.
pub(super) fn is_only_answers(mut data: &[u8]) -> bool {
    while !data.is_empty() {
        let rest = match data {
            [ESC, b'[', rest @ ..] => after_csi_answer(rest),
            [ESC, b']' | b'P' | b'_', rest @ ..] => after_text_answer(rest),
            _ => None,
        };
        let Some(rest) = rest else { return false };
        data = rest;
    }
    true
}

fn after_csi_answer(data: &[u8]) -> Option<&[u8]> {
    let is_param = |byte: &u8| matches!(byte, b'0'..=b'9' | b';' | b'?' | b'>' | b'=' | b'$');
    let end = data.iter().position(|byte| !is_param(byte))?;
    let (params, last) = (&data[..end], data[end]);
    let is_answer = match last {
        b'I' | b'O' => params.is_empty(),
        b'c' | b'n' | b'y' | b't' => !params.is_empty(),
        // F3 has a one in front of its modifier.
        b'R' => params.contains(&b';') && !params.starts_with(b"1;"),
        // Without the mark this is a key.
        b'u' => params.starts_with(b"?"),
        _ => false,
    };
    is_answer.then(|| &data[end + 1..])
}

/// Up to `BEL` or `ESC \\`.
fn after_text_answer(data: &[u8]) -> Option<&[u8]> {
    let end = data.iter().position(|byte| !matches!(byte, 0x20..=0x7e))?;
    match &data[end..] {
        [0x07, rest @ ..] | [ESC, b'\\', rest @ ..] => Some(rest),
        _ => None,
    }
}

/// One viewer's input stream. Keeps its place between chunks.
pub(super) struct InputTracker {
    state: State,
    params: Vec<u8>,
    in_paste: bool,
}

impl Default for InputTracker {
    fn default() -> Self {
        Self {
            state: State::Ground,
            params: Vec::new(),
            in_paste: false,
        }
    }
}

impl InputTracker {
    /// `on_key` hears what each key does to the input line.
    pub(super) fn feed(&mut self, data: &[u8], mut on_key: impl FnMut(Key)) -> Input {
        let mut seen = Input::default();
        for &byte in data {
            if let Some(key) = self.step(byte, &mut seen) {
                on_key(key);
            }
        }
        // An ESC that ends a chunk is the Escape key, not the start of a
        // sequence. In a paste it may be the end marker, split.
        if self.state == State::Esc && !self.in_paste {
            self.state = State::Ground;
            on_key(Key::Escape);
        }
        seen
    }

    fn text(&self, seen: &mut Input) {
        seen.typed = true;
        seen.typed_after_send = seen.sent;
    }

    fn step(&mut self, byte: u8, seen: &mut Input) -> Option<Key> {
        let mut key = None;
        self.state = match self.state {
            State::Ground => match byte {
                ESC => State::Esc,
                b'\r' if !self.in_paste => {
                    seen.sent = true;
                    seen.typed_after_send = false;
                    key = Some(Key::Enter);
                    State::Ground
                }
                0x08 | 0x7f | 0x20.. => {
                    self.text(seen);
                    key = Some(match byte {
                        0x08 | 0x7f if self.in_paste => Key::Text(b' '),
                        0x08 | 0x7f => Key::Erase,
                        _ => Key::Text(byte),
                    });
                    State::Ground
                }
                _ => {
                    key = match byte {
                        b'\n' => Some(Key::Text(b'\n')),
                        b'\r' if self.in_paste => Some(Key::Text(b'\n')),
                        _ if self.in_paste => Some(Key::Text(b' ')),
                        0x03 => Some(Key::Clear),
                        0x15 => Some(Key::EraseRow),
                        // Ctrl+L, Ctrl+O and Ctrl+T change the view.
                        0x0c | 0x0f | 0x14 => None,
                        _ => Some(Key::Edit),
                    };
                    State::Ground
                }
            },
            State::Esc => match byte {
                b'[' => {
                    self.params.clear();
                    State::Csi
                }
                // F-keys, and the cursor keys of some terminals.
                b'O' => State::Ss3,
                b']' | b'P' | b'_' | b'^' => State::Answer,
                ESC => {
                    key = Some(Key::Edit);
                    State::Esc
                }
                // Alt+Enter is a new line, Alt+letter a shortcut.
                _ => {
                    key = Some(match byte {
                        b'\r' => Key::Text(b'\n'),
                        _ => Key::Edit,
                    });
                    State::Ground
                }
            },
            State::Csi => match byte {
                0x40..=0x7e => {
                    let params = std::mem::take(&mut self.params);
                    match (params.as_slice(), byte) {
                        (b"200", b'~') => self.in_paste = true,
                        (b"201", b'~') => {
                            self.in_paste = false;
                            self.text(seen);
                        }
                        (b"", b'M') => {
                            self.state = State::Mouse(3);
                            return None;
                        }
                        (b"200", _) | (b"5" | b"6", b'~') => {}
                        (_, b'Z') => key = Some(Key::NextMode),
                        // Focus, mouse and answers of the terminal.
                        (_, b'I' | b'O' | b'M' | b'm' | b'R' | b'c' | b'n' | b't' | b'y') => {}
                        _ => key = Some(Key::Edit),
                    }
                    State::Ground
                }
                ESC => State::Esc,
                _ => {
                    if self.params.len() < 32 {
                        self.params.push(byte);
                    }
                    State::Csi
                }
            },
            State::Ss3 => {
                key = Some(Key::Edit);
                State::Ground
            }
            State::Mouse(1) => State::Ground,
            State::Mouse(left) => State::Mouse(left - 1),
            State::Answer => match byte {
                0x07 => State::Ground,
                ESC => State::AnswerEsc,
                _ => State::Answer,
            },
            State::AnswerEsc => match byte {
                b'\\' => State::Ground,
                _ => State::Answer,
            },
        };
        key
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(chunks: &[&[u8]]) -> Vec<(bool, bool)> {
        let mut t = InputTracker::default();
        chunks
            .iter()
            .map(|c| {
                let i = t.feed(c, |_| {});
                (i.typed, i.sent)
            })
            .collect()
    }

    #[test]
    fn text_is_typing_and_enter_is_a_send() {
        assert_eq!(
            feed(&[b"h", "ệ".as_bytes(), b"\x7f", b"\r", b"yes\r"]),
            [
                (true, false),
                (true, false),
                (true, false),
                (false, true),
                (true, true)
            ]
        );
    }

    #[test]
    fn keys_focus_mouse_and_terminal_answers_are_not_typing() {
        for quiet in [
            b"\x1b[A".as_slice(),
            b"\x1bOB",
            b"\x1b[I",
            b"\x1b[O",
            b"\x1b[<0;10;5M",
            b"\x1b[M !!",
            b"\x1b[?1;2c",
            b"\x1b[24;80R",
            b"\x1b]11;rgb:0000/0000/0000\x1b\\",
            b"\x1b",
            b"\x03",
            b"\x1b\r",
            b"\t",
        ] {
            assert_eq!(feed(&[quiet]), [(false, false)], "{quiet:?}");
        }
    }

    #[test]
    fn answers_of_a_terminal_are_told_from_keys() {
        let answers = [
            b"\x1b[?1;2c".as_slice(),
            b"\x1b[>0;276;0c\x1b[24;80R",
            b"\x1b[I",
            b"\x1b[O",
            b"\x1b[?2026;2$y",
            b"\x1b[?0u",
            b"\x1b]11;rgb:0000/0000/0000\x1b\\",
            b"\x1b]11;rgb:0000/0000/0000\x07",
            b"\x1bP>|xterm.js(5.6.0)\x1b\\",
        ];
        for answer in answers {
            assert!(is_only_answers(answer), "{answer:?}");
            let with_enter = [answer, b"\r"].concat();
            assert!(!is_only_answers(&with_enter), "{with_enter:?}");
        }
        for key in [
            b"\r".as_slice(),
            b"y",
            b"\x1b",
            b"\x1b[B",
            b"\x1b[1;2B",
            b"\x1bOB",
            b"\x1b[13u",
            b"\x1b[27;5;13~",
            b"\x1b[Z",
            b"\x1b[<0;10;5M",
            b"\x1b[200~a\x1b[201~",
            b"\x1b]11;\r\x07",
            b"\x1b]11;x",
            b"\x1b[?1;2",
        ] {
            assert!(!is_only_answers(key), "{key:?}");
        }
    }

    #[test]
    fn enter_inside_a_paste_is_not_a_send_even_when_the_paste_is_split() {
        assert_eq!(
            feed(&[b"\x1b[200~a\rb", b"\rc\x1b", b"[201~", b"\r"]),
            [(true, false), (true, false), (true, false), (false, true)]
        );
    }

    #[test]
    fn escape_then_enter_is_a_send() {
        assert_eq!(feed(&[b"\x1b", b"\r"]), [(false, false), (false, true)]);
    }
}
