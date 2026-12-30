//! What a node that was stopped knows, for `get` and `scan` on its folder.

use super::journal::{damaged, Entry, Journal};
use super::table::{value_at, Table};
use crate::store::{Disk, Error};

pub(crate) struct Known<D: Disk> {
    journal: Journal<D>,
    table: Table,
}

impl<D: Disk> Known<D> {
    /// Changes no file. The clock of this computer says which keys have ended by now.
    // rule: N9 v4, N11 v1, N14 v1
    pub(crate) fn open(disk: D) -> Result<Self, Error> {
        let (journal, mut table) = Journal::read(disk)?;
        table.forget_ended(journal.clock());
        Ok(Known { journal, table })
    }

    /// Whether clients sent writes that this node has, and it doesn't know whether more than half have them.
    // rule: N9 v4
    pub(crate) fn has_newer(&self) -> Result<bool, Error> {
        for place in self.table.done + 1..=self.journal.last() {
            let bytes = self.journal.get(place)?;
            let (_, entry) = Entry::from_bytes(&bytes).ok_or_else(|| damaged("a write can't be read"))?;
            if !matches!(entry, Entry::Begin(_) | Entry::Ended(_)) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    // rule: N9 v4
    pub(crate) fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>, Error> {
        self.table.place(key).map(|place| value_at(&self.journal, place)).transpose()
    }

    // rule: N9 v4
    pub(crate) fn keys(&self) -> Vec<Vec<u8>> {
        self.table.keys().into_iter().cloned().collect()
    }
}
