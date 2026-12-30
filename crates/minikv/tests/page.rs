//! A long list in parts: `scan after KEY limit N`.

mod program;
#[allow(dead_code)]
#[path = "program/group.rs"]
mod group;
use group::Group;
use program::*;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use tempfile::tempdir;

fn part(dir: &Path, after: Option<&[u8]>, limit: usize) -> (Vec<u8>, i32) {
    let limit = limit.to_string();
    let after = after.map(|key| [b"after", key]);
    raw(dir, &[&[&b"scan"[..]], &after.iter().flatten().copied().collect::<Vec<_>>()[..], &[b"limit", limit.as_bytes()]].concat())
}

fn good(text: &str) -> (String, i32) {
    (text.into(), 0)
}

fn wrong() -> (String, i32) {
    (String::new(), 2)
}

fn trouble() -> (String, i32) {
    (String::new(), 3)
}

/// The last key in these lines, if no key has a tab and no value a line break.
fn last_key(lines: &[u8]) -> Option<Vec<u8>> {
    let last = lines.strip_suffix(b"\n")?.rsplit(|b| *b == b'\n').next()?;
    last.split(|b| *b == b'\t').next().map(<[u8]>::to_vec)
}

/// All parts of this length, each after the last key of the one before.
fn all_parts(dir: &Path, limit: usize) -> Vec<Vec<u8>> {
    let mut parts: Vec<Vec<u8>> = vec![];
    loop {
        let last = parts.last().and_then(|part| last_key(part));
        let (out, code) = part(dir, last.as_deref(), limit);
        assert_eq!(code, 0);
        if out.is_empty() {
            return parts;
        }
        assert!(last < last_key(&out), "it goes on");
        parts.push(out);
    }
}

// rule: S27 v1, S13 v2
#[test]
fn the_example_of_the_user() {
    let home = tempdir().unwrap();
    let dir = &home.path().join("mydir");
    load(dir, b"put d 4\nput b 2\nput a 1\nput c 3\n");
    let before = files(dir);
    for (text, right) in [
        ("scan limit 2", "a\t1\nb\t2\n"),
        ("scan after b limit 2", "c\t3\nd\t4\n"),
        ("scan after d limit 2", ""),
        ("scan after b", "c\t3\nd\t4\n"),
        ("scan", "a\t1\nb\t2\nc\t3\nd\t4\n"),
        ("scan after a limit 1", "b\t2\n"),
        ("scan limit 4", "a\t1\nb\t2\nc\t3\nd\t4\n"),
        ("scan after a limit 9", "b\t2\nc\t3\nd\t4\n"),
        ("scan after z", ""),
        ("scan after 0 limit 1", "a\t1\n"),
    ] {
        assert_eq!(say(dir, text), good(right), "{text}");
    }
    assert_eq!(files(dir), before);
}

/// All parts behind each other are the whole list, whatever the keys and values are.
// rule: S27 v1, S4 v2
#[test]
fn every_line_once() {
    let home = tempdir().unwrap();
    let dir = &home.path().join("mydir");
    let mut all: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
    for n in 0..100u8 {
        let key = [&[n.wrapping_mul(37).max(1)][..], &b"\xff\t\n\xc3 "[..usize::from(n % 6)]].concat();
        all.insert(key, [&b"a\nb\tc\n\n\xff"[..usize::from(n % 9)], &vec![n; usize::from(n) * 50]].concat());
    }
    all.insert(vec![0xff; 1024], vec![]);
    all.insert(vec![0xff; 1023], b"\n".to_vec());
    assert!(all.len() > 95);
    for (key, value) in &all {
        assert_eq!(raw(dir, &[b"put", key, value]).1, 0);
    }
    let lines: Vec<Vec<u8>> = all.iter().map(|(key, value)| [key, &b"\t"[..], value, b"\n"].concat()).collect();
    let keys: Vec<&Vec<u8>> = all.keys().collect();
    assert_eq!(raw(dir, &[b"scan"]), (lines.concat(), 0));
    for limit in [1, 7, 100, 1000] {
        // The last key can't be read out of such lines, so it comes from what was stored.
        for (n, right) in lines.chunks(limit).enumerate() {
            let last = (n > 0).then(|| &keys[n * limit - 1][..]);
            assert!(part(dir, last, limit) == (right.concat(), 0), "part {n} of {limit}");
        }
        assert_eq!(part(dir, Some(keys[keys.len() - 1]), limit), (vec![], 0));
    }
    for (n, key) in keys.iter().enumerate() {
        assert!(raw(dir, &[b"scan", b"after", key]) == (lines[n + 1..].concat(), 0), "all after {key:?}");
    }
}

// rule: S27 v1, S14 v1
#[test]
fn a_key_that_is_not_there() {
    let home = tempdir().unwrap();
    let dir = &home.path().join("mydir");
    load(dir, b"put a 1\nput b 2\nput c 3 ttl 1\nput d 4\ndel b\n");
    std::thread::sleep(Duration::from_millis(1100));
    for (text, right) in [
        ("scan after a limit 1", "d\t4\n"),
        ("scan after b limit 1", "d\t4\n"),
        ("scan after c", "d\t4\n"),
        ("scan after bb", "d\t4\n"),
        ("scan after A", "a\t1\nd\t4\n"),
        ("scan limit 2", "a\t1\nd\t4\n"),
        ("scan limit 1", "a\t1\n"),
    ] {
        assert_eq!(say(dir, text), good(right), "{text}");
    }
    // A key with a 0 byte in it can be the last one, and then a bigger N helps.
    load(dir, b"put b\0 1\nput b\0b 2\n");
    assert_eq!(part(dir, Some(b"a"), 1), (b"b\0\t1\n".to_vec(), 0));
    assert_eq!(part(dir, Some(b"a"), 3), (b"b\0\t1\nb\0b\t2\nd\t4\n".to_vec(), 0));
    assert_eq!(part(dir, Some(b"b"), 1), (b"b\0\t1\n".to_vec(), 0));
}

// rule: S27 v1, S7 v2, S5 v2, S17 v1
#[test]
fn typed_wrong() {
    let home = tempdir().unwrap();
    let dir = &home.path().join("mydir");
    let long = "k".repeat(1025);
    let after_long = format!("scan after {long}");
    let wrongs = [
        "scan limit", "scan limit 0", "scan limit 000", "scan limit -1", "scan limit +1", "scan limit 2x", "scan limit 1.5", "scan limit ", "scan limit 2 ", "scan limit two",
        "scan after", "scan after ", "scan after  limit 2", "scan after a limit", "scan after a limit 0", "scan after a limit ", "scan limit 2 after a", "scan after a limit 2 b", "scan after a 2",
        "scan after a b", "scan a", "scan 2", "scan After a", "scan Limit 2", "scan after a Limit 2", "scan limit 2 limit 2", "scan after a after b", "scan after a limit 2 limit 2",
        "count limit 2", "count after a", "get after a", &after_long, "scan limit \u{0662}",
    ];
    for text in wrongs {
        assert_eq!(say(dir, text), wrong(), "{text}");
    }
    assert!(!dir.exists());
    load(dir, b"put a 1\nput limit 2\n");
    for text in wrongs {
        assert_eq!(say(dir, text), wrong(), "{text}");
    }
    let all = "a\t1\nlimit\t2\n";
    for (text, right) in [
        ("scan after a limit 002", "limit\t2\n"),
        ("scan limit 99999999999999999999999", all),
        ("scan limit 18446744073709551616", all),
        ("scan limit 18446744073709551617", all),
        ("scan limit 18446744073709551615", all),
        ("scan limit 00000000000000000000000000000000000000000000000001", "a\t1\n"),
        ("scan after limit", ""),
        ("scan after limit limit 2", ""),
        ("scan after after limit 1", "limit\t2\n"),
        ("scan after after", "limit\t2\n"),
    ] {
        assert_eq!(say(dir, text), good(right), "{text}");
    }
    assert_eq!(say(dir, &format!("scan limit {}", "9".repeat(50_000))), good(all));
    assert_eq!(say(dir, &format!("scan limit {}1", "0".repeat(50_000))), good("a\t1\n"));
    assert_eq!(say(dir, &format!("scan after {} limit 1", &long[1..])), good("limit\t2\n"), "the longest key there can be");
    for line in [&b"scan limit 2\n"[..], b"scan after a\n"] {
        assert_eq!(batch(dir, line), (vec![], 2));
        assert_eq!(load(dir, line), (vec![], 2));
    }
}

// rule: S27 v1, S8 v1
#[test]
fn where_no_store_is() {
    let home = tempdir().unwrap();
    let (none, empty, other) = (&home.path().join("none"), &home.path().join("empty"), &home.path().join("other"));
    fs::create_dir(empty).unwrap();
    fs::create_dir(other).unwrap();
    fs::write(other.join("mine"), "1").unwrap();
    for text in ["scan limit 2", "scan after a limit 2", "scan after a"] {
        for dir in [none, empty, other] {
            assert_eq!(say(dir, text), good(""));
        }
        assert!(!none.exists() && files(empty).is_empty() && files(other).len() == 1);
        assert_eq!(say(&other.join("mine"), text), trouble(), "a file is no folder");
    }
}

/// Every damage for which `scan` ends with 3 ends each part with 3, and with every other one the part is right.
// rule: S27 v1, S11 v2
#[test]
fn a_damaged_store() {
    let home = tempdir().unwrap();
    let dir = &home.path().join("mydir");
    load(dir, b"put a one\nput b two\nput c three\n");
    batch(dir, b"put d four\nput b five\n");
    let data = dir.join("minikv.data");
    let whole = fs::read(&data).unwrap();
    let mut codes = [0; 2];
    let places = (0..64).chain(4096..4096 + 64).chain(8192..whole.len());
    let changed = places.map(|at| {
        let mut bytes = whole.clone();
        bytes[at] ^= 1;
        bytes
    });
    for bytes in changed.chain((0..whole.len()).step_by(100).chain(whole.len() - 100..whole.len()).map(|len| whole[..len].to_vec())) {
        fs::write(&data, &bytes).unwrap();
        let (scan, code) = say(dir, "scan");
        let lines: Vec<&str> = scan.split_inclusive('\n').collect();
        let right = |part: &[&str]| (part.concat(), code);
        let (first, second) = lines.split_at(lines.len().min(2));
        assert_eq!((say(dir, "scan limit 2"), say(dir, "scan after b limit 2")), (right(first), right(second)));
        assert!(fs::read(&data).unwrap() == bytes, "it changes nothing");
        codes[usize::from(code == 0)] += 1;
    }
    let mut bytes = whole.clone();
    let place = bytes.windows(6).position(|w| w == b"cthree").unwrap();
    bytes[place + 1] ^= 1;
    fs::write(&data, bytes).unwrap();
    assert_eq!((say(dir, "scan limit 1"), say(dir, "scan after c limit 1")), (trouble(), trouble()));
    assert!(codes[0] > 200 && codes[1] > 1, "both have to come up: {codes:?}");
}

// rule: S27 v1, S12 v2
#[test]
fn an_answer_that_nobody_can_get() {
    let home = tempdir().unwrap();
    load(home.path(), b"put a 1\nput b 2\n");
    let shell = |line| answer(std::process::Command::new("sh").args(["-c", line, EXE]).arg(home.path()).output().unwrap());
    assert_eq!(shell(r#""$0" "$1" scan limit 1 >/dev/full"#), (vec![], 3));
    assert_eq!(shell(r#""$0" "$1" scan after a >/dev/full"#), (vec![], 3));
    assert_eq!(shell(r#""$0" "$1" scan after b >/dev/full"#), (vec![], 0), "there is nothing to write");
}

/// Others put and delete other keys meanwhile. Those that are there all the time come exactly once.
// rule: S27 v1, S9 v1, S10 v1
#[test]
fn a_hundred_thousand_keys_while_others_write() {
    let home = tempdir().unwrap();
    let dir = &home.path().join("mydir");
    let key = |n: usize| format!("key-{n:016}");
    let text: String = (0..100_000).map(|n| format!("put {} {n:0100}\n", key(n))).collect();
    assert_eq!(load(dir, text.as_bytes()).1, 0);
    let is_over = AtomicBool::new(false);
    std::thread::scope(|s| {
        let writes = s.spawn(|| {
            let mut n = 0;
            while !is_over.load(Relaxed) {
                // Between the others, all over the list.
                let more = |what: &str, value: &str| (0..100).map(|k| format!("{what} {}+{value}\n", key((k * 997 + n * 31) % 100_000))).collect::<String>();
                assert_eq!(load(dir, more("put", " 1").as_bytes()).1, 0);
                assert_eq!(load(dir, more("del", "").as_bytes()).1, 0);
                n += 1;
            }
            n
        });
        let start = Instant::now();
        let parts = std::panic::catch_unwind(|| all_parts(dir, 5000));
        let time = start.elapsed();
        is_over.store(true, Relaxed);
        let parts = parts.unwrap();
        assert!(time < Duration::from_secs(5) * parts.len() as u32, "{time:?}");
        let lines = String::from_utf8(parts.concat()).unwrap();
        let stayed: Vec<&str> = lines.lines().filter(|line| !line.contains('+')).collect();
        assert!(stayed.len() == 100_000 && stayed.iter().enumerate().all(|(n, line)| *line == format!("{}\t{n:0100}", key(n))));
        assert!(parts.iter().all(|part| part.iter().filter(|b| **b == b'\n').count() <= 5000));
        assert!(writes.join().unwrap() > 1);
    });
    assert!(all_parts(dir, 30_000).concat() == raw(dir, &[b"scan"]).0);
}

// rule: S27 v1, N9 v5, N4 v3
#[test]
fn in_the_folder_of_a_node() {
    let mut group = Group::started(1);
    let dir = group.dir(0);
    for line in ["put milk 1", "put bread 3", "put milk 2", "put eggs 6 ttl 1000", "put soon 1 ttl 1", "put salt 5", "del bread"] {
        group.ask_all(line);
    }
    assert!(group.ask_all("scan limit 2").1.starts_with("error"));
    assert_eq!((say(&dir, "scan limit 2"), say(&dir, "scan after a")), (trouble(), trouble()), "it runs");
    std::thread::sleep(Duration::from_secs(5));
    group.kill(0);
    let before = files(&dir);
    assert_eq!(say(&dir, "scan limit 2"), good("eggs\t6\nmilk\t2\n"));
    assert_eq!(say(&dir, "scan after milk limit 2"), good("salt\t5\n"));
    assert_eq!(say(&dir, "scan after bread limit 1"), good("eggs\t6\n"));
    for limit in 1..5 {
        assert_eq!(all_parts(&dir, limit).concat(), raw(&dir, &[b"scan"]).0);
    }
    assert_eq!(files(&dir), before);
}
