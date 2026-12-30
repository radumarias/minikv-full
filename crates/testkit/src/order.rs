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
}

/// Looks for an order of everything that was asked about one key, which isn't there at first.
pub fn fits_one_order(all: &[Asked]) -> bool {
    let seen: HashSet<&Option<String>> = all.iter().filter_map(|a| if let What::Saw(v) = &a.what { Some(v) } else { None }).collect();
    // Where nobody saw what may have been written, it makes no difference.
    let useless = |a: &Asked| a.maybe && !matches!(&a.what, What::Wrote(v) if seen.contains(v));
    let done: Vec<bool> = all.iter().map(useless).collect();
    let mut tried = HashSet::new();
    let mut open = vec![(done, None::<String>)];
    while let Some((mut done, value)) = open.pop() {
        look_around(all, &mut done, &value);
        if done.iter().all(|d| *d) {
            return true;
        }
        if !tried.insert((done.clone(), value.clone())) {
            continue;
        }
        for next in ready(all, &done) {
            let mut then = done.clone();
            then[next] = true;
            if let What::Wrote(new) = &all[next].what {
                if all[next].maybe {
                    open.push((then.clone(), value.clone()));
                }
                open.push((then, new.clone()));
            }
        }
    }
    false
}

/// Everybody who looks and sees this value can do that now.
fn look_around(all: &[Asked], done: &mut [bool], value: &Option<String>) {
    while let Some(next) = ready(all, done).into_iter().find(|n| matches!(&all[*n].what, What::Saw(v) if v == value)) {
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
