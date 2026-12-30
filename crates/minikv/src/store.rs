//! The store: one file to which every write is added, and an index in memory that says where each value stands.
//!
//! A write is safe in two steps. First its records are added and synced. Then the older of the two pages at the
//! beginning of the file is written anew, says that they count, and is synced. `layout.rs` has the bytes, and
//! `reading.rs` says what counts after a write that was cut short.

use crate::index::Index;
use crate::layout::{add_record, Entry, Next, Page, Place, PAGE, START};
use crate::reading::{damaged, read, read_pages, value_at, Found};
use std::time::UNIX_EPOCH;
use std::{fmt, io};

/// The most bytes a key can have.
pub const MAX_KEY: usize = 1024;
/// The most bytes a value can have.
pub const MAX_VALUE: usize = 1_000_000;
/// The most seconds that a value can be given. The fewest is 1.
pub const MAX_SECONDS: u64 = 1_000_000_000;

pub(crate) const DATA: &str = "minikv.data";
pub(crate) const NEW: &str = "minikv.new";
pub(crate) const NOTE: &str = "minikv.txt";
const NOTE_TEXT: &[u8] = b"This folder belongs to the program minikv, which keeps keys and values in the file minikv.data. \
Copy or move the whole folder, and change nothing in it by hand.\n";
/// About as many bytes are copied or written at once.
const PIECE: usize = 1 << 20;

/// One write without a time.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// Store this value under this key, in place of an older one.
    Put(Vec<u8>, Vec<u8>),
    /// Take this key away. It may be missing already.
    Del(Vec<u8>),
}

/// One write, with a time or without.
#[derive(Clone, Debug, PartialEq)]
pub enum Write {
    /// A change without a time. What it puts stays for good.
    Plain(Change),
    /// Store this value under this key, in place of an older one, for that many seconds.
    PutFor(Vec<u8>, Vec<u8>, u64),
}

/// Why a call was refused.
#[derive(Debug)]
pub enum Error {
    /// A key or a value is too long, a key is empty, or the seconds are 0 or too many. Nothing changed.
    Limit(&'static str),
    /// A file isn't what was written.
    Damaged(String),
    /// The disk or the system refused something.
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Limit(what) => f.write_str(what),
            Error::Damaged(what) => f.write_str(what),
            Error::Io(e) => write!(f, "there is trouble with the disk or the folder: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

/// One folder with files in it, and the clock. The contract says what it promises when the power goes.
#[allow(clippy::len_without_is_empty)]
pub trait Disk {
    /// How many bytes the file has, or nothing if there is no such file.
    fn len(&self, name: &str) -> io::Result<Option<u64>>;
    /// Reads from that place on. 0 only at the end of the file or if there is no room.
    fn read(&self, name: &str, at: u64, into: &mut [u8]) -> io::Result<usize>;
    /// Writes all bytes at that place. Makes the file if it isn't there.
    fn write(&mut self, name: &str, at: u64, bytes: &[u8]) -> io::Result<()>;
    /// The file ends after that many bytes.
    fn cut(&mut self, name: &str, len: u64) -> io::Result<()>;
    /// Everything in this file is safe from a loss of power.
    fn sync(&mut self, name: &str) -> io::Result<()>;
    /// Replaces a file that has the new name in one step.
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()>;
    /// The file is gone.
    fn remove(&mut self, name: &str) -> io::Result<()>;
    /// The names of all files are safe from a loss of power.
    fn sync_folder(&mut self) -> io::Result<()>;
    /// What the clock says: milliseconds since the start of 1970.
    fn now(&self) -> u64 {
        UNIX_EPOCH.elapsed().map_or(0, |since| since.as_millis() as u64)
    }
}

/// The keys and values in one folder.
pub struct Store<D: Disk> {
    disk: D,
    found: Found,
    /// Nothing is left on the disk that an earlier write didn't finish.
    settled: bool,
    /// A write failed, so nobody knows what is on the disk.
    failed: bool,
}

const LONG_VALUE: Error = Error::Limit("a value has at most 1,000,000 bytes");
const MORE_SECONDS: u64 = MAX_SECONDS + 1;

// rule: S7 v2
pub(crate) fn check_key(key: &[u8]) -> Result<(), Error> {
    match key.len() {
        0 => Err(Error::Limit("a key has at least 1 byte")),
        1..=MAX_KEY => Ok(()),
        _ => Err(Error::Limit("a key has at most 1024 bytes")),
    }
}

// rule: S7 v2
pub(crate) fn check(change: &Change) -> Result<(), Error> {
    match change {
        Change::Put(_, value) if value.len() > MAX_VALUE => Err(LONG_VALUE),
        Change::Put(key, _) | Change::Del(key) => check_key(key),
    }
}

// rule: S7 v2
pub(crate) fn check_write(write: &Write) -> Result<(), Error> {
    match write {
        Write::Plain(change) => check(change),
        Write::PutFor(_, _, 0 | MORE_SECONDS..) => Err(Error::Limit("SECONDS is a whole number from 1 to 1000000000, in digits")),
        Write::PutFor(_, value, _) if value.len() > MAX_VALUE => Err(LONG_VALUE),
        Write::PutFor(key, ..) => check_key(key),
    }
}

/// The record of a change without a time.
fn plain(change: &Change) -> Entry<'_> {
    match change {
        Change::Put(key, value) => Entry { key, value: Some(value), end: None },
        Change::Del(key) => Entry { key, value: None, end: None },
    }
}

/// The record of a write that is carried out now.
// rule: S14 v1
fn timed(write: &Write, now: u64) -> Entry<'_> {
    match write {
        Write::Plain(change) => plain(change),
        Write::PutFor(key, value, seconds) => Entry { key, value: Some(value), end: Some(now.saturating_add(seconds * 1000)) },
    }
}

impl<D: Disk> Store<D> {
    /// Reads and checks everything, and makes it safe, because what is shown has to stay. Changes no file.
    // rule: S1 v2, S8 v1
    pub fn open(disk: D) -> Result<Self, Error> {
        let mut store = Store { disk, found: Found::nothing(), settled: false, failed: false };
        store.look()?;
        Ok(store)
    }

    fn look(&mut self) -> Result<(), Error> {
        self.found = Found::read(&self.disk)?;
        if self.found.pages.is_some() {
            self.disk.sync(DATA)?;
            self.disk.sync_folder()?;
        }
        self.look_at_the_clock();
        Ok(())
    }

    /// From here on the store shows what is there at this moment.
    // rule: S14 v1
    fn look_at_the_clock(&mut self) {
        self.found.index.forget_ended(self.disk.now());
    }

    /// The number of the last write.
    // rule: S3 v1
    pub fn number(&self) -> u64 {
        self.found.now.number
    }

    /// The value of this key.
    // rule: S4 v2
    pub fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>, Error> {
        check_key(key)?;
        self.found.index.get(key).map(|place| value_at(&self.disk, place)).transpose()
    }

    /// All keys, sorted by their bytes.
    // rule: S4 v2
    pub fn keys(&self) -> Vec<Vec<u8>> {
        self.found.index.iter().map(|(key, _)| key.clone()).collect()
    }

    /// Carries out the changes and returns the number of the last one, once all of them are safe.
    // rule: S1 v2, S3 v1
    pub fn write(&mut self, changes: &[Change]) -> Result<u64, Error> {
        changes.iter().try_for_each(check)?;
        self.or_never_again(|store| store.add(changes.iter().map(plain), Next::Loose))
    }

    /// The same as `write`, for writes that can have a time.
    // rule: S1 v2, S3 v1
    pub fn write_timed(&mut self, writes: &[Write]) -> Result<u64, Error> {
        self.add_timed(writes, Next::Loose)
    }

    /// The same, but after a loss of power or an error all of the writes are there or none.
    // rule: S16 v1
    pub fn write_batch(&mut self, writes: &[Write]) -> Result<u64, Error> {
        self.add_timed(writes, Next::Tied)
    }

    // rule: S7 v2, S14 v1
    fn add_timed(&mut self, writes: &[Write], next: Next) -> Result<u64, Error> {
        writes.iter().try_for_each(check_write)?;
        let now = self.disk.now();
        self.or_never_again(|store| store.add(writes.iter().map(|write| timed(write, now)), next))
    }

    /// Writes a new file with only what counts and puts it in the place of the old one.
    // rule: S6 v1
    pub fn compact(&mut self) -> Result<u64, Error> {
        self.or_never_again(|store| {
            store.settle()?;
            store.look_at_the_clock();
            store.replace(Self::write_new)
        })
    }

    /// Catches up with what another program wrote in the meantime.
    // rule: S9 v1
    pub fn refresh(&mut self) -> Result<(), Error> {
        self.or_never_again(|store| {
            store.settled = false;
            let len = store.disk.len(DATA)?;
            let same = len == Some(store.found.len)
                && store.found.now.end == store.found.len
                && Some(read_pages(&store.disk)?) == store.found.pages;
            if !same {
                store.look()?;
            }
            store.look_at_the_clock();
            Ok(store.number())
        })
        .map(|_| ())
    }

    /// After an error nobody knows what is on the disk, so this store writes nothing any more. A new one looks again.
    // rule: S12 v2
    fn or_never_again(&mut self, step: impl FnOnce(&mut Self) -> Result<u64, Error>) -> Result<u64, Error> {
        if self.failed {
            return Err(Error::Io(io::Error::other("an earlier write failed, so the store has to be opened again")));
        }
        let result = step(self);
        self.failed = result.is_err();
        result
    }

    /// `next` says how each of the entries belongs to the one after it.
    // rule: S1 v2, S2 v1, S16 v1
    fn add<'a>(&mut self, entries: impl ExactSizeIterator<Item = Entry<'a>> + Clone, next: Next) -> Result<u64, Error> {
        if entries.len() == 0 {
            return Ok(self.number());
        }
        self.settle()?;
        let old = self.found.now;
        let (mut now, mut bytes, mut places) = (old, vec![], vec![]);
        for (n, entry) in entries.clone().enumerate() {
            let (at, from) = (now.end, bytes.len());
            let next = if n + 1 == entries.len() { Next::None } else { next };
            let sum = add_record(&mut bytes, now.sum, entry, next);
            let len = bytes.len() - from;
            places.push(entry.value.map(|_| Place { at, len, before: now.sum, end: entry.end }));
            now = Page { number: now.number + 1, end: at + len as u64, sum };
        }
        let written = self.disk.write(DATA, old.end, &bytes).and_then(|()| self.disk.sync(DATA));
        if let Err(e) = written {
            // Gives the room back, as far as the disk still can. Whatever stays there is replaced by the next write.
            let _ = self.disk.cut(DATA, old.end).and_then(|()| self.disk.sync(DATA));
            return Err(e.into());
        }
        self.turn_page(now)?;
        self.found.len = now.end;
        for (entry, place) in entries.zip(places) {
            self.found.index.set(entry.key, place);
        }
        self.found.now = now;
        self.look_at_the_clock();
        Ok(now.number)
    }

    /// Writes the older or the damaged page anew. The other one stays as it is, in case this one is cut short.
    // rule: S1 v2, S2 v1
    fn turn_page(&mut self, page: Page) -> Result<(), Error> {
        let pages = self.found.pages.expect("only a store with a file writes pages");
        let which = usize::from(matches!(pages, [Some(first), second] if second.is_none_or(|s| s.number < first.number)));
        self.write_page(which, page)
    }

    fn write_page(&mut self, which: usize, page: Page) -> Result<(), Error> {
        let bytes = page.to_bytes(which);
        let mut once = || self.disk.write(DATA, (which * PAGE) as u64, &bytes).and_then(|()| self.disk.sync(DATA));
        if let Err(e) = once() {
            // The records are safe by now. A second try leaves a whole page, if the disk works again.
            let _ = once();
            return Err(e.into());
        }
        if let Some(pages) = &mut self.found.pages {
            pages[which] = Some(page);
        }
        Ok(())
    }

    /// Before the first write: makes sure that what this store builds on is on the disk. An earlier program may have been
    /// killed or have failed after it wrote something, and a sync that went well since then proves nothing. So
    /// whatever got no `ok` for sure is written again.
    // rule: S1 v2, S2 v1, S12 v2
    fn settle(&mut self) -> Result<(), Error> {
        if self.settled {
            return Ok(());
        }
        if self.found.pages.is_none() {
            self.replace(Self::write_new)?;
        } else {
            self.disk.sync_folder()?;
        }
        self.write_note()?;
        self.settle_data()?;
        self.settled = true;
        Ok(())
    }

    fn settle_data(&mut self) -> Result<(), Error> {
        let Found { pages: Some([first, second]), now, len, .. } = self.found else { return Ok(()) };
        let (Some(first), Some(second)) = (first, second) else {
            // The records were safe before the page was touched.
            return self.turn_page(now);
        };
        let newest = if first.number > second.number { first } else { second };
        if len > newest.end {
            // Both pages were safe before anything was written there.
            return if now == newest { self.cut_rest() } else { self.replace(Self::write_copy).map(|_| ()) };
        }
        if first == second {
            // So it is only in a new file, which got its name when it was safe.
            return Ok(());
        }
        self.write_page(usize::from(second == newest), newest)
    }

    fn cut_rest(&mut self) -> Result<(), Error> {
        self.disk.cut(DATA, self.found.now.end)?;
        self.disk.sync(DATA)?;
        self.found.len = self.found.now.end;
        Ok(())
    }

    /// The small file that says that a store is here. It is safe before the first `ok`.
    // rule: S11 v1
    fn write_note(&mut self) -> Result<(), Error> {
        if self.number() > 0 && self.disk.len(NOTE)?.is_some() {
            return Ok(());
        }
        self.disk.write(NOTE, 0, NOTE_TEXT)?;
        self.disk.sync(NOTE)?;
        Ok(self.disk.sync_folder()?)
    }

    /// Makes a new file, and gives it the name of the old one once it is safe. If anything fails before that, the old
    /// one stays.
    // rule: S6 v1, S12 v2
    fn replace(&mut self, write: impl FnOnce(&mut Self) -> Result<Found, Error>) -> Result<u64, Error> {
        if self.disk.len(NEW)?.is_some() {
            self.disk.remove(NEW)?;
        }
        let made = write(self).and_then(|new| Ok(self.disk.rename(NEW, DATA).map(|()| new)?));
        match made {
            Ok(new) => self.found = new,
            Err(e) => {
                let _ = self.disk.remove(NEW);
                return Err(e);
            }
        }
        self.disk.sync_folder()?;
        Ok(self.number())
    }

    /// A file with only what counts.
    fn write_new(&mut self) -> Result<Found, Error> {
        let (mut now, mut index, mut bytes) = (Page { number: self.number(), ..Page::EMPTY }, Index::default(), vec![]);
        let mut written = START;
        for (key, place) in self.found.index.iter() {
            let (at, from) = (now.end, bytes.len());
            let value = value_at(&self.disk, *place)?;
            let sum = add_record(&mut bytes, now.sum, Entry { key, value: Some(&value), end: place.end }, Next::Loose);
            let len = bytes.len() - from;
            index.set(key, Some(Place { at, len, before: now.sum, end: place.end }));
            now = Page { end: at + len as u64, sum, ..now };
            if bytes.len() >= PIECE {
                self.disk.write(NEW, written, &bytes)?;
                written = now.end;
                bytes.clear();
            }
        }
        self.disk.write(NEW, written, &bytes)?;
        self.finish_new(now, index)
    }

    /// A file with the same records, for those behind the end that the newest page names: `get` may have shown them, so
    /// they can't be written again where they are. A loss of power could spoil them then.
    fn write_copy(&mut self) -> Result<Found, Error> {
        let now = self.found.now;
        let mut at = START;
        while at < now.end {
            let len = PIECE.min((now.end - at) as usize);
            let bytes = read(&self.disk, DATA, at, len)?;
            if bytes.len() < len {
                return Err(damaged("got shorter while it was read"));
            }
            self.disk.write(NEW, at, &bytes)?;
            at += len as u64;
        }
        self.finish_new(now, self.found.index.clone())
    }

    fn finish_new(&mut self, now: Page, index: Index) -> Result<Found, Error> {
        self.disk.write(NEW, 0, &[now.to_bytes(0), now.to_bytes(1)].concat())?;
        self.disk.sync(NEW)?;
        Ok(Found::new(Some([Some(now); 2]), index, now, now.end))
    }
}
