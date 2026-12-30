//! Stories of stores that get damaged and are repaired. What a repair may say comes from the file before the damage, which
//! is read here apart from the program.

use crate::first_version::{records, without_the_mark, MARK};
use crate::{Fault, Random, SimDisk};
use minikv::store::{Change, Disk, Error, Store, Write};
use std::collections::BTreeMap;

type Keys = BTreeMap<Vec<u8>, Vec<u8>>;
/// Each value with the moment at which it ends.
type Timed = BTreeMap<Vec<u8>, (Vec<u8>, u64)>;
/// A call at which the disk fails, how, and a seed if the power goes, too.
type Hit = (u64, Fault, Option<u64>);

const DATA: &str = "minikv.data";
const PAGES: usize = 8192;

/// What happened in the stories.
#[derive(Debug, Default, Clone, Copy)]
pub struct Repaired {
    pub brought_back: u64,
    pub refused: u64,
    pub not_damaged: u64,
    pub hit_while_repairing: u64,
}

impl Repaired {
    pub fn add(&mut self, other: Repaired) {
        self.brought_back += other.brought_back;
        self.refused += other.refused;
        self.not_damaged += other.not_damaged;
        self.hit_while_repairing += other.hit_while_repairing;
    }
}

/// A store, and what it was after each write.
#[derive(Clone)]
pub struct Lived {
    pub disk: SimDisk,
    /// What the store holds after each number, with the ends. Nothing inside a batch.
    states: Vec<Option<Timed>>,
    /// The number that the store had when its present file was made.
    base: usize,
    timed: bool,
}

impl Default for Lived {
    fn default() -> Self {
        Lived { disk: SimDisk::default(), states: vec![Some(BTreeMap::new())], base: 0, timed: false }
    }
}

impl Lived {
    fn store(&self) -> Store<SimDisk> {
        Store::open(self.disk.clone()).expect("the store isn't damaged yet")
    }

    /// Some writes with one call.
    pub fn write(&mut self, writes: &[Write], batch: bool) {
        let mut store = self.store();
        let now = self.disk.now();
        let mut keys = self.states.last().cloned().flatten().expect("the last write is whole");
        for (n, write) in writes.iter().enumerate() {
            match write.clone() {
                Write::Plain(Change::Put(k, v)) => keys.insert(k, (v, u64::MAX)),
                Write::PutFor(k, v, seconds) => keys.insert(k, (v, now + seconds * 1000)),
                Write::Plain(Change::Del(k)) => keys.remove(&k),
            };
            self.timed |= matches!(write, Write::PutFor(..));
            self.states.push((!batch || n + 1 == writes.len()).then(|| keys.clone()));
        }
        let number = if batch { store.write_batch(writes) } else { store.write_timed(writes) };
        assert_eq!(number.expect("the disk works"), self.states.len() as u64 - 1);
    }

    pub fn put(&mut self, key: &str, value: &str) {
        self.write(&[Write::Plain(Change::Put(key.into(), value.into()))], false);
    }

    pub fn compact(&mut self) {
        self.store().compact().expect("the disk works");
        self.base = self.states.len() - 1;
    }

    /// From now on the file is one that the version before could have written.
    pub fn make_old(&mut self) {
        if !self.timed {
            let old = without_the_mark(&self.bytes());
            self.disk.damage(DATA, Some(old));
        }
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.disk.bytes(DATA).expect("there is a store")
    }

    fn after(&self, number: usize) -> Option<Keys> {
        let now = self.disk.now();
        let there = self.states.get(number)?.clone()?;
        Some(there.into_iter().filter(|(_, (_, end))| *end > now).map(|(k, (v, _))| (k, v)).collect())
    }

    /// The last number before the first write that isn't there any more as it was. Nothing if that is in what was there when
    /// the file was made.
    fn last_whole(&self, whole: &[u8], damaged: &[u8]) -> Option<usize> {
        let mut all = records(whole);
        if self.has_mark(whole) {
            all.remove(0);
        }
        let same = |from: usize, to: usize| damaged.get(from..to) == Some(&whole[from..to]);
        let first = all.iter().take_while(|r| same(r.from, r.to)).count();
        let old = all.len() - (self.states.len() - 1 - self.base);
        if (first, old, self.base) == (0, 1, 1) {
            // The first write of all is damaged. That a compact came right after it changed nothing, and before it there was
            // nothing. A new file says that a compact was there, and an old one can't.
            return (!self.has_mark(whole)).then_some(0);
        }
        let number = (first + self.base).checked_sub(old).filter(|_| first >= old)?;
        (self.base..=number).rev().find(|n| self.states[*n].is_some())
    }

    fn has_mark(&self, file: &[u8]) -> bool {
        records(file).first().is_some_and(|r| r.kind == 2 && r.to == PAGES + MARK && r.key.starts_with(b"minikv base "))
    }

    /// Whether the repair has to work: the record at the beginning is whole, and what was there when the file was made is too.
    fn must_work(&self, whole: &[u8], damaged: &[u8]) -> bool {
        let mark = PAGES..PAGES + MARK;
        self.has_mark(whole) && damaged.get(mark.clone()) == Some(&whole[mark]) && self.last_whole(whole, damaged).is_some()
    }

    /// Puts this in the place of the file and repairs it. The disk can fail meanwhile.
    pub fn check(&self, damaged: Vec<u8>, fault: Option<Hit>) -> Result<Repaired, String> {
        let whole = self.bytes();
        let disk = SimDisk::default();
        for (name, bytes) in self.disk.everything() {
            disk.damage(&name, Some(bytes));
        }
        disk.set_clock(self.disk.clock());
        disk.damage(DATA, Some(damaged.clone()));
        let before = disk.everything();
        let mut told = Repaired::default();
        if let Ok(store) = Store::open(disk.clone()) {
            told.not_damaged = 1;
            let (same, lost) = Store::repair(disk.clone()).map_err(|e| format!("refused a store without damage: {e}"))?;
            let fine = same.number() == store.number() && same.number() as usize == self.states.len() - 1 && lost.is_none();
            return if fine && disk.everything() == before { Ok(told) } else { Err("changed a store without damage".into()) };
        }
        if let Some((call, fault, power)) = fault {
            disk.fail_at(disk.calls() + call, fault);
            let answer = Store::repair(disk.clone());
            told.hit_while_repairing = u64::from(disk.has_failed());
            if matches!(answer, Err(Error::Limit(_))) || matches!(answer, Err(Error::Io(_))) && !disk.has_failed() {
                return Err("said something that isn't what happened".into());
            }
            disk.repair();
            if let Some(seed) = power {
                disk.lose_power(&mut Random::new(seed));
            }
            if disk.bytes(DATA).as_ref() != Some(&damaged) && Store::open(disk.clone()).is_err() {
                return Err("left a file that is neither the damaged one nor repaired".into());
            }
        }
        self.compare(&disk, &whole, &damaged, before, told)
    }

    fn compare(&self, disk: &SimDisk, whole: &[u8], damaged: &[u8], before: BTreeMap<String, Vec<u8>>, mut told: Repaired) -> Result<Repaired, String> {
        let right = self.last_whole(whole, damaged);
        let mut store = match Store::repair(disk.clone()) {
            Err(Error::Damaged(_)) if !self.must_work(whole, damaged) => {
                told.refused = 1;
                return if disk.everything() == before { Ok(told) } else { Err("refused, and changed a file".into()) };
            }
            Err(e) => return Err(format!("said {e}, and could go back to {right:?}")),
            Ok((store, _)) => store,
        };
        told.brought_back = 1;
        let number = store.number() as usize;
        if Some(number) != right {
            return Err(format!("went back to {number}, and {right:?} is right"));
        }
        let keys: Result<Keys, Error> = store.keys().into_iter().map(|k| store.get(&k).map(|v| (k, v.unwrap_or_default()))).collect();
        if keys.map_err(|e| e.to_string())? != self.after(number).unwrap_or_default() {
            return Err(format!("isn't what the first {number} writes left"));
        }
        disk.lose_power(&mut Random::new(number as u64));
        let aside: Vec<_> = disk.everything().into_iter().filter(|(name, _)| name.starts_with("minikv.damaged-") && !before.contains_key(name)).collect();
        if aside != [("minikv.damaged-1".to_string(), damaged.to_vec())] {
            return Err(format!("put aside {:?}", aside.iter().map(|(name, _)| name).collect::<Vec<_>>()));
        }
        match store.write(&[Change::Put(b"next".to_vec(), vec![])]) {
            Ok(next) if next as usize == number + 1 => Ok(told),
            other => Err(format!("the next write after {number} says {other:?}")),
        }
    }
}

/// Changes something in the file.
fn blow(random: &mut Random, bytes: &mut Vec<u8>) {
    // Most of the file are the two pages, and more happens behind them.
    let from = if random.one_in(4) || bytes.len() <= PAGES { 0 } else { PAGES as u64 };
    let at = (from + random.below(bytes.len() as u64 - from)) as usize;
    let len = [1, 1, 1 + random.below(30), 1 + random.below(5000)][random.below(4) as usize];
    let to = (at + len as usize).min(bytes.len());
    match random.below(5) {
        0 => bytes[at..to].fill(0),
        1 => bytes.truncate(at),
        2 => bytes[at..to].fill_with(|| random.number() as u8),
        _ => bytes[at] ^= 1 << random.below(8),
    }
}

/// Tells the story of this seed. The error says what the repair did wrong.
// rule: S21 v1, S22 v1
pub fn repair_story(seed: u64) -> Result<Repaired, String> {
    let random = &mut Random::new(seed);
    let mut lived = Lived::default();
    let timed = random.one_in(2);
    for _ in 0..1 + random.below(8) {
        let one = |random: &mut Random| {
            let (key, len) = (vec![b'a' + random.below(4) as u8], [0, 3, 40, 700][random.below(4) as usize]);
            match random.below(4) {
                0 => Write::Plain(Change::Del(key)),
                1 if timed => Write::PutFor(key, random.bytes(len), 1 + random.below(6)),
                _ => Write::Plain(Change::Put(key, random.bytes(len))),
            }
        };
        let writes: Vec<Write> = (0..1 + random.below(4)).map(|_| one(random)).collect();
        lived.write(&writes, random.one_in(3));
        lived.disk.wait(random.below(1500));
        if random.one_in(6) {
            lived.compact();
        }
    }
    if random.one_in(3) {
        lived.make_old();
    }
    let mut all = Repaired::default();
    for _ in 0..6 {
        let mut damaged = lived.bytes();
        for _ in 0..1 + random.below(2) {
            if !damaged.is_empty() {
                blow(random, &mut damaged);
            }
        }
        let fault = [Fault::Once, Fault::Broken, Fault::Killed][random.below(3) as usize];
        let power = random.one_in(2).then(|| random.number());
        let fault = random.one_in(2).then(|| (1 + random.below(12), fault, power));
        all.add(lived.check(damaged, fault)?);
    }
    Ok(all)
}
