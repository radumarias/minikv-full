//! Several changes at once, by the calls with a disk that fails on purpose and by the program.

mod program;
use minikv::store::{Change, Error, Store, Write};
use program::*;
use std::io::Write as _;
use std::path::Path;
use std::time::Duration;
use tempfile::tempdir;
use testkit::{Fault, Random, SimDisk};

fn put(key: &str, value: &str) -> Write {
    Write::Plain(Change::Put(key.into(), value.into()))
}

fn del(key: &str) -> Write {
    Write::Plain(Change::Del(key.into()))
}

/// The number, and what is in the store.
fn shown(disk: &SimDisk) -> (u64, String) {
    let store = Store::open(disk.clone()).unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    let pairs = store.keys().into_iter().map(|k| (store.get(&k).unwrap().unwrap(), k));
    (store.number(), pairs.map(|(v, k)| format!("{}={}", text(k), text(v))).collect::<Vec<_>>().join(" "))
}

// rule: S16 v1, S3 v1
#[test]
fn a_batch_by_the_calls() {
    let disk = SimDisk::default();
    let mut store = Store::open(disk.clone()).unwrap();
    assert_eq!(store.write_batch(&[]).unwrap(), 0);
    assert_eq!(store.write_batch(&[put("old", "anna"), put("x", "1"), put("x", "2")]).unwrap(), 3);
    assert_eq!(store.write_batch(&[del("old"), put("new", "anna")]).unwrap(), 5);
    assert_eq!(store.write_batch(&[]).unwrap(), 5);
    assert_eq!(shown(&disk), (5, "new=anna x=2".into()));
    let wrong = [put("a", "1"), Write::PutFor(b"b".to_vec(), vec![], 0), put("c", "3")];
    assert!(matches!(store.write_batch(&wrong), Err(Error::Limit(_))));
    let timed = |key: &str, seconds| Write::PutFor(key.into(), b"t".to_vec(), seconds);
    assert_eq!(store.write_batch(&[timed("new", 1), timed("y", 2), del("nothing")]).unwrap(), 8);
    disk.wait(1000);
    assert_eq!(shown(&disk), (8, "x=2 y=t".into()));
    assert_eq!(store.compact().unwrap(), 8);
    assert_eq!(shown(&disk), (8, "x=2 y=t".into()));
}

type Step<'a> = &'a dyn Fn(&mut Store<SimDisk>) -> Result<u64, Error>;

/// Two batches, with something before, between and after them.
fn work(disk: &SimDisk) -> Result<u64, (u64, Error)> {
    let mut last = 0;
    let steps: [Step; 5] = [
        &|s| s.write_batch(&[put("a", "1"), put("b", "1")]),
        &|s| s.write_timed(&[put("c", "1"), put("d", "1")]),
        &|s| s.write_batch(&[del("a"), put("e", "1"), del("c"), put("f", &"1".repeat(700))]),
        &|s| s.compact(),
        &|s| s.write_batch(&[del("b"), del("d"), del("e"), del("f")]),
    ];
    for step in steps {
        last = Store::open(disk.clone()).and_then(|mut s| step(&mut s)).map_err(|e| (last, e))?;
    }
    Ok(last)
}

// rule: S16 v1, S2 v1, S12 v2
#[test]
fn all_or_none_after_every_kind_of_trouble() {
    let whole = SimDisk::default();
    assert_eq!(work(&whole).unwrap(), 12);
    let right = |number| match number {
        0 | 12 => "".into(),
        2 => "a=1 b=1".into(),
        3 => "a=1 b=1 c=1".into(),
        4 => "a=1 b=1 c=1 d=1".into(),
        8 => format!("b=1 d=1 e=1 f={}", "1".repeat(700)),
        other => panic!("{other} writes are a part of a batch"),
    };
    for fault in [Fault::Killed, Fault::Once, Fault::Broken] {
        for (call, seed) in (1..=whole.calls()).flat_map(|call| (0..30).map(move |seed| (call, seed))) {
            let disk = SimDisk::default();
            disk.fail_at(call, fault);
            let Err((safe, Error::Io(_))) = work(&disk) else { panic!("call {call} failed and nobody said so") };
            disk.repair();
            let mut there = shown(&disk);
            assert_eq!(there.1, right(there.0));
            assert!(there.0 >= safe);
            if seed > 0 {
                disk.lose_power(&mut Random::new(seed));
                there = shown(&disk);
                assert_eq!(there.1, right(there.0));
                assert!(there.0 >= safe);
            }
            // The next one gets the next number, and nothing of a part comes back with it.
            let mut store = Store::open(disk.clone()).unwrap();
            assert_eq!(store.write_batch(&[put("y", "n"), put("z", "n")]).unwrap(), there.0 + 2);
            disk.lose_power(&mut Random::new(seed + 1000));
            assert_eq!(shown(&disk), (there.0 + 2, format!("{} y=n z=n", there.1).trim().into()));
        }
    }
}

// rule: S15 v3
#[test]
fn a_store_of_a_first_version_that_was_killed() {
    let dir = tempdir().unwrap();
    let digits: Vec<u8> = include_str!("old/killed.data.hex").bytes().filter(u8::is_ascii_hexdigit).collect();
    let bytes: Vec<u8> = digits.chunks(2).map(|two| u8::from_str_radix(std::str::from_utf8(two).unwrap(), 16).unwrap()).collect();
    std::fs::write(dir.path().join("minikv.data"), bytes).unwrap();
    std::fs::write(dir.path().join("minikv.txt"), include_bytes!("old/minikv.txt")).unwrap();
    // It was killed while it wrote four lines of a load. Three of them were whole, and it showed them.
    assert_eq!(say(dir.path(), "scan"), ("a\t3\nc\t4\n".into(), 0));
    assert_eq!(batch(dir.path(), b"put d 5\nput e 6"), (b"ok 7\n".to_vec(), 0));
    assert_eq!(say(dir.path(), "scan"), ("a\t3\nc\t4\nd\t5\ne\t6\n".into(), 0));
}

// rule: S15 v3, S16 v1
#[test]
fn a_batch_with_one_line_leaves_the_same_as_a_put() {
    let (one, other) = (SimDisk::default(), SimDisk::default());
    Store::open(one.clone()).unwrap().write_batch(&[put("a", "1")]).unwrap();
    Store::open(other.clone()).unwrap().write_timed(&[put("a", "1")]).unwrap();
    assert!(one.everything() == other.everything());
    // And after a compact nobody can tell that there was a batch.
    Store::open(one.clone()).unwrap().write_batch(&[put("b", "1"), del("a")]).unwrap();
    Store::open(other.clone()).unwrap().write_timed(&[put("b", "1"), del("a")]).unwrap();
    assert!(one.everything() != other.everything());
    for disk in [&one, &other] {
        Store::open(disk.clone()).unwrap().compact().unwrap();
    }
    assert!(one.everything() == other.everything());
}

// rule: S16 v1, S13 v1
#[test]
fn the_example_with_the_customer() {
    let home = tempdir().unwrap();
    let dir = &home.path().join("new/mydir");
    assert_eq!(batch(dir, b"put old:7 anna\n"), (oks(1..2), 0));
    assert_eq!(batch(dir, b"del old:7\nput new:7 anna\n"), (oks(3..4), 0));
    assert_eq!(say(dir, "scan"), ("new:7\tanna\n".into(), 0));
    assert_eq!(say(dir, "put x y"), ("ok 4\n".into(), 0));
    assert_eq!(batch(dir, b""), (oks(4..5), 0));
    assert_eq!(batch(dir, b"put a 1\nput a two words \nput b x ttl 1000"), (oks(7..8), 0));
    assert_eq!(say(dir, "scan").0, "a\ttwo words \nb\tx\nnew:7\tanna\nx\ty\n");
}

fn refused(dir: &Path, text: &[u8]) -> String {
    let out = feed(start(dir, "batch"), text);
    let said = String::from_utf8(out.stderr.clone()).unwrap();
    assert_eq!(answer(out), (vec![], 2), "{said}");
    said
}

// rule: S17 v1
#[test]
fn one_wrong_line_and_nothing_happens() {
    let home = tempdir().unwrap();
    let missing = &home.path().join("shop");
    let there = &home.path().join("there");
    load(there, b"put a 1\nput b 2\n");
    let before = files(there);
    let long_value = [b"put k ".as_slice(), &vec![b'v'; 1_000_001]].concat();
    let wrong: [&[u8]; 12] = [
        b"putt b 2", b"compact", b"", b"get a", b"del a b", b"put a", b"put a 1 ttl 0", b"put a 1 ttl 1000000001", b" put a 1", b"compact ", b"put  1", &long_value,
    ];
    for line in wrong {
        for dir in [missing, there] {
            for (text, number) in [
                ([b"put a 9\n", line, b"\nput c 3\n"].concat(), 2),
                ([b"del a\nput b 9\n", line, b"\n"].concat(), 3),
                ([line, b"\nput a 9\nnonsense\n"].concat(), 1),
            ] {
                let said = refused(dir, &text);
                assert!(said.contains(&format!("line {number} ")), "{said}");
            }
        }
    }
    assert!(!missing.exists());
    assert_eq!(files(there), before);
    assert_eq!(answer(command(there, &[b"batch", b"x"]).output().unwrap()), (vec![], 2));
}

// rule: S17 v1
#[test]
fn large_batches() {
    let dir = tempdir().unwrap();
    let thousand: String = (0..1000).map(|n| format!("put k{n:03} {}\n", "v".repeat(990))).collect();
    assert!(thousand.len() == 1_000_000);
    assert_eq!(batch(dir.path(), thousand.as_bytes()), (oks(1000..1001), 0));
    assert_eq!(say(dir.path(), "scan").0.lines().count(), 1000);
    let lines = "del k001\n".repeat(100_000);
    assert_eq!(batch(dir.path(), lines.as_bytes()), (oks(101_000..101_001), 0));
    let before = files(dir.path());
    refused(dir.path(), (lines + "del k002\n").as_bytes());
    // A hundred lines with a million bytes each, and then one byte more.
    let line = |n: usize, len: usize| format!("put m{n:02} {}\n", "v".repeat(len - 9)).into_bytes();
    let mut most: Vec<u8> = (0..100).flat_map(|n| line(n, 1_000_000)).collect();
    most.push(b'\n');
    refused(dir.path(), &most);
    let one_more: Vec<u8> = (0..100).flat_map(|n| line(n, 1_000_000 + usize::from(n == 50))).collect();
    refused(dir.path(), &one_more);
    assert!(files(dir.path()) == before);
    most.pop();
    assert_eq!(batch(dir.path(), &most), (oks(101_100..101_101), 0));
}

// rule: S17 v1
#[test]
fn a_batch_that_never_ends_is_refused() {
    let dir = tempdir().unwrap();
    let missing = dir.path().join("missing");
    let line = r#"yes 'put a 1' | "$0" "$1" batch"#;
    let out = std::process::Command::new("sh").args(["-c", line, EXE]).arg(&missing).output().unwrap();
    assert_eq!(answer(out), (vec![], 2));
    // Zeros in front of the SECONDS that never end are one line, and it can't fill the memory either.
    let line = r#"{ printf 'put a 1\nput a 1 ttl '; tr '\0' 0 </dev/zero; } | "$0" "$1" batch"#;
    let out = std::process::Command::new("sh").args(["-c", line, EXE]).arg(&missing).output().unwrap();
    assert!(String::from_utf8_lossy(&out.stderr).contains("line 2 "));
    assert_eq!(answer(out), (vec![], 2));
    // A folder can't be read as stdin. That is trouble, and nothing was carried out.
    let mut child = command(&missing, &[b"batch"]);
    let out = child.stdin(std::fs::File::open(dir.path()).unwrap()).output().unwrap();
    assert_eq!(answer(out), (vec![], 3));
    assert!(!missing.exists());
}

// rule: S17 v1, S9 v1
#[test]
fn a_batch_that_waits_holds_up_nobody() {
    let home = tempdir().unwrap();
    let dir = &home.path().join("shop");
    let mut child = start(dir, "batch");
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"put a 1\nput b 2 ttl 1\n").unwrap();
    std::thread::sleep(Duration::from_millis(1200));
    assert!(!dir.exists(), "nothing is made before stdin has ended");
    assert_eq!(say(dir, "put c 3"), ("ok 1\n".into(), 0));
    assert_eq!(say(dir, "scan"), ("c\t3\n".into(), 0));
    drop(stdin);
    assert_eq!(answer(child.wait_with_output().unwrap()), (oks(3..4), 0));
    let scan = say(dir, "scan").0;
    assert_eq!(scan, "a\t1\nb\t2\nc\t3\n", "the time begins when the batch is carried out");
}

// rule: S16 v1, S9 v1
#[test]
fn nobody_sees_a_half() {
    let dir = tempdir().unwrap();
    batch(dir.path(), b"put a x\nput pad 1\n");
    std::thread::scope(|s| {
        let movers = s.spawn(|| {
            for _ in 0..60 {
                batch(dir.path(), b"del a\nput pad 1\nput b x\n");
                batch(dir.path(), b"del b\nput pad 2\nput a x\n");
            }
        });
        while !movers.is_finished() {
            let scan = say(dir.path(), "scan").0;
            assert_eq!(scan.lines().filter(|l| l.ends_with("\tx")).count(), 1, "{scan}");
        }
    });
}

// rule: S16 v1
#[test]
fn a_batch_that_is_killed() {
    let dir = tempdir().unwrap();
    let text = |round: usize| (0..1000).map(|n| format!("put k{n} {round:0900}\n")).collect::<String>();
    assert_eq!(batch(dir.path(), text(0).as_bytes()).1, 0);
    let (mut number, mut none, mut all) = (1000, 0, 0);
    for round in 1..=30 {
        let mut child = start(dir.path(), "batch");
        child.stdin.take().unwrap().write_all(text(round).as_bytes()).unwrap();
        std::thread::sleep(Duration::from_micros(400 * round as u64));
        child.kill().unwrap();
        child.wait().unwrap();
        let scan = say(dir.path(), "scan").0;
        let values: std::collections::BTreeSet<&str> = scan.lines().map(|l| l.split('\t').nth(1).unwrap()).collect();
        assert_eq!((scan.lines().count(), values.len()), (1000, 1), "round {round}: a part of it is there");
        let is_new = values.contains(&*format!("{round:0900}"));
        number += if is_new { 1000 } else { 0 };
        *if is_new { &mut all } else { &mut none } += 1;
        number += 1;
        assert_eq!(say(dir.path(), "del nothing").0, format!("ok {number}\n"));
        if number > 9000 {
            assert_eq!(say(dir.path(), "compact").1, 0);
        }
    }
    println!("{all} times all of it, {none} times nothing");
}

// rule: S16 v1, S12 v2
#[test]
fn a_batch_that_does_not_fit() {
    let dir = tempdir().unwrap();
    say(dir.path(), "put a 1");
    let text = format!("del a\nput b {}\nput c {}\n", "x".repeat(20_000), "x".repeat(80_000));
    std::fs::write(dir.path().join("lines"), &text).unwrap();
    let before = files(dir.path());
    let line = r#"trap '' XFSZ; ulimit -f 64; "$0" "$1" batch <"$1/lines""#;
    let out = std::process::Command::new("sh").args(["-c", line, EXE]).arg(dir.path()).output().unwrap();
    assert_eq!(answer(out), (vec![], 3));
    assert_eq!(files(dir.path()), before);
    assert_eq!(say(dir.path(), "scan").0, "a\t1\n");
    assert_eq!(batch(dir.path(), text.as_bytes()), (oks(4..5), 0));
    // The ok can't be written, and the batch is there all the same.
    let line = r#"printf 'del b\ndel c\nput d 1\n' | "$0" "$1" batch >/dev/full"#;
    let out = std::process::Command::new("sh").args(["-c", line, EXE]).arg(dir.path()).output().unwrap();
    assert_eq!(answer(out), (vec![], 3));
    assert_eq!(say(dir.path(), "scan").0, "d\t1\n");
}
