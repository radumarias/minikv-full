//! New files with only what is there now: the small one of a compact, and the copy of a whole store for a backup.

use crate::index::Index;
use crate::layout::{add_record, Entry, Mark, Next, Page, Place, MARK_LEN, START};
use crate::reading::Found;
use crate::store::{Disk, Error, DATA, NEW, NOTE, NOTE_TEXT};
use std::io::ErrorKind;

/// About as many bytes are written at once.
const PIECE: usize = 1 << 20;

/// A file that is being made: a mark, and one put for each key.
pub(crate) struct NewFile {
    now: Page,
    index: Index,
    /// What wasn't written yet, and where it goes.
    bytes: Vec<u8>,
    written: u64,
}

impl NewFile {
    /// For a store with this number, whose records will have so many bytes together.
    // rule: S21 v1
    pub(crate) fn new(number: u64, len: u64) -> NewFile {
        let (bytes, sum) = Mark { number, end: START + MARK_LEN as u64 + len }.to_record();
        NewFile { now: Page { number, end: START + bytes.len() as u64, sum }, index: Index::default(), bytes, written: START }
    }

    pub(crate) fn add(&mut self, disk: &mut impl Disk, entry: Entry) -> Result<(), Error> {
        let place = Place { at: self.now.end, len: entry.len() as usize, before: self.now.sum, end: entry.end };
        self.now.sum = add_record(&mut self.bytes, self.now.sum, entry, Next::Loose);
        self.now.end += entry.len();
        self.index.set(entry.key, Some(place));
        if self.bytes.len() >= PIECE {
            disk.write(NEW, self.written, &self.bytes)?;
            self.written = self.now.end;
            self.bytes.clear();
        }
        Ok(())
    }

    /// Makes it safe. It still has the name of a new file.
    pub(crate) fn finish(self, disk: &mut impl Disk) -> Result<Found, Error> {
        disk.write(NEW, self.written, &self.bytes)?;
        disk.write(NEW, 0, &[self.now.to_bytes(0), self.now.to_bytes(1)].concat())?;
        disk.sync(NEW)?;
        Ok(Found::new(Some([Some(self.now); 2]), self.index, self.now, self.now.end))
    }
}

/// What the sentence for people says until the copy is whole. No other text in a folder says that a backup has begun there.
pub(crate) const BEGUN: &[u8] =
    b"In this folder the program minikv makes a copy of a store. The copy is whole once the file minikv.data is here, and before that it is good for nothing.\n";

/// Hands over one more key with its value.
type Add<'a> = &'a mut dyn FnMut(Entry) -> Result<(), Error>;

/// Makes a store on a disk with nothing on it. The small file comes first, and from then on the store counts as damaged until its
/// data is there in one step.
// rule: S23 v1, S24 v1, S1 v3
pub(crate) fn make_copy<D: Disk>(mut disk: D, number: u64, len: u64, each: impl FnOnce(Add) -> Result<(), Error>) -> Result<u64, Error> {
    if disk.len(DATA)?.is_some() {
        return Err(Error::Io(std::io::Error::new(ErrorKind::AlreadyExists, "there is a store already")));
    }
    say(&mut disk, BEGUN)?;
    let mut new = NewFile::new(number, len);
    each(&mut |entry| new.add(&mut disk, entry))?;
    new.finish(&mut disk)?;
    disk.rename(NEW, DATA)?;
    // It is longer than the one before.
    say(&mut disk, NOTE_TEXT)?;
    Ok(number)
}

/// Writes the sentence for people, and makes that and all names safe.
fn say(disk: &mut impl Disk, text: &[u8]) -> Result<(), Error> {
    disk.write(NOTE, 0, text)?;
    disk.sync(NOTE)?;
    Ok(disk.sync_folder()?)
}
