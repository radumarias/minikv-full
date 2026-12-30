//! Stories in which a group begins twice: folders are lost, and those that had met their nodes aren't there. Then a write can be
//! missing that had its `ok`, but somebody has to end with a message. And whoever is in the group that works goes on.

use crate::{Random, SimDisk};
use minikv::nodes::{Node, Out};
use std::collections::{BTreeMap, HashMap};

/// What happened in such a story.
#[derive(Debug, Default, Clone, Copy)]
pub struct TwoTold {
    pub oks: u64,
    /// Writes that had their `ok` and are gone.
    pub gone: u64,
    /// Nodes that found another history.
    pub ends: u64,
    /// Those of them that had changed their files before.
    pub changed: u64,
}

impl TwoTold {
    pub fn add(&mut self, other: TwoTold) {
        self.oks += other.oks;
        self.gone += other.gone;
        self.ends += other.ends;
        self.changed += other.changed;
    }
}

const STEP: u64 = 5;
/// A group that is whole again has an answer in that time.
const PATIENCE: u64 = 10_000;

#[derive(Default)]
struct Computer {
    disk: SimDisk,
    node: Option<Node<SimDisk>>,
    /// The files when it was started.
    before: Option<BTreeMap<String, Vec<u8>>>,
    /// Lines that wait for it.
    lines: Vec<(u64, String)>,
    /// When it starts again.
    starts: Option<u64>,
    /// It has ended because of its history, and nobody starts it again.
    over: bool,
}

struct World {
    random: Random,
    now: u64,
    computers: Vec<Computer>,
    /// What is on its way: when it arrives, a number, to whom, from whom.
    mail: BTreeMap<(u64, u64), (usize, usize, Vec<u8>)>,
    numbers: u64,
    /// One step out of so many brings a line to each node.
    lines: u64,
    /// The lines that wait, by their number: which key a `put` is about, and whether it is a `get`.
    asked: HashMap<u64, (u64, bool)>,
    oks: Vec<u64>,
    last_ok: u64,
    seen: HashMap<u64, bool>,
    told: TwoTold,
}

/// Tells the story of this seed. The error says what was wrong.
// rule: N5 v2, N7 v1, N12 v1
pub fn two_histories(seed: u64) -> Result<TwoTold, String> {
    let mut random = Random::new(seed);
    let count = if random.one_in(2) { 3 } else { 5 };
    let mut world = World {
        now: 0,
        computers: (0..count).map(|_| Computer::default()).collect(),
        mail: BTreeMap::new(),
        numbers: 0,
        lines: [1, 3, 100][random.below(3) as usize],
        asked: HashMap::new(),
        oks: vec![],
        last_ok: 0,
        seen: HashMap::new(),
        told: TwoTold::default(),
        random,
    };
    world.tell().map_err(|what| format!("{what}, at {} ms with {count} nodes", world.now))?;
    Ok(world.told)
}

impl World {
    fn tell(&mut self) -> Result<(), String> {
        let (count, most) = (self.computers.len(), self.computers.len() / 2 + 1);
        let lost = 1 + self.random.below((count - most) as u64) as usize;
        let first = if self.random.one_in(2) { 0 } else { lost };
        if first > 0 {
            // At first without those that will lose their folder. Then some never hear of them, and have a part of the history.
            (first..count).for_each(|n| self.start_within(n, 300));
            self.run_until(|w| !w.oks.is_empty())?;
            (most..count).for_each(|n| self.stop(n));
        }
        (0..if first > 0 { first } else { most }).for_each(|n| self.start_within(n, 300));
        let before = self.oks.len();
        self.run_until(|w| w.oks.len() > before)?;
        let more = [1, 50, 1000][self.random.below(3) as usize];
        let more = self.random.below(more);
        self.run(more)?;
        self.stop_all();
        self.computers[..lost].iter_mut().for_each(|c| c.disk = SimDisk::default());
        // Those that knew the lost ones come later, or soon after all.
        let late = [100, 3000, 8000][self.random.below(3) as usize];
        for n in 0..count {
            self.start_within(n, if n < lost || n >= most { 500 } else { late });
        }
        for _ in 0..self.random.below(4) {
            let time = self.random.below(3000);
            self.run(time)?;
            let n = self.random.below(count as u64) as usize;
            self.stop(n);
            self.start_within(n, 3000);
        }
        self.run(3000)?;
        if self.random.one_in(2) {
            self.stop_all();
            (0..count).for_each(|n| self.start_within(n, 8000));
        }
        // From now on nothing breaks any more.
        self.run(8000 + PATIENCE)?;
        self.check(most)
    }

    fn check(&mut self, most: usize) -> Result<(), String> {
        let there = self.computers.iter().filter(|c| c.node.is_some()).count();
        if there < most {
            return Err(format!("only {there} nodes are left"));
        }
        if self.last_ok + PATIENCE < self.now {
            return Err(format!("the last answer was at {} ms", self.last_ok));
        }
        for key in self.oks.clone() {
            self.ask(key, true);
        }
        self.run(3000)?;
        self.told.oks = self.oks.len() as u64;
        self.told.gone = self.oks.iter().filter(|key| self.seen.get(key) == Some(&false)).count() as u64;
        if self.told.gone > 0 && self.told.ends == 0 {
            return Err(format!("{} writes are gone without a word", self.told.gone));
        }
        Ok(())
    }

    fn run(&mut self, time: u64) -> Result<(), String> {
        let end = self.now + time;
        self.run_until(|w| w.now >= end)
    }

    fn run_until(&mut self, is_there: impl Fn(&World) -> bool) -> Result<(), String> {
        let start = self.now;
        while !is_there(self) {
            if self.now > start + 8000 + PATIENCE {
                return Err("it takes too long".into());
            }
            self.now += STEP;
            if self.random.one_in(self.lines) {
                self.numbers += 1;
                self.ask(self.numbers, false);
            }
            for n in 0..self.computers.len() {
                self.work(n)?;
            }
        }
        Ok(())
    }

    /// Asks all nodes at once.
    fn ask(&mut self, key: u64, is_get: bool) {
        self.numbers += 1;
        self.asked.insert(self.numbers, (key, is_get));
        let line = if is_get { format!("get k{key}") } else { format!("put k{key} v") };
        self.computers.iter_mut().for_each(|c| c.lines.push((self.numbers, line.clone())));
    }

    // --- the nodes

    fn start_within(&mut self, n: usize, time: u64) {
        self.computers[n].starts = Some(self.now + self.random.below(time));
    }

    fn stop(&mut self, n: usize) {
        self.computers[n].node = None;
        self.computers[n].starts = None;
        if self.random.one_in(2) {
            self.computers[n].disk.lose_power(&mut self.random);
        }
    }

    fn stop_all(&mut self) {
        (0..self.computers.len()).for_each(|n| self.stop(n));
        self.mail.clear();
    }

    fn work(&mut self, n: usize) -> Result<(), String> {
        let (now, seed, count) = (self.now, self.random.number(), self.computers.len());
        let computer = &mut self.computers[n];
        if !computer.over && computer.starts.is_some_and(|at| at <= now) {
            computer.starts = None;
            computer.before = Some(computer.disk.everything());
            computer.node = Some(Node::open(computer.disk.clone(), n, count, seed).map_err(|e| e.to_string())?);
        }
        let here: Vec<_> = self.mail.iter().filter(|((at, _), (to, ..))| *at <= now && *to == n).map(|(when, _)| *when).collect();
        let here: Vec<_> = here.iter().filter_map(|when| self.mail.remove(when)).collect();
        let lines = std::mem::take(&mut computer.lines);
        let Some(node) = &mut computer.node else { return Ok(()) };
        // A line can come just after the message that lets a node lead.
        let lines_last = self.random.one_in(2);
        (lines.iter().filter(|_| !lines_last)).for_each(|(number, line)| node.line(*number, line.as_bytes()));
        here.iter().for_each(|(_, from, bytes)| node.message(*from, bytes));
        (lines.iter().filter(|_| lines_last)).for_each(|(number, line)| node.line(*number, line.as_bytes()));
        match node.work(now) {
            Ok(all) => all.into_iter().for_each(|out| self.goes_out(n, out)),
            Err(e) if e.to_string().contains("history") => {
                self.told.ends += 1;
                self.told.changed += u64::from(computer.before != Some(computer.disk.everything()));
                (computer.node, computer.over) = (None, true);
            }
            Err(e) => return Err(format!("node {n} ended with: {e}")),
        }
        Ok(())
    }

    fn goes_out(&mut self, from: usize, out: Out) {
        match out {
            Out::Send(to, bytes) => {
                self.numbers += 1;
                self.mail.insert((self.now + self.random.below(3 * STEP), self.numbers), (to, from, bytes));
            }
            Out::Answer(number, text) if text != b"retry" => match self.asked[&number] {
                (key, true) => drop(self.seen.insert(key, text.starts_with(b"value "))),
                (key, false) => {
                    self.oks.push(key);
                    self.last_ok = self.now;
                }
            },
            Out::Answer(..) => {}
        }
    }
}
