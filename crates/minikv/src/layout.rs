//! How `minikv.data` looks, byte by byte. All numbers are little endian.
//!
//! * Two pages of 4096 bytes. Each: the mark of this version (8 bytes), the number of the last write (8), where the
//!   data ends (8), the checksum of all records up to there (8), which of the two pages it is (1), zeros, and in the
//!   last 8 bytes the checksum of the page.
//! * Then the records. The first one is no write but a `Mark`: it says what number the store had with the records up to some byte.
//!   It looks like the del of a key that nobody has. Files of the versions before S21 don't have it. Each record: its checksum (8), which goes on from the one of the record before, 1 for a put, 2 for
//!   a del or 3 for a put that ends by itself, and 128 more for the last record of those that were written together or 64
//!   more for one that counts only together with the next one, because both are from one batch (1),
//!   the length of the key (2), the length of the value (4), only with a 3 the moment of the end in milliseconds since
//!   1970 (8), the key, the value. The first version doesn't know the 3, those before S16 don't know the 64, and they call such a file damaged.

use crate::checksum::checksum;
use crate::store::{MAX_KEY, MAX_VALUE};

pub(crate) const PAGE: usize = 4096;
/// Where the records begin.
pub(crate) const START: u64 = 2 * PAGE as u64;
/// The first bytes of every record. The key comes after them, or the moment of the end if there is one.
pub(crate) const HEAD: usize = 15;
const MARK: &[u8; 8] = b"minikv 1";
const PUT: u8 = 1;
const DEL: u8 = 2;
const PUT_UNTIL: u8 = 3;
const LAST: u8 = 128;
const TIED: u8 = 64;

/// How a record belongs to the next one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Next {
    /// Nothing more was written together with it.
    None,
    /// More was written together with it, and it counts also without that.
    Loose,
    /// It is from a batch and counts only if the next one does.
    Tied,
}

fn number(bytes: &[u8]) -> u64 {
    bytes.iter().rev().fold(0, |all, byte| all << 8 | u64::from(*byte))
}

/// What one of the two pages says: up to where the records count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Page {
    pub number: u64,
    pub end: u64,
    /// The checksum of all records up to `end`.
    pub sum: u64,
}

impl Page {
    pub(crate) const EMPTY: Page = Page { number: 0, end: START, sum: 0 };

    pub(crate) fn to_bytes(self, which: usize) -> Vec<u8> {
        let mut bytes = [&MARK[..], &self.number.to_le_bytes(), &self.end.to_le_bytes(), &self.sum.to_le_bytes(), &[which as u8]].concat();
        bytes.resize(PAGE - 8, 0);
        bytes.extend(checksum(0, &bytes).to_le_bytes());
        bytes
    }

    /// Nothing if a single byte isn't as it was written.
    // rule: S11 v2
    pub(crate) fn from_bytes(bytes: &[u8], which: usize) -> Option<Page> {
        let page = Page { number: number(&bytes[8..16]), end: number(&bytes[16..24]), sum: number(&bytes[24..32]) };
        (page.to_bytes(which) == bytes).then_some(page)
    }
}

/// Where a record stands, and what it takes to check it again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    pub at: u64,
    pub len: usize,
    /// The checksum of everything before it.
    pub before: u64,
    /// When the value ends by itself. Nothing if it stays.
    pub end: Option<u64>,
}

/// What a record says.
#[derive(Clone, Copy)]
pub(crate) struct Entry<'a> {
    pub key: &'a [u8],
    /// Nothing for a del.
    pub value: Option<&'a [u8]>,
    pub end: Option<u64>,
}

impl Entry<'_> {
    /// The bytes of its record.
    pub(crate) fn len(&self) -> u64 {
        let end = if self.end.is_some() { 8 } else { 0 };
        (HEAD + end + self.key.len() + self.value.map_or(0, <[u8]>::len)) as u64
    }
}

/// The first record of a file says up to where the records stand that were there when the file was made, and what number the
/// store had then. So each record behind them is known to be one write more, whatever else is damaged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Mark {
    pub number: u64,
    pub end: u64,
}

const MARK_KEY: &[u8; 12] = b"minikv base ";
/// The bytes of its record.
pub(crate) const MARK_LEN: usize = HEAD + MARK_KEY.len() + 16;

impl Mark {
    /// The key that would be deleted.
    pub(crate) fn key(self) -> Vec<u8> {
        [&MARK_KEY[..], &self.number.to_le_bytes(), &self.end.to_le_bytes()].concat()
    }

    /// The bytes of the record at the beginning of a file, and its checksum.
    pub(crate) fn to_record(self) -> (Vec<u8>, u64) {
        let mut bytes = vec![];
        let sum = add_record(&mut bytes, 0, Entry { key: &self.key(), value: None, end: None }, Next::Loose);
        (bytes, sum)
    }

    /// Nothing if a single byte isn't as it was written.
    pub(crate) fn from_record(bytes: &[u8]) -> Option<Mark> {
        let (number_at, end_at) = (MARK_LEN - 16, MARK_LEN - 8);
        let mark = Mark { number: number(bytes.get(number_at..end_at)?), end: number(bytes.get(end_at..MARK_LEN)?) };
        (mark.to_record().0 == bytes).then_some(mark)
    }
}

/// The first bytes of a record.
#[derive(Clone, Copy)]
pub(crate) struct Head {
    sum: u64,
    kind: u8,
    next: Next,
    key: usize,
    value: usize,
}

impl Head {
    /// Nothing if no record can begin like this.
    pub(crate) fn from_bytes(bytes: &[u8]) -> Option<Head> {
        let next = match bytes[8] & (LAST | TIED) {
            0 => Next::Loose,
            LAST => Next::None,
            TIED => Next::Tied,
            _ => return None,
        };
        let head = Head {
            sum: number(&bytes[..8]),
            kind: bytes[8] & !(LAST | TIED),
            next,
            key: number(&bytes[9..11]) as usize,
            value: number(&bytes[11..15]) as usize,
        };
        let fits = (1..=MAX_KEY).contains(&head.key) && head.value <= MAX_VALUE;
        (fits && (matches!(head.kind, PUT | PUT_UNTIL) || head.kind == DEL && head.value == 0)).then_some(head)
    }

    /// The bytes of the whole record.
    pub(crate) fn len(self) -> usize {
        self.key_at() + self.key + self.value
    }

    fn key_at(self) -> usize {
        if self.kind == PUT_UNTIL { HEAD + 8 } else { HEAD }
    }

    pub(crate) fn is_put(self) -> bool {
        self.kind != DEL
    }

    pub(crate) fn next(self) -> Next {
        self.next
    }

    /// Whether these are the bytes of the record as they were written, right after what `before` covers.
    // rule: S11 v2
    pub(crate) fn fits(self, before: u64, record: &[u8]) -> bool {
        checksum(before, &record[8..]) == self.sum
    }

    pub(crate) fn sum(self) -> u64 {
        self.sum
    }

    pub(crate) fn key(self, record: &[u8]) -> &[u8] {
        &record[self.key_at()..][..self.key]
    }

    pub(crate) fn value(self, record: &[u8]) -> &[u8] {
        &record[self.key_at() + self.key..]
    }

    // rule: S14 v1
    pub(crate) fn end(self, record: &[u8]) -> Option<u64> {
        (self.kind == PUT_UNTIL).then(|| number(&record[HEAD..HEAD + 8]))
    }
}

/// Adds a record to `bytes`. Returns its checksum.
/// Without an end the bytes are the ones that the version before S14 writes.
// rule: S14 v1, S15 v4, S16 v1
pub(crate) fn add_record(bytes: &mut Vec<u8>, before: u64, entry: Entry, next: Next) -> u64 {
    let kind = match entry {
        Entry { value: None, .. } => DEL,
        Entry { end: None, .. } => PUT,
        _ => PUT_UNTIL,
    };
    let value = entry.value.unwrap_or_default();
    let from = bytes.len();
    bytes.extend([0; 8]);
    bytes.push(match next {
        Next::None => kind | LAST,
        Next::Loose => kind,
        Next::Tied => kind | TIED,
    });
    bytes.extend((entry.key.len() as u16).to_le_bytes());
    bytes.extend((value.len() as u32).to_le_bytes());
    if let Some(end) = entry.end {
        bytes.extend(end.to_le_bytes());
    }
    bytes.extend(entry.key);
    bytes.extend(value);
    let sum = checksum(before, &bytes[from + 8..]);
    bytes[from..from + 8].copy_from_slice(&sum.to_le_bytes());
    sum
}
