//! What a node that was stopped knows, for `get` and `scan` on its folder.

use super::journal::{damaged, Entry, Journal};
use super::table::{value_at, Table};
use crate::store::{Disk, Error};
use std::fs::File;

pub(crate) struct Known<D: Disk> {
    journal: Journal<D>,
    table: Table,
    /// No node can start as long as this is held.
    _held: Option<File>,
}

impl<D: Disk> Known<D> {
    /// Changes no file.
    // rule: N9 v1, N11 v1
    pub(crate) fn open(disk: D, held: Option<File>) -> Result<Self, Error> {
        let (journal, table) = Journal::read(disk)?;
        Ok(Known { journal, table, _held: held })
    }

    /// Whether clients sent writes that this node has, and it doesn't know whether more than half have them.
    // rule: N9 v1
    pub(crate) fn has_newer(&self) -> Result<bool, Error> {
        for place in self.table.done + 1..=self.journal.last() {
            let bytes = self.journal.get(place)?;
            let (_, entry) = Entry::from_bytes(&bytes).ok_or_else(|| damaged("a write can't be read"))?;
            if !matches!(entry, Entry::Begin(_)) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    // rule: N9 v1
    pub(crate) fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>, Error> {
        self.table.place(key).map(|place| value_at(&self.journal, place)).transpose()
    }

    // rule: N9 v1
    pub(crate) fn keys(&self) -> Vec<Vec<u8>> {
        self.table.keys().into_iter().cloned().collect()
    }
}
