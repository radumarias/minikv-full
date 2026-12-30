//! The lines of clients, and those who wait for their answers.

use super::journal::{Entry, Journal};
use super::table::{value_at, Table};
use super::{Node, Out, Role};
use crate::lines::{parse, Line};
use crate::store::{Change, Disk, Error, Write};
use std::collections::VecDeque;

/// Nobody waits longer for an answer.
const PATIENCE: u64 = 3000;

/// A `put` or `del` that is in the log.
struct Writer {
    number: u64,
    place: u64,
    until: u64,
}

/// A `get`.
struct Looker {
    number: u64,
    until: u64,
    key: Vec<u8>,
    /// It comes behind the write at this place, and before the next one.
    place: u64,
    /// More than half have to say in this round or a later one that they know nobody else who leads.
    round: u64,
    /// Where the value stands, once the write before it is carried out. Nothing inside if there is none.
    found: Option<Option<u64>>,
}

/// Everybody who waits, in the order in which they came.
#[derive(Default)]
pub(super) struct Waiting {
    writers: VecDeque<Writer>,
    lookers: VecDeque<Looker>,
    /// How many of the lookers have found their value.
    found: usize,
    /// Counts how often the one that leads asked the others whether it still does.
    pub round: u64,
    asks: bool,
}

/// What a client can say to a node.
enum Said<'a> {
    Get(&'a [u8]),
    Write(Change),
}

fn retry(number: u64) -> Out {
    Out::Answer(number, b"retry".to_vec())
}

/// What a line says, or why it is wrong. A `get` is written like a `del`.
// rule: N4 v1
fn understand(line: &[u8]) -> Result<Said<'_>, &'static str> {
    if let Some(key) = line.strip_prefix(b"get ") {
        return parse(&[b"del ", key].concat()).map(|_| Said::Get(key));
    }
    match parse(line) {
        Ok(Line::Write(Write::Plain(change))) => Ok(Said::Write(change)),
        Ok(Line::Write(Write::PutFor(..))) => Err("a node can't store a value for some time only"),
        Ok(Line::Compact) => Err("a node knows no `compact`"),
        Err("it isn't `put K V`, `put K V ttl SECONDS`, `del K` or `compact`") => Err("it isn't `put K V`, `del K` or `get K`"),
        Err(what) => Err(what),
    }
}

impl<D: Disk> Node<D> {
    // rule: N3 v1, N4 v1
    pub(super) fn take_line(&mut self, number: u64, line: &[u8]) {
        let said = match understand(line) {
            Ok(said) => said,
            Err(what) => return self.output.push(Out::Answer(number, format!("error {what}").into_bytes())),
        };
        if self.role != Role::Leads {
            return self.output.push(retry(number));
        }
        let until = self.now + PATIENCE;
        match said {
            Said::Get(key) => self.waiting.add_looker(number, until, key, self.journal.last()),
            Said::Write(change) => {
                match &change {
                    Change::Put(key, value) => self.add(Entry::Put(key, value)),
                    Change::Del(key) => self.add(Entry::Del(key)),
                }
                self.waiting.writers.push_back(Writer { number, place: self.journal.last(), until });
            }
        }
    }

    // rule: N3 v1
    pub(super) fn give_up_waiting(&mut self) {
        let Waiting { writers, lookers, found, .. } = &mut self.waiting;
        while let Some(writer) = writers.pop_front_if(|w| w.until <= self.now) {
            self.output.push(retry(writer.number));
        }
        while let Some(looker) = lookers.pop_front_if(|l| l.until <= self.now) {
            *found = found.saturating_sub(1);
            self.output.push(retry(looker.number));
        }
    }
}

impl Waiting {
    // rule: N2 v1
    fn add_looker(&mut self, number: u64, until: u64, key: &[u8], place: u64) {
        self.asks = true;
        self.lookers.push_back(Looker { number, until, key: key.to_vec(), place, round: self.round + 1, found: None });
    }

    /// Whether the others have to be asked now, because somebody looks.
    pub(super) fn begin_round(&mut self) -> bool {
        self.round += u64::from(self.asks);
        std::mem::take(&mut self.asks)
    }

    /// The write that was just carried out gets its answer, if somebody here waits for it.
    // rule: N1 v1, N3 v1
    pub(super) fn written(&mut self, table: &Table, output: &mut Vec<Out>) {
        if let Some(writer) = self.writers.pop_front_if(|w| w.place == table.done) {
            output.push(Out::Answer(writer.number, format!("ok {}", table.number).into_bytes()));
        }
    }

    /// Everybody who comes before the next write looks now.
    // rule: N2 v1
    pub(super) fn look(&mut self, table: &Table) {
        while let Some(looker) = self.lookers.get_mut(self.found).filter(|l| l.place <= table.done) {
            looker.found = Some(table.place(&looker.key));
            self.found += 1;
        }
    }

    /// Answers those who have looked, if this node still led after they had come.
    // rule: N2 v1
    pub(super) fn shown<D: Disk>(&mut self, round: u64, journal: &Journal<D>, output: &mut Vec<Out>) -> Result<(), Error> {
        while let Some(Looker { number, found: Some(place), .. }) = self.lookers.pop_front_if(|l| l.found.is_some() && l.round <= round) {
            self.found -= 1;
            let answer = match place {
                Some(place) => [b"value ", &value_at(journal, place)?[..]].concat(),
                None => b"none".to_vec(),
            };
            output.push(Out::Answer(number, answer));
        }
        Ok(())
    }

    // rule: N3 v1
    pub(super) fn all_ask_again(&mut self, output: &mut Vec<Out>) {
        output.extend(self.writers.drain(..).map(|w| retry(w.number)));
        output.extend(self.lookers.drain(..).map(|l| retry(l.number)));
        self.found = 0;
        self.asks = false;
    }
}
