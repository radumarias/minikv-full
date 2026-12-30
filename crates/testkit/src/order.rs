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
}

impl What {
    /// Whether this can be so while the key has this value, and which one it has afterwards.
    fn after(&self, value: &Option<String>) -> Option<Option<String>> {
        match self {
            What::Wrote(new) => Some(new.clone()),
            What::Saw(v) => (v == value).then(|| value.clone()),
            What::Swapped(old, new) => (value.as_ref() == Some(old)).then(|| Some(new.clone())),
            What::WasNot(old) => (value.as_ref() != Some(old)).then(|| value.clone()),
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
    // The values that somebody saw, or that a swap needs.
    let matter = |a: &Asked| match &a.what {
        What::Saw(value) => Some(value.clone()),
        What::Swapped(old, _) => Some(Some(old.clone())),
        _ => None,
    };
    let matters: HashSet<Option<String>> = all.iter().filter_map(matter).collect();
    // Any other value can be the reason why a swap didn't work.
    let any_matters = all.iter().any(|a| matches!(a.what, What::WasNot(_)));
    let makes = |a: &Asked| match &a.what {
        What::Wrote(value) => Some(value.clone()),
        What::Swapped(_, new) => Some(Some(new.clone())),
        _ => None,
    };
    // Where nobody saw what may have been written, it makes no difference.
    let useless = |a: &Asked| a.maybe && !makes(a).is_some_and(|value| any_matters || matters.contains(&value));
    let done: Vec<bool> = all.iter().map(useless).collect();
    let mut tried = HashSet::new();
    let mut open = vec![(done, None::<String>)];
    while let Some((mut done, value)) = open.pop() {
        look_around(all, &mut done, &value);
        if done.iter().all(|d| *d) {
            return Some(true);
        }
        if tried.len() > MOST {
            return None;
        }
        if !tried.insert((done.clone(), value.clone())) {
            continue;
        }
        // The last one is tried first, and that is what happened for sure.
        let (maybe, sure): (Vec<usize>, Vec<usize>) = ready(all, &done).into_iter().partition(|n| all[*n].maybe);
        for next in maybe.into_iter().chain(sure) {
            let mut then = done.clone();
            then[next] = true;
            if all[next].maybe {
                open.push((then.clone(), value.clone()));
            }
            if let Some(new) = all[next].what.after(&value) {
                open.push((then, new));
            }
        }
    }
    Some(false)
}

/// Everybody who looks and sees this value can do that now, and everybody who misses another one.
fn look_around(all: &[Asked], done: &mut [bool], value: &Option<String>) {
    let fits = |n: &usize| all[*n].what.changes_nothing() && all[*n].what.after(value).is_some();
    while let Some(next) = ready(all, done).into_iter().find(fits) {
        done[next] = true;
    }
}

/// Those that can be the next: nothing that is still open was answered before they were asked.
fn ready(all: &[Asked], done: &[bool]) -> Vec<usize> {
    let first_end = (0..all.len()).filter(|n| !done[*n]).map(|n| all[n].end).min().unwrap_or(u64::MAX);
    let may = |n: &usize| !done[*n] && all[*n].start <= first_end && all[*n].after.is_none_or(|before| done[before]);
    (0..all.len()).filter(may).collect()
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
        let fits = |more: &[Asked]| fits_one_order(&[&[free.clone()], more].concat());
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
        let of_other = Asked { maybe: true, ..swap(2, 3, "other", "a") };
        assert!(!fits(&[of_other, asked(4, 5, saw("a"))]), "it can't have worked");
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
