//! One node of a group: what it does with what it hears, and when. It knows no network and no clock. `network.rs` brings
//! both, and tests bring others. `tla/Nodes.tla` is a model of who decides what.
//!
//! The nodes of a group choose one that leads, for a term. It adds the writes of its clients to its log and sends the log to
//! the others. A write is decided once more than half of the nodes have it on their disks. Every node carries out what is
//! decided, in the order of the log. The one that leads answers, and all others say `retry`.

mod clients;
mod journal;
mod known;
mod meeting;
mod messages;
mod table;
mod voting;
mod writing;

use crate::store::{Disk, Error};
use clients::Waiting;
use journal::Journal;
pub(crate) use known::Known;
use meeting::Peer;
use messages::Message;
use table::Table;

/// The most nodes that a group can have.
pub const MAX_NODES: usize = 7;

/// Something that has to go out now.
#[derive(Debug)]
pub enum Out {
    /// These bytes go to the node with this ID.
    Send(usize, Vec<u8>),
    /// The answer to the line with this number, without a line break.
    Answer(u64, Vec<u8>),
}

/// Something that came in and waits for `work`.
enum In {
    Line(u64, Vec<u8>),
    Message(usize, Vec<u8>),
}

#[derive(Debug, PartialEq)]
enum Role {
    /// It helps whoever leads.
    Follows,
    /// It asks the others for their votes, or on `trial` only whether they would vote. One bit for each that said yes.
    Stands { trial: bool, voices: u64 },
    Leads,
}

/// One node of a group, without its network and its clock.
pub struct Node<D: Disk> {
    id: usize,
    journal: Journal<D>,
    /// What the decided writes left.
    table: Table,
    role: Role,
    /// The others, and an entry for itself that nobody uses.
    peers: Vec<Peer>,
    /// A number for this start, so that nobody takes an answer to an earlier one for one to this.
    life: u64,
    random: u64,
    now: u64,
    /// When it worked first. Nothing before that.
    started: Option<u64>,
    /// When it last heard from one that leads. Nothing if it never did.
    heard: Option<u64>,
    /// If it hears from nobody who leads until then, it stands itself.
    stands_at: u64,
    /// When it asks for votes again.
    asks_at: u64,
    /// When it looks at its files again.
    checks_at: u64,
    /// When it may save again only to note what is decided.
    notes_at: u64,
    /// It was part of a group that worked, since it started.
    worked: bool,
    waiting: Waiting,
    input: Vec<In>,
    output: Vec<Out>,
}

/// After a start nobody may lead, so a node stands sooner. It asks the others first, so it doesn't disturb anybody.
const FIRST: (u64, u64) = (300, 800);
/// How often a node looks whether its files are still there.
const CHECK: u64 = 1000;
/// How long it may take until the disk knows what is decided, if there is nothing else to save.
const NOTE: u64 = 300;

impl<D: Disk> Node<D> {
    /// The node as its files say. Changes no file.
    pub fn open(disk: D, id: usize, count: usize, seed: u64) -> Result<Self, Error> {
        Node::with_list(disk, id, count, b"", seed)
    }

    /// The same, and the folder has to belong to a node that was started with this list.
    // rule: N6 v1, N10 v1
    pub(crate) fn with_list(disk: D, id: usize, count: usize, list: &[u8], seed: u64) -> Result<Self, Error> {
        assert!(id < count && count <= MAX_NODES, "there is no node {id} of {count}");
        let (journal, table) = Journal::open(disk, id, count, list)?;
        let mut node = Node {
            id,
            table,
            role: Role::Follows,
            peers: (0..count).map(|_| Peer::default()).collect(),
            life: 0,
            random: seed,
            now: 0,
            started: None,
            heard: None,
            stands_at: 0,
            asks_at: 0,
            checks_at: 0,
            notes_at: 0,
            worked: false,
            waiting: Waiting::default(),
            input: vec![],
            output: vec![],
            journal,
        };
        node.life = node.any_number();
        Ok(node)
    }

    /// Makes the files if this node is new, so that everybody sees that the folder belongs to a node.
    // rule: N9 v1
    pub(crate) fn settle(&mut self) -> Result<(), Error> {
        self.journal.save(true)
    }

    /// Hands in the line of a client, with a number for the answer.
    pub fn line(&mut self, number: u64, line: &[u8]) {
        self.input.push(In::Line(number, line.to_vec()));
    }

    /// Hands in what another node sent.
    pub fn message(&mut self, from: usize, bytes: &[u8]) {
        self.input.push(In::Message(from, bytes.to_vec()));
    }

    /// Does everything that has to be done now, and returns what has to go out once all that it promises is safe.
    // rule: N1 v1, N11 v1
    pub fn work(&mut self, now: u64) -> Result<Vec<Out>, Error> {
        self.now = now;
        if self.started.is_none() {
            self.started = Some(now);
            self.stand_later(FIRST.0, FIRST.1);
        }
        for input in std::mem::take(&mut self.input) {
            match input {
                In::Line(number, line) => self.take_line(number, &line),
                In::Message(from, bytes) => self.take_message(from, &bytes),
            }
        }
        self.look_at_the_time()?;
        self.save()?;
        // Only now, because this node counts itself.
        self.decide()?;
        self.lead()?;
        Ok(std::mem::take(&mut self.output))
    }

    fn take_message(&mut self, from: usize, bytes: &[u8]) {
        if from >= self.count() || from == self.id {
            return;
        }
        let Some((pass, message)) = Message::from_bytes(bytes, from, self.id) else { return };
        if let Message::Alive(alive) = message {
            return self.meet(from, &alive);
        }
        // Otherwise it is from an earlier life of the other node or of this one, or comes before both know that they have the
        // same history.
        if self.journal.state.joined && self.peers[from].is_heard(pass) {
            self.do_what_it_says(from, message);
        }
    }

    fn do_what_it_says(&mut self, from: usize, message: Message) {
        match message {
            Message::Ask { trial, term, end } => self.vote(from, trial, term, end),
            Message::Voice { trial, asked, term, yes } => self.count_voice(from, trial, asked, term, yes),
            Message::Log { .. } => self.take_log(from, message),
            Message::Have { term, yes, place, round } => self.take_have(from, term, yes, place, round),
            Message::Alive(_) => {}
        }
    }

    fn look_at_the_time(&mut self) -> Result<(), Error> {
        self.check_histories()?;
        self.join();
        self.greet();
        self.give_up_waiting();
        if self.now >= self.checks_at {
            self.checks_at = self.now + CHECK;
            self.journal.check()?;
        }
        if self.role == Role::Leads {
            self.see_who_is_there();
        } else if self.now >= self.stands_at {
            self.stand();
        }
        self.ask_again();
        Ok(())
    }

    /// Saves what the others are told next. What is decided is only noted now and then, because the others know it too.
    // rule: N1 v1, N9 v1
    fn save(&mut self) -> Result<(), Error> {
        let notes = self.journal.is_behind() && (self.now >= self.notes_at || self.journal.knows_nothing());
        if notes {
            self.notes_at = self.now + NOTE;
        }
        self.journal.save(notes)
    }

    fn count(&self) -> usize {
        self.peers.len()
    }

    /// How many are more than half.
    fn most(&self) -> usize {
        self.count() / 2 + 1
    }

    fn others(&self) -> impl Iterator<Item = usize> + use<D> {
        let id = self.id;
        (0..self.count()).filter(move |n| *n != id)
    }

    /// Whether this time was at least so long ago.
    fn is_past(&self, time: Option<u64>, long: u64) -> bool {
        time.is_none_or(|time| self.now >= time + long)
    }

    fn send(&mut self, to: usize, message: &Message) {
        let bytes = message.to_bytes(self.id, to, self.peers[to].their_pass);
        self.output.push(Out::Send(to, bytes));
    }

    /// A number that looks random and isn't 0 (splitmix64).
    fn any_number(&mut self) -> u64 {
        self.random = self.random.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.random;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z ^ (z >> 31)).max(1)
    }

    /// Stands for the next term if nobody leads until some moment between these two, from now on.
    fn stand_later(&mut self, least: u64, most: u64) {
        self.stands_at = self.now + least + self.any_number() % (most - least);
    }
}
