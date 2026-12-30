//! What a store keeps in memory: for each key, where its value stands and when it ends.

use crate::layout::{Entry, Place};
use std::collections::BTreeMap;
use std::ops::Bound;

#[derive(Clone, Debug, Default)]
pub(crate) struct Index {
    places: BTreeMap<Vec<u8>, Place>,
    /// No key ends before this moment. Nothing if none ends at all.
    first_end: Option<u64>,
    /// How many bytes the records of all these values have together.
    bytes: u64,
}

impl Index {
    /// Where the value of this key stands from now on, or nothing if the key is gone.
    pub(crate) fn set(&mut self, key: &[u8], place: Option<Place>) {
        let old = match place {
            Some(new) => {
                self.first_end = self.first_end.into_iter().chain(new.end).min();
                self.bytes += new.len as u64;
                self.places.insert(key.to_vec(), new)
            }
            None => self.places.remove(key),
        };
        self.bytes -= old.map_or(0, |place| place.len as u64);
    }

    /// How many bytes the records of all values would have after these entries, one for each key.
    // rule: S18 v1
    pub(crate) fn bytes_with(&self, latest: &BTreeMap<&[u8], Entry>) -> u64 {
        let old: u64 = latest.keys().filter_map(|key| self.places.get(*key)).map(|place| place.len as u64).sum();
        let new: u64 = latest.values().filter(|entry| entry.value.is_some()).map(Entry::len).sum();
        self.bytes - old + new
    }

    pub(crate) fn get(&self, key: &[u8]) -> Option<Place> {
        self.places.get(key).copied()
    }

    /// Sorted by the bytes of the keys.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&Vec<u8>, &Place)> {
        self.places.iter()
    }

    /// The same from this key on.
    pub(crate) fn from(&self, first: &[u8]) -> impl Iterator<Item = (&Vec<u8>, &Place)> {
        self.places.range::<[u8], _>((Bound::Included(first), Bound::Unbounded))
    }

    /// Takes away what has ended by now. An older value of such a key isn't here any more, so it can't come back.
    // rule: S14 v1
    pub(crate) fn forget_ended(&mut self, now: u64) {
        if self.first_end.is_some_and(|end| end <= now) {
            self.places.retain(|_, place| place.end.is_none_or(|end| end > now));
            self.first_end = self.places.values().filter_map(|place| place.end).min();
            self.bytes = self.places.values().map(|place| place.len as u64).sum();
        }
    }
}
