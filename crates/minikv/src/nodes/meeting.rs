//! How nodes get to know each other: who is there, in which life, with which history, and what a node with an empty folder has to
//! ask the others before it may vote.

use super::messages::{Alive, End, Mark};
use super::{Message, Node, Role, FIRST};
use crate::store::{Disk, Error};
use std::io;

/// Everybody says that often that it is there, and more often to somebody who hasn't answered yet.
const GREET: u64 = 500;
const GREET_AGAIN: u64 = 100;
/// So long a new node waits for those that don't answer.
const NEW: u64 = 2500;
/// After that time a node tells people that it waits.
const TELL: u64 = 2000;
/// A node that comes back has found somebody with its own history by then.
const ALONE: u64 = 3000;

/// What a node knows about another one. A new life of that one starts anew with nothing.
#[derive(Debug, Default)]
pub(super) struct Peer {
    life: u64,
    /// What the other one has to say in every message, and what this one has to say to it. 0 is nothing yet.
    pass: u64,
    pub their_pass: u64,
    history: History,
    /// What it said last, in answer to this life.
    said: Option<Said>,
    greeted: Option<u64>,
    /// Up to where the other one knows everything to be decided.
    decided: u64,
    /// For the one that leads: the next write to send, up to where the other one has the log, the last round that it answered,
    /// until when to wait for an answer to writes, when it said something and when it was told something.
    pub next: u64,
    pub has: u64,
    pub round: u64,
    pub waits_until: u64,
    pub heard: Option<u64>,
    pub told: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum History {
    #[default]
    Unknown,
    Same,
    Other,
}

#[derive(Clone, Copy, Debug)]
struct Said {
    joined: bool,
    term: u64,
    promised: End,
}

impl Peer {
    /// Whether a message with this pass counts.
    pub(super) fn is_heard(&self, pass: u64) -> bool {
        self.pass != 0 && self.pass == pass && self.history == History::Same
    }

    /// Whether the other one listens to this one.
    pub(super) fn is_known(&self) -> bool {
        self.their_pass != 0 && self.history == History::Same
    }
}

fn has(set: u64, n: usize) -> bool {
    set >> n & 1 == 1
}

impl<D: Disk> Node<D> {
    /// Somebody says that it is there.
    // rule: N6 v1, N7 v1
    pub(super) fn meet(&mut self, from: usize, alive: &Alive) {
        let is_new = self.peers[from].life != alive.life;
        if is_new {
            // Whatever an earlier life said doesn't count any more. The other one may have lost its folder.
            self.forget_voice(from);
            let (pass, next) = (self.any_number(), self.journal.last() + 1);
            self.peers[from] = Peer { life: alive.life, pass, next, heard: Some(self.now), ..Peer::default() };
        }
        self.compare(from, alive);
        let peer = &mut self.peers[from];
        peer.decided = alive.decided.place;
        let knows_me = alive.to_life == self.life;
        if knows_me {
            peer.their_pass = alive.pass;
            peer.said = Some(Said { joined: alive.joined, term: alive.term, promised: alive.promised });
        }
        if peer.history == History::Same {
            let seen = if alive.joined { 1 << from } else { 0 };
            self.journal.state.met |= alive.met | seen;
        }
        if is_new || !knows_me {
            self.peers[from].greeted = None;
        }
    }

    /// Whether both know the same writes to be decided, as far as both know any.
    // rule: N7 v1
    fn compare(&mut self, from: usize, alive: &Alive) {
        let mine = self.journal.state.decided;
        let theirs = if alive.decided.place <= mine { alive.decided } else { alive.yours };
        let can_tell = theirs.place <= mine && (theirs.place > 0 || mine == 0 || alive.decided.place == 0);
        if can_tell {
            let same = self.journal.mark(theirs.place) == theirs;
            if !same {
                self.finds_another_history(from);
            } else if self.peers[from].history == History::Unknown {
                self.peers[from].history = History::Same;
            }
        }
    }

    pub(super) fn finds_another_history(&mut self, from: usize) {
        self.peers[from].history = History::Other;
    }

    /// A node that comes back to a group with another history ends, and leaves its files as they are. One that works in a
    /// group goes on without the other one.
    // rule: N7 v1
    pub(super) fn check_histories(&self) -> Result<(), Error> {
        let others = self.peers.iter().filter(|p| p.history == History::Other).count();
        let is_alone = !self.worked && self.is_past(self.started, ALONE);
        if others >= self.most() || others > 0 && is_alone {
            let what = "the other nodes have another history than this one. So writes that were answered with `ok` may be missing \
there. The files of this node stay as they are";
            return Err(Error::Io(io::Error::other(what)));
        }
        Ok(())
    }

    /// A node with an empty folder may have voted and stored something in an earlier life. The others know everything that
    /// matters of it: which terms there were, and how long a log can be of which more than half have everything. So it asks them
    /// before it does anything.
    // rule: N5 v2, N7 v1
    pub(super) fn join(&mut self) {
        if self.journal.state.joined {
            return;
        }
        let said: Vec<Said> = self.others().filter_map(|n| self.peers[n].said).collect();
        let all = said.len() + 1 == self.count();
        let enough = said.len() + 1 >= self.most() && self.is_past(self.started, NEW);
        let may = if self.is_met(self.id) { all && self.lost_folders() < self.most() } else { all || enough };
        if !may {
            return;
        }
        let state = &mut self.journal.state;
        state.joined = true;
        state.term = said.iter().map(|s| s.term).max().unwrap_or(0);
        // It could have voted for anybody in that term.
        state.voted = Some(self.id);
        state.floor = said.iter().map(|s| s.promised).max().unwrap_or_default();
        self.stand_later(FIRST.0, FIRST.1);
    }

    fn is_met(&self, n: usize) -> bool {
        has(self.journal.state.met, n)
    }

    /// How many are there that were met before and know nothing of it.
    fn lost_folders(&self) -> usize {
        let lost = |n: &usize| self.is_met(*n) && self.peers[*n].said.is_some_and(|s| !s.joined);
        1 + self.others().filter(lost).count()
    }

    /// Those for which a node with a lost folder waits, once people should know.
    // rule: N7 v1
    pub(crate) fn waits_for(&self) -> Vec<usize> {
        if self.journal.state.joined || !self.is_met(self.id) || !self.is_past(self.started, TELL) {
            return vec![];
        }
        self.others().filter(|n| self.peers[*n].said.is_none_or(|s| !s.joined)).collect()
    }

    /// Those that have another history.
    // rule: N12 v1
    pub(crate) fn strangers(&self) -> Vec<usize> {
        self.others().filter(|n| self.peers[*n].history == History::Other).collect()
    }

    /// Says to the others that it is there.
    // rule: N6 v1
    pub(super) fn greet(&mut self) {
        for n in self.others() {
            let peer = &self.peers[n];
            let often = if peer.is_known() { GREET } else { GREET_AGAIN };
            if !self.is_past(peer.greeted, often) {
                continue;
            }
            let decided = self.journal.state.decided;
            // Nothing if this node doesn't know so much.
            let yours = if peer.decided <= decided { self.journal.mark(peer.decided) } else { Mark { place: u64::MAX, sum: 0 } };
            let state = &self.journal.state;
            let alive = Alive {
                life: self.life,
                to_life: peer.life,
                pass: peer.pass,
                joined: state.joined,
                met: state.met,
                term: state.term,
                promised: self.journal.promised(),
                decided: self.journal.mark(decided),
                yours,
            };
            self.peers[n].greeted = Some(self.now);
            self.send(n, &Message::Alive(alive));
        }
    }

    fn forget_voice(&mut self, from: usize) {
        if let Role::Stands { voices, .. } = &mut self.role {
            *voices &= !(1 << from);
        }
    }
}
