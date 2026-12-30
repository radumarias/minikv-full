//! The lines of clients, and those who wait for their answers.

use super::journal::{Entry, Journal};
use super::table::{value_at, Place, Table};
use super::{Node, Out, Role};
use crate::lines::{parse, Line};
use crate::store::{check_key, check_value, end_after, Change, Disk, Error, Write};
use std::collections::VecDeque;

/// Nobody waits longer for an answer.
const PATIENCE: u64 = 3000;

/// A `put` or `del` that is in the log, or a `swap` that became a `put`.
struct Writer {
    number: u64,
    place: u64,
    until: u64,
}

/// A `get`, or a `swap` that found another value. A `no` has to be as sure as a value.
struct Looker {
    number: u64,
    until: u64,
    /// Nothing for a `swap`.
    key: Option<Vec<u8>>,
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
    Write(Write),
    /// The key, the old value and the new one.
    Swap(&'a [u8], &'a [u8], &'a [u8]),
}

fn retry(number: u64) -> Out {
    Out::Answer(number, b"retry".to_vec())
}

/// What a line says, or why it is wrong. A `get` is written like a `del`.
// rule: N4 v3, N13 v2
fn understand(line: &[u8]) -> Result<Said<'_>, &'static str> {
    if let Some(key) = line.strip_prefix(b"get ") {
        return parse(&[b"del ", key].concat()).map(|_| Said::Get(key));
    }
    if let Some(words) = line.strip_prefix(b"swap ") {
        return understand_swap(words);
    }
    if !line.starts_with(b"put ") && !line.starts_with(b"del ") {
        return Err("it isn't `put K V`, `swap K OLD NEW`, `del K` or `get K`");
    }
    match parse(line)? {
        Line::Write(write) => Ok(Said::Write(write)),
        Line::Compact => Err("a node can't do that"),
    }
}

/// What stands behind `swap `.
// rule: N13 v2
fn understand_swap(words: &[u8]) -> Result<Said<'_>, &'static str> {
    let mut words = words.splitn(3, |b| *b == b' ');
    let (Some(key), Some(old), Some(new)) = (words.next(), words.next(), words.next()) else {
        return Err("a space has to stand behind the key, and another one behind the old value");
    };
    match check_key(key).and_then(|()| check_value(old)).and_then(|()| check_value(new)) {
        Err(Error::Limit(what)) => Err(what),
        _ => Ok(Said::Swap(key, old, new)),
    }
}

/// What goes into the log. The time of a value begins now.
// rule: N14 v1
fn entry_of(write: &Write, now: u64) -> Entry<'_> {
    match write {
        Write::Plain(Change::Put(key, value)) => Entry::Put(key, value),
        Write::Plain(Change::Del(key)) => Entry::Del(key),
        Write::PutFor(key, value, seconds) => Entry::PutUntil(key, value, end_after(now, *seconds)),
    }
}

impl<D: Disk> Node<D> {
    // rule: N3 v2, N4 v3
    pub(super) fn take_line(&mut self, number: u64, line: &[u8]) -> Result<(), Error> {
        let said = match understand(line) {
            Ok(said) => said,
            Err(what) => {
                self.output.push(Out::Answer(number, format!("error {what}").into_bytes()));
                return Ok(());
            }
        };
        if self.role != Role::Leads {
            self.output.push(retry(number));
            return Ok(());
        }
        match said {
            Said::Get(key) => self.get(number, key)?,
            Said::Write(write) => self.write(number, entry_of(&write, self.journal.clock())),
            Said::Swap(key, old, new) if self.is_value(key, old)? => self.write(number, Entry::Put(key, new)),
            Said::Swap(..) => self.answer_later(number, None),
        }
        Ok(())
    }

    fn write(&mut self, number: u64, entry: Entry) {
        self.add(entry);
        self.waiting.writers.push_back(Writer { number, place: self.journal.last(), until: self.now + PATIENCE });
    }

    // rule: N2 v1, N14 v1
    fn get(&mut self, number: u64, key: &[u8]) -> Result<(), Error> {
        // If the time of the key is over, that is in the log now, and in front of the answer. Without times there is nothing to look for.
        if self.journal.has_times {
            self.place_now(key)?;
        }
        self.answer_later(number, Some(key.to_vec()));
        Ok(())
    }

    // rule: N2 v1
    fn answer_later(&mut self, number: u64, key: Option<Vec<u8>>) {
        let (until, place) = (self.now + PATIENCE, self.journal.last());
        self.waiting.add_looker(number, until, key, place);
    }

    /// Where the value of the key stands behind all writes in the log, also those of which nobody knows yet whether they count. An
    /// answer counts only if all of them do, so this is right whenever it matters. If the time of the value is over by the clock of this
    /// computer, that goes into the log before anybody hears of it. So nobody with another clock can show the value again.
    // rule: N13 v2, N14 v1
    fn place_now(&mut self, key: &[u8]) -> Result<Option<Place>, Error> {
        while self.table.next_ahead() <= self.journal.last() {
            let bytes = self.journal.get(self.table.next_ahead())?;
            self.table.look_ahead(&bytes)?;
        }
        let place = self.table.place_ahead(key);
        if place.is_some_and(|place| place.has_ended(self.journal.clock())) {
            self.add(Entry::Ended(key));
            return Ok(None);
        }
        Ok(place)
    }

    /// Whether this is the value of the key now. The disk is read only if the length is right. So a short line never costs a long
    /// value, and no client holds up the others with many of them.
    // rule: N13 v2, N8 v1
    fn is_value(&mut self, key: &[u8], value: &[u8]) -> Result<bool, Error> {
        match self.place_now(key)?.filter(|place| place.len as usize == value.len()) {
            Some(place) => Ok(value_at(&self.journal, place.at)? == value),
            None => Ok(false),
        }
    }

    // rule: N3 v2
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
    fn add_looker(&mut self, number: u64, until: u64, key: Option<Vec<u8>>, place: u64) {
        self.asks = true;
        self.lookers.push_back(Looker { number, until, key, place, round: self.round + 1, found: None });
    }

    /// Whether the others have to be asked now, because somebody looks.
    pub(super) fn begin_round(&mut self) -> bool {
        self.round += u64::from(self.asks);
        std::mem::take(&mut self.asks)
    }

    /// The write that was just carried out gets its answer, if somebody here waits for it.
    // rule: N1 v2, N3 v2
    pub(super) fn written(&mut self, table: &Table, output: &mut Vec<Out>) {
        if let Some(writer) = self.writers.pop_front_if(|w| w.place == table.done) {
            output.push(Out::Answer(writer.number, format!("ok {}", table.number).into_bytes()));
        }
    }

    /// Everybody who comes before the next write looks now.
    // rule: N2 v1
    pub(super) fn look(&mut self, table: &Table) {
        while let Some(looker) = self.lookers.get_mut(self.found).filter(|l| l.place <= table.done) {
            looker.found = Some(looker.key.as_ref().and_then(|key| table.place(key)));
            self.found += 1;
        }
    }

    /// Answers those who have looked, and those who heard `no`, if this node still led after they had come.
    // rule: N2 v1
    pub(super) fn shown<D: Disk>(&mut self, round: u64, journal: &Journal<D>, output: &mut Vec<Out>) -> Result<(), Error> {
        while let Some(Looker { number, key, found: Some(place), .. }) = self.lookers.pop_front_if(|l| l.found.is_some() && l.round <= round) {
            self.found -= 1;
            let answer = match place {
                Some(place) => [b"value ", &value_at(journal, place)?[..]].concat(),
                None if key.is_none() => b"no".to_vec(),
                None => b"none".to_vec(),
            };
            output.push(Out::Answer(number, answer));
        }
        Ok(())
    }

    // rule: N3 v2
    pub(super) fn all_ask_again(&mut self, output: &mut Vec<Out>) {
        output.extend(self.writers.drain(..).map(|w| retry(w.number)));
        output.extend(self.lookers.drain(..).map(|l| retry(l.number)));
        self.found = 0;
        self.asks = false;
    }
}
