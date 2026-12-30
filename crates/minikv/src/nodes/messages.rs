//! What nodes say to each other, as bytes. Bytes that no node has written are no message.

use crate::checksum::checksum;

/// Where a log ends, or how far a node promised to hold everything: the term of the last write, and its place. The one
/// with the larger term is ahead, and with the same term the longer one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct End {
    pub term: u64,
    pub place: u64,
}

/// A place in the log, and the checksum of everything up to there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Mark {
    pub place: u64,
    pub sum: u64,
}

/// Everybody sends this to everybody now and then. It is the only message that is heard from a node that isn't known yet.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Alive {
    /// A number of its own for each start of a node.
    pub life: u64,
    /// The life of the receiver that this is for, or 0 if the sender hasn't heard of it yet.
    pub to_life: u64,
    /// The receiver has to say this number in every other message, so that nothing is heard from an earlier life.
    pub pass: u64,
    pub joined: bool,
    /// One bit for each node that somebody has seen as a part of the group.
    pub met: u64,
    /// The sender was part of a group that worked, since it started.
    pub worked: bool,
    pub term: u64,
    pub promised: End,
    /// What the sender knows to be decided.
    pub decided: Mark,
    /// The sender's sum at the place up to which the receiver knows everything to be decided, if the sender's log is so long.
    pub yours: Mark,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Message {
    Alive(Alive),
    /// Asks for a vote in this term, or on `trial` only whether there would be one.
    Ask { trial: bool, term: u64, end: End },
    /// The answer: `asked` is the term of the question, and `term` the one of the node that answers.
    Voice { trial: bool, asked: u64, term: u64, yes: bool },
    /// The writes behind `before`, and how much of the log is decided.
    Log { term: u64, before: Mark, decided: u64, round: u64, writes: Vec<Vec<u8>> },
    /// The answer: the node has the log up to `place`, or has another one and needs what is behind `place`. Its disk knows everything
    /// up to `noted` to be decided.
    Have { term: u64, yes: bool, place: u64, noted: u64, round: u64 },
}

/// How many numbers each kind of message has.
const NUMBERS: [usize; 5] = [13, 4, 4, 5, 5];

impl Message {
    /// Whether somebody says this who leads or wants to.
    pub(crate) fn is_of_leader(&self) -> bool {
        matches!(self, Message::Ask { .. } | Message::Log { .. })
    }

    /// The bytes: a checksum of all that follows (8), from whom (1), to whom (1), the pass (8), which message (1), its numbers (8 each,
    /// little endian), and the writes, each with its length (4) in front.
    pub(crate) fn to_bytes(&self, from: usize, to: usize, pass: u64) -> Vec<u8> {
        let mut bytes = vec![0; 8];
        bytes.extend([from as u8, to as u8]);
        bytes.extend(pass.to_le_bytes());
        let (kind, numbers, writes): (u8, Vec<u64>, &[Vec<u8>]) = match self {
            Message::Alive(a) => (0, a.numbers(), &[]),
            Message::Ask { trial, term, end } => (1, vec![u64::from(*trial), *term, end.term, end.place], &[]),
            Message::Voice { trial, asked, term, yes } => (2, vec![u64::from(*trial), *asked, *term, u64::from(*yes)], &[]),
            Message::Log { term, before, decided, round, writes } => (3, vec![*term, before.place, before.sum, *decided, *round], writes),
            Message::Have { term, yes, place, noted, round } => (4, vec![*term, u64::from(*yes), *place, *noted, *round], &[]),
        };
        bytes.push(kind);
        numbers.iter().for_each(|n| bytes.extend(n.to_le_bytes()));
        for write in writes {
            bytes.extend((write.len() as u32).to_le_bytes());
            bytes.extend(write);
        }
        let sum = checksum(0, &bytes[8..]);
        bytes[..8].copy_from_slice(&sum.to_le_bytes());
        bytes
    }

    /// The pass and the message, or nothing if it isn't one from this node to that one.
    // rule: N8 v1
    pub(crate) fn from_bytes(bytes: &[u8], from: usize, to: usize) -> Option<(u64, Message)> {
        let (sum, rest) = bytes.split_first_chunk::<8>()?;
        if checksum(0, rest) != u64::from_le_bytes(*sum) {
            return None;
        }
        let (head, mut rest) = rest.split_first_chunk::<11>()?;
        let [says_from, says_to, .., kind] = *head;
        if (usize::from(says_from), usize::from(says_to)) != (from, to) {
            return None;
        }
        let pass = numbers(&mut &head[2..], 1)?[0];
        let numbers = numbers(&mut rest, *NUMBERS.get(usize::from(kind))?)?;
        Some((pass, Message::from_numbers(kind, &numbers, writes(rest)?)?))
    }

    fn from_numbers(kind: u8, numbers: &[u64], writes: Vec<Vec<u8>>) -> Option<Message> {
        Some(match (kind, numbers) {
            (0, numbers) => Message::Alive(Alive::from_numbers(numbers)?),
            (1, &[trial, term, last, place]) => Message::Ask { trial: trial == 1, term, end: End { term: last, place } },
            (2, &[trial, asked, term, yes]) => Message::Voice { trial: trial == 1, asked, term, yes: yes == 1 },
            (3, &[term, place, sum, decided, round]) => Message::Log { term, before: Mark { place, sum }, decided, round, writes },
            (4, &[term, yes, place, noted, round]) => Message::Have { term, yes: yes == 1, place, noted, round },
            _ => return None,
        })
    }
}

impl Alive {
    fn numbers(&self) -> Vec<u64> {
        let Alive { life, to_life, pass, joined, met, worked, term, promised, decided, yours } = self;
        vec![
            *life, *to_life, *pass, u64::from(*joined), *met, u64::from(*worked), *term, promised.term, promised.place,
            decided.place, decided.sum, yours.place, yours.sum,
        ]
    }

    fn from_numbers(numbers: &[u64]) -> Option<Alive> {
        let &[life, to_life, pass, joined, met, worked, term, last, promised, decided, sum, yours, your_sum] = numbers else { return None };
        Some(Alive {
            life,
            to_life,
            pass,
            joined: joined == 1,
            met,
            worked: worked == 1,
            term,
            promised: End { term: last, place: promised },
            decided: Mark { place: decided, sum },
            yours: Mark { place: yours, sum: your_sum },
        })
    }
}

/// So many numbers, little endian. What is behind them stays in `rest`.
pub(crate) fn numbers(rest: &mut &[u8], count: usize) -> Option<Vec<u64>> {
    let (numbers, behind) = rest.split_at_checked(8 * count)?;
    *rest = behind;
    Some(numbers.as_chunks::<8>().0.iter().map(|n| u64::from_le_bytes(*n)).collect())
}

fn writes(mut rest: &[u8]) -> Option<Vec<Vec<u8>>> {
    let mut all = vec![];
    while !rest.is_empty() {
        let (len, behind) = rest.split_first_chunk::<4>()?;
        let (write, behind) = behind.split_at_checked(u32::from_le_bytes(*len) as usize)?;
        all.push(write.to_vec());
        rest = behind;
    }
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    // rule: N8 v1
    #[test]
    fn messages_come_back_as_they_were() {
        let mark = Mark { place: 3, sum: u64::MAX };
        let end = End { term: 4, place: 9 };
        let alive = Alive { life: 1, to_life: 2, pass: 3, joined: true, met: 5, worked: true, term: 6, promised: end, decided: mark, yours: mark };
        let all = [
            Message::Alive(alive),
            Message::Ask { trial: true, term: 7, end },
            Message::Voice { trial: false, asked: 7, term: 8, yes: true },
            Message::Log { term: 1, before: mark, decided: 2, round: 6, writes: vec![vec![], vec![1, 2, 3]] },
            Message::Have { term: 1, yes: false, place: 2, noted: 1, round: 3 },
        ];
        for message in all {
            let bytes = message.to_bytes(1, 2, 77);
            assert_eq!(Message::from_bytes(&bytes, 1, 2), Some((77, message)));
            assert_eq!(Message::from_bytes(&bytes, 2, 1), None);
            for len in 0..bytes.len() {
                assert_eq!(Message::from_bytes(&bytes[..len], 1, 2), None);
                let mut other = bytes.clone();
                other[len] ^= 1;
                assert_eq!(Message::from_bytes(&other, 1, 2), None);
            }
        }
    }
}
