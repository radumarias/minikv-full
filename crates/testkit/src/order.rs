//! Whether answers fit one order in which each write and each look has its moment between its question and its answer.

use std::collections::HashSet;

/// What was asked about one key, and what came back.
#[derive(Clone, Debug)]
pub struct Asked {
    /// When it was sent.
    pub start: u64,
    /// When the answer came. The largest number if none came.
    pub end: u64,
    pub what: What,
    /// Nobody knows whether it happened. If it did, it was between `start` and `end`.
    pub maybe: bool,
    /// One that has to come before this one, though its answer came later: they were lines of one connection.
    pub after: Option<usize>,
}

/// Nothing stands for a key that isn't there.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Wrote(Option<String>),
    Saw(Option<String>),
    /// The second value took the place of the first.
    Swapped(String, String),
    /// Somebody wanted to swap this value, and it wasn't there.
    WasNot(String),
    /// The time of this value was over.
    Ended(String),
}

impl What {
    /// Whether this can be so while the key has this value, and which one it has afterwards.
    fn after(&self, value: &Option<String>) -> Option<Option<String>> {
        match self {
            What::Wrote(new) => Some(new.clone()),
            What::Saw(v) => (v == value).then(|| value.clone()),
            What::Swapped(old, new) => (value.as_ref() == Some(old)).then(|| Some(new.clone())),
            What::WasNot(old) => (value.as_ref() != Some(old)).then(|| value.clone()),
            What::Ended(old) => (value.as_ref() == Some(old)).then_some(None),
        }
    }

    fn changes_nothing(&self) -> bool {
        matches!(self, What::Saw(_) | What::WasNot(_))
    }
}

/// So many orders are tried before somebody has to look why there are so many.
const MOST: usize = 300_000;

/// Whether there is an order of everything that was asked about one key, which isn't there at first.
pub fn fits_one_order(all: &[Asked]) -> bool {
    look_for_an_order(all).expect("too many orders to try")
}

/// The same, or nothing if there are too many to try.
pub fn look_for_an_order(all: &[Asked]) -> Option<bool> {
    let search = Search { all, spare: spare(all), idle: idle(all), over: over(all) };
    let mut tried = HashSet::new();
    let mut open = vec![(vec![false; all.len()], None::<String>)];
    while let Some((mut done, value)) = open.pop() {
        search.look_around(&mut done, &value);
        if (0..all.len()).all(|n| done[n] || search.spare[n] || search.idle[n]) {
            return Some(true);
        }
        if tried.len() > MOST {
            return None;
        }
        if tried.insert((done.clone(), value.clone())) {
            search.go_on(&done, &value, &mut open);
        }
    }
    Some(false)
}

/// Those that may have happened, and nobody saw what they wrote. They matter only as the reason why a swap missed its value, or why
/// there was none, if the time of what they wrote was over.
fn spare(all: &[Asked]) -> Vec<bool> {
    let needs = |a: &Asked| match &a.what {
        What::Saw(value) => Some(value.clone()),
        What::Swapped(old, _) | What::WasNot(old) => Some(Some(old.clone())),
        What::Wrote(_) | What::Ended(_) => None,
    };
    let needed: HashSet<Option<String>> = all.iter().filter_map(needs).collect();
    let is_seen = |a: &Asked| match &a.what {
        What::Wrote(value) => needed.contains(value),
        What::Swapped(_, new) => needed.contains(&Some(new.clone())),
        // Its place matters also for the writes that come after it.
        What::Ended(_) => true,
        What::Saw(_) | What::WasNot(_) => false,
    };
    all.iter().map(|a| a.maybe && !is_seen(a)).collect()
}

/// Those that may still happen when everybody has got an answer, and nobody waits for them. Nobody has to decide that they don't.
fn idle(all: &[Asked]) -> Vec<bool> {
    let is_awaited = |n: usize| all.iter().any(|a| a.after == Some(n));
    (0..all.len()).map(|n| all[n].maybe && all[n].end == u64::MAX && !is_awaited(n)).collect()
}

/// For each write with a time the end of its value.
fn over(all: &[Asked]) -> Vec<Option<usize>> {
    let end_of = |value: &String| all.iter().position(|a| matches!(&a.what, What::Ended(v) if v == value));
    all.iter().map(|a| if let What::Wrote(Some(value)) = &a.what { end_of(value) } else { None }).collect()
}

struct Search<'a> {
    all: &'a [Asked],
    over: Vec<Option<usize>>,
    spare: Vec<bool>,
    idle: Vec<bool>,
}

/// What was done already, and the value that it left.
type State = (Vec<bool>, Option<String>);

impl Search<'_> {
    /// Everybody who looks and sees this value can do that now, and everybody who misses another one.
    fn look_around(&self, done: &mut [bool], value: &Option<String>) {
        let fits = |n: &usize| self.all[*n].what.changes_nothing() && self.all[*n].what.after(value).is_some();
        while let Some(next) = self.ready(done).into_iter().find(fits) {
            done[next] = true;
        }
    }

    /// All that can come next. What is pushed last is tried first, and that is what happened for sure.
    fn go_on(&self, done: &[bool], value: &Option<String>, open: &mut Vec<State>) {
        let ready = self.ready(done);
        let is_waiting = |of: fn(&What) -> bool| ready.iter().any(|n| of(&self.all[*n].what));
        let missed = is_waiting(|what| matches!(what, What::WasNot(_)));
        let none = is_waiting(|what| *what == What::Saw(None));
        if missed || none {
            open.extend(self.reasons(done, value, missed).into_iter().map(|n| self.carry_out(n, done, value).expect("it was looked at")));
        }
        let (maybe, sure): (Vec<usize>, Vec<usize>) = ready.into_iter().partition(|n| self.all[*n].maybe);
        for next in maybe.into_iter().chain(sure) {
            if self.all[next].maybe && !self.idle[next] {
                open.push((with(next, done), value.clone()));
            }
            open.extend(self.carry_out(next, done, value));
        }
    }

    fn carry_out(&self, next: usize, done: &[bool], value: &Option<String>) -> Option<State> {
        self.all[next].what.after(value).map(|new| (with(next, done), new))
    }

    /// Those that can be the next: nothing that is still open was answered before they were asked.
    fn ready(&self, done: &[bool]) -> Vec<usize> {
        let first_end = self.first_end(done);
        let is_done = |before: usize| done[before] || self.spare[before];
        let may = |n: &usize| !done[*n] && !self.spare[*n] && self.all[*n].start <= first_end && self.all[*n].after.is_none_or(is_done);
        (0..self.all.len()).filter(may).collect()
    }

    fn first_end(&self, done: &[bool]) -> u64 {
        (0..self.all.len()).filter(|n| !done[*n] && !self.spare[*n]).map(|n| self.all[n].end).min().unwrap_or(u64::MAX)
    }

    /// Somebody missed the value that is there, or found none, so something that nobody saw may have come before. It makes no difference
    /// which one it is, so it is the one that can wait least, of the writes, of those with a time and of the swaps. If nobody
    /// `missed` the value, only a write helps whose time is over by now.
    fn reasons(&self, done: &[bool], value: &Option<String>, missed: bool) -> Vec<usize> {
        let first_end = self.first_end(done);
        let last_start = (0..self.all.len()).filter(|n| done[*n]).map(|n| self.all[n].start).max().unwrap_or(0);
        let mut passed = vec![false; self.all.len()];
        for n in (0..self.all.len()).filter(|n| done[*n]) {
            // The lines in front of it on the same connection can't come any more.
            let mut line = self.all[n].after;
            while let Some(before) = line {
                passed[before] = true;
                line = self.all[before].after;
            }
        }
        let may = |n: &usize| {
            let a = &self.all[*n];
            self.spare[*n] && !done[*n] && !passed[*n] && a.start <= first_end && last_start <= a.end && a.what.after(value).is_some_and(|new| new != *value)
        };
        let first = |is_right: &dyn Fn(&usize) -> bool| (0..self.all.len()).filter(may).filter(|n| is_right(n)).min_by_key(|n| self.all[*n].end);
        let is_swap = |n: &usize| matches!(self.all[*n].what, What::Swapped(..));
        let is_over = |n: &usize| self.over[*n].is_some_and(|end| self.all[end].start <= first_end);
        let reasons = [
            first(&|n| missed && is_swap(n)),
            first(&|n| missed && !is_swap(n) && self.over[*n].is_none()),
            first(&|n| missed && self.over[*n].is_some()),
            first(&is_over),
        ];
        let mut found: Vec<usize> = reasons.into_iter().flatten().collect();
        found.dedup();
        found
    }
}

fn with(next: usize, done: &[bool]) -> Vec<bool> {
    let mut then = done.to_vec();
    then[next] = true;
    then
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(start: u64, end: u64, what: What) -> Asked {
        Asked { start, end, what, maybe: false, after: None }
    }

    fn wrote(v: &str) -> What {
        What::Wrote(Some(v.into()))
    }

    fn saw(v: &str) -> What {
        What::Saw(Some(v.into()))
    }

    #[test]
    fn it_finds_what_does_not_fit() {
        let one = [asked(0, 5, wrote("1")), asked(3, 9, wrote("2")), asked(10, 12, saw("1"))];
        assert!(fits_one_order(&one));
        assert!(!fits_one_order(&[one.to_vec(), vec![asked(13, 14, saw("2"))]].concat()), "something older after something newer");
        assert!(!fits_one_order(&[asked(0, 1, wrote("1")), asked(2, 3, What::Saw(None))]), "a write that is gone");
        assert!(!fits_one_order(&[asked(2, 3, saw("1"))]), "a value that nobody wrote");
        let mut lines = [asked(0, 9, wrote("1")), asked(0, 9, saw("1"))];
        assert!(fits_one_order(&lines));
        lines[0].after = Some(1);
        assert!(!fits_one_order(&lines), "two lines in the wrong order");
    }

    #[test]
    fn swaps_that_worked_and_others() {
        let swap = |start, end, old: &str, new: &str| asked(start, end, What::Swapped(old.into(), new.into()));
        let was_not = |start, end, old: &str| asked(start, end, What::WasNot(old.into()));
        let free = asked(0, 1, wrote("free"));
        let fits = |more: &[Asked]| fits_one_order(&[std::slice::from_ref(&free), more].concat());
        assert!(fits(&[swap(2, 9, "free", "a"), was_not(2, 9, "free"), asked(10, 11, saw("a"))]));
        assert!(!fits(&[swap(2, 9, "free", "a"), swap(2, 9, "free", "b")]), "two won");
        assert!(!fits(&[swap(2, 3, "free", "a"), asked(4, 5, saw("free"))]), "the winner is gone");
        assert!(!fits(&[was_not(2, 3, "free"), swap(4, 5, "free", "a")]), "it was still there");
        assert!(fits(&[was_not(2, 5, "free"), swap(4, 5, "free", "a")]));
        // Somebody may have won and doesn't know it.
        let maybe = |end| Asked { maybe: true, ..swap(2, end, "free", "a") };
        for end in [3, u64::MAX] {
            assert!(fits(&[maybe(end), was_not(4, 5, "free")]));
            assert!(fits(&[maybe(end), swap(4, 5, "free", "b"), asked(6, 7, saw("b"))]));
            assert!(!fits(&[maybe(end), was_not(4, 5, "free"), swap(6, 7, "free", "b")]));
            assert!(!fits(&[maybe(end), was_not(4, 5, "free"), asked(6, 7, saw("free"))]));
        }
        let lost = |n: usize, end| Asked { maybe: true, ..asked(2, end, wrote(&format!("lost{n}"))) };
        assert!(fits(&[lost(0, 3), was_not(3, 5, "free"), swap(6, 7, "lost0", "b")]));
        assert!(fits(&[lost(1, 3), was_not(3, 5, "free"), asked(3, 5, saw("free"))]));
        assert!(!fits(&[lost(1, 3), was_not(3, 5, "free"), asked(6, 7, saw("free"))]), "nobody brought it back");
        assert!(!fits(&[lost(1, 3), asked(4, 5, saw("free")), was_not(6, 7, "free")]), "too late to be the reason");
        let line = Asked { after: Some(1), ..asked(2, 4, saw("free")) };
        assert!(!fits(&[lost(1, u64::MAX), line.clone(), was_not(5, 6, "free")]), "it comes before the line behind it");
        assert!(fits(&[lost(1, u64::MAX), line, was_not(5, 6, "free"), lost(2, u64::MAX)]));
        let of_other = Asked { maybe: true, ..swap(2, 3, "other", "a") };
        assert!(!fits(&[of_other, asked(4, 5, saw("a"))]), "it can't have worked");
    }

    #[test]
    fn values_that_end() {
        let ended = |start| Asked { maybe: true, ..asked(start, u64::MAX, What::Ended("1".into())) };
        let none = |start, end| asked(start, end, What::Saw(None));
        let all = |more: &[Asked]| fits_one_order(&[&[asked(0, 1, wrote("1")), ended(5)], more].concat());
        assert!(all(&[asked(6, 7, saw("1")), none(8, 9)]));
        assert!(all(&[none(2, 6)]));
        assert!(!all(&[none(2, 4)]), "too early");
        assert!(!all(&[none(6, 7), asked(8, 9, saw("1"))]), "it came back");
        assert!(!all(&[asked(2, 3, wrote("2")), none(6, 7)]), "another value stays");
        assert!(!all(&[asked(2, 3, wrote("0")), asked(4, 5, wrote("1")), none(6, 7), asked(8, 9, saw("0"))]), "an older one comes back");
        let swap = asked(6, 9, What::Swapped("1".into(), "2".into()));
        assert!(all(&[swap.clone(), asked(10, 11, saw("2"))]));
        assert!(!all(&[none(4, 5), swap]), "it had ended");
        assert!(all(&[asked(6, 7, What::WasNot("1".into())), none(8, 9)]));
        let maybe = |end| [Asked { maybe: true, ..asked(2, end, wrote("5")) }, Asked { maybe: true, ..asked(6, u64::MAX, What::Ended("5".into())) }];
        for end in [4, u64::MAX] {
            let [write, over] = maybe(end);
            assert!(fits_one_order(&[asked(0, 1, wrote("0")), write.clone(), over.clone(), none(7, 8)]), "nobody saw it, and it is over");
            assert!(!fits_one_order(&[asked(0, 1, wrote("0")), write, over, none(7, 8), asked(9, 10, saw("0"))]));
        }
    }

    #[test]
    fn a_write_that_may_have_happened() {
        let maybe = |end| Asked { maybe: true, ..asked(0, end, wrote("1")) };
        for end in [5, u64::MAX] {
            assert!(fits_one_order(&[maybe(end), asked(6, 7, What::Saw(None))]));
            assert!(fits_one_order(&[maybe(end), asked(6, 7, saw("1"))]));
            assert!(!fits_one_order(&[maybe(end), asked(6, 7, saw("1")), asked(8, 9, What::Saw(None))]));
        }
        let late = |end| [maybe(end), asked(6, 7, What::Saw(None)), asked(8, 9, saw("1"))];
        assert!(!fits_one_order(&late(5)), "it was settled when somebody looked");
        assert!(fits_one_order(&late(u64::MAX)));
    }
}
