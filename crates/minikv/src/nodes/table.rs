//! What the decided writes left: for each key the place of its last `put` in the log. The values stay on the disk.

use super::journal::{damaged, Entry, Journal};
use crate::store::{Disk, Error};
use std::collections::HashMap;

/// A write without its value, which stays on the disk.
pub(crate) enum Step {
    Begin,
    /// The key, how long the value is, and when it ends.
    Put(Vec<u8>, u32, u64),
    Del(Vec<u8>),
    Ended(Vec<u8>),
}

/// The end of a value that stays.
const NEVER: u64 = u64::MAX;

impl From<Entry<'_>> for Step {
    fn from(entry: Entry) -> Step {
        match entry {
            Entry::Begin(_) => Step::Begin,
            Entry::Put(key, value) => Step::Put(key.to_vec(), value.len() as u32, NEVER),
            Entry::PutUntil(key, value, end) => Step::Put(key.to_vec(), value.len() as u32, end),
            Entry::Del(key) => Step::Del(key.to_vec()),
            Entry::Ended(key) => Step::Ended(key.to_vec()),
        }
    }
}

fn read(bytes: &[u8]) -> Result<Step, Error> {
    let (_, entry) = Entry::from_bytes(bytes).ok_or_else(|| damaged("a write can't be read"))?;
    Ok(entry.into())
}

/// The place of a `put` in the log, how long its value is, and when it ends.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    pub at: u64,
    pub len: u32,
    end: u64,
}

impl Place {
    /// Whether the time of the value is over if the clock says this.
    // rule: N14 v1
    pub(crate) fn has_ended(&self, now: u64) -> bool {
        self.end != NEVER && self.end <= now
    }

    /// The moment at which the value ends, or nothing if it stays.
    pub(crate) fn end(&self) -> Option<u64> {
        Some(self.end).filter(|end| *end != NEVER)
    }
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
            Step::Put(key, len, end) => {
                self.is_no_more_ahead(&key);
                self.places.insert(key, Place { at: self.done, len, end });
            }
            Step::Del(key) => self.remove(&key),
            // Nobody asked for this, so it gets no number.
            Step::Ended(key) => return self.remove(&key),
        }
        self.number += 1;
    }

    fn remove(&mut self, key: &[u8]) {
        self.is_no_more_ahead(key);
        self.places.remove(key);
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
    // rule: N13 v2
    pub(crate) fn look_ahead(&mut self, bytes: &[u8]) -> Result<(), Error> {
        let place = self.next_ahead();
        match read(bytes)? {
            Step::Begin => {}
            Step::Put(key, len, end) => drop(self.ahead.insert(key, (place, Some(Place { at: place, len, end })))),
            Step::Del(key) | Step::Ended(key) => drop(self.ahead.insert(key, (place, None))),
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
    // rule: N13 v2
    pub(crate) fn place_ahead(&self, key: &[u8]) -> Option<Place> {
        self.ahead.get(key).map_or_else(|| self.places.get(key).copied(), |(_, put)| *put)
    }

    /// Where the value of this key stands.
    pub(crate) fn place(&self, key: &[u8]) -> Option<u64> {
        self.places.get(key).map(|place| place.at)
    }

    /// Forgets all keys whose time is over if the clock says this.
    // rule: N9 v4, N14 v1
    pub(crate) fn forget_ended(&mut self, now: u64) {
        self.places.retain(|_, place| !place.has_ended(now));
    }

    /// All keys, sorted by their bytes.
    // rule: N9 v4
    pub(crate) fn keys(&self) -> Vec<&Vec<u8>> {
        self.places().into_iter().map(|(key, _)| key).collect()
    }

    /// The same with the place of each value.
    pub(crate) fn places(&self) -> Vec<(&Vec<u8>, &Place)> {
        let mut all: Vec<_> = self.places.iter().collect();
        all.sort_by_key(|(key, _)| *key);
        all
    }
}

/// The value that the `put` at this place stored.
pub(crate) fn value_at<D: Disk>(journal: &Journal<D>, place: u64) -> Result<Vec<u8>, Error> {
    match Entry::from_bytes(&journal.get(place)?) {
        Some((_, Entry::Put(_, value) | Entry::PutUntil(_, value, _))) => Ok(value.to_vec()),
        _ => Err(damaged("a write isn't what it was")),
    }
}
