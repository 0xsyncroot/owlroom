//! A large message goes in parts, so that others get their turn in between.
//!
//! Each part is a binary message: the number of the whole one (8 bytes),
//! whether it is the last part (1 byte), and its share of the text. Both ends
//! say in `authenticate` that they put parts together ([`KEY`]). An end that
//! doesn't say so gets every message whole, as a text message.

use std::collections::HashMap;

use tokio_tungstenite::tungstenite::Utf8Bytes;

use super::MAX_REQUEST_BYTES;

/// In the params of `authenticate`, and in its result.
pub const KEY: &str = "parts";

/// The text in one part. A message waits for at least one of them, so it is
/// little for a slow link: a quarter of a second at 1 Mbit/s.
pub(super) const PART: usize = 32 << 10;
/// What is not longer goes whole.
pub(super) const WHOLE: usize = 2 * PART;

const HEAD: usize = 9;
/// Messages of which some parts are here.
const MAX_OPEN: usize = MAX_REQUEST_BYTES / WHOLE;

pub(super) fn part(number: u64, is_last: bool, text: &[u8]) -> Vec<u8> {
    let mut part = Vec::with_capacity(HEAD + text.len());
    part.extend(number.to_be_bytes());
    part.push(is_last.into());
    part.extend(text);
    part
}

/// Puts the messages of the other end together.
#[derive(Default)]
pub struct Parts {
    open: HashMap<u64, Vec<u8>>,
    bytes: usize,
}

impl Parts {
    /// Returns the message that `part` completes. After an error nothing that
    /// follows can be relied on, so the connection has to end.
    pub fn add(&mut self, part: &[u8]) -> Result<Option<Utf8Bytes>, &'static str> {
        let (number, rest) = part.split_first_chunk().ok_or("a part without a head")?;
        let (is_last, text) = rest.split_first().ok_or("a part without a head")?;
        let number = u64::from_be_bytes(*number);
        self.bytes += text.len();
        if self.bytes > MAX_REQUEST_BYTES {
            return Err("too much in parts");
        }
        let whole = self.open.entry(number).or_default();
        whole.extend(text);
        if *is_last == 0 {
            let is_too_many = self.open.len() > MAX_OPEN;
            return if is_too_many {
                Err("too many parts")
            } else {
                Ok(None)
            };
        }
        let whole = self.open.remove(&number).unwrap_or_default();
        self.bytes -= whole.len();
        let whole = String::from_utf8(whole).map_err(|_| "parts that are no text")?;
        Ok(Some(whole.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_the_same_wherever_it_was_cut() {
        let text = "aẞé😀";
        for cut in 0..=text.len() {
            let mut parts = Parts::default();
            let (one, two) = text.as_bytes().split_at(cut);
            assert_eq!(parts.add(&part(7, false, one)), Ok(None));
            // Another one in between.
            assert_eq!(parts.add(&part(8, true, b"b")), Ok(Some("b".into())));
            assert_eq!(parts.add(&part(7, true, two)), Ok(Some(text.into())));
            assert_eq!((parts.open.len(), parts.bytes), (0, 0));
        }
    }

    #[test]
    fn nobody_fills_the_memory() {
        let mut parts = Parts::default();
        let half = vec![b'a'; MAX_REQUEST_BYTES / 2];
        assert_eq!(parts.add(&part(1, false, &half)), Ok(None));
        assert_eq!(parts.add(&part(2, false, &half)), Ok(None));
        assert!(parts.add(&part(3, false, b"a")).is_err());

        let mut parts = Parts::default();
        for number in 0..MAX_OPEN as u64 {
            assert_eq!(parts.add(&part(number, false, b"")), Ok(None));
        }
        assert!(parts.add(&part(u64::MAX, false, b"")).is_err());
    }

    #[test]
    fn what_is_no_part_is_an_error() {
        for wrong in [&b""[..], b"12345678", &part(1, true, b"\xff")] {
            assert!(Parts::default().add(wrong).is_err());
        }
    }
}
