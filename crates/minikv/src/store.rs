//! The store: one file to which every write is added, and an index in memory that says where each value stands.
//!
//! A write is safe in two steps. First its records are added and synced. Then the older of the two pages at the
//! beginning of the file is written anew, says that they count, and is synced. If the file would get too big by that,
//! a new and small one takes its place instead. `layout.rs` has the bytes, and
//! `reading.rs` says what counts after a write that was cut short.

use crate::index::Index;
use crate::layout::{add_record, Entry, Mark, Next, Page, Place, MARK_LEN, PAGE, START};
use crate::reading::{read_pages, value_at, Found, Values};
use crate::repairing::{bring_back, REPAIR};
use std::collections::BTreeMap;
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
/// The file may have as many bytes more than twice what it has right after a compact.
const SLACK: u64 = 2_000_000;

/// The last entry of each key, out of those that are written together.
type Latest<'a> = BTreeMap<&'a [u8], Entry<'a>>;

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
    /// The file has a second name from now on, and takes no more room. If one of the names goes to another file later, this
    /// one is still there under the other name. `Unsupported` if this disk can't do that.
    fn link(&mut self, _name: &str, _second: &str) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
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
pub(crate) fn check_value(value: &[u8]) -> Result<(), Error> {
    if value.len() > MAX_VALUE { Err(Error::Limit("a value has at most 1,000,000 bytes")) } else { Ok(()) }
}

// rule: S7 v2
pub(crate) fn check(change: &Change) -> Result<(), Error> {
    match change {
        Change::Put(key, value) => check_value(value).and_then(|()| check_key(key)),
        Change::Del(key) => check_key(key),
    }
}

// rule: S7 v2
pub(crate) fn check_write(write: &Write) -> Result<(), Error> {
    match write {
        Write::Plain(change) => check(change),
        Write::PutFor(_, _, 0 | MORE_SECONDS..) => Err(Error::Limit("SECONDS is a whole number from 1 to 1000000000, in digits")),
        Write::PutFor(key, value, _) => check_value(value).and_then(|()| check_key(key)),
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
        Write::PutFor(key, value, seconds) => Entry { key, value: Some(value), end: Some(end_after(now, *seconds)) },
    }
}

/// The moment at which a value ends that gets so many seconds now.
// rule: S14 v1, N14 v1
pub(crate) fn end_after(now: u64, seconds: u64) -> u64 {
    now.saturating_add(seconds * 1000)
}

impl<D: Disk> Store<D> {
    /// Reads and checks everything, and makes it safe, because what is shown has to stay. Changes no file.
    // rule: S1 v3, S8 v1
    pub fn open(disk: D) -> Result<Self, Error> {
        let mut store = Store { disk, found: Found::nothing(), settled: false, failed: false };
        store.look()?;
        Ok(store)
    }

    /// Opens the store also if it is damaged, and makes it then what it was after the last write that is still sure. Returns a
    /// line for people that says what is lost, if it was damaged.
    // rule: S21 v1, S22 v1
    pub fn repair(disk: D) -> Result<(Self, Option<String>), Error> {
        let mut store = Store { disk, found: Found::nothing(), settled: false, failed: false };
        let damage = match store.look() {
            Ok(()) if store.found.pages.is_some() => return Ok((store, None)),
            Ok(()) => return Err(Error::Io(io::Error::new(io::ErrorKind::NotFound, "there is no store in it"))),
            Err(Error::Damaged(damage)) => damage,
            Err(e) => return Err(e),
        };
        let lost = bring_back(&mut store.disk, &damage)?;
        store.look()?;
        store.write_note()?;
        Ok((store, Some(lost)))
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

    /// What the clock says now.
    pub(crate) fn clock(&self) -> u64 {
        self.disk.now()
    }

    /// The number of the last write.
    // rule: S3 v2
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

    /// Shows all keys from this one on with their values, sorted by their bytes, until `see` says that it is enough.
    pub(crate) fn show_from(&self, first: &[u8], mut see: impl FnMut(&[u8], &[u8]) -> Result<bool, Error>) -> Result<(), Error> {
        let mut values = Values::new(&self.disk);
        for (key, place) in self.found.index.from(first) {
            if !see(key, values.at(*place)?)? {
                break;
            }
        }
        Ok(())
    }

    /// Carries out the changes and returns the number of the last one, once all of them are safe.
    // rule: S1 v3, S3 v2
    pub fn write(&mut self, changes: &[Change]) -> Result<u64, Error> {
        changes.iter().try_for_each(check)?;
        self.or_never_again(|store| store.add(&changes.iter().map(plain).collect::<Vec<_>>(), Next::Loose))
    }

    /// The same as `write`, for writes that can have a time.
    // rule: S1 v3, S3 v2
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
        self.or_never_again(|store| store.add(&writes.iter().map(|write| timed(write, now)).collect::<Vec<_>>(), next))
    }

    /// Stores the new value under this key if it has the old one now, and returns the number of this write once it is safe.
    /// Otherwise nothing, and no file changes.
    // rule: S20 v1, S7 v2, S14 v1
    pub fn swap(&mut self, key: &[u8], old: &[u8], new: &[u8]) -> Result<Option<u64>, Error> {
        check_key(key)?;
        [old, new].into_iter().try_for_each(check_value)?;
        self.or_never_again(|store| {
            store.look_at_the_clock();
            if store.get(key)?.as_deref() != Some(old) {
                return Ok(None);
            }
            store.add(&[Entry { key, value: Some(new), end: None }], Next::Loose).map(Some)
        })
    }

    /// Writes a new file with only what counts and puts it in the place of the old one.
    // rule: S6 v1
    pub fn compact(&mut self) -> Result<u64, Error> {
        self.or_never_again(|store| {
            store.settle()?;
            store.look_at_the_clock();
            store.make_small()
        })
    }

    /// STUB
    pub fn backup(&self, _to: D) -> Result<u64, Error> {
        Ok(0)
    }

    /// Catches up with what another program wrote in the meantime.
    // rule: S9 v1
    pub fn refresh(&mut self) -> Result<(), Error> {
        self.or_never_again(|store| {
            store.settled = false;
            if !store.is_file_the_same()? {
                store.look()?;
            }
            store.look_at_the_clock();
            Ok(())
        })
    }

    /// Whether the file is still the one that this store knows.
    fn is_file_the_same(&self) -> Result<bool, Error> {
        let len = self.disk.len(DATA)?;
        Ok(len == Some(self.found.len) && self.found.now.end == self.found.len && Some(read_pages(&self.disk)?) == self.found.pages)
    }

    /// After an error nobody knows what is on the disk, so this store writes nothing any more. A new one looks again.
    // rule: S12 v2
    fn or_never_again<T>(&mut self, step: impl FnOnce(&mut Self) -> Result<T, Error>) -> Result<T, Error> {
        if self.failed {
            return Err(Error::Io(io::Error::other("an earlier write failed, so the store has to be opened again")));
        }
        let result = step(self);
        self.failed = result.is_err();
        result
    }

    /// `next` says how each of the entries belongs to the one after it, as long as they are added to the old file.
    // rule: S1 v3, S2 v1, S16 v1, S18 v2
    fn add(&mut self, entries: &[Entry], next: Next) -> Result<u64, Error> {
        if entries.is_empty() {
            return Ok(self.number());
        }
        self.settle()?;
        self.look_at_the_clock();
        if !self.tidy_with(entries)? {
            self.append(entries, next)?;
        }
        self.look_at_the_clock();
        Ok(self.number())
    }

    fn append(&mut self, entries: &[Entry], next: Next) -> Result<(), Error> {
        let old = self.found.now;
        let (mut now, mut bytes, mut places) = (old, vec![], vec![]);
        for (n, entry) in entries.iter().enumerate() {
            let next = if n + 1 == entries.len() { Next::None } else { next };
            let place = Place { at: now.end, len: entry.len() as usize, before: now.sum, end: entry.end };
            let sum = add_record(&mut bytes, now.sum, *entry, next);
            places.push(entry.value.map(|_| place));
            now = Page { number: now.number + 1, end: now.end + entry.len(), sum };
        }
        let written = self.disk.write(DATA, old.end, &bytes).and_then(|()| self.disk.sync(DATA));
        if let Err(e) = written {
            // Gives the room back, as far as the disk still can. Whatever stays there is replaced by the next write.
            let _ = self.disk.cut(DATA, old.end).and_then(|()| self.disk.sync(DATA));
            return Err(e.into());
        }
        self.turn_page(now)?;
        self.found.len = now.end;
        for (entry, place) in entries.iter().zip(places) {
            self.found.index.set(entry.key, place);
        }
        self.found.now = now;
        Ok(())
    }

    /// If the file would get too big with these entries, makes a new one with everything that is there after them. It
    /// takes the place of the old one in one step, so all of the entries are there then or none. False if they still have
    /// to be added to the old file: because it doesn't get too big, or because the new one can't be made.
    // rule: S18 v2, S19 v1
    fn tidy_with(&mut self, entries: &[Entry]) -> Result<bool, Error> {
        let end = self.found.now.end + entries.iter().map(Entry::len).sum::<u64>();
        // Most of the time this is all there is to do.
        if end <= SLACK || end <= self.found.not_before {
            return Ok(false);
        }
        let latest: Latest = entries.iter().map(|entry| (entry.key, *entry)).collect();
        if end <= 2 * (START + MARK_LEN as u64 + self.found.index.bytes_with(&latest)) + SLACK {
            return Ok(false);
        }
        match self.replace(&latest, self.number() + entries.len() as u64) {
            // The old file is still there, if nobody but the disk says so.
            Err(Error::Io(_)) if self.is_file_the_same()? => {
                self.found.not_before = self.found.now.end + SLACK;
                return Ok(false);
            }
            other => other?,
        }
        // A second try, because a write that is there but got no `ok` would be a pity.
        self.disk.sync_folder().or_else(|_| self.disk.sync_folder())?;
        Ok(true)
    }

    /// Writes the older or the damaged page anew. The other one stays as it is, in case this one is cut short.
    // rule: S1 v3, S2 v1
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
    // rule: S1 v3, S2 v1, S12 v2
    fn settle(&mut self) -> Result<(), Error> {
        if self.settled {
            return Ok(());
        }
        if self.found.pages.is_none() {
            self.make_small()?;
        } else {
            self.take_away_what_is_left_over();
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
            // Both pages were safe before anything was written there. If whole records stand there, `get` may have shown
            // them, so they can't be written again where they are: a loss of power could spoil them then.
            return if now == newest { self.cut_rest() } else { self.make_small().map(|_| ()) };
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
    // rule: S11 v2
    fn write_note(&mut self) -> Result<(), Error> {
        if self.number() > 0 && self.disk.len(NOTE)?.is_some() {
            return Ok(());
        }
        self.disk.write(NOTE, 0, NOTE_TEXT)?;
        self.disk.sync(NOTE)?;
        Ok(self.disk.sync_folder()?)
    }

    /// A new file could have been left over by a program that was killed. It can be larger than all the rest.
    // rule: S18 v2, S22 v1
    fn take_away_what_is_left_over(&mut self) {
        for name in [NEW, REPAIR] {
            if let Ok(Some(_)) = self.disk.len(name) {
                // If that isn't possible, it doesn't matter for this write.
                let _ = self.disk.remove(name);
            }
        }
    }

    /// Makes a new file with only what counts.
    // rule: S6 v1, S12 v2
    fn make_small(&mut self) -> Result<u64, Error> {
        self.replace(&Latest::new(), self.number())?;
        self.disk.sync_folder()?;
        Ok(self.number())
    }

    /// Makes a new file with everything that is there after the latest entries, and gives it the name of the old one once
    /// it is safe. The name itself isn't safe yet then. If anything fails, the old file stays.
    // rule: S6 v1, S12 v2, S19 v1, S15 v4
    fn replace(&mut self, latest: &Latest, number: u64) -> Result<(), Error> {
        if self.disk.len(NEW)?.is_some() {
            self.disk.remove(NEW)?;
        }
        let made = self.write_new(latest, number).and_then(|new| Ok(self.disk.rename(NEW, DATA).map(|()| new)?));
        match made {
            Ok(new) => self.found = new,
            Err(e) => {
                let _ = self.disk.remove(NEW);
                return Err(e);
            }
        }
        Ok(())
    }

    fn write_new(&mut self, latest: &Latest, number: u64) -> Result<Found, Error> {
        let mut new = NewFile { now: Page { number, ..Page::EMPTY }, index: Index::default(), bytes: vec![], written: START };
        let mark = Mark { number, end: START + MARK_LEN as u64 + self.found.index.bytes_with(latest) };
        new.add(&mut self.disk, Entry { key: &mark.key(), value: None, end: None })?;
        for (key, place) in self.found.index.iter().filter(|(key, _)| !latest.contains_key(&key[..])) {
            let value = value_at(&self.disk, *place)?;
            new.add(&mut self.disk, Entry { key, value: Some(&value), end: place.end })?;
        }
        for entry in latest.values().filter(|entry| entry.value.is_some()) {
            new.add(&mut self.disk, *entry)?;
        }
        self.disk.write(NEW, new.written, &new.bytes)?;
        self.disk.write(NEW, 0, &[new.now.to_bytes(0), new.now.to_bytes(1)].concat())?;
        self.disk.sync(NEW)?;
        Ok(Found::new(Some([Some(new.now); 2]), new.index, new.now, new.now.end))
    }
}

/// A file that is being made: a mark, and one put for each key.
struct NewFile {
    now: Page,
    index: Index,
    /// What wasn't written yet, and where it goes.
    bytes: Vec<u8>,
    written: u64,
}

impl NewFile {
    fn add(&mut self, disk: &mut impl Disk, entry: Entry) -> Result<(), Error> {
        let place = Place { at: self.now.end, len: entry.len() as usize, before: self.now.sum, end: entry.end };
        self.now.sum = add_record(&mut self.bytes, self.now.sum, entry, Next::Loose);
        self.now.end += entry.len();
        self.index.set(entry.key, entry.value.map(|_| place));
        if self.bytes.len() >= PIECE {
            disk.write(NEW, self.written, &self.bytes)?;
            self.written = self.now.end;
            self.bytes.clear();
        }
        Ok(())
    }
}
