//! The lines that `load` reads.

use crate::store::{check_write, Change, Error, Write, MAX_KEY, MAX_VALUE};
use std::io::{ErrorKind, Read, Result};

/// The longest line that can be right, but for the digits of its SECONDS: `put `, a key, a space, a value and ` ttl `.
const LONGEST: usize = 4 + MAX_KEY + 1 + MAX_VALUE + TTL.len();
const TTL: &[u8] = b" ttl ";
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
        let space = rest.iter().position(|b| *b == b' ').ok_or("there is no space behind the key")?;
        let (key, text) = (rest[..space].to_vec(), &rest[space + 1..]);
        match split_time(text) {
            Some((value, digits)) => Write::PutFor(key, value.to_vec(), seconds(digits)),
            None => Write::Plain(Change::Put(key, text.to_vec())),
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

/// The value and the digits of the SECONDS, if the text ends with ` ttl ` and digits.
// rule: S5 v2
fn split_time(text: &[u8]) -> Option<(&[u8], &[u8])> {
    let digits = text.iter().rev().take_while(|b| b.is_ascii_digit()).count();
    let (before, digits) = text.split_at(text.len() - digits);
    before.strip_suffix(TTL).filter(|_| !digits.is_empty()).map(|value| (value, digits))
}

/// The number that these digits make, or one that is not allowed if they make none or a very large one.
// rule: S7 v2
pub(crate) fn seconds(digits: &[u8]) -> u64 {
    let digit = |b: &u8| b.is_ascii_digit().then(|| u64::from(b - b'0'));
    digits.iter().try_fold(0u64, |all, b| all.checked_mul(10)?.checked_add(digit(b)?)).unwrap_or(0)
}

/// Whether nothing that follows can make this line right. Any number of zeros may stand in front of the SECONDS.
// rule: S7 v2
fn is_too_long(line: &[u8]) -> bool {
    let right = |(before, digits): (&[u8], &[u8])| before.len() + TTL.len() <= LONGEST && digits.iter().skip_while(|b| **b == b'0').count() <= 10;
    line.len() > LONGEST && !split_time(line).is_some_and(right)
}

/// Hands out the lines that are there, and waits only if there is none.
pub(crate) struct Lines<R> {
    input: R,
    /// What was read and not handed out yet. No line in it is whole.
    rest: Vec<u8>,
    ended: bool,
    bytes: usize,
}

impl<R: Read> Lines<R> {
    pub(crate) fn new(input: R) -> Self {
        Lines { input, rest: vec![], ended: false, bytes: 0 }
    }

    /// How many bytes were read so far, line breaks and all.
    pub(crate) fn bytes(&self) -> usize {
        self.bytes
    }

    /// All whole lines that came with the next piece of input, at least one. Nothing at the end.
    /// A line that is too long to be right, also with a time, is handed out before its end has come.
    // rule: S5 v2
    pub(crate) fn next(&mut self) -> Result<Option<Vec<Vec<u8>>>> {
        while !self.ended && !is_too_long(&self.rest) {
            let before = self.rest.len();
            self.read_piece()?;
            if let Some(last) = self.rest[before..].iter().rposition(|b| *b == b'\n') {
                let rest = self.rest.split_off(before + last + 1);
                let whole = std::mem::replace(&mut self.rest, rest);
                let lines = whole[..whole.len() - 1].split(|b| *b == b'\n');
                return Ok(Some(lines.map(<[u8]>::to_vec).collect()));
            }
        }
        // The last line counts also without a line feed.
        let last = std::mem::take(&mut self.rest);
        Ok((!last.is_empty()).then(|| vec![last]))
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
    use super::{Lines, LONGEST};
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
        let mut lines = Lines::new(Pieces(vec![b"a\nb\nc", b"d", b"\n", b"\n\ne"]));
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
        let mut lines = Lines::new(std::io::repeat(b'x'));
        assert!(lines.next().unwrap().unwrap()[0].len() > LONGEST);
        let ones = b"put a 1 ttl ".chain(std::io::repeat(b'1'));
        assert!(Lines::new(ones).next().unwrap().unwrap()[0].len() > LONGEST);
    }
}
