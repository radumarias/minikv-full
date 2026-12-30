//! How many keys there are, and how many begin alike.

mod program;
#[allow(dead_code)]
#[path = "program/group.rs"]
mod group;
use group::Group;
use program::*;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use tempfile::tempdir;

/// `count`, or `count` with a prefix.
fn count(dir: &Path, prefix: Option<&[u8]>) -> (String, i32) {
    let args: Vec<&[u8]> = [&b"count"[..]].into_iter().chain(prefix).collect();
    let (out, code) = raw(dir, &args);
    (String::from_utf8(out).unwrap(), code)
}

fn is(n: u64) -> (String, i32) {
    (format!("{n}\n"), 0)
}

fn trouble() -> (String, i32) {
    (String::new(), 3)
}

// rule: S26 v1, S13 v2
#[test]
fn the_example_of_the_user() {
    let home = tempdir().unwrap();
    let dir = &home.path().join("mydir");
    load(dir, b"put milk 2\nput milkshake 1\nput eggs 6\n");
    let before = files(dir);
    assert_eq!(count(dir, None), is(3));
    for (prefix, right) in [("milk", 2), ("milks", 1), ("milkshake", 1), ("milkshakes", 0), ("Milk", 0), ("m", 2), ("mil*", 0), ("ilk", 0), ("tea", 0), ("", 3)] {
        assert_eq!(count(dir, Some(prefix.as_bytes())), is(right), "{prefix}");
    }
    assert_eq!(files(dir), before);
}

// rule: S26 v1, S14 v1
#[test]
fn only_what_is_there_now() {
    let home = tempdir().unwrap();
    let dir = &home.path().join("mydir");
    load(dir, b"put a 1\nput b 1\nput a 2\ndel b\ndel never\n");
    let start = Instant::now();
    say(dir, "put ab 1 ttl 2");
    let both = (count(dir, None), count(dir, Some(b"a")));
    if start.elapsed() < Duration::from_secs(2) {
        assert_eq!(both, (is(2), is(2)));
    }
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!((count(dir, None), count(dir, Some(b"a"))), (is(1), is(1)));
    say(dir, "put b 1");
    assert_eq!((count(dir, None), count(dir, Some(b"a"))), (is(2), is(1)));
    say(dir, "compact");
    assert_eq!((count(dir, None), count(dir, Some(b"a"))), (is(2), is(1)));
    say(dir, "swap b 1 2");
    say(dir, "del a");
    assert_eq!((count(dir, None), count(dir, Some(b"a"))), (is(1), is(0)));
}

// rule: S26 v1, S8 v1
#[test]
fn where_no_store_is() {
    let home = tempdir().unwrap();
    let (none, empty, other) = (&home.path().join("none"), &home.path().join("empty"), &home.path().join("other"));
    fs::create_dir(empty).unwrap();
    fs::create_dir(other).unwrap();
    fs::write(other.join("mine"), "1").unwrap();
    for prefix in [None, Some(&b"a"[..])] {
        for dir in [none, empty, other] {
            assert_eq!(count(dir, prefix), is(0));
        }
        assert!(!none.exists() && files(empty).is_empty() && files(other).len() == 1);
        assert_eq!(count(&other.join("mine"), prefix), trouble(), "a file is no folder");
    }
    // A store without any write.
    say(empty, "compact");
    assert_eq!((count(empty, None), count(empty, Some(b""))), (is(0), is(0)));
}

/// Every damage for which `scan` ends with 3 ends `count` with 3, and with every other one it counts right.
// rule: S26 v1, S11 v2
#[test]
fn a_damaged_store() {
    let home = tempdir().unwrap();
    let dir = &home.path().join("mydir");
    load(dir, b"put milk 2\nput eggs 6\nput bread 1\n");
    batch(dir, b"put milkshake 1\ndel bread\n");
    let data = dir.join("minikv.data");
    let whole = fs::read(&data).unwrap();
    let mut codes = [0; 2];
    let places = (0..64).chain(4096..4096 + 64).chain(8192..whole.len()).chain([1000, 5000]);
    let changed = places.map(|at| {
        let mut bytes = whole.clone();
        bytes[at] ^= 1;
        bytes
    });
    for bytes in changed.chain((0..whole.len()).step_by(100).chain(whole.len() - 100..whole.len()).map(|len| whole[..len].to_vec())) {
        fs::write(&data, &bytes).unwrap();
        let (scan, code) = say(dir, "scan");
        let right = if code == 0 { (is(scan.lines().count() as u64), is(scan.matches("milk").count() as u64)) } else { (trouble(), trouble()) };
        assert_eq!((count(dir, None), count(dir, Some(b"milk"))), right);
        assert!(fs::read(&data).unwrap() == bytes, "it changes nothing");
        codes[usize::from(code == 0)] += 1;
    }
    // With this one byte in the value of eggs nothing can be counted, milk neither.
    let mut bytes = whole.clone();
    let place = bytes.windows(5).position(|w| w == b"eggs6").expect("the value stands behind the key");
    bytes[place + 4] ^= 1;
    fs::write(&data, &bytes).unwrap();
    assert_eq!((count(dir, None), count(dir, Some(b"milk"))), (trouble(), trouble()));
    fs::remove_file(&data).unwrap();
    assert_eq!((count(dir, None), count(dir, Some(b"milk"))), (trouble(), trouble()));
    assert!(codes[0] > 200 && codes[1] > 1, "both have to come up: {codes:?}");
}

// rule: S26 v1, S4 v2
#[test]
fn keys_that_are_no_text() {
    let home = tempdir().unwrap();
    let dir = &home.path().join("mydir");
    let long = |last: u8| [vec![0xfe; 1023], vec![last]].concat();
    for key in [&b"\xff"[..], b"\xff\xff", b"\xff\n", b"\n", b"\n\xff\n", "ä".as_bytes(), "ö".as_bytes(), &long(0xfe), &long(b'a')] {
        assert_eq!(raw(dir, &[b"put", key, b"two\nlines"]).1, 0);
    }
    load(dir, b"put a\0b 1\nput a\0 2\nput a 3\nput \0 4\n");
    assert_eq!(count(dir, None), is(13));
    let right: [(&[u8], u64); 9] = [(b"\xff", 3), (b"\xff\xff", 1), (b"\xff\n", 1), (b"\n", 2), (b"\n\xff\n", 1), (b"\xc3", 2), ("ä".as_bytes(), 1), (b"a", 3), (b"b", 0)];
    for (prefix, right) in right {
        assert_eq!(count(dir, Some(prefix)), is(right), "{prefix:?}");
    }
    let prefix = vec![0xfe; 1025];
    for (len, right) in [(1, 2), (1023, 2), (1024, 1), (1025, 0)] {
        assert_eq!(count(dir, Some(&prefix[..len])), is(right), "{len}");
    }
    assert_eq!(count(dir, Some(&[b'a'; 100_000])), is(0), "longer than any key can be");
}

// rule: S26 v1, S7 v2, S5 v2, S17 v1
#[test]
fn typed_wrong() {
    let home = tempdir().unwrap();
    let dir = &home.path().join("mydir");
    for text in ["count a b", "count a b c", "Count", "counts", "count a "] {
        assert_eq!(say(dir, text), ("".into(), 2), "{text}");
    }
    assert_eq!(count(Path::new(""), None), ("".into(), 2));
    assert!(!dir.exists());
    // It is no line for the others.
    for line in [&b"count\n"[..], b"count a\n"] {
        assert_eq!(batch(dir, line), (vec![], 2));
        assert!(!dir.exists());
    }
    assert_eq!(load(dir, b"put a 1\ncount\nput b 1\n"), (oks(1..2), 2));
    assert_eq!(count(dir, None), is(1));
}

// rule: S26 v1, S12 v2
#[test]
fn an_answer_that_nobody_can_get() {
    let home = tempdir().unwrap();
    say(home.path(), "put a 1");
    let shell = |line| answer(std::process::Command::new("sh").args(["-c", line, EXE]).arg(home.path()).output().unwrap());
    assert_eq!(shell(r#""$0" "$1" count >/dev/full"#), (vec![], 3));
    assert_eq!(shell(r#""$0" "$1" count >&-"#), (vec![], 0));
}

/// Others put and delete ten keys at once, again and again. Nobody ever counts some of the ten.
// rule: S26 v1, S9 v1, S10 v1, S16 v1
#[test]
fn a_hundred_thousand_keys_while_others_write() {
    let home = tempdir().unwrap();
    let dir = &home.path().join("mydir");
    let text: String = (0..100_000).map(|n| format!("put key-{n:016} {n:0100}\n")).collect();
    assert_eq!(load(dir, text.as_bytes()).1, 0);
    for (prefix, right) in [(None, 100_000), (Some(&b"key-"[..]), 100_000), (Some(b"key-00000000000001"), 100), (Some(b"key-1"), 0)] {
        let start = Instant::now();
        assert_eq!(count(dir, prefix), is(right));
        assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
    }
    let is_over = AtomicBool::new(false);
    let ten = |what: &dyn Fn(u32) -> String| (0..10).map(what).collect::<String>();
    std::thread::scope(|s| {
        let writes = s.spawn(|| {
            let mut n = 0;
            while !is_over.load(Relaxed) {
                assert_eq!(batch(dir, ten(&|k| format!("put more{k} 1\n")).as_bytes()).1, 0);
                assert_eq!(batch(dir, ten(&|k| format!("del more{k}\n")).as_bytes()).1, 0);
                n += 1;
            }
            n
        });
        let seen: Vec<_> = (0..25).map(|_| (count(dir, None), count(dir, Some(b"more")))).collect();
        is_over.store(true, Relaxed);
        assert!(seen.iter().all(|(all, _)| [is(100_000), is(100_010)].contains(all)), "{seen:?}");
        assert!(seen.iter().all(|(_, more)| [is(0), is(10)].contains(more)), "{seen:?}");
        assert!(writes.join().unwrap() > 1);
    });
}

// rule: S26 v1, N9 v5, N4 v3
#[test]
fn in_the_folder_of_a_node() {
    let mut group = Group::started(1);
    let dir = group.dir(0);
    for line in ["put milk 1", "put bread 3", "put milk 2", "put milkshake 6 ttl 1000", "put milky 1 ttl 1", "del bread", "swap milk 2 3"] {
        group.ask_all(line);
    }
    assert!(group.ask_all("count").1.starts_with("error"));
    assert!(group.ask_all("count milk").1.starts_with("error"));
    assert_eq!((count(&dir, None), count(&dir, Some(b"milk"))), (trouble(), trouble()), "it runs");
    std::thread::sleep(Duration::from_secs(5));
    group.kill(0);
    let before = files(&dir);
    assert_eq!(say(&dir, "scan"), ("milk\t3\nmilkshake\t6\n".into(), 0));
    assert_eq!((count(&dir, None), count(&dir, Some(b"milk")), count(&dir, Some(b"milks"))), (is(2), is(2), is(1)));
    assert_eq!(files(&dir), before);
    let place = before.iter().position(|(name, _)| name == "minikv.node").unwrap();
    let mut bytes = before[place].1.clone();
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(dir.join("minikv.node"), bytes).unwrap();
    assert_eq!((count(&dir, None), say(&dir, "scan")), (trouble(), trouble()));
    // Nobody ever wrote into this one.
    let mut group = Group::started(1);
    group.ask_all("get nothing");
    group.kill(0);
    assert_eq!(count(&group.dir(0), None), is(0));
}
