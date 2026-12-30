//! What the decided writes left: for each key the place of its last `put` in the log. The values stay on the disk.

use super::journal::{damaged, Entry, Journal};
use crate::store::{Disk, Error};
use std::collections::HashMap;

/// A write without its value, which stays on the disk.
pub(crate) enum Step {
    Begin,
    Put(Vec<u8>),
    Del(Vec<u8>),
}

impl From<Entry<'_>> for Step {
    fn from(entry: Entry) -> Step {
        match entry {
            Entry::Begin(_) => Step::Begin,
            Entry::Put(key, _) => Step::Put(key.to_vec()),
            Entry::Del(key) => Step::Del(key.to_vec()),
        }
    }
}

#[derive(Default)]
pub(crate) struct Table {
    places: HashMap<Vec<u8>, u64>,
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
        let (_, entry) = Entry::from_bytes(bytes).ok_or_else(|| damaged("a write can't be read"))?;
        self.take(entry.into());
        Ok(())
    }

    pub(crate) fn take(&mut self, step: Step) {
        self.done += 1;
        match step {
            Step::Begin => return,
            Step::Put(key) => drop(self.places.insert(key, self.done)),
            Step::Del(key) => drop(self.places.remove(&key)),
        }
        self.number += 1;
    }

    /// Where the value of this key stands.
    pub(crate) fn place(&self, key: &[u8]) -> Option<u64> {
        self.places.get(key).copied()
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
