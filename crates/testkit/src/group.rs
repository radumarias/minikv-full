//! A story of a group: the real code of all nodes in one program, with a network, clocks and disks that come from one seed.
//! Messages are lost, late, repeated and in the wrong order. Nodes are killed, sleep, are cut off, lose their power or their
//! folder, and their disks fail. At the end all answers have to fit one order.

use crate::order::{look_for_an_order, Asked, What};
use crate::{Fault, Random, SimDisk};
use minikv::nodes::{Node, Out};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

/// What happened in a story.
#[derive(Debug, Default, Clone, Copy)]
pub struct GroupTold {
    pub answers: u64,
    pub retries: u64,
    /// Swaps that worked, and those that heard `no`.
    pub won: u64,
    pub late: u64,
    /// Writes with a time that got their `ok`, and answers that show that one had ended.
    pub timed: u64,
    pub ended: u64,
    pub kills: u64,
    pub errors: u64,
    pub power_losses: u64,
    pub lost_folders: u64,
    pub sleeps: u64,
    pub cuts: u64,
}

impl GroupTold {
    pub fn add(&mut self, other: GroupTold) {
        self.answers += other.answers;
        self.retries += other.retries;
        self.won += other.won;
        self.late += other.late;
        self.timed += other.timed;
        self.ended += other.ended;
        self.kills += other.kills;
        self.errors += other.errors;
        self.power_losses += other.power_losses;
        self.lost_folders += other.lost_folders;
        self.sleeps += other.sleeps;
        self.cuts += other.cuts;
    }
}

const KEYS: [&str; 3] = ["a", "b", "c"];
/// The trouble ends here, in milliseconds.
const CALM: u64 = 20_000;
/// Then fewer than half of the nodes end for good.
const FEWER: u64 = CALM + 12_000;
const END: u64 = FEWER + 11_000;
/// A client that asks everybody gets an answer in that time, if more than half are there.
const PATIENCE: u64 = 10_000;
/// A line gets its answer in that time.
const LINE: u64 = 5_000;
/// The clocks of two computers differ by that much at most.
const SKEW: u64 = 2_000;

struct Computer {
    disk: SimDisk,
    node: Option<Node<SimDisk>>,
    /// Counts its starts, so that nothing goes from one life into the next.
    life: u64,
    /// Until then it does nothing, as after `kill -STOP`.
    asleep: u64,
    /// Since when it has run without a pause.
    awake: u64,
    /// How much the time differs that it hands to `work`.
    clock: u64,
    /// How much the clock is ahead that says when keys end.
    ahead: u64,
    /// It never comes back.
    over: bool,
    /// Its folder was lost, and since then there was no time for it to get everything back.
    empty: bool,
}

enum Event {
    Start(usize),
    Work(usize, u64, bool),
    Arrive { to: usize, from: usize, bytes: Vec<u8> },
    Line { to: usize, life: u64, number: u64 },
    Ask(usize),
    GiveUp(usize, u64),
    Trouble,
    Fewer,
}

struct Question {
    client: usize,
    node: usize,
    life: u64,
    key: usize,
    line: Line,
    start: u64,
    end: u64,
    answer: Option<String>,
    after: Option<usize>,
}

#[derive(Debug)]
enum Line {
    Get,
    Del,
    Put(String),
    /// For so many seconds.
    PutFor(String, u64),
    Swap(String, String),
}

struct Client {
    node: usize,
    waits: Vec<usize>,
    /// How often it asked.
    round: u64,
}

struct Group {
    random: Random,
    now: u64,
    events: BinaryHeap<Reverse<(u64, u64)>>,
    what: BTreeMap<u64, Event>,
    next: u64,
    computers: Vec<Computer>,
    /// `cut[a][b]`: nothing goes from a to b.
    cut: Vec<Vec<bool>>,
    /// One message out of so many is lost.
    loss: u64,
    /// One message out of so many is late. If many are, nobody notices soon that somebody is gone.
    late: u64,
    questions: Vec<Question>,
    /// The value of each key that somebody heard of last. Many want to swap it at the same time.
    known: Vec<String>,
    clients: Vec<Client>,
    /// When the last trouble was, and the last answer that was no `retry`.
    trouble: u64,
    success: u64,
    /// Since when all nodes are there and reach each other.
    whole: Option<u64>,
    /// All of them have met each other.
    met: bool,
    /// One question out of so many is a write.
    writes: u64,
    told: GroupTold,
}

/// Tells the story of this seed. The error says what was wrong with the group.
// rule: N1 v2, N2 v1, N3 v2, N5 v2, N6 v1, N7 v1, N11 v1, N13 v2, N14 v1
pub fn group_story(seed: u64) -> Result<GroupTold, String> {
    let mut random = Random::new(seed);
    let count = [3, 3, 3, 5, 5, 1, 2, 4, 6, 7][random.below(10) as usize];
    let computer = |random: &mut Random| Computer {
        disk: SimDisk::default(),
        node: None,
        life: 0,
        asleep: 0,
        awake: 0,
        clock: random.below(1_000_000),
        ahead: random.below(SKEW + 1),
        over: false,
        empty: false,
    };
    let computers = (0..count).map(|_| computer(&mut random)).collect();
    let clients = (0..4).map(|n| Client { node: n % count, waits: vec![], round: 0 }).collect();
    let mut group = Group {
        now: 0,
        events: BinaryHeap::new(),
        what: BTreeMap::new(),
        next: 0,
        computers,
        cut: vec![vec![false; count]; count],
        loss: [10, 30, 100, 1_000_000][random.below(4) as usize],
        late: [40, 1_000_000][random.below(2) as usize],
        questions: vec![],
        known: vec!["nothing".into(); KEYS.len()],
        clients,
        trouble: 0,
        success: 0,
        whole: None,
        met: false,
        // With few of them there is time for keys to end.
        writes: [2, 2, 12, 60][random.below(4) as usize],
        told: GroupTold::default(),
        random,
    };
    group.tell().map_err(|what| format!("{what}, at {} ms with {count} nodes", group.now))?;
    group.check_order()?;
    Ok(group.told)
}

impl Group {
    fn count(&self) -> usize {
        self.computers.len()
    }

    fn later(&mut self, after: u64, event: Event) {
        self.next += 1;
        self.events.push(Reverse((self.now + after, self.next)));
        self.what.insert(self.next, event);
    }

    fn tell(&mut self) -> Result<(), String> {
        // Sometimes a node is there for the first time only when the others have worked for a while.
        for n in 0..self.count() {
            let late = n > self.count() / 2 && self.random.one_in(4);
            let after = self.random.below(if late { 6000 } else { 50 });
            self.later(after, Event::Start(n));
        }
        for client in 0..self.clients.len() {
            self.later(client as u64, Event::Ask(client));
        }
        self.later(3_000, Event::Trouble);
        self.later(FEWER, Event::Fewer);
        while let Some(Reverse((at, id))) = self.events.pop().filter(|Reverse((at, _))| *at <= END) {
            self.now = at;
            let event = self.what.remove(&id).expect("each event is there once");
            self.happens(event)?;
            self.look_whether_all_are_there();
            if self.is_well() && self.now > self.trouble.max(self.success) + PATIENCE {
                return Err(format!("nobody got an answer since {} ms, and the last trouble was at {}", self.success, self.trouble));
            }
        }
        Ok(())
    }

    fn happens(&mut self, event: Event) -> Result<(), String> {
        match event {
            Event::Start(n) => return self.start(n),
            Event::Work(n, life, again) if self.computers[n].life == life => return self.work(n, again),
            Event::Arrive { to, from, bytes } => self.arrive(to, from, bytes),
            Event::Line { to, life, number } if self.computers[to].life == life => self.line(to, number),
            Event::Ask(client) => self.ask(client),
            Event::GiveUp(client, round) => return self.give_up(client, round),
            Event::Trouble => self.make_trouble(),
            Event::Fewer => self.fewer(),
            _ => {}
        }
        Ok(())
    }

    fn look_whether_all_are_there(&mut self) {
        let now = self.now;
        if self.cut.iter().flatten().any(|cut| *cut) || self.computers.iter().any(|c| c.node.is_none() || c.asleep > now) {
            self.whole = None;
        } else if now >= *self.whole.get_or_insert(now) + 2000 {
            self.computers.iter_mut().for_each(|c| c.empty = false);
            self.met = true;
        }
    }

    /// Whether more than half of the nodes run and reach each other. One with an empty folder counts only once it has had time
    /// to get everything back.
    fn is_well(&self) -> bool {
        let n = self.count();
        let runs = |c: usize| self.computers[c].node.is_some() && self.computers[c].asleep <= self.now && !self.computers[c].empty;
        let meet = |a: usize, b: usize| a == b || !self.cut[a][b] && !self.cut[b][a];
        (1..1usize << n).filter(|set| set.count_ones() as usize > n / 2).any(|set| {
            let of: Vec<usize> = (0..n).filter(|c| set >> c & 1 == 1).collect();
            of.iter().all(|a| runs(*a) && of.iter().all(|b| meet(*a, *b)))
        })
    }

    // --- the nodes

    fn start(&mut self, n: usize) -> Result<(), String> {
        if self.computers[n].node.is_some() || self.computers[n].over {
            return Ok(());
        }
        let (seed, count, now) = (self.random.number(), self.count(), self.now);
        let computer = &mut self.computers[n];
        computer.disk.repair();
        computer.disk.set_clock(now + computer.ahead);
        computer.node = Some(Node::open(computer.disk.clone(), n, count, seed).map_err(|e| format!("node {n} doesn't start: {e}"))?);
        computer.life += 1;
        computer.awake = now;
        let life = computer.life;
        self.trouble = now;
        self.later(0, Event::Work(n, life, true));
        Ok(())
    }

    /// `again` is for the calls that come anyway.
    fn work(&mut self, n: usize, again: bool) -> Result<(), String> {
        let now = self.now;
        let computer = &mut self.computers[n];
        let life = computer.life;
        if computer.asleep > now {
            let after = computer.asleep - now;
            self.later(after, Event::Work(n, life, again));
            return Ok(());
        }
        let Some(node) = &mut computer.node else { return Ok(()) };
        computer.disk.set_clock(now + computer.ahead);
        match node.work(now + computer.clock) {
            Ok(all) => all.into_iter().try_for_each(|out| match out {
                Out::Send(to, bytes) => {
                    self.send(n, to, bytes);
                    Ok(())
                }
                Out::Answer(number, text) => self.answered(number, &text),
            })?,
            Err(_) if computer.disk.has_failed() => {
                self.told.errors += 1;
                self.stop(n);
            }
            Err(e) => return Err(format!("node {n} ended with: {e}")),
        }
        if again {
            self.later(50, Event::Work(n, life, true));
        }
        Ok(())
    }

    fn stop(&mut self, n: usize) {
        let now = self.now;
        self.computers[n].node = None;
        self.computers[n].life += 1;
        self.computers[n].disk.repair();
        self.trouble = now;
        for client in 0..self.clients.len() {
            // The connection breaks.
            if self.clients[client].waits.iter().any(|q| self.questions[*q].node == n) {
                self.go_on(client, true);
            }
        }
        let after = [20, 500, 3000][self.random.below(3) as usize];
        let after = self.random.below(after);
        self.later(after, Event::Start(n));
    }

    fn send(&mut self, from: usize, to: usize, bytes: Vec<u8>) {
        assert!(from != to && to < self.count(), "a message to nobody");
        if self.cut[from][to] || self.random.one_in(self.loss) {
            return;
        }
        let copies = if self.random.one_in(50) { 2 } else { 1 };
        for _ in 0..copies {
            let longest = if self.random.one_in(self.late) { 1500 } else { 4 };
            let after = self.random.below(longest);
            self.later(after, Event::Arrive { to, from, bytes: bytes.clone() });
        }
    }

    fn arrive(&mut self, to: usize, from: usize, bytes: Vec<u8>) {
        let now = self.now;
        let computer = &mut self.computers[to];
        if computer.asleep > now {
            let after = computer.asleep - now;
            return self.later(after, Event::Arrive { to, from, bytes });
        }
        if let Some(node) = &mut computer.node {
            node.message(from, &bytes);
            let life = computer.life;
            let after = self.random.below(3);
            self.later(after, Event::Work(to, life, false));
        }
    }

    // --- the clients

    fn ask(&mut self, client: usize) {
        self.clients[client].round += 1;
        let (node, round) = (self.clients[client].node, self.clients[client].round);
        let life = self.computers[node].life;
        if self.computers[node].node.is_none() {
            return self.go_on(client, true);
        }
        let lines = 1 + self.random.below(3);
        for _ in 0..lines {
            let key = self.random.below(KEYS.len() as u64) as usize;
            let number = self.questions.len();
            let line = self.line_about(key, number);
            let after = self.clients[client].waits.last().copied();
            let question = Question { client, node, life, key, line, start: self.now, end: u64::MAX, answer: None, after };
            self.questions.push(question);
            self.clients[client].waits.push(number);
            self.later(2, Event::Line { to: node, life, number: number as u64 });
        }
        self.later(1000, Event::GiveUp(client, round));
        self.later(LINE + 50, Event::GiveUp(client, round));
    }

    /// Each value is another one, so that everybody can see from which write it is.
    fn line_about(&mut self, key: usize, number: usize) -> Line {
        if !self.random.one_in(self.writes) {
            return Line::Get;
        }
        match self.random.below(10) {
            0 | 1 => Line::Del,
            2..6 => Line::Swap(self.known[key].clone(), format!("v{number}")),
            6 | 7 => Line::PutFor(format!("v{number}"), 1 + self.random.below(6)),
            _ => Line::Put(format!("v{number}")),
        }
    }

    fn line(&mut self, to: usize, number: u64) {
        let now = self.now;
        let question = &self.questions[number as usize];
        let key = KEYS[question.key];
        let line = match &question.line {
            Line::Get => format!("get {key}"),
            Line::Del => format!("del {key}"),
            Line::Put(value) => format!("put {key} {value}"),
            Line::PutFor(value, seconds) => format!("put {key} {value} ttl {seconds}"),
            Line::Swap(old, new) => format!("swap {key} {old} {new}"),
        };
        let computer = &mut self.computers[to];
        if computer.asleep > now {
            let (after, life) = (computer.asleep - now, computer.life);
            return self.later(after, Event::Line { to, life, number });
        }
        if let Some(node) = &mut computer.node {
            node.line(number, line.as_bytes());
            let life = computer.life;
            let after = self.random.below(2);
            self.later(after, Event::Work(to, life, false));
        }
    }

    fn answered(&mut self, number: u64, text: &[u8]) -> Result<(), String> {
        let text = String::from_utf8_lossy(text).into_owned();
        let question = self.questions.get_mut(number as usize).ok_or("an answer to nothing")?;
        if question.answer.is_some() {
            return Err(format!("two answers to one line, and the second is {text}"));
        }
        let is_ok = text.strip_prefix("ok ").is_some_and(|n| n.parse::<u64>().is_ok());
        let right = match &question.line {
            _ if text == "retry" => true,
            Line::Get => text == "none" || text.starts_with("value "),
            Line::Swap(..) if text == "no" => true,
            _ => is_ok,
        };
        if !right {
            return Err(format!("the answer {text}"));
        }
        match &question.line {
            Line::Swap(..) if text == "no" => self.told.late += 1,
            Line::Swap(_, new) if is_ok => {
                self.told.won += 1;
                self.known[question.key].clone_from(new);
            }
            Line::PutFor(new, _) if is_ok => {
                self.told.timed += 1;
                self.known[question.key].clone_from(new);
            }
            Line::Put(new) if is_ok => self.known[question.key].clone_from(new),
            Line::Get if text != "retry" && text != "none" => self.known[question.key] = text["value ".len()..].into(),
            _ => {}
        }
        let client = question.client;
        let there = self.clients[client].waits.iter().position(|q| *q == number as usize);
        // Somebody who has given up gets nothing any more.
        let Some(there) = there else { return Ok(()) };
        question.end = self.now;
        let retry = text == "retry";
        question.answer = Some(text);
        self.clients[client].waits.remove(there);
        if retry {
            self.told.retries += 1;
        } else {
            self.told.answers += 1;
            self.success = self.now;
        }
        if self.clients[client].waits.is_empty() {
            // Not everybody stays where the answers come from. So two nodes that both believe to lead are both asked.
            let wanders = self.random.one_in(6);
            self.go_on(client, retry || wanders);
        }
        Ok(())
    }

    /// The client asks again soon, here or at the next node.
    fn go_on(&mut self, client: usize, elsewhere: bool) {
        let count = self.count();
        self.clients[client].waits.clear();
        self.clients[client].round += 1;
        if elsewhere {
            self.clients[client].node = (self.clients[client].node + 1) % count;
        }
        let after = 1 + self.random.below(if elsewhere { 60 } else { 200 });
        self.later(after, Event::Ask(client));
    }

    /// Nobody waits for long at a node that is asleep. One that is awake has to answer.
    fn give_up(&mut self, client: usize, round: u64) -> Result<(), String> {
        if self.clients[client].round != round || self.clients[client].waits.is_empty() {
            return Ok(());
        }
        let first = &self.questions[self.clients[client].waits[0]];
        let computer = &self.computers[first.node];
        if computer.asleep > self.now || computer.awake > first.start {
            self.go_on(client, true);
        } else if self.now >= first.start + LINE {
            return Err(format!("node {} left a line of life {} without an answer", first.node, first.life));
        }
        Ok(())
    }

    // --- the trouble

    fn make_trouble(&mut self) {
        if self.now >= CALM {
            return self.calm_down();
        }
        let n = self.random.below(self.count() as u64) as usize;
        // One after the other, and only a node that the others know.
        let may_lose = self.count() > 1 && self.met && self.computers.iter().all(|c| !c.empty);
        // Somebody sets a clock, forward or back.
        if self.random.one_in(4) {
            self.computers[n].ahead = self.random.below(SKEW + 1);
        }
        match self.random.below(9) {
            0 | 1 => self.kill(n),
            2 | 3 => {
                let fault = [Fault::Killed, Fault::Once, Fault::Broken][self.random.below(3) as usize];
                let disk = &self.computers[n].disk;
                disk.fail_at(disk.calls() + 1 + self.random.below(12), fault);
            }
            4 => self.sleep(n),
            5 | 6 => self.cut_off(n),
            7 if may_lose => self.lose_folder(n),
            _ => self.heal(),
        }
        // Now and then there is time for everything to get well again.
        let most = if self.random.one_in(4) { 7000 } else { 900 };
        let after = 20 + self.random.below(most);
        self.later(after, Event::Trouble);
    }

    fn kill(&mut self, n: usize) {
        self.told.kills += 1;
        let all = self.random.one_in(6);
        let power = self.random.one_in(2);
        for n in if all { 0..self.count() } else { n..n + 1 } {
            self.stop(n);
            if power {
                self.told.power_losses += 1;
                self.computers[n].disk.lose_power(&mut self.random);
            }
        }
    }

    fn sleep(&mut self, n: usize) {
        self.told.sleeps += 1;
        self.computers[n].asleep = self.computers[n].asleep.max(self.now + self.random.below(6000));
        self.computers[n].awake = self.computers[n].asleep;
        self.trouble = self.computers[n].asleep;
    }

    fn cut_off(&mut self, n: usize) {
        self.told.cuts += 1;
        self.trouble = self.now;
        let other = self.random.below(self.count() as u64) as usize;
        match self.random.below(3) {
            0 => self.cut[n][other] = true,
            1 => (self.cut[n][other], self.cut[other][n]) = (true, true),
            _ => {
                for m in (0..self.count()).filter(|m| *m != n) {
                    (self.cut[n][m], self.cut[m][n]) = (true, true);
                }
            }
        }
    }

    fn heal(&mut self) {
        self.trouble = self.now;
        self.cut.iter_mut().flatten().for_each(|cut| *cut = false);
    }

    /// The others needn't be there or have everything. Then the node has to wait for them.
    fn lose_folder(&mut self, n: usize) {
        self.told.lost_folders += 1;
        self.stop(n);
        self.computers[n].disk = SimDisk::default();
        self.computers[n].empty = true;
        self.trouble = self.now;
    }

    fn calm_down(&mut self) {
        self.heal();
        for computer in &mut self.computers {
            computer.disk.repair();
        }
    }

    fn fewer(&mut self) {
        for _ in 0..(self.count() - 1) / 2 {
            let n = self.random.below(self.count() as u64) as usize;
            if !self.computers[n].over {
                self.stop(n);
                self.computers[n].over = true;
            }
        }
    }

    // --- the answers

    fn check_order(&mut self) -> Result<(), String> {
        self.check_numbers()?;
        self.check_ends()?;
        for (key, name) in KEYS.iter().enumerate() {
            let of: Vec<usize> = (0..self.questions.len()).filter(|q| self.questions[*q].key == key).collect();
            let place = |q: usize| of.iter().position(|o| *o == q);
            let mut asked: Vec<Asked> = of
                .iter()
                .map(|q| {
                    let question = &self.questions[*q];
                    Asked { start: question.start, end: question.end, what: question.seen(), maybe: question.is_open(), after: question.after.and_then(place) }
                })
                .collect();
            asked.extend(of.iter().filter_map(|q| self.questions[*q].may_end()));
            let what = match look_for_an_order(&asked) {
                Some(true) => continue,
                Some(false) => "fit no order",
                None => "can have too many orders to try them",
            };
            let all: Vec<String> = of.iter().map(|q| self.questions[*q].to_string()).collect();
            return Err(format!("the answers about {name} {what}:\n{}", all.join("\n")));
        }
        Ok(())
    }

    /// Nobody who asks when the time of a value is over by all clocks sees it.
    fn check_ends(&mut self) -> Result<(), String> {
        let ends: BTreeMap<&str, u64> = self.questions.iter().filter_map(|q| Some((q.line.timed()?.0, q.ends_at_last()?))).collect();
        for question in &self.questions {
            let shown = match (&question.line, question.answer.as_deref().unwrap_or_default()) {
                (Line::Get, answer) => answer.strip_prefix("value "),
                (Line::Swap(old, _), answer) => answer.starts_with("ok ").then_some(old.as_str()),
                _ => None,
            };
            let end = shown.and_then(|value| ends.get(value)).copied().unwrap_or(u64::MAX);
            if question.start > end {
                return Err(format!("the time was over at {end} ms: {question}"));
            }
        }
        let is_over = |q: &&Question| matches!((&q.line, q.answer.as_deref()), (Line::Swap(old, _), Some("no")) if ends.get(old.as_str()).is_some_and(|end| q.start > *end));
        self.told.ended += self.questions.iter().filter(is_over).count() as u64;
        Ok(())
    }

    /// The numbers go up with the writes.
    fn check_numbers(&self) -> Result<(), String> {
        let number = |q: &Question| q.answer.as_ref()?.strip_prefix("ok ")?.parse::<u64>().ok();
        let mut writes: Vec<(u64, u64, u64)> = self.questions.iter().filter_map(|q| Some((q.start, q.end, number(q)?))).collect();
        writes.sort();
        for (at, (_, end, first)) in writes.iter().enumerate() {
            if let Some((_, _, second)) = writes[at + 1..].iter().find(|(start, _, n)| n == first || start > end && n < first) {
                return Err(format!("the number {second} came after {first}"));
            }
        }
        Ok(())
    }
}

impl Line {
    /// The value and the seconds.
    fn timed(&self) -> Option<(&str, u64)> {
        if let Line::PutFor(value, seconds) = self { Some((value, *seconds)) } else { None }
    }
}

impl Question {
    /// When everybody's clock says that the time of this `put` is over. Nothing if nobody knows when it began at the latest.
    fn ends_at_last(&self) -> Option<u64> {
        let (_, seconds) = self.line.timed()?;
        (self.end != u64::MAX).then(|| self.end + 1000 * seconds + SKEW)
    }

    /// The end of the value of this `put`, which can come from the moment on when the first clock says so.
    fn may_end(&self) -> Option<Asked> {
        let (value, seconds) = self.line.timed()?;
        let start = (self.start + 1000 * seconds).saturating_sub(SKEW);
        Some(Asked { start, end: u64::MAX, what: What::Ended(value.into()), maybe: true, after: None })
    }

    fn is_open(&self) -> bool {
        self.answer.as_ref().is_none_or(|a| a == "retry")
    }

    fn seen(&self) -> What {
        let answer = self.answer.as_deref().unwrap_or_default();
        match &self.line {
            Line::Get => What::Saw(answer.strip_prefix("value ").map(String::from)),
            Line::Del => What::Wrote(None),
            Line::Put(value) | Line::PutFor(value, _) => What::Wrote(Some(value.clone())),
            Line::Swap(old, _) if answer == "no" => What::WasNot(old.clone()),
            Line::Swap(old, new) => What::Swapped(old.clone(), new.clone()),
        }
    }
}

impl std::fmt::Display for Question {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let end = if self.end == u64::MAX { "never".into() } else { self.end.to_string() };
        write!(f, "{} to {end}, client {} at node {}: {:?} gave {:?}", self.start, self.client, self.node, self.line, self.answer)
    }
}
