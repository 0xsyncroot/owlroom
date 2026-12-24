//! The last part of a session's output, for a viewer that joins later.
//!
//! Most sessions are open without anybody looking at them, and what a
//! terminal program draws repeats itself. So all but the newest output is
//! kept compressed.

use std::collections::VecDeque;
use std::io::Read;

use flate2::Compression;
use flate2::read::{DeflateDecoder, DeflateEncoder};

use super::screen::{Modes, Piece, Scanner};

/// Output kept, before compression.
pub(super) const SCROLLBACK_BYTES: usize = 1024 * 1024;
/// How much further to look for the end of a line when cutting old output.
const CUT_SEARCH: usize = 64 * 1024;
/// Compressed together. The newest one or two of these are not.
const BLOCK: usize = 64 * 1024;
/// Less than this isn't worth the work.
const MIN_PACK: usize = 4 * 1024;

const ESC: u8 = 0x1b;
const BEL: u8 = 0x07;

struct Packed {
    /// Before compression.
    len: usize,
    bytes: Box<[u8]>,
}

impl Packed {
    fn new(raw: &[u8]) -> Self {
        let mut bytes = Vec::new();
        // Neither reads from nor writes to anything that can fail.
        let _ = DeflateEncoder::new(raw, Compression::default()).read_to_end(&mut bytes);
        Self {
            len: raw.len(),
            bytes: bytes.into(),
        }
    }

    fn unpack(&self) -> Vec<u8> {
        let mut raw = Vec::with_capacity(self.len);
        let _ = DeflateDecoder::new(&*self.bytes).read_to_end(&mut raw);
        raw
    }
}

/// The last [`SCROLLBACK_BYTES`] of output. What is cut off is still read for
/// the modes it set: a viewer that joins after a long session must get
/// bracketed paste, or its multi-line paste would be sent line by line.
pub(super) struct Scrollback {
    /// Oldest first.
    packed: VecDeque<Packed>,
    /// What came after them.
    newest: Vec<u8>,
    limit: usize,
    cut: Scanner,
    modes_before: Modes,
}

impl Scrollback {
    pub(super) fn new(limit: usize) -> Self {
        Self {
            packed: VecDeque::new(),
            newest: Vec::new(),
            limit,
            cut: Scanner::default(),
            modes_before: Modes::default(),
        }
    }

    pub(super) fn len(&self) -> usize {
        self.packed.iter().map(|block| block.len).sum::<usize>() + self.newest.len()
    }

    pub(super) fn push(&mut self, bytes: &[u8]) {
        self.newest.extend_from_slice(bytes);
        while self.newest.len() >= 2 * BLOCK {
            let rest = self.newest.split_off(BLOCK);
            self.packed.push_back(Packed::new(&self.newest));
            self.newest = rest;
        }
        let len = self.len();
        if len > self.limit + self.limit / 8 {
            self.cut(len - self.limit);
        }
    }

    /// Nobody needs it soon.
    pub(super) fn pack(&mut self) {
        if self.newest.len() < MIN_PACK {
            self.newest.shrink_to_fit();
            return;
        }
        let mut raw = std::mem::take(&mut self.newest);
        // Many small ones would hardly get smaller.
        if self.packed.back().is_some_and(|last| last.len < BLOCK)
            && let Some(last) = self.packed.pop_back()
        {
            let mut joined = last.unpack();
            joined.append(&mut raw);
            raw = joined;
        }
        self.packed.push_back(Packed::new(&raw));
    }

    /// Drop the first `extra` bytes and what is left of their last line.
    fn cut(&mut self, mut extra: usize) {
        let (mut last, mut searched) = (None, 0);
        loop {
            let old = self.packed.pop_front();
            let (mut old, was_packed) = match old {
                Some(block) => (block.unpack(), true),
                None => (std::mem::take(&mut self.newest), false),
            };
            let certain = extra.min(old.len());
            self.read_cut(&old[..certain]);
            last = old[..certain].last().copied().or(last);
            extra -= certain;
            let mut gone = certain;
            // Start what is left on a new line, never inside a sequence.
            let mut done = extra == 0;
            while done && !(self.cut.at_ground() && (last == Some(b'\n') || searched >= CUT_SEARCH))
            {
                let Some(byte) = old.get(gone).copied() else {
                    done = false;
                    break;
                };
                self.read_cut(&[byte]);
                last = Some(byte);
                gone += 1;
                searched += 1;
            }
            old.drain(..gone);
            if !was_packed {
                self.newest = old;
                return;
            }
            if done {
                if !old.is_empty() {
                    self.packed.push_front(Packed::new(&old));
                }
                return;
            }
        }
    }

    fn read_cut(&mut self, bytes: &[u8]) {
        let modes = &mut self.modes_before;
        self.cut.feed(bytes, |piece| modes.apply(&piece));
    }

    /// The last `len` bytes, or all there is.
    pub(super) fn tail(&self, len: usize) -> Vec<u8> {
        let mut parts = vec![self.newest[self.newest.len().saturating_sub(len)..].to_vec()];
        let mut missing = len - parts[0].len();
        for block in self.packed.iter().rev() {
            if missing == 0 {
                break;
            }
            let mut raw = block.unpack();
            raw.drain(..raw.len().saturating_sub(missing));
            missing -= raw.len();
            parts.push(raw);
        }
        parts.reverse();
        parts.concat()
    }

    /// Bytes that bring an empty terminal to the current screen.
    pub(super) fn snapshot(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.len() + 64);
        self.modes_before.write_to(&mut out);
        let mut scanner = Replay::default();
        for block in &self.packed {
            scanner.feed(&block.unpack(), &mut out);
        }
        scanner.feed(&self.newest, &mut out);
        scanner.finish(&mut out);
        out
    }
}

/// Copies output for replay without what must happen only once: questions to
/// the terminal (the joining terminal would answer, and its answer would be
/// typed into Claude), clipboard writes, notifications and the bell.
#[derive(Default)]
struct Replay {
    scanner: Scanner,
    /// The raw bytes of a sequence whose kind is not known yet.
    raw: Vec<u8>,
}

impl Replay {
    fn feed(&mut self, bytes: &[u8], out: &mut Vec<u8>) {
        for run in bytes.chunk_by(|_, next| *next != ESC) {
            if self.scanner.at_ground() && run[0] != ESC {
                out.extend(run.iter().filter(|b| **b != BEL));
                continue;
            }
            // `run` starts or continues a sequence and may end with text.
            for (i, byte) in run.iter().enumerate() {
                self.raw.push(*byte);
                let mut keep = None;
                self.scanner.feed(&[*byte], |piece| {
                    keep = Some(match piece {
                        Piece::Csi(content) => !is_csi_query(content),
                        Piece::Osc(content) => !is_osc_once(content),
                        // Nothing a screen needs; some are questions.
                        Piece::Text => false,
                        Piece::Esc(b'Z') => false,
                        Piece::Esc(_) | Piece::Plain(_) => true,
                    });
                });
                if self.scanner.at_ground() {
                    if keep != Some(false) {
                        out.append(&mut self.raw);
                    }
                    self.raw.clear();
                    out.extend(run[i + 1..].iter().filter(|b| **b != BEL));
                    break;
                }
            }
        }
    }

    /// The output may stop inside a sequence that live output will finish.
    fn finish(mut self, out: &mut Vec<u8>) {
        out.append(&mut self.raw);
    }
}

fn is_csi_query(content: &[u8]) -> bool {
    matches!(
        content,
        [.., b'c' | b'n' | b't'] | [b'?', .., b'u' | b'S'] | [b'>', .., b'q'] | [.., b'$', b'p']
    )
}

fn is_osc_once(content: &[u8]) -> bool {
    let kind = content.split(|b| *b == b';').next().unwrap_or_default();
    content.ends_with(b"?") || matches!(kind, b"52" | b"9" | b"99" | b"777")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot_of(bytes: &[u8]) -> Vec<u8> {
        let mut s = Scrollback::new(SCROLLBACK_BYTES);
        s.push(bytes);
        s.snapshot()
    }

    #[test]
    fn plain_output_and_colours_are_replayed_unchanged() {
        let text = "\x1b[1;31mđỏ\x1b[0m\r\n\x1b(B\x1b[2K\x1b]0;✳ title\x07ok".as_bytes();
        assert_eq!(snapshot_of(text), text);
    }

    #[test]
    fn questions_bells_and_clipboard_writes_are_not_replayed() {
        let noisy = b"a\x1b[c\x1b[>0q\x1b[6n\x1b[?u\x1b]11;?\x1b\\\x1b]52;c;aGk=\x07\x1bP+q544e\x1b\\\x07b\x1b[?2026$pc";
        assert_eq!(snapshot_of(noisy), b"abc");
    }

    #[test]
    fn an_unfinished_sequence_is_kept_for_live_output_to_finish() {
        assert_eq!(snapshot_of(b"a\x1b[3"), b"a\x1b[3");
    }

    #[test]
    fn long_output_is_cut_at_a_line_and_keeps_the_modes() {
        let mut s = Scrollback::new(1000);
        s.push(b"\x1b[?2004h\x1b[?25l\x1b[?2026h");
        for i in 0..500 {
            s.push(format!("\x1b[32mline {i}\x1b[0m\r\n").as_bytes());
        }
        let got = String::from_utf8(s.snapshot()).unwrap();
        let rest = got.strip_prefix("\x1b[?25l\x1b[?2004h").expect(&got);
        assert!(rest.starts_with("\x1b[32mline "), "{rest:?}");
        assert!(rest.ends_with("line 499\x1b[0m\r\n"));
        assert!(got.len() < 1200);
    }

    #[test]
    fn a_reset_forgets_earlier_modes() {
        let mut s = Scrollback::new(100);
        s.push(b"\x1b[?2004h\x1bc");
        s.push(&b"0123456789\n".repeat(40));
        assert!(!s.snapshot().contains(&ESC));
    }

    /// A screen that is drawn over and over, every time a little different.
    fn drawn(rounds: std::ops::Range<usize>) -> Vec<u8> {
        let row = |n: usize| {
            format!(
                "\x1b[{};1H\x1b[38;5;{}m● line {n} đã xong\x1b[0m\r\n",
                n % 40,
                n % 7
            )
        };
        rounds.map(row).collect::<String>().into_bytes()
    }

    #[test]
    fn packed_output_is_the_same_output() {
        let mut all = Vec::new();
        let mut kept = Scrollback::new(SCROLLBACK_BYTES);
        for round in 0..200 {
            let bytes = drawn(round * 100..round * 100 + 80);
            all.extend_from_slice(&bytes);
            kept.push(&bytes);
            if round % 7 == 0 {
                kept.pack();
            }
        }
        assert!(all.len() > 9 * BLOCK && all.len() < SCROLLBACK_BYTES);
        assert_eq!(kept.len(), all.len());
        assert!(kept.snapshot() == all);
        for len in [0, 1, 100, BLOCK, 3 * BLOCK + 5, all.len(), all.len() + 9] {
            let expected = &all[all.len().saturating_sub(len)..];
            assert!(kept.tail(len) == expected, "{len}");
        }
    }

    /// 1,000 silent sessions are held at once.
    #[test]
    fn a_silent_session_needs_little_memory() {
        let mut kept = Scrollback::new(SCROLLBACK_BYTES);
        for round in 0..400 {
            kept.push(&drawn(round * 100..round * 100 + 100));
        }
        assert!(kept.len() >= SCROLLBACK_BYTES);
        kept.pack();
        let held: usize = kept.packed.iter().map(|block| block.bytes.len()).sum();
        assert!(held < SCROLLBACK_BYTES / 8, "{held}");
        assert_eq!(kept.newest.capacity(), 0);
    }

    #[test]
    fn packed_output_is_cut_at_a_line_too() {
        let mut kept = Scrollback::new(3 * BLOCK);
        let mut all = b"\x1b[?2004h".to_vec();
        kept.push(&all);
        for round in 0..200 {
            let bytes = drawn(round * 100..round * 100 + 90);
            all.extend_from_slice(&bytes);
            kept.push(&bytes);
            assert!(kept.len() <= 3 * BLOCK + 3 * BLOCK / 8);
        }
        let got = kept.snapshot();
        let rest = got.strip_prefix(b"\x1b[?2004h").unwrap();
        assert!(all.ends_with(rest) && rest.starts_with(b"\x1b["));
        assert!(all[..all.len() - rest.len()].ends_with(b"\n"));
        assert!(rest.len() > 2 * BLOCK);
    }
}
