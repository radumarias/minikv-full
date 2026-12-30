//! What a store keeps in memory: for each key, where its value stands and when it ends.

use crate::layout::Place;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub(crate) struct Index {
    places: BTreeMap<Vec<u8>, Place>,
    /// No key ends before this moment. Nothing if none ends at all.
    first_end: Option<u64>,
}

impl Index {
    pub(crate) fn insert(&mut self, key: Vec<u8>, place: Place) {
        self.first_end = self.first_end.into_iter().chain(place.end).min();
        self.places.insert(key, place);
    }

    pub(crate) fn remove(&mut self, key: &[u8]) {
        self.places.remove(key);
    }

    pub(crate) fn get(&self, key: &[u8]) -> Option<Place> {
        self.places.get(key).copied()
    }

    /// Sorted by the bytes of the keys.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&Vec<u8>, &Place)> {
        self.places.iter()
    }

    /// Takes away what has ended by now. An older value of such a key isn't here any more, so it can't come back.
    // rule: S14 v1
    pub(crate) fn forget_ended(&mut self, now: u64) {
        if self.first_end.is_some_and(|end| end <= now) {
            self.places.retain(|_, place| place.end.is_none_or(|end| end > now));
            self.first_end = self.places.values().filter_map(|place| place.end).min();
        }
    }
}
