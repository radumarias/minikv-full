//! The lines that `load` reads.

use crate::store::{check_write, Change, Error, Write, MAX_KEY, MAX_VALUE};
use std::io::{ErrorKind, Read, Result};

/// The longest line that can be right, but for the digits of its SECONDS: `put `, a key, a space, a value and ` ttl `.
pub(crate) const LONGEST: usize = 4 + MAX_KEY + 1 + MAX_VALUE + TTL.len();
const TTL: &[u8] = b" ttl ";
/// The same for a line that begins with `swap `, which only nodes know. It has two values.
pub(crate) const LONGEST_SWAP: usize = 5 + MAX_KEY + 1 + MAX_VALUE + 1 + MAX_VALUE;
/// As much is read at once.
const PIECE: usize = 1 << 20;

#[derive(Debug, PartialEq)]
pub(crate) enum Line {
    Write(Write),
    Compact,
}

/// What a line says, or why it is wrong.
// rule: S5 v2
pub(crate) fn parse(line: &[u8]) -> std::result::Result<Line, &'static str> {
    if line == b"compact" {
        return Ok(Line::Compact);
    }
    let write = if let Some(rest) = line.strip_prefix(b"put ") {
        let (key, text) = split_key(rest).ok_or("there is no space behind the key")?;
        match split_time(text) {
            Some((value, digits)) => Write::PutFor(key.to_vec(), value.to_vec(), seconds(digits)),
            None => Write::Plain(Change::Put(key.to_vec(), text.to_vec())),
        }
    } else if let Some(key) = line.strip_prefix(b"del ") {
        if key.contains(&b' ') {
            return Err("there is a space in the key or behind it");
        }
        Write::Plain(Change::Del(key.to_vec()))
    } else {
        return Err("it isn't `put K V`, `put K V ttl SECONDS`, `del K` or `compact`");
    };
    match check_write(&write) {
        Err(Error::Limit(what)) => Err(what),
        _ => Ok(Line::Write(write)),
    }
}

/// The key, and the text behind it and its space.
// rule: S5 v2
fn split_key(rest: &[u8]) -> Option<(&[u8], &[u8])> {
    let space = rest.iter().position(|b| *b == b' ')?;
    Some((&rest[..space], &rest[space + 1..]))
}

/// The value and the digits of the SECONDS, if the text ends with ` ttl ` and digits.
// rule: S5 v2
fn split_time(text: &[u8]) -> Option<(&[u8], &[u8])> {
    let digits = text.iter().rev().take_while(|b| b.is_ascii_digit()).count();
    let (before, digits) = text.split_at(text.len() - digits);
    before.strip_suffix(TTL).filter(|_| !digits.is_empty()).map(|value| (value, digits))
}

/// Where the SECONDS begin in a line that is longer than LONGEST, if it can be right because of them.
// rule: S5 v2, S7 v2, N4 v3
pub(crate) fn begin_of_seconds(line: &[u8]) -> Option<usize> {
    let (_, text) = split_key(line.strip_prefix(b"put ")?)?;
    let (_, digits) = split_time(text)?;
    Some(line.len() - digits.len()).filter(|begin| *begin <= LONGEST)
}

/// The number that these digits make, or one that is not allowed if they make none or a very large one.
// rule: S7 v2
pub(crate) fn seconds(digits: &[u8]) -> u64 {
    let digit = |b: &u8| b.is_ascii_digit().then(|| u64::from(b - b'0'));
    digits.iter().try_fold(0u64, |all, b| all.checked_mul(10)?.checked_add(digit(b)?)).unwrap_or(0)
}

/// How many somebody wants at most, or nothing if these are no digits or make 0. A number that is too large for this computer
/// is more than there can be.
// rule: S27 v1
pub(crate) fn limit(digits: &[u8]) -> Option<usize> {
    let add = |all: usize, b: &u8| b.is_ascii_digit().then(|| all.saturating_mul(10).saturating_add(usize::from(b - b'0')));
    digits.iter().try_fold(0, add).filter(|all| *all > 0)
}

/// Hands out the lines that are there, and waits only if there is none.
pub(crate) struct Lines<R> {
    input: R,
    /// What was read and not handed out yet. No line in it is whole.
    rest: Vec<u8>,
    ended: bool,
    /// How many bytes were read so far, and how many may be read at most.
    bytes: usize,
    most: usize,
    /// If this isn't 0, `rest` is right up to here if only digits follow, and ends here with zeros in front of them.
    zeros: usize,
}

impl<R: Read> Lines<R> {
    /// Reads no further once there were more than `most` bytes, line breaks and all.
    pub(crate) fn new(input: R, most: usize) -> Self {
        Lines { input, rest: vec![], ended: false, bytes: 0, most, zeros: 0 }
    }

    /// Whether there were more bytes than allowed. Then the last line that was handed out may be cut off.
    // rule: S17 v1
    pub(crate) fn are_too_many(&self) -> bool {
        self.bytes > self.most
    }

    /// All whole lines that came with the next piece of input, at least one. Nothing at the end.
    /// A line that is too long to be right, also with a time, is handed out before its end has come.
    // rule: S5 v2, S17 v1
    pub(crate) fn next(&mut self) -> Result<Option<Vec<Vec<u8>>>> {
        while !self.ended && !self.are_too_many() && self.can_be_right() {
            let before = self.rest.len();
            self.read_piece()?;
            if let Some(last) = self.rest[before..].iter().rposition(|b| *b == b'\n') {
                let rest = self.rest.split_off(before + last + 1);
                let whole = std::mem::replace(&mut self.rest, rest);
                self.zeros = 0;
                let lines = whole[..whole.len() - 1].split(|b| *b == b'\n');
                return Ok(Some(lines.map(<[u8]>::to_vec).collect()));
            }
        }
        // The last line counts also without a line feed.
        let last = std::mem::take(&mut self.rest);
        Ok((!last.is_empty()).then(|| vec![last]))
    }

    /// Whether `rest` can be the beginning of a right line. Any number of zeros may stand in front of the SECONDS, and they
    /// are looked at only once, because there may be very many.
    // rule: S7 v2
    fn can_be_right(&mut self) -> bool {
        if self.rest.len() <= LONGEST {
            return true;
        }
        let digits = if self.zeros > 0 {
            &self.rest[self.zeros..]
        } else {
            let Some(begin) = begin_of_seconds(&self.rest) else { return false };
            &self.rest[begin..]
        };
        let zeros = digits.iter().take_while(|b| **b == b'0').count();
        let others = &digits[zeros..];
        if others.is_empty() {
            self.zeros = self.rest.len();
        }
        others.len() <= 10 && others.iter().all(u8::is_ascii_digit)
    }

    fn read_piece(&mut self) -> Result<()> {
        let before = self.rest.len();
        self.rest.resize(before + PIECE, 0);
        let read = loop {
            match self.input.read(&mut self.rest[before..]) {
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                other => break other,
            }
        };
        self.rest.truncate(before + *read.as_ref().unwrap_or(&0));
        let read = read?;
        self.bytes += read;
        self.ended = read == 0;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Lines, LONGEST, PIECE};
    use std::io::Read;

    /// Gives its pieces one by one.
    struct Pieces(Vec<&'static [u8]>);

    impl Read for Pieces {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            if self.0.is_empty() {
                return Ok(0);
            }
            let piece = self.0.remove(0);
            into[..piece.len()].copy_from_slice(piece);
            Ok(piece.len())
        }
    }

    // rule: S5 v2
    #[test]
    fn lines_come_as_soon_as_they_are_whole() {
        let mut lines = Lines::new(Pieces(vec![b"a\nb\nc", b"d", b"\n", b"\n\ne"]), 100);
        let mut next = || lines.next().unwrap().map(|l| l.iter().map(|l| String::from_utf8(l.clone()).unwrap()).collect::<Vec<_>>());
        assert_eq!(next().unwrap(), ["a", "b"]);
        assert_eq!(next().unwrap(), ["cd"]);
        assert_eq!(next().unwrap(), ["", ""]);
        assert_eq!(next().unwrap(), ["e"]);
        assert_eq!(next(), None);
    }

    // rule: S5 v2
    #[test]
    fn a_line_without_an_end_is_not_read_forever() {
        let mut lines = Lines::new(std::io::repeat(b'x'), usize::MAX);
        assert!(lines.next().unwrap().unwrap()[0].len() > LONGEST);
        let ones = b"put a 1 ttl ".chain(std::io::repeat(b'1'));
        assert!(Lines::new(ones, usize::MAX).next().unwrap().unwrap()[0].len() > LONGEST);
        let zeros = |end: &'static [u8]| b"put a 1 ttl ".chain(std::io::repeat(b'0').take(5_000_000)).chain(end).chain(std::io::repeat(b'0'));
        for end in [b"5".as_slice(), b"s", b" "] {
            assert!(Lines::new(zeros(end), usize::MAX).next().unwrap().unwrap()[0].len() > 5_000_000);
        }
        let mut limited = Lines::new(zeros(b""), 7_000_000);
        let read = limited.next().unwrap().unwrap()[0].len();
        assert!(limited.are_too_many() && read > 7_000_000 && read <= 7_000_000 + PIECE);
    }
}
