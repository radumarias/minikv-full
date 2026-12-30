//! The file of a store as the first version knew it, read slowly and apart from the program. It knows only `put` and `del`.

use std::collections::BTreeMap;

type Keys = BTreeMap<Vec<u8>, Vec<u8>>;

const PAGES: usize = 8192;
/// How many bytes the first record of a new file has, which says what number the store has where.
pub const MARK: usize = 43;

/// CRC-64/XZ, bit by bit.
fn checksum(before: u64, bytes: &[u8]) -> u64 {
    !bytes.iter().fold(!before, |sum, byte| {
        (0..8).fold(sum ^ u64::from(*byte), |sum, _| if sum & 1 == 1 { (sum >> 1) ^ 0xc96c_5795_d787_0f42 } else { sum >> 1 })
    })
}

fn number(bytes: &[u8]) -> usize {
    bytes.iter().rev().fold(0, |all, byte| all << 8 | usize::from(*byte))
}

/// One record: where it stands, and what it says.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub from: usize,
    pub to: usize,
    /// 1 for a put, 2 for a del, 3 for a put with an end.
    pub kind: u8,
    /// 128 for the last one of a write, 64 for one that is tied to the next.
    pub flags: u8,
    pub key: Vec<u8>,
    pub value: Vec<u8>,
}

/// All records from `from` on that follow each other without a mistake.
pub fn records(file: &[u8]) -> Vec<Record> {
    let (mut all, mut sum, mut from) = (vec![], 0, PAGES);
    while let Some(head) = file.get(from..from + 15) {
        let kind = head[8] & 63;
        let key = from + 15 + if kind == 3 { 8 } else { 0 };
        let value = key + number(&head[9..11]);
        let to = value + number(&head[11..15]);
        if to > file.len() || checksum(sum, &file[from + 8..to]) != number(&head[..8]) as u64 {
            break;
        }
        sum = number(&head[..8]) as u64;
        all.push(Record { from, to, kind, flags: head[8] & !63, key: file[key..value].to_vec(), value: file[value..to].to_vec() });
        from = to;
    }
    all
}

/// A file with these records, and with what the two pages say: a number, and after how many records it is so.
fn file_with(records: &[Record], pages: [(u64, usize); 2]) -> Vec<u8> {
    let (mut body, mut sums) = (vec![], vec![(PAGES as u64, 0u64)]);
    for record in records {
        let rest = [&[record.kind | record.flags][..], &(record.key.len() as u16).to_le_bytes(), &(record.value.len() as u32).to_le_bytes(), &record.key, &record.value].concat();
        let sum = checksum(sums[sums.len() - 1].1, &rest);
        body.extend(sum.to_le_bytes());
        body.extend(rest);
        sums.push(((PAGES + body.len()) as u64, sum));
    }
    let page = |which: usize| {
        let (number, count) = pages[which];
        let mut page = [&b"minikv 1"[..], &number.to_le_bytes(), &sums[count].0.to_le_bytes(), &sums[count].1.to_le_bytes(), &[which as u8]].concat();
        page.resize(4088, 0);
        page.extend(checksum(0, &page).to_le_bytes());
        page
    };
    [page(0), page(1), body].concat()
}

fn pages(file: &[u8]) -> [(u64, usize); 2] {
    [0, 4096].map(|at| (number(&file[at + 8..at + 16]) as u64, number(&file[at + 16..at + 24])))
}

/// The same file without the first record, as a version before this one would have written it. Only for a whole file
/// without ends.
pub fn without_the_mark(file: &[u8]) -> Vec<u8> {
    let all = records(file);
    assert_eq!((all[0].kind, all[0].to, all.last().map(|r| r.to)), (2, PAGES + MARK, Some(file.len())), "this isn't a whole new file");
    let count = |end: usize| all.iter().filter(|r| r.to <= end).count() - 1;
    file_with(&all[1..], pages(file).map(|(number, end)| (number, count(end))))
}

/// The number and the keys that the first version finds in this file, or nothing if it calls it damaged. Only for a file
/// that nobody was killed over.
pub fn first_version_reads(file: &[u8]) -> Option<(u64, Keys)> {
    let all = records(file);
    let (number, end) = pages(file).into_iter().max()?;
    if end != file.len() || all.last().map_or(PAGES, |r| r.to) != end || all.iter().any(|r| r.kind > 2 || r.flags & 64 != 0) {
        return None;
    }
    let mut keys = BTreeMap::new();
    for record in all {
        match record.kind {
            1 => keys.insert(record.key, record.value),
            _ => keys.remove(&record.key),
        };
    }
    Some((number, keys))
}
