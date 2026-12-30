//! Keys that end by themselves, by the calls with a clock of their own and by the program with the real one.

mod program;
use minikv::store::{Change, Error, Store, Write, MAX_SECONDS, MAX_VALUE};
use program::*;
use std::path::Path;
use std::time::{Duration, Instant};
use tempfile::tempdir;
use testkit::{first_version_reads, without_the_mark, Fault, Random, SimDisk};

fn put(key: &str, value: &str) -> Write {
    Write::Plain(Change::Put(key.into(), value.into()))
}

fn put_for(key: &str, value: &str, seconds: u64) -> Write {
    Write::PutFor(key.into(), value.into(), seconds)
}

/// Opens the store and says what is in it.
fn shown(disk: &SimDisk) -> String {
    let store = Store::open(disk.clone()).unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    let pairs = store.keys().into_iter().map(|k| (store.get(&k).unwrap().expect("a key without a value"), k));
    pairs.map(|(v, k)| format!("{}={}", text(k), text(v))).collect::<Vec<_>>().join(" ")
}

fn store_with(writes: &[Write]) -> SimDisk {
    let disk = SimDisk::default();
    assert_eq!(Store::open(disk.clone()).unwrap().write_timed(writes).unwrap(), writes.len() as u64);
    disk
}

// rule: S14 v1
#[test]
fn a_key_is_there_until_its_time_is_over() {
    let disk = store_with(&[put_for("session", "anna", 1800), put("milk", "2")]);
    disk.wait(1_799_999);
    assert_eq!(shown(&disk), "milk=2 session=anna");
    disk.wait(1);
    assert_eq!(shown(&disk), "milk=2");
    let mut store = Store::open(disk.clone()).unwrap();
    assert_eq!(store.get(b"session").unwrap(), None);
    assert_eq!(store.number(), 2, "that a key ends is no write");
    assert_eq!(store.write(&[Change::Del(b"session".to_vec())]).unwrap(), 3);
}

// rule: S14 v1, S4 v2
#[test]
fn only_the_last_write_says_when_a_key_ends() {
    let disk = store_with(&[
        put("old", "1"),
        put_for("old", "2", 5),
        put_for("stays", "1", 5),
        put("stays", "2"),
        put_for("longer", "1", 5),
        put_for("longer", "2", 9),
        put_for("shorter", "1", 9),
        put_for("shorter", "2", 5),
        put_for("deleted", "1", 9),
        Write::Plain(Change::Del(b"deleted".to_vec())),
    ]);
    assert_eq!(shown(&disk), "longer=2 old=2 shorter=2 stays=2");
    disk.wait(5000);
    assert_eq!(shown(&disk), "longer=2 stays=2", "an older value never comes back");
    disk.wait(4000);
    assert_eq!(shown(&disk), "stays=2");
    Store::open(disk.clone()).unwrap().write_timed(&[put_for("old", "3", 1)]).unwrap();
    assert_eq!(shown(&disk), "old=3 stays=2", "the time starts anew");
}

// rule: S14 v1, S6 v1
#[test]
fn compact_keeps_the_end_and_drops_what_has_ended() {
    let mut writes = vec![put("keep", "1"), put_for("later", "2", 50), put("old", "x")];
    writes.extend((0..1000).map(|n| put_for(&format!("key{n}"), &"v".repeat(100), 1)));
    writes.push(put_for("old", "y", 1));
    let disk = store_with(&writes);
    disk.wait(1000);
    let mut store = Store::open(disk.clone()).unwrap();
    assert_eq!(store.compact().unwrap(), 1004);
    assert_eq!(store.keys(), [b"keep".to_vec(), b"later".to_vec()]);
    let room: usize = disk.everything().values().map(Vec::len).sum();
    assert!(room <= 10_000 + (4 + 1 + 32) + (5 + 1 + 32), "{room}");
    disk.wait(48_999);
    assert_eq!(shown(&disk), "keep=1 later=2");
    disk.wait(1);
    assert_eq!(shown(&disk), "keep=1");
    assert_eq!(store.compact().unwrap(), 1004);
    assert_eq!(store.keys(), [b"keep"], "compact looks at the clock");
}

// rule: S14 v1
#[test]
fn a_store_goes_by_the_moment_at_which_it_last_looked() {
    let disk = store_with(&[put("a", "1"), put_for("b", "2", 5), put_for("c", "3", 7), put_for("d", "4", 20)]);
    let mut store = Store::open(disk.clone()).unwrap();
    disk.wait(5000);
    assert_eq!((store.keys().len(), store.get(b"b").unwrap()), (4, Some(b"2".to_vec())));
    store.refresh().unwrap();
    assert_eq!((store.keys().len(), store.get(b"b").unwrap()), (3, None));
    disk.wait(2000);
    assert_eq!(store.write(&[Change::Put(b"e".to_vec(), b"5".to_vec())]).unwrap(), 5);
    assert_eq!(store.keys(), [b"a", b"d", b"e"]);
    disk.wait(13_000);
    store.refresh().unwrap();
    assert_eq!(store.keys(), [b"a", b"e"]);
    // The time of a value begins with its write, and not when the store was opened.
    store.write_timed(&[put_for("f", "6", 1)]).unwrap();
    disk.wait(999);
    assert_eq!(shown(&disk), "a=1 e=5 f=6");
}

// rule: S14 v1
#[test]
fn a_clock_that_somebody_sets() {
    let disk = store_with(&[put("a", "old"), put_for("a", "1", 5), put("stays", "2")]);
    disk.set_clock(1_000_000);
    assert_eq!(shown(&disk), "stays=2");
    disk.set_clock(0);
    assert_eq!(shown(&disk), "a=1 stays=2");
    disk.set_clock(1_000_000);
    Store::open(disk.clone()).unwrap().compact().unwrap();
    disk.set_clock(0);
    assert_eq!(shown(&disk), "stays=2", "neither the ended value nor the one before it");
}

// rule: S7 v2
#[test]
fn seconds_that_are_not_allowed() {
    let disk = SimDisk::default();
    let mut store = Store::open(disk.clone()).unwrap();
    let wrong = [
        put_for("a", "1", 0),
        put_for("a", "1", MAX_SECONDS + 1),
        put_for("a", "1", u64::MAX),
        put_for("", "1", 5),
        put_for(&"k".repeat(1025), "1", 5),
        put_for("a", &"v".repeat(MAX_VALUE + 1), 5),
    ];
    for write in wrong {
        assert!(matches!(store.write_timed(&[put("b", "1"), write]), Err(Error::Limit(_))));
    }
    assert!(disk.everything().is_empty());
    let longest = put_for(&"k".repeat(1024), &"v".repeat(MAX_VALUE), MAX_SECONDS);
    assert_eq!(store.write_timed(&[longest]).unwrap(), 1);
    disk.wait(MAX_SECONDS * 1000 - 1);
    assert_eq!(Store::open(disk.clone()).unwrap().keys().len(), 1);
    disk.wait(1);
    assert_eq!(Store::open(disk).unwrap().keys().len(), 0);
}

// rule: S1 v3, S2 v1, S14 v1
#[test]
fn the_time_is_as_safe_as_the_value() {
    let work = |disk: &SimDisk| {
        let mut store = Store::open(disk.clone())?;
        store.write_timed(&[put("a", "old")])?;
        store.write_timed(&[put_for("a", "1", 3), put_for("b", "2", 1000)])?;
        store.compact()
    };
    let whole = SimDisk::default();
    work(&whole).unwrap();
    for call in 1..=whole.calls() + 1 {
        for seed in 0..20 {
            let disk = SimDisk::default();
            disk.fail_at(call, Fault::Killed);
            assert_eq!(work(&disk).is_err(), call <= whole.calls());
            disk.repair();
            disk.lose_power(&mut Random::new(seed));
            let number = Store::open(disk.clone()).unwrap().number() as usize;
            assert_eq!(shown(&disk), ["", "a=old", "a=1", "a=1 b=2"][number], "call {call}");
            disk.wait(2999);
            assert_eq!(shown(&disk), ["", "a=old", "a=1", "a=1 b=2"][number], "call {call}");
            disk.wait(1);
            assert_eq!(shown(&disk), ["", "a=old", "", "b=2"][number], "call {call}");
        }
    }
}

/// The files of a store that the version before wrote. The first one is here as digits, 32 bytes on each line.
fn old_files() -> [(&'static str, Vec<u8>); 2] {
    let digits: Vec<u8> = include_str!("old/minikv.data.hex").bytes().filter(u8::is_ascii_hexdigit).collect();
    let byte = |two: &[u8]| u8::from_str_radix(std::str::from_utf8(two).unwrap(), 16).unwrap();
    [("minikv.data", digits.chunks(2).map(byte).collect()), ("minikv.txt", include_bytes!("old/minikv.txt").to_vec())]
}
const OLD_SCAN: &str = "bread\t3 ttl 5\neggs\t6 ttl 1000\nempty\t\nmilk\t4\n";

// rule: S15 v4
#[test]
fn a_store_of_the_version_before() {
    let dir = tempdir().unwrap();
    for (name, bytes) in old_files() {
        std::fs::write(dir.path().join(name), bytes).unwrap();
    }
    assert_eq!(say(dir.path(), "scan"), (OLD_SCAN.into(), 0));
    assert_eq!(say(dir.path(), "get bread"), ("3 ttl 5\n".into(), 0));
    assert_eq!(say(dir.path(), "put new 1 ttl 1000"), ("ok 9\n".into(), 0));
    assert_eq!(say(dir.path(), "del empty"), ("ok 10\n".into(), 0));
    assert_eq!(say(dir.path(), "compact"), ("ok 10\n".into(), 0));
    assert_eq!(say(dir.path(), "scan"), (OLD_SCAN.replace("empty\t\n", "").replace("milk\t4\n", "milk\t4\nnew\t1\n"), 0));
    let disk = SimDisk::default();
    old_files().into_iter().for_each(|(name, bytes)| disk.damage(name, Some(bytes)));
    disk.wait(u64::MAX / 4);
    assert_eq!(shown(&disk), "bread=3 ttl 5 eggs=6 ttl 1000 empty= milk=4", "none of its keys ends");
}

// rule: S15 v4
#[test]
fn without_a_time_an_earlier_version_goes_on_with_the_files() {
    let disk = SimDisk::default();
    let put = |key: &str, value: &str| Change::Put(key.into(), value.into());
    let del = |key: &str| Change::Del(key.into());
    let step = |changes: &[Change]| Store::open(disk.clone()).unwrap().write(changes).unwrap();
    for change in [put("milk", "1"), put("milk", "2"), del("milk"), put("bread", "3 ttl 5")] {
        step(&[change]);
    }
    Store::open(disk.clone()).unwrap().compact().unwrap();
    step(&[put("milk", "4"), put("eggs", "6 ttl 1000"), del("nothing"), put("empty", "")]);
    // But for the first record, which looks like a `del` to it, they are even the same as before.
    let [(data, old), (note, text)] = old_files();
    let new = disk.bytes(data).unwrap();
    assert!(without_the_mark(&new) == old);
    assert!(disk.bytes(note).unwrap() == text);
    assert_eq!(first_version_reads(&new), first_version_reads(&old));
    assert_eq!(first_version_reads(&new).unwrap().1.len(), 4);
    // Once the last key with a time is gone, a compact leaves no trace of it.
    let mut store = Store::open(disk.clone()).unwrap();
    store.write(&[put("a", "1")]).unwrap();
    store.compact().unwrap();
    let before = disk.bytes("minikv.data").unwrap();
    let other = store_with(&[put_for("x", "1", 1)]);
    let mut store = Store::open(other.clone()).unwrap();
    for change in [put("bread", "3 ttl 5"), put("milk", "4"), put("eggs", "6 ttl 1000"), put("empty", ""), put("a", "1"), del("no"), del("no"), del("no")] {
        store.write(&[change]).unwrap();
    }
    other.wait(1000);
    store.compact().unwrap();
    assert!(other.bytes("minikv.data").unwrap() == before);
}

// rule: S14 v1, S4 v2
#[test]
fn the_example_with_the_session() {
    let home = tempdir().unwrap();
    let shop = &home.path().join("shop");
    let start = Instant::now();
    assert_eq!(say(shop, "put milk 2"), ("ok 1\n".into(), 0));
    assert_eq!(say(shop, "put milk 3 ttl 2"), ("ok 2\n".into(), 0));
    assert_eq!(say(shop, "put session anna ttl 2"), ("ok 3\n".into(), 0));
    assert_eq!(load(shop, b"put line of a load ttl 2\nput stays 1 ttl 2\nput stays 1\n"), (oks(4..7), 0));
    let there = (say(shop, "get session"), say(shop, "scan"));
    if start.elapsed() < Duration::from_secs(2) {
        assert_eq!(there, (("anna\n".into(), 0), ("line\tof a load\nmilk\t3\nsession\tanna\nstays\t1\n".into(), 0)));
    }
    std::thread::sleep(Duration::from_millis(2010));
    assert_eq!(say(shop, "get session"), ("".into(), 1));
    assert_eq!(say(shop, "get milk"), ("".into(), 1));
    assert_eq!(say(shop, "scan"), ("stays\t1\n".into(), 0));
    assert_eq!(say(shop, "del session"), ("ok 7\n".into(), 0));
    assert_eq!(say(shop, "compact"), ("ok 7\n".into(), 0));
    assert_eq!(say(shop, "scan"), ("stays\t1\n".into(), 0));
}

/// The clock of the computer decides when a key ends that somebody watches, and a `load` that is open sees it too.
// rule: S14 v1, S9 v1
#[test]
fn a_scan_that_is_read_slowly_goes_by_one_moment() {
    use std::io::Read;
    let dir = tempdir().unwrap();
    let text: String = (0..3000).map(|n| format!("put k{n:05} {n:0100} ttl 2\n")).collect();
    assert_eq!(load(dir.path(), text.as_bytes()).1, 0);
    let mut scan = command(dir.path(), &[b"scan"]).spawn().unwrap();
    let mut out = scan.stdout.take().unwrap();
    let mut first = [0; 100];
    out.read_exact(&mut first).unwrap();
    std::thread::sleep(Duration::from_millis(2100));
    let mut rest = vec![];
    out.read_to_end(&mut rest).unwrap();
    assert_eq!(scan.wait().unwrap().code(), Some(0));
    let all: String = (0..3000).map(|n| format!("k{n:05}\t{n:0100}\n")).collect();
    assert!([&first[..], &rest].concat() == all.as_bytes());
    assert_eq!(say(dir.path(), "scan"), ("".into(), 0));
}

// rule: S5 v2
#[test]
fn lines_with_a_time() {
    let home = tempdir().unwrap();
    let dir = &home.path().join("a");
    let lines = b"put a x y ttl 1000\nput b 1 ttl 5s\nput c ttl 5\nput d  ttl 1000\nput e 1 ttl 7 ttl 1000\nput f 1 ttl 0\nput g 1\n";
    assert_eq!(load(dir, lines), (oks(1..6), 2));
    assert_eq!(say(dir, "scan").0, "a\tx y\nb\t1 ttl 5s\nc\tttl 5\nd\t\ne\t1 ttl 7\n");
    let right: [(&str, &str); 14] = [
        ("1 ttl 5 ", "1 ttl 5 "), ("1 ttl 5\r", "1 ttl 5\r"), ("1 ttl -5", "1 ttl -5"), ("1 ttl +5", "1 ttl +5"), ("1 ttl 1.5", "1 ttl 1.5"),
        ("1 ttl ", "1 ttl "), ("1 ttl  5", "1 ttl  5"), ("1 TTL 5", "1 TTL 5"), ("1 ttl5", "1 ttl5"), ("1ttl 5", "1ttl 5"), ("1\tttl 5", "1\tttl 5"),
        ("1  ttl 900", "1 "), ("1 ttl 1000000000", "1"), ("1 ttl 00000000900", "1"),
    ];
    for (n, (line, value)) in right.iter().enumerate() {
        let dir = &home.path().join(format!("right{n}"));
        assert_eq!(load(dir, format!("put a {line}\nput ttl 5").as_bytes()), (oks(1..3), 0), "{line:?}");
        assert_eq!(say(dir, "get a").0, format!("{value}\n"), "{line:?}");
        assert_eq!(say(dir, "get ttl").0, "5\n");
    }
    for (n, line) in ["put a 1 ttl 0", "put a 1 ttl 000", "put a 1 ttl 1000000001", "put a 1 ttl 99999999999999999999999", "put  1 ttl 5"].iter().enumerate() {
        let dir = &home.path().join(format!("wrong{n}"));
        assert_eq!(load(dir, format!("put b 1\n{line}\nput c 1\n").as_bytes()), (oks(1..2), 2), "{line:?}");
        assert_eq!(say(dir, "scan").0, "b\t1\n");
    }
}

// rule: S5 v2, S7 v2
#[test]
fn the_longest_lines_with_a_time() {
    let dir = tempdir().unwrap();
    let line = |value: usize, end: &str| [b"put ".as_slice(), &[b'k'; 1024], b" ", &vec![b'v'; value], end.as_bytes(), b"\n"].concat();
    let many_zeros = format!(" ttl {}60", "0".repeat(3_000_000));
    let text = [line(1_000_000, " ttl 1000000000"), line(999_990, &many_zeros), line(1_000_000, &many_zeros)].concat();
    assert_eq!(load(dir.path(), &text), (oks(1..4), 0));
    assert_eq!(raw(dir.path(), &[b"get", &[b'k'; 1024]]).0.len(), 1_000_001);
    assert_eq!(load(dir.path(), &line(1_000_001, " ttl 60")), (vec![], 2));
    assert_eq!(load(dir.path(), &line(1_000_000, " ttl 60s")), (vec![], 2));
}

/// A line that is twice as long takes twice as long, and not four times.
// rule: S5 v2, S7 v2, S17 v1
#[test]
fn a_time_with_very_many_zeros() {
    let dir = tempdir().unwrap();
    let text = format!("put a 1 ttl {}900\n", "0".repeat(60_000_000));
    let start = Instant::now();
    assert_eq!(load(dir.path(), text.as_bytes()), (oks(1..2), 0));
    assert_eq!(batch(dir.path(), text.as_bytes()), (oks(2..3), 0));
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
    assert_eq!(say(dir.path(), "get a").0, "1\n");
}

// rule: S7 v2
#[test]
fn a_time_that_is_typed_wrong() {
    let home = tempdir().unwrap();
    let dir: &Path = &home.path().join("shop");
    let put = |words: &[&[u8]]| raw(dir, &[&[b"put".as_slice(), b"a", b"1"], words].concat());
    let seconds: [&[u8]; 12] = [b"0", b"000", b"1000000001", b"99999999999999999999999", b"-5", b"+5", b"1.5", b"5s", b"", b" 5", b"5 ", b"\xd9\xa5"];
    for wrong in seconds {
        assert_eq!(put(&[b"ttl", wrong]), (vec![], 2), "{wrong:?}");
    }
    for wrong in [&[b"ttl".as_slice()] as &[&[u8]], &[b"TTL", b"5"], &[b"5"], &[b"ttl", b"5", b"6"], &[b"ttl", b"5", b"ttl", b"5"], &[b"5", b"ttl"]] {
        assert_eq!(put(wrong), (vec![], 2), "{wrong:?}");
    }
    assert_eq!(raw(dir, &[b"put", b"a", b"ttl", b"5"]), (vec![], 2));
    assert_eq!(raw(dir, &[b"del", b"a", b"ttl", b"5"]), (vec![], 2));
    assert!(!dir.exists());
    assert_eq!(put(&[b"ttl", b"1000000000"]), (oks(1..2), 0));
    assert_eq!(put(&[b"ttl", b"00000000060"]), (oks(2..3), 0));
    assert_eq!(raw(dir, &[b"put", b"b", b"1 ttl 5"]), (oks(3..4), 0));
    assert_eq!(raw(dir, &[b"put", b"c", b"", b"ttl", b"900"]), (oks(4..5), 0));
    assert_eq!(say(dir, "scan").0, "a\t1\nb\t1 ttl 5\nc\t\n");
}
