//! Reads records from `minikv.data` and believes none of them before it was checked.

use crate::index::Index;
use crate::layout::{Head, Next, Page, Place, HEAD, PAGE, START};
use crate::store::{Disk, Error, DATA, NOTE};
use std::io;

/// As much is read at once, if a record isn't longer.
const PIECE: usize = 256 * 1024;

/// A window on the file, so that small records don't need a call of the disk each.
// rule: S10 v1
pub(crate) struct Window<'a, D: Disk> {
    disk: &'a D,
    at: u64,
    bytes: Vec<u8>,
}

impl<'a, D: Disk> Window<'a, D> {
    pub(crate) fn new(disk: &'a D) -> Self {
        Window { disk, at: 0, bytes: vec![] }
    }

    /// `len` bytes from `at` on, or nothing if the file ends before.
    pub(crate) fn show(&mut self, at: u64, len: usize) -> io::Result<Option<&[u8]>> {
        if at < self.at || at + len as u64 > self.at + self.bytes.len() as u64 {
            self.bytes = read(self.disk, DATA, at, len.max(PIECE))?;
            self.at = at;
        }
        let from = (at - self.at) as usize;
        Ok(self.bytes.get(from..from + len))
    }
}

/// Up to `len` bytes from `at` on. Fewer only if the file ends there.
pub(crate) fn read<D: Disk>(disk: &D, name: &str, at: u64, len: usize) -> io::Result<Vec<u8>> {
    let mut bytes = vec![0; len];
    let mut done = 0;
    while done < len {
        match disk.read(name, at + done as u64, &mut bytes[done..])? {
            0 => break,
            n => done += n,
        }
    }
    bytes.truncate(done);
    Ok(bytes)
}

/// The value of a record that was read before. It is checked again.
// rule: S11 v2
pub(crate) fn value_at<D: Disk>(disk: &D, place: Place) -> Result<Vec<u8>, Error> {
    let mut record = read(disk, DATA, place.at, place.len)?;
    let len = checked_value(place, &record)?.len();
    Ok(record.split_off(record.len() - len))
}

// rule: S11 v2
fn checked_value(place: Place, record: &[u8]) -> Result<&[u8], Error> {
    let head = record.get(..HEAD).and_then(Head::from_bytes);
    match head.filter(|h| h.len() == record.len() && place.len == record.len() && h.fits(place.before, record)) {
        Some(head) => Ok(head.value(record)),
        None => Err(damaged(&format!("changed while it was read, at byte {}", place.at))),
    }
}

/// The same as `value_at` for many records, which is faster if they stand one behind the other.
pub(crate) struct Values<'a, D: Disk>(Window<'a, D>);

impl<'a, D: Disk> Values<'a, D> {
    pub(crate) fn new(disk: &'a D) -> Self {
        Values(Window::new(disk))
    }

    // rule: S11 v2
    pub(crate) fn at(&mut self, place: Place) -> Result<&[u8], Error> {
        checked_value(place, self.0.show(place.at, place.len)?.unwrap_or_default())
    }
}

pub(crate) fn damaged(what: &str) -> Error {
    Error::Damaged(format!("{DATA} is damaged: it {what}"))
}

/// Everything that a store knows about its file.
#[derive(Debug)]
pub(crate) struct Found {
    /// The two pages. Nothing for one that was cut short or damaged. Neither if there is no file yet.
    pub pages: Option<[Option<Page>; 2]>,
    pub index: Index,
    /// The state after all records that count, also those behind the end that the newest page names.
    pub now: Page,
    /// Whether the last record that counts is also the last of those that were written together.
    complete: bool,
    /// How long the file is.
    pub len: u64,
    /// This file couldn't be tidied, so nobody tries it again before it gets longer than that. Another file, or one that
    /// was read anew, knows nothing of it.
    pub not_before: u64,
}

impl Found {
    pub(crate) fn nothing() -> Found {
        Found::new(None, Index::default(), Page::EMPTY, 0)
    }

    pub(crate) fn new(pages: Option<[Option<Page>; 2]>, index: Index, now: Page, len: u64) -> Found {
        Found { pages, index, now, complete: true, len, not_before: 0 }
    }

    /// Reads and checks the whole file.
    // rule: S2 v1, S11 v2
    pub(crate) fn read<D: Disk>(disk: &D) -> Result<Found, Error> {
        let Some(len) = disk.len(DATA)? else {
            return match disk.len(NOTE)? {
                Some(_) => Err(Error::Damaged(format!("{DATA} is gone, and {NOTE} says that it was there, or that a backup was not finished"))),
                None => Ok(Found::nothing()),
            };
        };
        let pages = read_pages(disk)?;
        let newest = newest(&pages).ok_or_else(|| damaged("doesn't begin like a file of this program"))?;
        let mut found = Found { pages: Some(pages), len, ..Found::nothing() };
        let mut window = Window::new(disk);
        found.read_records(&mut window, newest.end)?;
        found.compare(newest)?;
        found.now.number = newest.number;
        found.read_rest(&mut window)?;
        Ok(found)
    }

    /// The records up to `end`. Stops before the first one that isn't whole, or before its whole batch if it is from one.
    /// Returns how many there were.
    // rule: S16 v1
    fn read_records<D: Disk>(&mut self, window: &mut Window<D>, end: u64) -> Result<u64, Error> {
        let (mut count, mut now) = (0, self.now);
        // The records of a batch that has not ended yet: each key, and its place if it was put.
        let mut waiting: Vec<(Vec<u8>, Option<Place>)> = vec![];
        while let Some(head) = whole_head(window, now.end, end)? {
            let (at, len, before) = (now.end, head.len(), now.sum);
            let Some(record) = window.show(at, len)?.filter(|r| head.fits(before, r)) else { break };
            let place = head.is_put().then(|| Place { at, len, before, end: head.end(record) });
            now = Page { number: now.number, end: at + len as u64, sum: head.sum() };
            if head.next() == Next::Tied {
                waiting.push((head.key(record).to_vec(), place));
                continue;
            }
            count += waiting.len() as u64 + 1;
            waiting.drain(..).for_each(|(key, place)| self.index.set(&key, place));
            self.index.set(head.key(record), place);
            self.now = now;
            self.complete = head.next() == Next::None;
        }
        Ok(count)
    }

    /// The records have to end exactly where the page says, and with the checksum that it names.
    fn compare(&self, page: Page) -> Result<(), Error> {
        if self.len < page.end {
            return Err(damaged(&format!("has {} bytes and should have {}", self.len, page.end)));
        }
        if (self.now.end, self.now.sum) != (page.end, page.sum) {
            return Err(damaged(&format!("isn't what was written, at byte {} or soon after", self.now.end)));
        }
        Ok(())
    }

    /// What stands behind the end that the newest page names: whole records count, because the write that left them was
    /// cut short after they were written. If a page is damaged, that is only right if such a write was changing it, and
    /// then all of its records were safe already.
    // rule: S2 v1, S11 v2
    fn read_rest<D: Disk>(&mut self, window: &mut Window<D>) -> Result<(), Error> {
        let count = self.read_records(window, self.len)?;
        self.now.number = self.now.number.saturating_add(count);
        if self.is_page_broken() && (count == 0 || !self.complete || self.now.end != self.len) {
            return Err(damaged("isn't what was written, in its first 8192 bytes"));
        }
        Ok(())
    }

    pub(crate) fn is_page_broken(&self) -> bool {
        self.pages.is_some_and(|pages| pages.contains(&None))
    }
}

/// The head of the record at `at`, if a record can stand there and ends no later than `end`.
pub(crate) fn whole_head<D: Disk>(window: &mut Window<D>, at: u64, end: u64) -> io::Result<Option<Head>> {
    let room = end.saturating_sub(at);
    if room < HEAD as u64 {
        return Ok(None);
    }
    let head = window.show(at, HEAD)?.and_then(Head::from_bytes);
    Ok(head.filter(|h| h.len() as u64 <= room))
}

pub(crate) fn read_pages<D: Disk>(disk: &D) -> io::Result<[Option<Page>; 2]> {
    let bytes = read(disk, DATA, 0, START as usize)?;
    let page = |which: usize| bytes.get(which * PAGE..(which + 1) * PAGE).and_then(|b| Page::from_bytes(b, which));
    Ok([page(0), page(1)])
}

fn newest(pages: &[Option<Page>; 2]) -> Option<Page> {
    pages.iter().flatten().copied().max_by_key(|p| p.number)
}
