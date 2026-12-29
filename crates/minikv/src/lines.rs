//! The lines that `load` reads.

use crate::store::{check, Change, Error, MAX_KEY, MAX_VALUE};
use std::io::{ErrorKind, Read, Result};

/// The longest line that can be right: `put `, a key, a space and a value.
const LONGEST: usize = 4 + MAX_KEY + 1 + MAX_VALUE;
/// As much is read at once.
const PIECE: usize = 1 << 20;

#[derive(Debug, PartialEq)]
pub(crate) enum Line {
    Write(Change),
    Compact,
}

/// What a line says, or why it is wrong.
// rule: S5 v1
pub(crate) fn parse(line: &[u8]) -> std::result::Result<Line, &'static str> {
    if line == b"compact" {
        return Ok(Line::Compact);
    }
    let change = if let Some(rest) = line.strip_prefix(b"put ") {
        let space = rest.iter().position(|b| *b == b' ').ok_or("there is no space behind the key")?;
        Change::Put(rest[..space].to_vec(), rest[space + 1..].to_vec())
    } else if let Some(key) = line.strip_prefix(b"del ") {
        if key.contains(&b' ') {
            return Err("there is a space in the key or behind it");
        }
        Change::Del(key.to_vec())
    } else {
        return Err("it isn't `put K V`, `del K` or `compact`");
    };
    match check(&change) {
        Err(Error::Limit(what)) => Err(what),
        _ => Ok(Line::Write(change)),
    }
}

/// Hands out the lines that are there, and waits only if there is none.
pub(crate) struct Lines<R> {
    input: R,
    /// What was read and not handed out yet. No line in it is whole.
    rest: Vec<u8>,
    ended: bool,
}

impl<R: Read> Lines<R> {
    pub(crate) fn new(input: R) -> Self {
        Lines { input, rest: vec![], ended: false }
    }

    /// All whole lines that came with the next piece of input, at least one. Nothing at the end.
    /// A line that is too long to be right is handed out before its end has come.
    // rule: S5 v1
    pub(crate) fn next(&mut self) -> Result<Option<Vec<Vec<u8>>>> {
        while !self.ended && self.rest.len() <= LONGEST {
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
        self.ended = read? == 0;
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

    // rule: S5 v1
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

    // rule: S5 v1
    #[test]
    fn a_line_without_an_end_is_not_read_forever() {
        let mut lines = Lines::new(std::io::repeat(b'x'));
        assert!(lines.next().unwrap().unwrap()[0].len() > LONGEST);
    }
}
