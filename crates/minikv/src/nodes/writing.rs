//! How writes get to all nodes, and when they are decided.

use super::journal::Entry;
use super::meeting::Peer;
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
        self.worked = Some(self.now);
        let next = self.journal.last() + 1;
        for n in self.others() {
            let peer = &mut self.peers[n];
            (peer.next, peer.has, peer.noted, peer.round, peer.waits_until, peer.told_place) = (next, 0, 0, 0, 0, 0);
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
    // rule: N3 v1, N5 v2
    pub(super) fn see_who_is_there(&mut self) {
        let there = self.others().filter(|n| !self.is_past(self.peers[*n].heard, LONELY)).count();
        if there + 1 < self.most() {
            self.follow();
        } else {
            self.worked = Some(self.now);
        }
    }

    /// The largest number that more than half of the nodes have reached, if this one has reached `mine`.
    fn reached(&self, mine: u64, by: impl Fn(&Peer) -> u64) -> u64 {
        let mut all: Vec<u64> = self.others().map(|n| by(&self.peers[n])).chain([mine]).collect();
        all.sort_unstable();
        all[self.count() - self.most()]
    }

    /// Finds out what is decided, carries it out and answers. The one that leads waits until the disks of more than half know that a
    /// write is decided, not only the write. If a folder is lost then and the group begins anew without that write, the
    /// others find out that they have another history.
    // rule: N1 v1, N2 v1, N7 v1
    pub(super) fn decide(&mut self) -> Result<(), Error> {
        let mut known = self.journal.decided;
        if self.role == Role::Leads {
            let held = self.reached(self.journal.last(), |peer| peer.has);
            // A write of an earlier term could still be replaced, unless one of this term is behind it.
            if held > self.journal.decided && self.journal.term_at(held) == self.journal.state.term {
                self.journal.decided = held;
            }
            known = self.reached(self.journal.noted(), |peer| peer.noted).min(self.journal.decided);
        }
        self.waiting.look(&self.table);
        while self.table.done < known {
            self.table.carry_out(&self.journal.get(self.table.done + 1)?)?;
            self.waiting.written(&self.table, &mut self.output);
            self.waiting.look(&self.table);
        }
        // Only who still leads knows the newest writes.
        let round = self.reached(u64::MAX, |peer| peer.round);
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
            // The other one can only note what it has.
            let tells = self.journal.decided.min(peer.next - 1) > peer.told_place;
            if peer.is_known() && (sends || asks || tells || self.is_past(peer.told, BEAT)) {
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
        let (term, decided) = (self.journal.state.term, self.journal.decided);
        let before = self.journal.mark(next - 1);
        self.peers[n].told_place = decided.min(next - 1 + writes.len() as u64);
        Ok(Message::Log { term, before, decided, round: self.waiting.round, writes })
    }

    /// Takes what the one that leads sent. The answer says how far this node has the same log.
    // rule: N1 v1, N6 v1
    pub(super) fn take_log(&mut self, from: usize, message: Message) {
        let Message::Log { term, before, decided, round, writes } = message else { return };
        self.see_term(term);
        if term < self.journal.state.term {
            let term = self.journal.state.term;
            return self.send(from, &Message::Have { term, yes: false, place: 0, noted: 0, round: 0 });
        }
        self.role = Role::Follows;
        self.heard = Some(self.now);
        self.stand_later(LEAST, MOST);
        let known = self.journal.decided;
        let place = before.place + writes.len() as u64;
        let yes = before.place <= self.journal.last() && self.journal.mark(before.place) == before;
        // Whoever leads has everything that is decided.
        let is_other = !yes && before.place <= known || yes && !self.take_writes(before, writes);
        if is_other {
            return self.finds_another_history(from);
        }
        self.worked = Some(self.now);
        if yes {
            self.journal.decided = known.max(decided.min(place));
        }
        self.send(from, &Message::Have { term, yes, place: if yes { place } else { known }, noted: self.journal.decided, round });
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
                if mark.place <= self.journal.decided {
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

    pub(super) fn take_have(&mut self, from: usize, message: Message) {
        let Message::Have { term, yes, place, noted, round } = message else { return };
        self.see_term(term);
        if self.role != Role::Leads || term != self.journal.state.term || place > self.journal.last() {
            return;
        }
        let now = self.now;
        let peer = &mut self.peers[from];
        peer.heard = Some(now);
        peer.round = peer.round.max(round);
        peer.noted = peer.noted.max(noted);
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
