//! Kills, errors and losses of power at every point, on a disk in memory that has them on purpose.

use minikv::store::{Change, Error, Store};
use testkit::{story, story_of_large_values, Fault, Random, SimDisk};

fn put(key: &str, value: &str) -> Change {
    Change::Put(key.into(), value.into())
}

/// Some writes and compacts, each step a program of its own. Returns the number of the last `ok`.
fn work(disk: &SimDisk) -> Result<u64, (u64, Error)> {
    let mut last = 0;
    let steps: [&[Change]; 6] = [
        &[put("a", "1")],
        &[put("b", "2"), put("a", "3")],
        &[],
        &[Change::Del(b"a".to_vec())],
        &[],
        &[put("c", "4"), put("b", "5"), put("d", "6")],
    ];
    for changes in steps {
        let step = || {
            let mut store = Store::open(disk.clone())?;
            if changes.is_empty() { store.compact() } else { store.write(changes) }
        };
        last = step().map_err(|e| (last, e))?;
    }
    Ok(last)
}

/// What the store holds after the first writes of `work`.
const AFTER: [&[(&str, &str)]; 8] = [
    &[],
    &[("a", "1")],
    &[("a", "1"), ("b", "2")],
    &[("a", "3"), ("b", "2")],
    &[("b", "2")],
    &[("b", "2"), ("c", "4")],
    &[("b", "5"), ("c", "4")],
    &[("b", "5"), ("c", "4"), ("d", "6")],
];

fn check(disk: &SimDisk, safe: u64) -> u64 {
    let store = Store::open(disk.clone()).unwrap_or_else(|e| panic!("{e}"));
    let number = store.number();
    assert!(number >= safe, "{number} writes are there, and {safe} got their ok");
    let found: Vec<_> = store.keys().into_iter().map(|k| (k.clone(), store.get(&k).unwrap().unwrap())).collect();
    let right: Vec<_> = AFTER[number as usize].iter().map(|(k, v)| (k.as_bytes().to_vec(), v.as_bytes().to_vec())).collect();
    assert_eq!(found, right);
    number
}

fn at_every_call(fault: Fault, power: bool) {
    let whole = SimDisk::default();
    assert_eq!(work(&whole).unwrap(), 7);
    for call in 1..=whole.calls() {
        for seed in 0..if power { 40 } else { 1 } {
            let disk = SimDisk::default();
            disk.fail_at(call, fault);
            let Err((safe, Error::Io(_))) = work(&disk) else { panic!("call {call} failed and nobody said so") };
            disk.repair();
            if power {
                disk.lose_power(&mut Random::new(seed));
            }
            let shown = check(&disk, safe);
            assert!(safe == 0 || disk.bytes("minikv.txt").is_some(), "minikv.txt has to be safe before the first ok");
            // What was shown is safe, and the next write gets the next number.
            disk.lose_power(&mut Random::new(seed + 1000));
            assert_eq!(check(&disk, shown), shown);
            let mut store = Store::open(disk.clone()).unwrap();
            assert_eq!(store.write(&[put("new", "n")]).unwrap(), shown + 1);
            drop(store);
            disk.lose_power(&mut Random::new(seed + 2000));
            assert_eq!(Store::open(disk).unwrap().get(b"new").unwrap().unwrap(), b"n");
        }
    }
}

// rule: S1 v2, S2 v1
#[test]
fn killed_at_every_point() {
    at_every_call(Fault::Killed, false);
}

// rule: S1 v2, S2 v1
#[test]
fn without_power_at_every_point() {
    at_every_call(Fault::Killed, true);
}

// rule: S12 v2, S2 v1
#[test]
fn an_error_at_every_point() {
    for fault in [Fault::Once, Fault::Broken] {
        let whole = SimDisk::default();
        assert_eq!(work(&whole).unwrap(), 7);
        for call in 1..=whole.calls() {
            let disk = SimDisk::default();
            disk.fail_at(call, fault);
            let Err((safe, Error::Io(_))) = work(&disk) else { panic!("call {call} failed and nobody said so") };
            disk.repair();
            let there = check(&disk, safe);
            let mut store = Store::open(disk.clone()).unwrap();
            assert_eq!(store.write(&[put("new", "n")]).unwrap(), there + 1);
            drop(store);
            // What got its ok after the error is safe as well.
            disk.lose_power(&mut Random::new(call));
            assert_eq!(Store::open(disk).unwrap().get(b"new").unwrap().unwrap(), b"n");
        }
    }
}

// rule: S1 v2, S9 v1
#[test]
fn another_program_is_killed_while_a_load_waits() {
    for seed in 0..40 {
        let disk = SimDisk::default();
        let mut waits = Store::open(disk.clone()).unwrap();
        waits.write(&[put("a", "1")]).unwrap();
        waits.compact().unwrap();
        // The other one puts a file with the same bytes in its place, and doesn't make the name safe any more.
        let mut other = Store::open(disk.clone()).unwrap();
        disk.fail_at(disk.calls() + 6, Fault::Killed);
        other.compact().unwrap_err();
        disk.repair();
        assert!(disk.bytes("minikv.new").is_none(), "it was killed too early for this test");
        waits.refresh().unwrap();
        waits.write(&[put("b", "2")]).unwrap();
        disk.lose_power(&mut Random::new(seed));
        assert_eq!(Store::open(disk).unwrap().get(b"b").unwrap().unwrap(), b"2");
    }
}

// rule: S1 v2, S2 v1, S3 v1, S12 v2
#[test]
fn stories_of_many_blows() {
    let stories = 2000;
    let mut writes = 0;
    for seed in 0..stories {
        writes += story(seed).unwrap_or_else(|e| panic!("seed {seed}: the store {e}")).writes;
    }
    assert!(writes > stories, "only {writes} writes got their ok");
}

// rule: S1 v2, S2 v1, S16 v1, S18 v1, S19 v1
#[test]
fn stories_of_large_values() {
    let writes: u64 = (0..60).map(|seed| story_of_large_values(seed).unwrap_or_else(|e| panic!("seed {seed}: the store {e}")).writes).sum();
    assert!(writes > 300, "only {writes} writes got their ok");
}
