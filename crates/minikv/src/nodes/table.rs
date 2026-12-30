//! What the decided writes left: for each key the place of its last `put` in the log. The values stay on the disk.

use super::journal::{damaged, Entry, Journal};
use crate::store::{Disk, Error};
use std::collections::HashMap;

/// A write without its value, which stays on the disk.
pub(crate) enum Step {
    Begin,
    /// The key, and how long the value is.
    Put(Vec<u8>, u32),
    Del(Vec<u8>),
}

impl From<Entry<'_>> for Step {
    fn from(entry: Entry) -> Step {
        match entry {
            Entry::Begin(_) => Step::Begin,
            Entry::Put(key, value) => Step::Put(key.to_vec(), value.len() as u32),
            Entry::Del(key) => Step::Del(key.to_vec()),
        }
    }
}

fn read(bytes: &[u8]) -> Result<Step, Error> {
    let (_, entry) = Entry::from_bytes(bytes).ok_or_else(|| damaged("a write can't be read"))?;
    Ok(entry.into())
}

/// The place of a `put` in the log, and how long its value is.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    pub at: u64,
    pub len: u32,
}

#[derive(Default)]
pub(crate) struct Table {
    places: HashMap<Vec<u8>, Place>,
    /// What the writes behind `done` will leave, as far as somebody asked for it: for each of their keys the place of its last
    /// write, and the same with the length if that is a `put`.
    ahead: HashMap<Vec<u8>, (u64, Option<Place>)>,
    /// Up to this place they are in `ahead`.
    looked: u64,
    /// How many writes of clients were carried out.
    pub number: u64,
    /// The place of the last write that was carried out.
    pub done: u64,
}

impl Table {
    /// For so many keys. That is faster, and the room takes no memory before it is used.
    pub(crate) fn with_room(keys: usize) -> Table {
        Table { places: HashMap::with_capacity(keys), ..Table::default() }
    }

    /// Carries out the next write.
    // rule: N2 v1
    pub(crate) fn carry_out(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.take(read(bytes)?);
        Ok(())
    }

    pub(crate) fn take(&mut self, step: Step) {
        self.done += 1;
        match step {
            Step::Begin => return,
            Step::Put(key, len) => {
                self.is_no_more_ahead(&key);
                self.places.insert(key, Place { at: self.done, len });
            }
            Step::Del(key) => {
                self.is_no_more_ahead(&key);
                self.places.remove(&key);
            }
        }
        self.number += 1;
    }

    fn is_no_more_ahead(&mut self, key: &[u8]) {
        if self.ahead.get(key).is_some_and(|(place, _)| *place == self.done) {
            self.ahead.remove(key);
        }
    }

    /// The place of the next write that has to be looked at, before anybody can say what all of them leave.
    pub(crate) fn next_ahead(&self) -> u64 {
        self.looked.max(self.done) + 1
    }

    /// Looks at the next write that isn't carried out yet.
    // rule: N13 v1
    pub(crate) fn look_ahead(&mut self, bytes: &[u8]) -> Result<(), Error> {
        let place = self.next_ahead();
        match read(bytes)? {
            Step::Begin => {}
            Step::Put(key, len) => drop(self.ahead.insert(key, (place, Some(Place { at: place, len })))),
            Step::Del(key) => drop(self.ahead.insert(key, (place, None))),
        }
        self.looked = place;
        Ok(())
    }

    /// The writes behind `done` may be other ones now.
    pub(crate) fn forget_ahead(&mut self) {
        self.ahead.clear();
        self.looked = 0;
    }

    /// Where the value of this key stands after all writes that were looked at.
    // rule: N13 v1
    pub(crate) fn place_ahead(&self, key: &[u8]) -> Option<Place> {
        self.ahead.get(key).map_or_else(|| self.places.get(key).copied(), |(_, put)| *put)
    }

    /// Where the value of this key stands.
    pub(crate) fn place(&self, key: &[u8]) -> Option<u64> {
        self.places.get(key).map(|place| place.at)
    }

    /// All keys, sorted by their bytes.
    // rule: N9 v1
    pub(crate) fn keys(&self) -> Vec<&Vec<u8>> {
        let mut keys: Vec<_> = self.places.keys().collect();
        keys.sort();
        keys
    }
}

/// The value that the `put` at this place stored.
pub(crate) fn value_at<D: Disk>(journal: &Journal<D>, place: u64) -> Result<Vec<u8>, Error> {
    match Entry::from_bytes(&journal.get(place)?) {
        Some((_, Entry::Put(_, value))) => Ok(value.to_vec()),
        _ => Err(damaged("a write isn't what it was")),
    }
}
