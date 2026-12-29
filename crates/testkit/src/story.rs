//! A story is a chain of writes, kills, errors and losses of power that comes from one seed. After each blow the
//! store has to be what the contract says.

use crate::{Fault, Random, SimDisk};
use minikv::store::{Change, Error, Store};
use std::collections::BTreeMap;

/// What happened in a story.
#[derive(Debug, Default, Clone, Copy)]
pub struct Told {
    pub writes: u64,
    pub kills: u64,
    pub errors: u64,
    pub power_losses: u64,
    /// The store said "damaged" after an error of the disk and a loss of power. Allowed, but it should be rare.
    pub doubts: u64,
}

struct Story {
    disk: SimDisk,
    random: Random,
    /// Every write that may be there, in order.
    history: Vec<Change>,
    /// As many of them got their `ok`, so they have to be there.
    safe: usize,
    /// As many were seen in the store. They have to stay too, unless the disk has an error: a write that never got its
    /// `ok` may go then, says the contract under "Out of scope".
    shown: usize,
    /// The disk had an error, and nothing got its `ok` since then.
    doubt: bool,
    told: Told,
    wrong: Option<String>,
}

/// What the first writes leave behind.
fn after(writes: &[Change]) -> BTreeMap<Vec<u8>, Vec<u8>> {
    let mut all = BTreeMap::new();
    for change in writes {
        match change {
            Change::Put(k, v) => all.insert(k.clone(), v.clone()),
            Change::Del(k) => all.remove(k),
        };
    }
    all
}

/// Tells the story of this seed. The error says what was wrong with the store.
// rule: S1 v1, S2 v1, S3 v1, S6 v1, S12 v1
pub fn story(seed: u64) -> Result<Told, String> {
    let mut story = Story {
        disk: SimDisk::default(),
        random: Random::new(seed),
        history: vec![],
        safe: 0,
        shown: 0,
        doubt: false,
        told: Told::default(),
        wrong: None,
    };
    for _ in 0..8 {
        let fault = story.session()?;
        if !story.aftermath(fault)? {
            break;
        }
    }
    Ok(story.told)
}

impl Story {
    /// One program works on the store until it ends or something hits it.
    fn session(&mut self) -> Result<Fault, String> {
        let fault = [Fault::Once, Fault::Broken, Fault::Killed, Fault::Killed][self.random.below(4) as usize];
        self.disk.fail_at(self.disk.calls() + 1 + self.random.below(25), fault);
        if let Err(e) = self.work() {
            if !matches!(e, Error::Io(_)) {
                return Err(format!("said {e} where only the disk failed"));
            }
        }
        self.wrong.take().map_or(Ok(fault), Err)
    }

    fn work(&mut self) -> Result<(), Error> {
        let mut store = Store::open(self.disk.clone())?;
        for _ in 0..1 + self.random.below(4) {
            match self.random.below(6) {
                0 => {
                    store.compact()?;
                }
                1 => store.refresh()?,
                _ => self.write(&mut store)?,
            }
        }
        Ok(())
    }

    fn write(&mut self, store: &mut Store<SimDisk>) -> Result<(), Error> {
        let changes: Vec<Change> = (0..1 + self.random.below(3)).map(|_| self.change()).collect();
        self.history.truncate(store.number() as usize);
        self.history.extend(changes.iter().cloned());
        let number = store.write(&changes)?;
        if number as usize != self.history.len() {
            self.wrong = Some(format!("answered {number} to write number {}", self.history.len()));
        }
        self.told.writes += changes.len() as u64;
        self.safe = number as usize;
        self.shown = self.safe;
        self.doubt = false;
        Ok(())
    }

    fn change(&mut self) -> Change {
        let key = vec![b'a' + self.random.below(4) as u8];
        if self.random.one_in(4) {
            return Change::Del(key);
        }
        let len = [0, 3, 40, 700][self.random.below(4) as usize];
        Change::Put(key, self.random.bytes(len))
    }

    /// The disk works again, perhaps after the power was gone. False if the story ends here.
    fn aftermath(&mut self, fault: Fault) -> Result<bool, String> {
        if self.disk.repair() {
            match fault {
                Fault::Killed => self.told.kills += 1,
                _ => {
                    self.told.errors += 1;
                    self.doubt = true;
                }
            }
        }
        for _ in 0..self.random.below(3) {
            self.look()?;
        }
        if self.random.one_in(2) {
            return Ok(true);
        }
        self.disk.lose_power(&mut self.random);
        self.told.power_losses += 1;
        match self.look() {
            Err(_) if self.doubt && matches!(Store::open(self.disk.clone()), Err(Error::Damaged(_))) => {
                self.told.doubts += 1;
                Ok(false)
            }
            other => other.map(|()| true),
        }
    }

    /// Opens the store and compares it with the history.
    fn look(&mut self) -> Result<(), String> {
        let before = self.disk.everything();
        let store = Store::open(self.disk.clone()).map_err(|e| format!("doesn't open: {e}"))?;
        if self.disk.everything() != before {
            return Err("a look changed a file".into());
        }
        let number = store.number() as usize;
        let least = if self.doubt { self.safe } else { self.safe.max(self.shown) };
        if number < least || number > self.history.len() {
            return Err(format!("has {number} writes, but {least} are safe and {} were made", self.history.len()));
        }
        let found: Result<BTreeMap<_, _>, Error> =
            store.keys().into_iter().map(|k| store.get(&k).map(|v| (k, v.unwrap_or_default()))).collect();
        if found.map_err(|e| e.to_string())? != after(&self.history[..number]) {
            return Err(format!("isn't what the first {number} writes left"));
        }
        self.shown = number;
        Ok(())
    }
}
