//! A stub: a node that does nothing.

use crate::store::{Disk, Error};

/// The most nodes that a group can have.
pub const MAX_NODES: usize = 7;

/// Something that has to go out now.
#[derive(Debug)]
pub enum Out {
    /// These bytes go to the node with this ID.
    Send(usize, Vec<u8>),
    /// The answer to the line with this number.
    Answer(u64, Vec<u8>),
}

/// One node of a group.
pub struct Node<D: Disk> {
    _disk: D,
}

impl<D: Disk> Node<D> {
    pub fn open(disk: D, _id: usize, _count: usize, _seed: u64) -> Result<Self, Error> {
        Ok(Node { _disk: disk })
    }

    pub fn line(&mut self, _number: u64, _line: &[u8]) {}

    pub fn message(&mut self, _from: usize, _bytes: &[u8]) {}

    pub fn work(&mut self, _now: u64) -> Result<Vec<Out>, Error> {
        Ok(vec![])
    }
}
