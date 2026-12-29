//! How `minikv.data` looks, byte by byte. All numbers are little endian.
//!
//! * Two pages of 4096 bytes. Each: the mark of this version (8 bytes), the number of the last write (8), where the
//!   data ends (8), the checksum of all records up to there (8), which of the two pages it is (1), zeros, and in the
//!   last 8 bytes the checksum of the page.
//! * Then the records. Each: its checksum (8), which goes on from the one of the record before, 1 for a put or 2 for
//!   a del, and 128 more for the last record of those that were written together (1), the length of the key (2), the length of the value (4), the key, the value.

use crate::checksum::checksum;
use crate::store::{Change, MAX_KEY, MAX_VALUE};

pub(crate) const PAGE: usize = 4096;
/// Where the records begin.
pub(crate) const START: u64 = 2 * PAGE as u64;
/// The bytes of a record before its key.
pub(crate) const HEAD: usize = 15;
const MARK: &[u8; 8] = b"minikv 1";
const PUT: u8 = 1;
const DEL: u8 = 2;
const LAST: u8 = 128;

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
    // rule: S11 v1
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
}

/// The first bytes of a record.
#[derive(Clone, Copy)]
pub(crate) struct Head {
    sum: u64,
    kind: u8,
    last: bool,
    key: usize,
    value: usize,
}

impl Head {
    /// Nothing if no record can begin like this.
    pub(crate) fn from_bytes(bytes: &[u8]) -> Option<Head> {
        let head = Head {
            sum: number(&bytes[..8]),
            kind: bytes[8] & !LAST,
            last: bytes[8] & LAST != 0,
            key: number(&bytes[9..11]) as usize,
            value: number(&bytes[11..15]) as usize,
        };
        let fits = (1..=MAX_KEY).contains(&head.key) && head.value <= MAX_VALUE;
        (fits && (head.kind == PUT || head.kind == DEL && head.value == 0)).then_some(head)
    }

    /// The bytes of the whole record.
    pub(crate) fn len(self) -> usize {
        HEAD + self.key + self.value
    }

    pub(crate) fn is_put(self) -> bool {
        self.kind == PUT
    }

    /// Whether all records that were written together with it are there.
    pub(crate) fn is_last(self) -> bool {
        self.last
    }

    /// Whether these are the bytes of the record as they were written, right after what `before` covers.
    // rule: S11 v1
    pub(crate) fn fits(self, before: u64, record: &[u8]) -> bool {
        checksum(before, &record[8..]) == self.sum
    }

    pub(crate) fn sum(self) -> u64 {
        self.sum
    }

    pub(crate) fn key(self, record: &[u8]) -> &[u8] {
        &record[HEAD..HEAD + self.key]
    }

    pub(crate) fn value(self, record: &[u8]) -> &[u8] {
        &record[HEAD + self.key..]
    }
}

/// Adds the record of a change to `bytes`. Returns its checksum. `last` says that nothing more is written together with it.
pub(crate) fn add_record(bytes: &mut Vec<u8>, before: u64, change: &Change, last: bool) -> u64 {
    let (kind, key, value) = match change {
        Change::Put(key, value) => (PUT, key, &value[..]),
        Change::Del(key) => (DEL, key, &[][..]),
    };
    let from = bytes.len();
    bytes.extend([0; 8]);
    bytes.push(if last { kind | LAST } else { kind });
    bytes.extend((key.len() as u16).to_le_bytes());
    bytes.extend((value.len() as u32).to_le_bytes());
    bytes.extend(key);
    bytes.extend(value);
    let sum = checksum(before, &bytes[from + 8..]);
    bytes[from..from + 8].copy_from_slice(&sum.to_le_bytes());
    sum
}
