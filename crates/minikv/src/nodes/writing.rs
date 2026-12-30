//! How writes get to all nodes, and when they are decided.

use super::journal::Entry;
use super::messages::Mark;
use super::voting::{LEAST, MOST};
use super::{Message, Node, Role};
use crate::store::{Disk, Error};

/// The one that leads says something at least that often.
const BEAT: u64 = 100;
/// So long it waits for an answer to writes before it sends them again.
const AGAIN: u64 = 1000;
/// If it hears from fewer than half for so long, it stops to lead.
const LONELY: u64 = 2000;
/// About as many bytes go into one message.
const PIECE: usize = 1 << 20;

impl<D: Disk> Node<D> {
    /// The first write of a term says only that it began. Once it is decided, everything before it is, too.
    // rule: N2 v1
    pub(super) fn begin_to_lead(&mut self) {
        self.role = Role::Leads;
        self.worked = true;
        let next = self.journal.last() + 1;
        for n in self.others() {
            let peer = &mut self.peers[n];
            (peer.next, peer.has, peer.round, peer.waits_until) = (next, 0, 0, 0);
            (peer.heard, peer.told) = (Some(self.now), None);
        }
        self.waiting.round = 0;
        let begin = Entry::Begin(self.any_number());
        self.add(begin);
    }

    pub(super) fn add(&mut self, entry: Entry) {
        let bytes = entry.to_bytes(self.journal.state.term);
        assert!(self.journal.add(bytes), "a write that this node made can be read");
    }

    /// Without more than half of the others nobody gets an answer.
    // rule: N3 v1, N5 v1
    pub(super) fn see_who_is_there(&mut self) {
        let there = self.others().filter(|n| !self.is_past(self.peers[*n].heard, LONELY)).count();
        if there + 1 < self.most() {
            self.follow();
        }
    }

    /// The largest number that more than half of the nodes have reached. This node has reached all.
    fn reached(&self, by: impl Fn(usize) -> u64) -> u64 {
        let mut all: Vec<u64> = self.others().map(by).chain([u64::MAX]).collect();
        all.sort_unstable();
        all[self.count() - self.most()]
    }

    /// Finds out what is decided, carries it out and answers.
    // rule: N1 v1, N2 v1
    pub(super) fn decide(&mut self) -> Result<(), Error> {
        if self.role == Role::Leads {
            let held = self.reached(|n| self.peers[n].has).min(self.journal.last());
            // A write of an earlier term could still be replaced, unless one of this term is behind it.
            if held > self.journal.state.decided && self.journal.term_at(held) == self.journal.state.term {
                self.journal.state.decided = held;
            }
        }
        self.waiting.look(&self.table);
        while self.table.done < self.journal.state.decided {
            self.table.carry_out(&self.journal.get(self.table.done + 1)?)?;
            self.waiting.written(&self.table, &mut self.output);
            self.waiting.look(&self.table);
        }
        // Only who still leads knows the newest writes.
        let round = self.reached(|n| self.peers[n].round);
        self.waiting.shown(round, &self.journal, &mut self.output)
    }

    /// Sends the others what they need: writes, a question for those who `get`, or that somebody leads.
    // rule: N2 v1, N6 v1
    pub(super) fn lead(&mut self) -> Result<(), Error> {
        if self.role != Role::Leads {
            return Ok(());
        }
        let asks = self.waiting.begin_round();
        for n in self.others() {
            let peer = &self.peers[n];
            let sends = peer.next <= self.journal.last() && self.now >= peer.waits_until;
            if peer.is_known() && (sends || asks || self.is_past(peer.told, BEAT)) {
                let message = self.log_for(n, sends)?;
                self.peers[n].told = Some(self.now);
                self.send(n, &message);
            }
        }
        Ok(())
    }

    fn log_for(&mut self, n: usize, sends: bool) -> Result<Message, Error> {
        let next = self.peers[n].next;
        let (mut writes, mut bytes) = (vec![], 0);
        if sends {
            self.peers[n].waits_until = self.now + AGAIN;
            for place in next..=self.journal.last() {
                writes.push(self.journal.get(place)?);
                bytes += writes.last().map_or(0, Vec::len);
                if bytes >= PIECE {
                    break;
                }
            }
        }
        let (term, decided) = (self.journal.state.term, self.journal.state.decided);
        let before = self.journal.mark(next - 1);
        Ok(Message::Log { term, before, decided, round: self.waiting.round, writes })
    }

    /// Takes what the one that leads sent. The answer says how far this node has the same log.
    // rule: N1 v1, N6 v1
    pub(super) fn take_log(&mut self, from: usize, message: Message) {
        let Message::Log { term, before, decided, round, writes } = message else { return };
        self.see_term(term);
        if term < self.journal.state.term {
            let term = self.journal.state.term;
            return self.send(from, &Message::Have { term, yes: false, place: 0, round: 0 });
        }
        self.role = Role::Follows;
        (self.heard, self.worked) = (Some(self.now), true);
        self.stand_later(LEAST, MOST);
        let known = self.journal.state.decided;
        let place = before.place + writes.len() as u64;
        let yes = before.place <= self.journal.last() && self.journal.mark(before.place) == before;
        // Whoever leads has everything that is decided.
        let is_other = !yes && before.place <= known || yes && !self.take_writes(before, writes);
        if is_other {
            return self.finds_another_history(from);
        }
        if yes {
            self.journal.state.decided = known.max(decided.min(place));
        }
        self.send(from, &Message::Have { term, yes, place: if yes { place } else { known }, round });
    }

    /// Adds what is missing, and replaces what is different. False if something would be replaced that is decided.
    // rule: N1 v1
    fn take_writes(&mut self, before: Mark, writes: Vec<Vec<u8>>) -> bool {
        let mut mark = before;
        for bytes in writes {
            mark = Mark { place: mark.place + 1, sum: crate::checksum::checksum(mark.sum, &bytes) };
            if mark.place <= self.journal.last() {
                if self.journal.mark(mark.place) == mark {
                    continue;
                }
                if mark.place <= self.journal.state.decided {
                    return false;
                }
                self.journal.cut(mark.place - 1);
            }
            if !self.journal.add(bytes) {
                return false;
            }
        }
        true
    }

    pub(super) fn take_have(&mut self, from: usize, term: u64, yes: bool, place: u64, round: u64) {
        self.see_term(term);
        if self.role != Role::Leads || term != self.journal.state.term || place > self.journal.last() {
            return;
        }
        let now = self.now;
        let peer = &mut self.peers[from];
        peer.heard = Some(now);
        peer.round = peer.round.max(round);
        if yes {
            peer.has = peer.has.max(place);
        }
        // An answer to a question without writes doesn't end the waiting for one with writes.
        if !yes || place >= peer.next {
            peer.waits_until = 0;
            peer.next = place.max(peer.has) + 1;
        }
    }
}
