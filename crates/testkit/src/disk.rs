//! A disk in memory with the promises of `Disk` in the contract, and not one more.
//!
//! For each file it knows what a program reads now, what is safe, and which bytes are neither old nor new for sure.
//! After a loss of power each of those is old, new or garbage. A `sync` that fails keeps them unsure, and a later
//! one doesn't help them: only writing them again does.

use crate::Random;
use minikv::store::Disk;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Error, ErrorKind, Result};
use std::rc::Rc;

/// What goes wrong at one call that changes something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault {
    /// This call fails, and the ones after it work.
    Once,
    /// This call and all after it fail, and what waited for a `sync` is lost for good if the power goes.
    Broken,
    /// Nothing of this call but a part of a write happens, and nothing after it: `kill -9`.
    Killed,
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Safe,
    /// Written, and the next `sync` that goes well makes it safe.
    Waiting,
    /// Written, and then a `sync` failed.
    Lost,
}

#[derive(Clone, Default)]
struct File {
    now: Vec<u8>,
    /// What is on the disk for sure. Only right where `state` says `Safe`.
    old: Vec<u8>,
    state: Vec<State>,
    /// The length may be anything from the shortest to the longest since the last good `sync`.
    lengths: (usize, usize),
}

impl File {
    fn mark(&mut self, from: usize, to: usize) {
        if self.state.len() < to {
            self.state.resize(to, State::Safe);
        }
        self.state[from..to].fill(State::Waiting);
        self.lengths = (self.lengths.0.min(self.now.len()), self.lengths.1.max(self.now.len()));
    }

    fn write(&mut self, at: usize, bytes: &[u8]) {
        let before = self.now.len();
        self.now.resize(before.max(at + bytes.len()), 0);
        self.now[at..at + bytes.len()].copy_from_slice(bytes);
        self.mark(at.min(before), at + bytes.len());
    }

    fn cut(&mut self, len: usize) {
        let before = self.now.len();
        self.now.resize(len, 0);
        self.mark(len.min(before), len.max(before));
    }

    fn sync(&mut self) {
        let old = std::mem::replace(&mut self.old, self.now.clone());
        if !self.state.iter().take(self.now.len()).any(|s| *s == State::Lost) {
            self.state.clear();
            self.lengths = (self.now.len(), self.now.len());
            return;
        }
        for (at, state) in self.state.iter_mut().enumerate() {
            match state {
                State::Waiting => *state = State::Safe,
                State::Lost if at < self.old.len() => self.old[at] = old.get(at).copied().unwrap_or(0),
                _ => {}
            }
        }
    }

    fn sync_failed(&mut self) {
        self.state.iter_mut().filter(|s| **s == State::Waiting).for_each(|s| *s = State::Lost);
    }

    fn after_power_loss(&self, random: &mut Random) -> File {
        let len = self.lengths.0 + random.below((self.lengths.1 - self.lengths.0 + 1) as u64) as usize;
        let len = [len, self.lengths.0, self.lengths.1, self.now.len()][random.below(4) as usize];
        let mut bytes = vec![0; len];
        let how = random.below(5);
        let mut piece = 0;
        for (at, byte) in bytes.iter_mut().enumerate() {
            if at % 512 == 0 {
                piece = random.below(3);
            }
            let old = self.old.get(at).copied().unwrap_or(0);
            let new = self.now.get(at).copied().unwrap_or(0);
            let unsure = self.state.get(at).is_some_and(|s| *s != State::Safe);
            *byte = match (unsure, how) {
                (false, _) => old,
                (true, 0) => old,
                (true, 1) => new,
                (true, 2) => [old, new, random.number() as u8][piece as usize],
                (true, 3) => [old, new, random.number() as u8][random.below(3) as usize],
                (true, _) => [old, new, 0][piece as usize],
            };
        }
        File { old: bytes.clone(), state: vec![], lengths: (len, len), now: bytes }
    }
}

type Names = BTreeMap<String, usize>;

#[derive(Default)]
struct Inside {
    files: Vec<File>,
    names: Names,
    safe_names: Names,
    calls: u64,
    fault: Option<(u64, Fault)>,
    /// A call that failed at least once.
    failed: bool,
    /// Milliseconds since `START`.
    clock: u64,
    /// The most bytes that all files together had at any moment.
    most: usize,
    /// A write fails if all files together would have more bytes than that.
    room: Option<usize>,
}

/// What the clock says at first, in milliseconds since 1970.
const START: u64 = 1_800_000_000_000;

/// Every clone is the same disk.
#[derive(Clone, Default)]
pub struct SimDisk(Rc<RefCell<Inside>>);

impl SimDisk {
    /// How many calls that change or sync something were made so far.
    pub fn calls(&self) -> u64 {
        self.0.borrow().calls
    }

    /// Lets the call with this number fail, counted as `calls` does.
    pub fn fail_at(&self, call: u64, fault: Fault) {
        self.0.borrow_mut().fault = Some((call, fault));
    }

    /// Whether a call has failed since the last repair.
    pub fn has_failed(&self) -> bool {
        self.0.borrow().failed
    }

    /// The disk works again. Says whether anything had failed.
    pub fn repair(&self) -> bool {
        let mut inside = self.0.borrow_mut();
        inside.fault = None;
        std::mem::take(&mut inside.failed)
    }

    /// The power goes and comes back.
    pub fn lose_power(&self, random: &mut Random) {
        let mut inside = self.0.borrow_mut();
        let all: Vec<String> = inside.names.keys().chain(inside.safe_names.keys()).cloned().collect();
        let mut names = Names::new();
        for name in all {
            let from = if random.one_in(2) { &inside.names } else { &inside.safe_names };
            if let Some(file) = from.get(&name) {
                names.insert(name, *file);
            }
        }
        inside.files = inside.files.iter().map(|f| f.after_power_loss(random)).collect();
        inside.names = names.clone();
        inside.safe_names = names;
    }

    /// How many bytes all files together have.
    pub fn size(&self) -> usize {
        self.0.borrow().size()
    }

    /// The most that `size` was at any moment since the last time somebody asked.
    pub fn take_most(&self) -> usize {
        let mut inside = self.0.borrow_mut();
        let now = inside.size();
        std::mem::replace(&mut inside.most, now).max(now)
    }

    /// From now on there is room for so many bytes, or for any number of them.
    pub fn set_room(&self, room: Option<usize>) {
        self.0.borrow_mut().room = room;
    }

    /// The clock goes on. Nothing else moves it.
    pub fn wait(&self, milliseconds: u64) {
        self.0.borrow_mut().clock += milliseconds;
    }

    /// Somebody sets the clock, and it says that many milliseconds more than at first.
    pub fn set_clock(&self, milliseconds: u64) {
        self.0.borrow_mut().clock = milliseconds;
    }

    /// What `set_clock` would have to say for the present time.
    pub fn clock(&self) -> u64 {
        self.0.borrow().clock
    }

    /// The bytes of a file as a program sees them now.
    pub fn bytes(&self, name: &str) -> Option<Vec<u8>> {
        let inside = self.0.borrow();
        inside.names.get(name).map(|f| inside.files[*f].now.clone())
    }

    /// Replaces a file from outside, or takes it away.
    pub fn damage(&self, name: &str, bytes: Option<Vec<u8>>) {
        let mut inside = self.0.borrow_mut();
        inside.names.remove(name);
        if let Some(now) = bytes {
            let file = File { old: now.clone(), state: vec![], lengths: (now.len(), now.len()), now };
            inside.files.push(file);
            let id = inside.files.len() - 1;
            inside.names.insert(name.into(), id);
        }
        inside.safe_names = inside.names.clone();
    }

    /// All files there are, to see that nothing changed.
    pub fn everything(&self) -> BTreeMap<String, Vec<u8>> {
        let inside = self.0.borrow();
        inside.names.iter().map(|(n, f)| (n.clone(), inside.files[*f].now.clone())).collect()
    }
}

impl Inside {
    /// Counts the call. True if it has to fail.
    fn fails(&mut self) -> bool {
        self.calls += 1;
        let fails = match self.fault {
            Some((at, Fault::Once)) => self.calls == at,
            Some((at, _)) => self.calls >= at,
            None => false,
        };
        self.failed |= fails;
        fails
    }

    fn size(&self) -> usize {
        // A file with two names takes its room once.
        self.names.values().collect::<BTreeSet<_>>().into_iter().map(|id| self.files[*id].now.len()).sum()
    }

    fn file(&mut self, name: &str) -> Result<&mut File> {
        let id = *self.names.get(name).ok_or(ErrorKind::NotFound)?;
        Ok(&mut self.files[id])
    }
}

fn failure() -> Error {
    Error::other("the disk failed on purpose")
}

impl Disk for SimDisk {
    fn len(&self, name: &str) -> Result<Option<u64>> {
        let inside = self.0.borrow();
        Ok(inside.names.get(name).map(|f| inside.files[*f].now.len() as u64))
    }

    fn read(&self, name: &str, at: u64, into: &mut [u8]) -> Result<usize> {
        let mut inside = self.0.borrow_mut();
        let now = &inside.file(name)?.now;
        let from = now.get(at as usize..).unwrap_or(&[]);
        // Never more than 5000 bytes at once, because a disk may give less than it was asked for.
        let n = from.len().min(into.len()).min(5000);
        into[..n].copy_from_slice(&from[..n]);
        Ok(n)
    }

    fn write(&mut self, name: &str, at: u64, bytes: &[u8]) -> Result<()> {
        let mut inside = self.0.borrow_mut();
        let fails = inside.fails();
        if fails && inside.calls.is_multiple_of(3) {
            return Err(failure());
        }
        if !inside.names.contains_key(name) {
            inside.files.push(File::default());
            let id = inside.files.len() - 1;
            inside.names.insert(name.into(), id);
        }
        let before = inside.file(name)?.now.len();
        let more = (at as usize + bytes.len()).saturating_sub(before);
        if inside.room.is_some_and(|room| inside.size() + more > room) {
            return Err(ErrorKind::StorageFull.into());
        }
        // A write that fails has written a part.
        let part = if fails { bytes.len() / 2 } else { bytes.len() };
        inside.file(name)?.write(at as usize, &bytes[..part]);
        inside.most = inside.most.max(inside.size());
        if fails { Err(failure()) } else { Ok(()) }
    }

    fn cut(&mut self, name: &str, len: u64) -> Result<()> {
        let mut inside = self.0.borrow_mut();
        if inside.fails() {
            return Err(failure());
        }
        inside.file(name)?.cut(len as usize);
        Ok(())
    }

    fn sync(&mut self, name: &str) -> Result<()> {
        let mut inside = self.0.borrow_mut();
        let stopped = matches!(inside.fault, Some((_, Fault::Killed)));
        let fails = inside.fails();
        let file = inside.file(name)?;
        match (fails, stopped) {
            (false, _) => file.sync(),
            // The disk refused, and the system takes the bytes for done.
            (true, false) => file.sync_failed(),
            // The program was killed before it could ask.
            (true, true) => {}
        }
        if fails { Err(failure()) } else { Ok(()) }
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        let mut inside = self.0.borrow_mut();
        if inside.fails() {
            return Err(failure());
        }
        let id = inside.names.remove(from).ok_or(ErrorKind::NotFound)?;
        inside.names.insert(to.into(), id);
        Ok(())
    }

    fn link(&mut self, name: &str, second: &str) -> Result<()> {
        let mut inside = self.0.borrow_mut();
        if inside.fails() {
            return Err(failure());
        }
        if inside.names.contains_key(second) {
            return Err(ErrorKind::AlreadyExists.into());
        }
        let id = *inside.names.get(name).ok_or(ErrorKind::NotFound)?;
        inside.names.insert(second.into(), id);
        Ok(())
    }

    fn remove(&mut self, name: &str) -> Result<()> {
        let mut inside = self.0.borrow_mut();
        if inside.fails() {
            return Err(failure());
        }
        inside.names.remove(name).ok_or(ErrorKind::NotFound)?;
        Ok(())
    }

    fn sync_folder(&mut self) -> Result<()> {
        let mut inside = self.0.borrow_mut();
        if inside.fails() {
            return Err(failure());
        }
        inside.safe_names = inside.names.clone();
        Ok(())
    }

    fn now(&self) -> u64 {
        START + self.0.borrow().clock
    }
}
