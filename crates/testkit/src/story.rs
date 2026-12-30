//! A story is a chain of writes, kills, errors and losses of power that comes from one seed. After each blow the
//! store has to be what the contract says.

use crate::{Fault, Random, SimDisk};
use minikv::store::{Change, Disk, Error, Store, Write};
use std::collections::{BTreeMap, BTreeSet};

/// What happened in a story.
#[derive(Debug, Default, Clone, Copy)]
pub struct Told {
    pub writes: u64,
    pub kills: u64,
    pub errors: u64,
    pub power_losses: u64,
}

struct Story {
    disk: SimDisk,
    random: Random,
    /// Every write that may be there, in order, and what the clock said at that moment.
    history: Vec<(Write, u64)>,
    /// The numbers with which a batch would be there by halves.
    halves: BTreeSet<usize>,
    /// As many of them got their `ok`, so they have to be there.
    safe: usize,
    /// As many were seen in the store. They have to stay too, unless the disk has an error: a write that never got its
    /// `ok` may go then, says the contract under "Out of scope".
    shown: usize,
    /// Values are so large that the store has to tidy.
    large: bool,
    /// The disk had an error, and nothing got its `ok` since then.
    doubt: bool,
    told: Told,
    wrong: Option<String>,
}

/// What the first writes leave behind, and what is still there of it now.
fn after(writes: &[(Write, u64)], now: u64) -> BTreeMap<Vec<u8>, Vec<u8>> {
    let mut all = BTreeMap::new();
    for (write, at) in writes {
        match write {
            Write::Plain(Change::Put(k, v)) => all.insert(k.clone(), (v.clone(), u64::MAX)),
            Write::PutFor(k, v, seconds) => all.insert(k.clone(), (v.clone(), at + seconds * 1000)),
            Write::Plain(Change::Del(k)) => all.remove(k),
        };
    }
    all.into_iter().filter(|(_, (_, end))| *end > now).map(|(k, (v, _))| (k, v)).collect()
}

/// Tells the story of this seed. The error says what was wrong with the store.
// rule: S1 v2, S2 v1, S3 v1, S6 v1, S12 v2, S14 v1, S16 v1, S20 v1
pub fn story(seed: u64) -> Result<Told, String> {
    tell(seed, false)
}

/// The same with values so large that the files get too big again and again.
// rule: S18 v1, S19 v1
pub fn story_of_large_values(seed: u64) -> Result<Told, String> {
    tell(seed, true)
}

fn tell(seed: u64, large: bool) -> Result<Told, String> {
    let mut story = Story {
        disk: SimDisk::default(),
        random: Random::new(seed),
        history: vec![],
        halves: BTreeSet::new(),
        safe: 0,
        shown: 0,
        large,
        doubt: false,
        told: Told::default(),
        wrong: None,
    };
    for _ in 0..8 {
        let fault = story.session()?;
        story.aftermath(fault)?;
    }
    Ok(story.told)
}

impl Story {
    /// One program works on the store until it ends or something hits it.
    fn session(&mut self) -> Result<Fault, String> {
        let fault = [Fault::Once, Fault::Broken, Fault::Killed, Fault::Killed][self.random.below(4) as usize];
        self.disk.fail_at(self.disk.calls() + 1 + self.random.below(25), fault);
        if let Err(e) = self.work() {
            if !matches!(e, Error::Io(_)) || !self.disk.has_failed() {
                return Err(format!("said {e}, and that isn't what happened"));
            }
        }
        self.wrong.take().map_or(Ok(fault), Err)
    }

    fn work(&mut self) -> Result<(), Error> {
        let mut store = Store::open(self.disk.clone())?;
        for _ in 0..1 + self.random.below(4) {
            self.disk.wait(self.random.below(1500));
            match self.random.below(7) {
                0 => {
                    store.compact()?;
                }
                1 => store.refresh()?,
                2 => self.swap(&mut store)?,
                _ => self.write(&mut store)?,
            }
        }
        Ok(())
    }

    fn write(&mut self, store: &mut Store<SimDisk>) -> Result<(), Error> {
        let writes: Vec<Write> = (0..1 + self.random.below(4)).map(|_| self.one()).collect();
        let now = self.disk.now();
        self.forget_what_is_gone(store);
        let begin = self.history.len();
        self.history.extend(writes.iter().map(|w| (w.clone(), now)));
        let number = if self.random.one_in(2) {
            self.halves.extend(begin + 1..self.history.len());
            store.write_batch(&writes)?
        } else {
            store.write_timed(&writes)?
        };
        self.got_ok(number, writes.len());
        Ok(())
    }

    /// Most of the time from the value that is there.
    fn swap(&mut self, store: &mut Store<SimDisk>) -> Result<(), Error> {
        self.forget_what_is_gone(store);
        let (key, now) = (self.key(), self.disk.now());
        let there = after(&self.history, now).remove(&key);
        let old = there.clone().filter(|_| !self.random.one_in(4)).unwrap_or_else(|| self.value());
        let new = self.value();
        if there.is_none_or(|value| value != old) {
            let before = self.disk.everything();
            if store.swap(&key, &old, &new)?.is_some() || self.disk.everything() != before {
                self.wrong = Some("swapped a value that isn't there".into());
            }
            return Ok(());
        }
        self.history.push((Write::Plain(Change::Put(key.clone(), new.clone())), now));
        match store.swap(&key, &old, &new)? {
            Some(number) => self.got_ok(number, 1),
            None => self.wrong = Some("didn't swap a value that is there".into()),
        }
        Ok(())
    }

    /// What isn't in the store now never comes back.
    fn forget_what_is_gone(&mut self, store: &Store<SimDisk>) {
        self.history.truncate(store.number() as usize);
        self.halves.split_off(&self.history.len());
    }

    fn got_ok(&mut self, number: u64, writes: usize) {
        if number as usize != self.history.len() {
            self.wrong = Some(format!("answered {number} to write number {}", self.history.len()));
        }
        self.told.writes += writes as u64;
        self.check_size();
        self.safe = number as usize;
        self.shown = self.safe;
        self.doubt = false;
    }

    /// After an `ok` the files are small, unless the disk failed and so the tidying may have failed.
    fn check_size(&mut self) {
        let there = after(&self.history, self.disk.now());
        let compacted: usize = 8192 + 200 + there.iter().map(|(k, v)| k.len() + v.len() + 23).sum::<usize>();
        let (size, most) = (self.disk.size(), 2 * compacted + 2_000_000);
        if size > most && !self.disk.has_failed() {
            self.wrong = Some(format!("has {size} bytes in its files, and {most} are allowed"));
        }
    }

    fn key(&mut self) -> Vec<u8> {
        vec![b'a' + self.random.below(4) as u8]
    }

    fn value(&mut self) -> Vec<u8> {
        let len = if self.large { [3, 90_000, 400_000, 700_000] } else { [0, 3, 40, 700] }[self.random.below(4) as usize];
        self.random.bytes(len)
    }

    fn one(&mut self) -> Write {
        let key = self.key();
        if self.random.one_in(4) {
            return Write::Plain(Change::Del(key));
        }
        let value = self.value();
        if self.random.one_in(2) {
            return Write::PutFor(key, value, 1 + self.random.below(6));
        }
        Write::Plain(Change::Put(key, value))
    }

    /// The disk works again, perhaps after the power was gone.
    fn aftermath(&mut self, fault: Fault) -> Result<(), String> {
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
            return Ok(());
        }
        self.disk.lose_power(&mut self.random);
        self.disk.wait(self.random.below(3000));
        self.told.power_losses += 1;
        self.look()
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
        if self.halves.contains(&number) {
            return Err(format!("has {number} writes, and that is a part of a batch"));
        }
        let found: Result<BTreeMap<_, _>, Error> =
            store.keys().into_iter().map(|k| store.get(&k).map(|v| (k, v.unwrap_or_default()))).collect();
        if found.map_err(|e| e.to_string())? != after(&self.history[..number], self.disk.now()) {
            return Err(format!("isn't what the first {number} writes left"));
        }
        self.shown = number;
        Ok(())
    }
}
