//! The files stay small by themselves, by the calls with a disk that fails on purpose and by the program.

mod program;
use minikv::store::{Change, Error, Store, Write};
use program::*;
use reference::Reference;
use std::io::{BufRead, BufReader, Write as _};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tempfile::tempdir;
use testkit::{Fault, Random, SimDisk};

const SLACK: usize = 2_000_000;
/// The pages at the beginning of the file, and the small file beside it.
const FIXED: usize = 8192 + 161;

fn put(key: &str, byte: u8, len: usize) -> Write {
    Write::Plain(Change::Put(key.into(), vec![byte; len]))
}

fn del(key: &str) -> Write {
    Write::Plain(Change::Del(key.into()))
}

fn open(disk: &SimDisk) -> Store<SimDisk> {
    Store::open(disk.clone()).unwrap()
}

/// The number, and for each key the length and the first byte of its value.
fn shown(disk: &SimDisk) -> (u64, Vec<(String, usize, Option<u8>)>) {
    let store = open(disk);
    let one = |k: Vec<u8>| {
        let value = store.get(&k).unwrap().unwrap();
        assert!(value.iter().all(|b| *b == value[0]), "a value is mixed");
        (String::from_utf8(k).unwrap(), value.len(), value.first().copied())
    };
    (store.number(), store.keys().into_iter().map(one).collect())
}

fn has(key: &str, len: usize, byte: u8) -> (String, usize, Option<u8>) {
    (key.into(), len, Some(byte))
}

/// A store whose file has got too big because there was never room for a new one. That is also what a version leaves
/// that doesn't tidy.
fn too_big(values: usize) -> SimDisk {
    let disk = SimDisk::default();
    open(&disk).write_timed(&[put("small", b's', 10)]).unwrap();
    for n in 0..values {
        disk.set_room(Some(disk.size() + 500_100));
        open(&disk).write_timed(&[put("big", b'a' + n as u8 % 26, 500_000)]).unwrap();
    }
    disk.set_room(None);
    disk.take_most();
    assert!(disk.size() > values * 500_000);
    disk
}

// rule: S18 v1
#[test]
fn the_same_megabyte_again_and_again() {
    let disk = SimDisk::default();
    let mut store = open(&disk);
    for n in 0..60u8 {
        assert_eq!(store.write_timed(&[put("a", n, 1_000_000)]).unwrap(), u64::from(n) + 1);
        assert!(disk.size() <= 2 * (FIXED + 1_000_016) + SLACK, "{}", disk.size());
    }
    // In small pieces, and every value of a size of its own.
    for round in 1..40usize {
        let writes: Vec<Write> = (0..1000).map(|n| put(&format!("k{n}"), round as u8, 900 + round)).collect();
        if round % 2 == 0 { store.write_timed(&writes) } else { store.write_batch(&writes) }.unwrap();
        assert!(disk.size() <= 2 * (FIXED + 2_000_000) + SLACK, "{}", disk.size());
    }
    assert!(disk.take_most() <= 10_000_000);
    assert_eq!(shown(&disk).1.len(), 1001);
    assert_eq!(store.compact().unwrap(), 60 + 39_000);
}

// rule: S18 v1
#[test]
fn what_is_deleted_or_has_ended_takes_no_room() {
    let keys: Vec<String> = (0..100).map(|n| format!("key{n}")).collect();
    let full = || {
        let disk = SimDisk::default();
        let mut store = open(&disk);
        for k in &keys {
            store.write_timed(&[put(k, b'x', 100_000)]).unwrap();
        }
        assert!(disk.size() < 10_100_000, "a store that only grows is never tidied");
        assert_eq!(disk.take_most(), disk.size());
        disk
    };
    let one_by_one = full();
    let mut store = open(&one_by_one);
    for k in &keys {
        store.write_timed(&[del(k)]).unwrap();
    }
    assert_eq!(store.number(), 200);
    let at_once = full();
    assert_eq!(open(&at_once).write_batch(&keys.iter().map(|k| del(k)).collect::<Vec<_>>()).unwrap(), 200);
    let ended = SimDisk::default();
    open(&ended).write_timed(&keys.iter().map(|k| Write::PutFor(k.as_bytes().to_vec(), vec![1; 100_000], 5)).collect::<Vec<_>>()).unwrap();
    ended.wait(5000);
    assert!(ended.size() > 10_000_000);
    assert_eq!(open(&ended).write_timed(&[put("a", b'1', 1)]).unwrap(), 101);
    for disk in [one_by_one, at_once, ended] {
        assert!(disk.size() <= 2 * (FIXED + 17) + SLACK, "{}", disk.size());
        assert!(shown(&disk).1.len() <= 1);
    }
}

// rule: S18 v1, S16 v1
#[test]
fn a_very_large_batch_with_the_same_key() {
    let disk = SimDisk::default();
    let writes: Vec<Write> = (0..80).map(|n| put("a", n, 1_000_000)).chain([put("b", 1, 1), put("a", 99, 1_000_000)]).collect();
    assert_eq!(open(&disk).write_batch(&writes).unwrap(), 82);
    assert!(disk.take_most() <= 10_000_000);
    assert_eq!(shown(&disk), (82, vec![has("a", 1_000_000, 99), has("b", 1, 1)]));
    assert_eq!(open(&disk).write_timed(&[del("b")]).unwrap(), 83);
}

/// The last write tidies. Before it there are `small` and a `big` in a file that is nearly too big.
fn before_a_tidy() -> SimDisk {
    let disk = SimDisk::default();
    let mut store = open(&disk);
    store.write_timed(&[put("small", b's', 10)]).unwrap();
    for n in 0..6 {
        store.write_timed(&[put("big", b'a' + n, 500_000)]).unwrap();
    }
    assert!(disk.size() > 3_000_000, "it didn't tidy yet");
    disk
}

// rule: S19 v1, S1 v2, S2 v1, S16 v1, S12 v2
#[test]
fn every_kind_of_trouble_while_it_tidies() {
    let writes = [put("big", b'z', 500_000), del("small"), put("new", b'n', 100_000)];
    let step = |disk: &SimDisk| Store::open(disk.clone()).and_then(|mut s| s.write_batch(&writes));
    let whole = before_a_tidy();
    let first = whole.calls() + 1;
    assert_eq!(step(&whole).unwrap(), 10);
    let last = whole.calls();
    assert!(whole.size() < 700_000, "it tidied");
    let (before, after) = (shown(&before_a_tidy()), shown(&whole));
    assert_eq!(after.1, [has("big", 500_000, b'z'), has("new", 100_000, b'n')]);
    let mut done_without = 0;
    for call in first..=last {
        for (fault, seed) in [Fault::Killed, Fault::Once, Fault::Broken].into_iter().flat_map(|f| [(f, 0), (f, 1), (f, 2)]) {
            let disk = before_a_tidy();
            disk.fail_at(call, fault);
            let answer = step(&disk);
            done_without += u64::from(answer.is_ok());
            assert!(fault != Fault::Killed || answer.is_err());
            assert!(!matches!(answer, Err(Error::Damaged(_) | Error::Limit(_))), "{answer:?}");
            disk.repair();
            if seed > 0 {
                disk.lose_power(&mut Random::new(seed));
            }
            let there = shown(&disk);
            assert!(there == after || answer.is_err() && there == before, "call {call}, {fault:?}: {there:?}");
            assert!(disk.size() <= 10_000_000);
            assert_eq!(open(&disk).write_timed(&[put("next", b'1', 1)]).unwrap(), there.0 + 1);
            assert!(disk.bytes("minikv.new").is_none(), "the next write takes away what is left over");
            disk.lose_power(&mut Random::new(seed + 9));
            assert_eq!(shown(&disk).0, there.0 + 1);
        }
    }
    assert!(done_without >= 4, "a write is carried out although the new file can't be made");
}

// rule: S18 v1, S19 v1
#[test]
fn whoever_is_killed_while_it_tidies_does_not_make_it_grow() {
    let disk = before_a_tidy();
    let (size, there) = (disk.size(), shown(&disk));
    for n in 0..30 {
        disk.fail_at(disk.calls() + 4 + n % 4, Fault::Killed);
        Store::open(disk.clone()).and_then(|mut s| s.write_timed(&[put("big", b'y', 500_000)])).unwrap_err();
        disk.repair();
        assert!(disk.size() <= size + 600_000, "{n}: {}", disk.size());
        assert_eq!(shown(&disk), there);
    }
    assert_eq!(open(&disk).write_timed(&[put("big", b'y', 500_000)]).unwrap(), 8);
    assert!(disk.size() < 600_000);
}

// rule: S19 v1, S12 v2
#[test]
fn no_room_for_another_file() {
    let disk = too_big(12);
    let number = open(&disk).number();
    disk.set_room(Some(disk.size() + 300_000));
    let mut store = open(&disk);
    let mut attempts = 0;
    for n in 1..=100u64 {
        let calls = disk.calls();
        assert_eq!(store.write_timed(&[put("small", b't', 1000)]).unwrap(), number + n);
        attempts += u64::from(disk.calls() - calls > 4);
    }
    assert!(attempts <= 1, "it tried {attempts} times, and after a failure it has to wait");
    assert!(disk.bytes("minikv.new").is_none());
    // The same store tries again after 2,000,000 more bytes.
    disk.set_room(None);
    let mut written = 0;
    while disk.size() > 3_000_000 {
        store.write_timed(&[put("small", b't', 100_000)]).unwrap();
        written += 100_000;
        assert!(written <= 2_000_000);
    }
    assert_eq!(shown(&disk).1, [has("big", 500_000, b'l'), has("small", 100_000, b't')]);
    // And another one tries at once.
    let disk = too_big(12);
    disk.set_room(Some(disk.size() + 1000));
    assert_eq!(open(&disk).write_timed(&[put("small", b't', 10)]).unwrap(), 14);
    disk.set_room(None);
    assert_eq!(open(&disk).write_timed(&[put("small", b't', 10)]).unwrap(), 15);
    assert!(disk.size() < 600_000);
}

/// Lets the tidying of this store fail once, so that it waits before it tries again.
fn failed_once(disk: &SimDisk) -> Store<SimDisk> {
    disk.set_room(Some(disk.size() + 300_000));
    let mut store = open(disk);
    store.write_timed(&[put("small", b't', 1000)]).unwrap();
    assert!(disk.size() > 5_000_000);
    disk.set_room(None);
    store
}

/// Overwrites the same value for a long time. The files have to stay small after every single write.
fn goes_on_small(disk: &SimDisk, store: &mut Store<SimDisk>) {
    for n in 0..150u8 {
        store.write_timed(&[put("big", n, 100_000)]).unwrap();
        assert!(disk.size() <= 2 * (FIXED + 100_018 + 1020) + SLACK, "write {n}: {}", disk.size());
    }
}

// rule: S18 v1, S19 v1
#[test]
fn a_failure_is_forgotten_once_the_file_is_small() {
    // This store tidies by itself in the end.
    let disk = too_big(12);
    let mut store = failed_once(&disk);
    let mut written = 0;
    while disk.size() > 3_000_000 {
        store.write_timed(&[put("big", b'x', 100_000)]).unwrap();
        written += 100_000;
        assert!(written <= 2_100_000);
    }
    goes_on_small(&disk, &mut store);
    // Its own compact makes the file small, as a line of a load can.
    let disk = too_big(12);
    let mut store = failed_once(&disk);
    store.compact().unwrap();
    store.write_timed(&[put("big", b'x', 100_000)]).unwrap();
    goes_on_small(&disk, &mut store);
    // Somebody else tidies, or says `compact`.
    for by_compact in [false, true] {
        let disk = too_big(12);
        let mut store = failed_once(&disk);
        let mut other = open(&disk);
        if by_compact { other.compact() } else { other.write_timed(&[put("big", b'y', 100_000)]) }.unwrap();
        store.refresh().unwrap();
        store.write_timed(&[put("big", b'x', 100_000)]).unwrap();
        goes_on_small(&disk, &mut store);
    }
}

/// The same with a `load` that stays open, whose own line or somebody else makes the file small.
// rule: S18 v1, S19 v1
#[test]
fn a_load_that_goes_on_after_a_failure() {
    let line = |n: usize| format!("put big {n}{}\n", "x".repeat(99_000));
    for by_itself in [true, false] {
        let dir = tempdir().unwrap();
        let blocked = dir.path().join("minikv.new");
        let mut child = start_load(dir.path());
        let mut stdin = child.stdin.take().unwrap();
        let mut answers = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut say_line = |text: &str| {
            stdin.write_all(text.as_bytes()).unwrap();
            assert!(answers.next().unwrap().unwrap().starts_with("ok "));
            size(dir.path())
        };
        say_line("put a 1\n");
        std::fs::create_dir(&blocked).unwrap();
        for n in 0..60 {
            say_line(&line(n));
        }
        std::fs::remove_dir(&blocked).unwrap();
        assert!(size(dir.path()) > 5_000_000);
        if by_itself { say_line("compact\n"); } else { say(dir.path(), "del a"); }
        for n in 0..100 {
            let bytes = say_line(&line(n));
            assert!(bytes <= 2 * (FIXED as u64 + 100_000) + 2_000_000, "line {n}: {bytes}");
        }
        drop(stdin);
        assert_eq!(child.wait().unwrap().code(), Some(0));
    }
}

// rule: S19 v1, S11 v1
#[test]
fn damage_that_the_tidying_finds() {
    for by_batch in [false, true] {
        let disk = too_big(12);
        let mut store = open(&disk);
        let mut bytes = disk.bytes("minikv.data").unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        disk.damage("minikv.data", Some(bytes));
        let before = disk.everything();
        let writes = [put("small", b'x', 10)];
        let answer = if by_batch { store.write_batch(&writes) } else { store.write_timed(&writes) };
        assert!(matches!(&answer, Err(Error::Damaged(what)) if what.contains("minikv.data")), "{answer:?}");
        assert!(disk.everything() == before);
        assert!(matches!(store.write_timed(&writes), Err(Error::Io(_))));
        assert!(disk.everything() == before);
    }
}

// rule: S18 v1, S19 v1, S15 v3, S8 v1
#[test]
fn a_big_store_of_an_earlier_version() {
    let disk = too_big(40);
    let dir = tempdir().unwrap();
    disk.everything().iter().for_each(|(name, bytes)| std::fs::write(dir.path().join(name), bytes).unwrap());
    std::fs::write(dir.path().join("mine"), "keep me").unwrap();
    std::fs::write(dir.path().join("minikv.new"), vec![7; 100_000]).unwrap();
    let before = files(dir.path());
    let scan = raw(dir.path(), &[b"scan"]);
    assert_eq!(say(dir.path(), "get small"), ("ssssssssss\n".into(), 0));
    assert_eq!(batch(dir.path(), b""), (oks(41..42), 0));
    assert!(files(dir.path()).iter().filter(|f| f.0 != "minikv.new").eq(before.iter().filter(|f| f.0 != "minikv.new")), "nothing was written");
    assert_eq!(say(dir.path(), "put a 1"), ("ok 42\n".into(), 0));
    assert_eq!(raw(dir.path(), &[b"scan"]), ([b"a\t1\n", &scan.0[..]].concat(), 0));
    let after = files(dir.path());
    assert_eq!(after.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["mine", "minikv.data", "minikv.txt"]);
    assert!(after.iter().map(|f| f.1.len()).sum::<usize>() <= 2 * (FIXED + 500_100) + SLACK);
    assert_eq!(after[0].1, b"keep me");
}

fn size(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries.map(|e| e.unwrap().metadata().map_or(0, |m| m.len())).sum()
}

/// Does something, and says how many bytes the folder had at most meanwhile, as far as somebody can see who looks often.
fn most_during(dir: &Path, work: impl FnOnce()) -> u64 {
    let done = AtomicBool::new(false);
    std::thread::scope(|s| {
        let looker = s.spawn(|| {
            let mut most = 0;
            while !done.load(Ordering::Relaxed) {
                most = most.max(size(dir));
                std::thread::sleep(Duration::from_micros(300));
            }
            most
        });
        work();
        done.store(true, Ordering::Relaxed);
        looker.join().unwrap()
    })
}

// rule: S18 v1, S19 v1, S3 v1, S13 v1
#[test]
fn all_day_long() {
    let dir = &tempdir().unwrap().path().join("shop");
    let mut reference = Reference::default();
    let most = most_during(dir, || {
        let long = |n: usize| format!("put long {n}{}\n", "x".repeat(999_990));
        let many = |n: usize| (0..2000).map(|k| format!("put k{k} {n:0400}\n")).collect::<String>();
        for text in [(0..30).map(long).collect::<String>() + "del long\n", (0..30).map(many).collect(), (0..30).map(many).rev().collect()] {
            assert!(load(dir, text.as_bytes()) == reference.load(text.as_bytes()));
            assert!(raw(dir, &[b"scan"]) == reference.scan());
        }
        for n in 0..12 {
            let text: String = (0..1000).map(|k| format!("put k{k} {n:0980}\n")).collect();
            assert_eq!(batch(dir, text.as_bytes()), reference.batch(text.as_bytes()));
            assert_eq!(say(dir, &format!("put one {}", "y".repeat(100_000))).0, format!("ok {}\n", reference.put(b"one", &[b'y'; 100_000])));
        }
        assert!(raw(dir, &[b"scan"]) == reference.scan());
    });
    assert!(most > 2_000_000 && most <= 10_000_000, "{most}");
    let tidied = size(dir);
    assert_eq!(say(dir, "compact").0, format!("ok {}\n", reference.number));
    assert!(tidied <= 2 * size(dir) + 2_000_000);
    assert!(raw(dir, &[b"scan"]) == reference.scan());
}

/// A folder stands where the new file has to go, so nobody can make it.
// rule: S19 v1, S12 v2
#[test]
fn a_new_file_that_can_not_be_made() {
    let dir = tempdir().unwrap();
    let blocked = dir.path().join("minikv.new");
    std::fs::create_dir(&blocked).unwrap();
    std::fs::remove_dir(&blocked).unwrap();
    say(dir.path(), "put a 1");
    std::fs::create_dir(&blocked).unwrap();
    let text: String = (0..50).map(|n| format!("put big {n}{}\n", "x".repeat(99_000))).collect();
    assert_eq!(load(dir.path(), text.as_bytes()), (oks(2..52), 0));
    assert_eq!(say(dir.path(), "put a 2"), ("ok 52\n".into(), 0));
    assert_eq!(batch(dir.path(), b"put a 3\nput b 4\n"), (oks(54..55), 0));
    assert!(size(dir.path()) > 4_900_000);
    std::fs::remove_dir(&blocked).unwrap();
    assert_eq!(say(dir.path(), "del b"), ("ok 55\n".into(), 0));
    assert!(size(dir.path()) < 200_000);
    assert_eq!(say(dir.path(), "get a").0, "3\n");
}

// rule: S19 v1, S11 v1
#[test]
fn a_load_that_finds_damage_while_it_tidies() {
    let dir = tempdir().unwrap();
    say(dir.path(), &format!("put keep {}", "k".repeat(1000)));
    let mut child = start_load(dir.path());
    let mut stdin = child.stdin.take().unwrap();
    let mut answers = BufReader::new(child.stdout.take().unwrap()).lines();
    let line = format!("put big {}\n", "x".repeat(400_000));
    stdin.write_all(line.as_bytes()).unwrap();
    assert_eq!(answers.next().unwrap().unwrap(), "ok 2");
    let data = dir.path().join("minikv.data");
    let mut bytes = std::fs::read(&data).unwrap();
    bytes[8192 + 500] ^= 1;
    std::fs::write(&data, &bytes).unwrap();
    let mut before = files(dir.path());
    let mut number = 2;
    while stdin.write_all(line.as_bytes()).is_ok() {
        let Some(Ok(answer)) = answers.next() else { break };
        number += 1;
        assert_eq!(answer, format!("ok {number}"));
        before = files(dir.path());
        assert!(number < 20, "it never tidied");
    }
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&out.stderr).contains("minikv.data"));
    assert!(files(dir.path()) == before);
    assert_eq!(say(dir.path(), "get big"), ("".into(), 3));
}

// rule: S19 v1, S1 v2, S2 v1, S18 v1
#[test]
fn killed_at_any_moment() {
    let dir = &tempdir().unwrap().path().join("shop");
    let most = most_during(dir, || {
        let mut there = 0u64;
        for round in 0..25u64 {
            let mut child = start_load(dir);
            let mut stdin = child.stdin.take().unwrap();
            std::thread::spawn(move || {
                for n in there + 1.. {
                    if stdin.write_all(format!("put k{} {n:060000}\n", n % 5).as_bytes()).is_err() {
                        return;
                    }
                }
            });
            let mut answers = BufReader::new(child.stdout.take().unwrap()).lines();
            let mut last = there;
            for _ in 0..5 + round % 7 {
                last = answers.next().unwrap().unwrap().strip_prefix("ok ").unwrap().parse().unwrap();
            }
            std::thread::sleep(Duration::from_micros(700 * round));
            child.kill().unwrap();
            child.wait().unwrap();
            last = answers.map_while(Result::ok).filter_map(|l| l.strip_prefix("ok ").and_then(|n| n.parse().ok())).max().map_or(last, |n: u64| n.max(last));
            let scan = say(dir, "scan").0;
            let values: Vec<u64> = scan.lines().map(|l| l.split('\t').nth(1).unwrap().parse().unwrap()).collect();
            there = *values.iter().max().unwrap();
            assert!(there >= last, "{last} got its ok, and {there} is the last one there");
            let mut sorted = values.clone();
            sorted.sort();
            assert_eq!(sorted, (there - 4..=there).collect::<Vec<_>>());
            there += 1;
            assert_eq!(say(dir, &format!("put k{} {there}", there % 5)).0, format!("ok {there}\n"));
        }
    });
    assert!(most <= 10_000_000, "{most}");
}

// rule: S10 v1, S18 v1
#[test]
fn a_hundred_thousand_keys_that_are_tidied() {
    let dir = tempdir().unwrap();
    let text = |round: u64, keys: u64| (0..keys).map(|n| format!("put key-{n:016} {:0100}\n", n + round)).collect::<String>();
    load(dir.path(), text(0, 100_000).as_bytes());
    let start = Instant::now();
    let halves: String = (1..5).map(|round| text(round, 50_000)).collect();
    assert_eq!(load(dir.path(), halves.as_bytes()).1, 0);
    assert!(start.elapsed() < Duration::from_secs(150), "{:?}", start.elapsed());
    // Fills the file until it is nearly too big, and then single ones make it so.
    say(dir.path(), "compact");
    let most = 2 * size(dir.path()) + 2_000_000;
    while size(dir.path()) < most - 1_500_000 {
        load(dir.path(), format!("put big0 {:01000}\n", 0).repeat(500).as_bytes());
    }
    let mut tidied = 0;
    for n in 0..20 {
        let (before, start) = (size(dir.path()), Instant::now());
        assert_eq!(say(dir.path(), &format!("put big{} {}", n % 2, "b".repeat(100_000))).1, 0);
        assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
        tidied += u64::from(size(dir.path()) < before);
    }
    assert_eq!(tidied, 1);
    assert_eq!(say(dir.path(), "scan").0.lines().count(), 100_002);
}
