//! How the nodes choose the one that leads.

use super::messages::End;
use super::{Message, Node, Role};
use crate::store::Disk;

/// Whoever heard of one that leads a shorter time ago than that wants no other one.
pub(super) const LEAST: u64 = 1000;
/// Somebody stands after a time between these two without one that leads, so that seldom two stand at the same moment.
pub(super) const MOST: u64 = 2000;
/// So long it waits for votes before it asks again.
const ASK: u64 = 200;

impl<D: Disk> Node<D> {
    /// Nobody leads, so this node asks the others for their votes. First it only asks whether it would get them, and changes nothing.
    /// Otherwise one that was cut off for a while would come back with a high term and stop the one that leads.
    // rule: N5 v1
    pub(super) fn stand(&mut self) {
        self.stand_later(LEAST, MOST);
        self.role = Role::Follows;
        // It must not lead with less than it promised to have.
        if self.journal.state.joined && self.journal.end() >= self.journal.state.floor {
            self.ask_for_votes(true);
        }
    }

    fn ask_for_votes(&mut self, trial: bool) {
        if !trial {
            self.journal.state.term += 1;
            self.journal.state.voted = Some(self.id);
        }
        self.role = Role::Stands { trial, voices: 1 << self.id };
        self.asks_at = self.now;
        self.count_voices();
    }

    /// Asks those that haven't said yes, now and again, because messages get lost.
    // rule: N5 v1
    pub(super) fn ask_again(&mut self) {
        let Role::Stands { trial, voices } = self.role else { return };
        if self.now < self.asks_at {
            return;
        }
        self.asks_at = self.now + ASK;
        let (term, end) = (self.journal.state.term + u64::from(trial), self.journal.end());
        for n in self.others().filter(|n| voices >> n & 1 == 0) {
            if self.peers[n].is_known() {
                self.send(n, &Message::Ask { trial, term, end });
            }
        }
    }

    /// Votes for one node in each term, and only for one that has at least what this node promised to have.
    // rule: N1 v1, N7 v1
    pub(super) fn vote(&mut self, from: usize, trial: bool, asked: u64, end: End) {
        if !trial {
            self.see_term(asked);
        }
        let state = &self.journal.state;
        let has_enough = end >= self.journal.promised();
        let yes = has_enough
            && if trial {
                asked > state.term && self.role != Role::Leads && self.is_past(self.heard, LEAST)
            } else {
                asked == state.term && state.voted.is_none_or(|n| n == from)
            };
        if yes && !trial {
            self.journal.state.voted = Some(from);
            self.stand_later(LEAST, MOST);
        }
        let term = self.journal.state.term;
        self.send(from, &Message::Voice { trial, asked, term, yes });
    }

    pub(super) fn count_voice(&mut self, from: usize, trial: bool, asked: u64, term: u64, yes: bool) {
        self.see_term(term);
        let now_asked = self.journal.state.term + u64::from(trial);
        match &mut self.role {
            Role::Stands { trial: on_trial, voices } if yes && *on_trial == trial && asked == now_asked => {
                *voices |= 1 << from;
                self.count_voices();
            }
            _ => {}
        }
    }

    // rule: N2 v1
    fn count_voices(&mut self) {
        let Role::Stands { trial, voices } = self.role else { return };
        if (voices.count_ones() as usize) < self.most() {
            return;
        }
        if trial {
            self.ask_for_votes(false);
        } else {
            self.begin_to_lead();
        }
    }

    /// Nobody leads in an old term.
    // rule: N2 v1
    pub(super) fn see_term(&mut self, term: u64) {
        if term > self.journal.state.term {
            self.journal.state.term = term;
            self.journal.state.voted = None;
            self.follow();
        }
    }

    /// Whoever waits for an answer has to ask again.
    // rule: N3 v1
    pub(super) fn follow(&mut self) {
        if self.role == Role::Leads {
            self.stand_later(LEAST, MOST);
        }
        self.role = Role::Follows;
        self.waiting.all_ask_again(&mut self.output);
    }
}
