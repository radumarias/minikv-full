//! What a node has on its disk: its log and what it promised to the others. All of it is in a store of its own, so what that
//! promises for a loss of power, a full disk and damage holds here too.
//!
//! The store holds `s` with the state, `d` with the place up to which everything is decided (8 bytes, little endian), `l` with the
//! list of addresses, and for each write in the log `w` and its place (8 bytes,
//! the largest first) with the bytes of the write. If they don't fit into one value, the rest is under `x` and the place.
//!
//! The bytes of a write: the term (8, little endian), what it is (1), the length of the key (2), the key, the value. In front of a value
//! with a time stands the moment of its end (8).

use super::messages::{numbers, End, Mark};
use super::table::{Step, Table};
use crate::checksum::checksum;
use crate::store::{Change, Disk, Error, Store, Write, DATA, MAX_VALUE};
use std::io;
use std::sync::mpsc::sync_channel;

/// What a write in the log says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Entry<'a> {
    /// A term began. The number is a random one, so that two groups never have the same history.
    Begin(u64),
    Put(&'a [u8], &'a [u8]),
    Del(&'a [u8]),
    /// The value counts until this moment, in milliseconds since the start of 1970.
    PutUntil(&'a [u8], &'a [u8], u64),
    /// The one that led found that the time of this key was over, and from here on it is over for everybody.
    Ended(&'a [u8]),
}

impl Entry<'_> {
    pub(crate) fn to_bytes(self, term: u64) -> Vec<u8> {
        let (what, key, number, value) = match self {
            Entry::Begin(number) => (0, &b""[..], Some(number), &b""[..]),
            Entry::Put(key, value) => (1, key, None, value),
            Entry::Del(key) => (2, key, None, &b""[..]),
            Entry::PutUntil(key, value, end) => (3, key, Some(end), value),
            Entry::Ended(key) => (4, key, None, &b""[..]),
        };
        let number = number.map(u64::to_le_bytes);
        [&term.to_le_bytes()[..], &[what], &(key.len() as u16).to_le_bytes(), key, number.as_ref().map_or(&[], |n| &n[..]), value].concat()
    }

    fn from_parts<'a>(what: u8, key: &'a [u8], mut value: &'a [u8]) -> Option<Entry<'a>> {
        // These have a number in front of the value.
        let number = if matches!(what, 0 | 3) { numbers(&mut value, 1)?[0] } else { 0 };
        Some(match what {
            0 => Entry::Begin(number),
            1 => Entry::Put(key, value),
            2 => Entry::Del(key),
            3 => Entry::PutUntil(key, value, number),
            4 => Entry::Ended(key),
            _ => return None,
        })
    }

    fn has_time(&self) -> bool {
        matches!(self, Entry::PutUntil(..))
    }

    /// The term and what it says, or nothing if no node has written this.
    pub(crate) fn from_bytes(mut bytes: &[u8]) -> Option<(u64, Entry<'_>)> {
        let term = numbers(&mut bytes, 1)?[0];
        let (what, rest) = bytes.split_first()?;
        let (len, rest) = rest.split_first_chunk::<2>()?;
        let (key, value) = rest.split_at_checked(u16::from_le_bytes(*len) as usize)?;
        Some((term, Entry::from_parts(*what, key, value)?))
    }
}

/// What a node must not forget, beside its log.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct State {
    pub id: usize,
    pub count: usize,
    /// It may vote. A node with an empty folder asks the others before that.
    pub joined: bool,
    /// One bit for each node that somebody has seen as a part of the group.
    pub met: u64,
    pub term: u64,
    /// For whom it voted in this term.
    pub voted: Option<usize>,
    /// It helps nobody whose log ends before that.
    pub floor: End,
}

impl State {
    fn to_bytes(&self) -> Vec<u8> {
        let voted = self.voted.map_or(u64::MAX, |id| id as u64);
        let numbers =
            [1, self.id as u64, self.count as u64, u64::from(self.joined), self.met, self.term, voted, self.floor.term, self.floor.place];
        numbers.iter().flat_map(|n| n.to_le_bytes()).collect()
    }

    fn from_bytes(mut bytes: &[u8]) -> Option<State> {
        // The first number is the version of all this.
        let &[1, id, count, joined, met, term, voted, last, floor] = &numbers(&mut bytes, 9)?[..] else { return None };
        Some(State {
            id: id as usize,
            count: count as usize,
            joined: joined == 1,
            met,
            term,
            voted: (voted != u64::MAX).then_some(voted as usize),
            floor: End { term: last, place: floor },
        })
    }
}

/// The log and the state. Changes are safe only after `save`.
pub(crate) struct Journal<D: Disk> {
    store: Store<D>,
    pub state: State,
    saved: Option<State>,
    /// Everything up to here is decided.
    pub decided: u64,
    /// The same, as the disk knows it.
    noted: u64,
    list: Vec<u8>,
    /// For each write its term, and the checksum of everything up to it.
    ends: Vec<(u64, u64)>,
    /// A write with a time was in the log. As long as there was none, nobody has to look whether a key has ended.
    pub has_times: bool,
    /// What `save` has to write.
    changes: Vec<Write>,
    /// Where in `changes` each of the last writes of the log stands that aren't saved yet.
    fresh: Vec<usize>,
}

fn key(what: u8, place: u64) -> Vec<u8> {
    [&[what][..], &place.to_be_bytes()].concat()
}

fn put(key: Vec<u8>, value: Vec<u8>) -> Write {
    Write::Plain(Change::Put(key, value))
}

pub(crate) fn damaged(what: &str) -> Error {
    Error::Damaged(format!("{DATA} is damaged: {what}"))
}

fn refused(what: String) -> Error {
    Error::Io(io::Error::other(what))
}

/// Nothing in a new folder.
fn read_state<D: Disk>(store: &Store<D>) -> Result<Option<State>, Error> {
    match store.get(b"s")?.map(|bytes| State::from_bytes(&bytes)) {
        Some(Some(state)) => Ok(Some(state)),
        Some(None) => Err(damaged("the state of the node can't be read")),
        None if store.number() == 0 => Ok(None),
        None => Err(damaged("the state of the node isn't there")),
    }
}

fn read_decided<D: Disk>(store: &Store<D>) -> Result<u64, Error> {
    let bytes = store.get(b"d")?.unwrap_or(vec![0; 8]);
    let place = bytes.try_into().map_err(|_| damaged("nobody can read what is decided"))?;
    Ok(u64::from_le_bytes(place))
}

impl<D: Disk> Journal<D> {
    /// What this node has, and the table of what is decided. Changes no file.
    // rule: N10 v1, N11 v1
    pub(crate) fn open(disk: D, id: usize, count: usize, list: &[u8]) -> Result<(Self, Table), Error> {
        let (mut journal, table) = Journal::read(disk)?;
        if journal.saved.is_none() {
            (journal.state.id, journal.state.count, journal.list) = (id, count, list.to_vec());
        }
        let State { id: old_id, count: old_count, .. } = journal.state;
        if (old_id, old_count) != (id, count) {
            return Err(refused(format!("the folder belongs to node {old_id} of {old_count}, and this is node {id} of {count}")));
        }
        if journal.list != list {
            let old = String::from_utf8_lossy(&journal.list);
            return Err(refused(format!("the node was started with another list before: {old}")));
        }
        Ok((journal, table))
    }

    /// The same for somebody who only looks. In a new folder the state is one of nobody.
    // rule: N11 v1
    pub(crate) fn read(disk: D) -> Result<(Self, Table), Error> {
        let store = Store::open(disk)?;
        let saved = read_state(&store)?;
        let new = State { id: 0, count: 0, joined: false, met: 0, term: 0, voted: None, floor: End::default() };
        let decided = read_decided(&store)?;
        let list = store.get(b"l")?.unwrap_or_default();
        let mut journal = Journal { store, state: saved.clone().unwrap_or(new), saved, decided, noted: decided, list, ends: vec![], has_times: false, changes: vec![], fresh: vec![] };
        let table = journal.read_writes()?;
        if table.done < journal.decided {
            return Err(damaged("writes are missing"));
        }
        Ok((journal, table))
    }

    /// Goes through all writes once, in their order. There can be very many, so another thread makes the table meanwhile.
    // rule: N5 v2
    fn read_writes(&mut self) -> Result<Table, Error> {
        let (sender, pieces) = sync_channel::<Vec<Step>>(8);
        let writes = self.decided;
        let table = std::thread::spawn(move || {
            let mut table = Table::with_room(writes as usize);
            pieces.into_iter().flatten().for_each(|step| table.take(step));
            table
        });
        let walked = self.walk(|steps| drop(sender.send(steps)));
        drop(sender);
        let table = table.join().map_err(|_| damaged("a write can't be read"));
        (self.ends, self.has_times) = walked?;
        table
    }

    /// Checks all writes, returns the end after each and whether one has a time, and hands on what is decided, in pieces.
    // rule: N11 v1
    fn walk(&self, hand_on: impl Fn(Vec<Step>)) -> Result<(Vec<(u64, u64)>, bool), Error> {
        let (mut ends, mut sum, mut steps, mut has_times) = (vec![], 0, vec![], false);
        self.store.show_from(b"w", |name, bytes| {
            let place = ends.len() as u64 + 1;
            let Some(found) = name.strip_prefix(b"w") else { return Ok(false) };
            if found != place.to_be_bytes() {
                return Err(damaged("a write is missing"));
            }
            let whole = if bytes.len() == MAX_VALUE { self.find(place)?.unwrap_or_default() } else { vec![] };
            let bytes = if whole.is_empty() { bytes } else { &whole };
            let (term, entry) = Entry::from_bytes(bytes).ok_or_else(|| damaged("a write can't be read"))?;
            sum = checksum(sum, bytes);
            ends.push((term, sum));
            has_times |= entry.has_time();
            if place <= self.decided {
                steps.push(entry.into());
            }
            if steps.len() >= 4096 {
                hand_on(std::mem::take(&mut steps));
            }
            Ok(true)
        })?;
        hand_on(steps);
        Ok((ends, has_times))
    }

    /// Notes the end of the log after this write.
    fn count(&mut self, bytes: &[u8]) -> Option<()> {
        let (term, entry) = Entry::from_bytes(bytes)?;
        self.has_times |= entry.has_time();
        let sum = checksum(self.mark(self.last()).sum, bytes);
        self.ends.push((term, sum));
        Some(())
    }

    /// What the clock of this computer says. Only ends of keys go by it.
    // rule: N14 v1
    pub(crate) fn clock(&self) -> u64 {
        self.store.clock()
    }

    /// The place of the last write. The first one has place 1.
    pub(crate) fn last(&self) -> u64 {
        self.ends.len() as u64
    }

    pub(crate) fn mark(&self, place: u64) -> Mark {
        Mark { place, sum: if place == 0 { 0 } else { self.ends[place as usize - 1].1 } }
    }

    /// The term of a write, or 0 for the place before the first one.
    pub(crate) fn term_at(&self, place: u64) -> u64 {
        if place == 0 { 0 } else { self.ends[place as usize - 1].0 }
    }

    pub(crate) fn end(&self) -> End {
        End { term: self.term_at(self.last()), place: self.last() }
    }

    /// How far this node promised to hold everything.
    // rule: N7 v1
    pub(crate) fn promised(&self) -> End {
        self.end().max(self.state.floor)
    }

    /// The bytes of a write in the log.
    // rule: N11 v1
    pub(crate) fn get(&self, place: u64) -> Result<Vec<u8>, Error> {
        self.find(place)?.ok_or_else(|| damaged("a write is missing"))
    }

    fn find(&self, place: u64) -> Result<Option<Vec<u8>>, Error> {
        if let Some(n) = place.checked_sub(self.last_saved() + 1) {
            return Ok(self.find_fresh(n as usize));
        }
        let Some(mut bytes) = self.store.get(&key(b'w', place))? else { return Ok(None) };
        if bytes.len() == MAX_VALUE {
            bytes.extend(self.store.get(&key(b'x', place))?.ok_or_else(|| damaged("a part of a write is missing"))?);
        }
        Ok(Some(bytes))
    }

    /// The place of the last write that is saved as it is in the log now.
    fn last_saved(&self) -> u64 {
        self.last() - self.fresh.len() as u64
    }

    /// The bytes of a write that `save` still has to write.
    fn find_fresh(&self, n: usize) -> Option<Vec<u8>> {
        let part = |at: usize| if let Write::Plain(Change::Put(_, bytes)) = &self.changes[at] { &bytes[..] } else { &[] };
        let at = *self.fresh.get(n)?;
        let first = part(at);
        // The rest of a long one stands in front of it.
        Some(if first.len() == MAX_VALUE { [first, part(at - 1)].concat() } else { first.to_vec() })
    }

    /// Adds a write. False if these bytes are none.
    pub(crate) fn add(&mut self, mut bytes: Vec<u8>) -> bool {
        if self.count(&bytes).is_none() {
            return false;
        }
        let place = self.last();
        if bytes.len() >= MAX_VALUE {
            self.changes.push(put(key(b'x', place), bytes.split_off(MAX_VALUE)));
        }
        self.fresh.push(self.changes.len());
        self.changes.push(put(key(b'w', place), bytes));
        true
    }

    /// Takes away everything behind this place.
    pub(crate) fn cut(&mut self, place: u64) {
        for gone in place + 1..=self.last() {
            self.changes.extend(b"wx".map(|what| Write::Plain(Change::Del(key(what, gone)))));
        }
        self.fresh.truncate(place.saturating_sub(self.last_saved()) as usize);
        self.ends.truncate(place as usize);
    }

    /// Up to where the disk knows everything to be decided.
    pub(crate) fn noted(&self) -> u64 {
        self.noted
    }

    /// Whether the disk has to know the state now. It needn't yet if this node only met somebody, and `may_wait` says so.
    fn is_state_changed(&self, may_wait: bool) -> bool {
        let same = |saved: &State| if may_wait { State { met: saved.met, ..self.state.clone() } == *saved } else { self.state == *saved };
        !self.saved.as_ref().is_some_and(same)
    }

    /// Makes everything safe that others will rely on, all of it or nothing.
    // rule: N1 v2, N7 v1, N11 v1
    pub(crate) fn save(&mut self, may_wait: bool) -> Result<(), Error> {
        if self.saved.is_none() {
            self.changes.push(put(b"l".to_vec(), self.list.clone()));
        }
        if self.noted != self.decided {
            self.changes.push(put(b"d".to_vec(), self.decided.to_le_bytes().to_vec()));
        }
        let may_wait = may_wait && self.changes.is_empty();
        if self.is_state_changed(may_wait) {
            self.changes.push(put(b"s".to_vec(), self.state.to_bytes()));
            self.saved = Some(self.state.clone());
        }
        if !self.changes.is_empty() {
            self.store.write_batch(&std::mem::take(&mut self.changes))?;
            self.fresh.clear();
        }
        self.noted = self.decided;
        Ok(())
    }

    /// Looks whether the files are still the ones that this node has written.
    // rule: N11 v1
    pub(crate) fn check(&mut self) -> Result<(), Error> {
        let before = self.store.number();
        self.store.refresh()?;
        if self.store.number() != before {
            return Err(damaged("it is gone, or somebody else has changed it"));
        }
        Ok(())
    }
}
