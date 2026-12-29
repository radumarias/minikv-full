//! The program when it is killed, when several run at once, when the disk is full and when files are damaged.

mod program;
use program::*;
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;
use tempfile::tempdir;

fn number(answer: &str) -> u64 {
    answer.trim_end().strip_prefix("ok ").unwrap_or_else(|| panic!("{answer:?}")).parse().unwrap()
}

/// Runs a line of shell with the program as `$0` and the folder as `$1`.
fn shell(dir: &Path, line: &str) -> (Vec<u8>, i32) {
    answer(Command::new("sh").args(["-c", line, EXE]).arg(dir).stdin(Stdio::null()).output().unwrap())
}

// rule: S1 v1, S2 v1
#[test]
fn a_load_that_is_killed() {
    let dir = tempdir().unwrap();
    let mut there = 0;
    for round in 0..8u64 {
        let mut child = start_load(dir.path());
        let mut stdin = child.stdin.take().unwrap();
        std::thread::spawn(move || {
            for n in there + 1.. {
                if stdin.write_all(format!("put k{} {n}\n", n % 50).as_bytes()).is_err() {
                    return;
                }
            }
        });
        let mut answers = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut last = 0;
        for _ in 0..500 + round * 37 {
            last = number(&answers.next().unwrap().unwrap());
        }
        child.kill().unwrap();
        child.wait().unwrap();
        last = answers.map_while(Result::ok).filter(|l| l.starts_with("ok ")).last().map_or(last, |l| number(&l).max(last));
        let scan = String::from_utf8(raw(dir.path(), &[b"scan"]).0).unwrap();
        let values: BTreeSet<u64> = scan.lines().map(|l| l.split('\t').nth(1).unwrap().parse().unwrap()).collect();
        there = *values.last().unwrap();
        assert!(there >= last, "{last} got its ok, and {there} is the last one there");
        assert_eq!(values, (there - 49..=there).collect(), "a write is missing or there is one too many");
        assert_eq!(say(dir.path(), &format!("put k{} {}", (there + 1) % 50, there + 1)).0, format!("ok {}\n", there + 1));
        there += 1;
    }
}

// rule: S2 v1, S6 v1
#[test]
fn a_compact_that_is_killed() {
    let dir = tempdir().unwrap();
    let text: String = (0..60_000).map(|n| format!("put k{} {n:0200}\n", n % 20_000)).collect();
    load(dir.path(), text.as_bytes());
    let before = raw(dir.path(), &[b"scan"]);
    for round in 0..12 {
        let mut child = command(dir.path(), &[b"compact"]).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(5 + 12 * round));
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(raw(dir.path(), &[b"scan"]) == before);
        assert_eq!(say(dir.path(), "del nothing").0, format!("ok {}\n", 60_001 + round));
    }
}

// rule: S9 v1, S3 v1
#[test]
fn ten_programs_at_once() {
    let home = tempdir().unwrap();
    let dir = home.path().join("new");
    let threads: Vec<_> = (0..10)
        .map(|who| {
            let dir = dir.clone();
            std::thread::spawn(move || {
                let one = |n| number(&say(&dir, &format!("put {who}-{n} {n}")).0);
                (0..20).map(one).collect::<Vec<u64>>()
            })
        })
        .collect();
    for _ in 0..20 {
        let (_, code) = say(&dir, "scan");
        assert_eq!(code, 0);
    }
    let mut numbers: Vec<u64> = threads.into_iter().flat_map(|t| t.join().unwrap()).collect();
    numbers.sort();
    assert_eq!(numbers, (1..=200).collect::<Vec<_>>());
    assert_eq!(say(&dir, "scan").0.lines().count(), 200);
}

// rule: S9 v1
#[test]
fn nobody_waits_for_a_slow_reader() {
    let dir = tempdir().unwrap();
    let text: String = (0..3000).map(|n| format!("put k{n:05} {n:0100}\n")).collect();
    assert_eq!(load(dir.path(), text.as_bytes()).1, 0);
    let mut scan = command(dir.path(), &[b"scan"]).spawn().unwrap();
    let mut first = [0; 100];
    scan.stdout.as_mut().unwrap().read_exact(&mut first).unwrap();
    // A load that nobody reads from has more answers than fit into a pipe.
    let mut stuck = start_load(dir.path());
    let mut stdin = stuck.stdin.take().unwrap();
    let writer = std::thread::spawn(move || drop(stdin.write_all("del nothing\n".repeat(30_000).as_bytes())));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(say(dir.path(), "put k00000 new").1, 0);
    assert_eq!(say(dir.path(), "compact").1, 0);
    assert_eq!(say(dir.path(), "get k00000").0, "new\n");
    // The scan goes on with what was there when it began.
    let mut rest = vec![];
    scan.stdout.take().unwrap().read_to_end(&mut rest).unwrap();
    assert_eq!(scan.wait().unwrap().code(), Some(0));
    let all: String = (0..3000).map(|n| format!("k{n:05}\t{n:0100}\n")).collect();
    assert!([&first[..], &rest].concat() == all.as_bytes());
    stuck.kill().unwrap();
    stuck.wait().unwrap();
    writer.join().unwrap();
}

// rule: S9 v1
#[test]
fn a_store_can_be_loaded_from_its_own_scan() {
    let dir = tempdir().unwrap();
    let text: String = (0..3000).map(|n| format!("put k{n:05} {n:0100}\n")).collect();
    load(dir.path(), text.as_bytes());
    let line = r#"timeout 60 "$0" "$1" scan | tr '\t' ' ' | sed 's/^/put /' | timeout 60 "$0" "$1" load | tail -n 1"#;
    assert_eq!(shell(dir.path(), line), (b"ok 6000\n".to_vec(), 0));
}

// rule: S12 v1
#[test]
fn a_disk_without_room() {
    let dir = tempdir().unwrap();
    say(dir.path(), "put a 1");
    // No file may get longer than 64 or 32 kB, and the program gets an error and no signal.
    let full = |kb: u32, args: &str| shell(dir.path(), &format!(r#"trap '' XFSZ; ulimit -f {kb}; "$0" "$1" {args}"#));
    let before = files(dir.path());
    let big = format!("put big {}", "x".repeat(100_000));
    assert_eq!(full(64, &big), (vec![], 3));
    assert_eq!(files(dir.path()), before, "what didn't fit is cleared away");
    assert_eq!(say(dir.path(), "get a"), ("1\n".into(), 0));
    assert_eq!(say(dir.path(), "get big"), ("".into(), 1));
    assert_eq!(say(dir.path(), &big), ("ok 2\n".into(), 0));
    let before = files(dir.path());
    assert_eq!(full(32, "compact"), (vec![], 3));
    assert_eq!(files(dir.path()), before);
    assert_eq!(say(dir.path(), "put b 2"), ("ok 3\n".into(), 0));
}

// rule: S12 v1, S13 v1
#[test]
fn answers_that_nobody_can_get() {
    let dir = tempdir().unwrap();
    say(dir.path(), "put a 1");
    assert_eq!(shell(dir.path(), r#""$0" "$1" get a >/dev/full"#), (vec![], 3));
    assert_eq!(shell(dir.path(), r#""$0" "$1" scan >/dev/full"#), (vec![], 3));
    assert_eq!(shell(dir.path(), r#"printf 'put b 1\n' | "$0" "$1" load >/dev/full"#), (vec![], 3));
    // Closed before the start: nobody wants to see it, and all goes on as usual.
    assert_eq!(shell(dir.path(), r#""$0" "$1" put c 1 >&-"#), (vec![], 0));
    assert_eq!(shell(dir.path(), r#"printf 'put d 1\nput e 1\n' | "$0" "$1" load >&-"#), (vec![], 0));
    assert_eq!(shell(dir.path(), r#""$0" "$1" get x >&-"#), (vec![], 1));
    assert_eq!(say(dir.path(), "scan").0, "a\t1\nb\t1\nc\t1\nd\t1\ne\t1\n");
}

// rule: S11 v1
#[test]
fn a_damaged_file_stops_every_command() {
    let dir = tempdir().unwrap();
    load(dir.path(), b"put milk 2\nput bread 3\n");
    let data = dir.path().join("minikv.data");
    let whole = std::fs::read(&data).unwrap();
    let mut changed = whole.clone();
    *changed.last_mut().unwrap() ^= 1;
    for bytes in [Some(changed), Some(whole[..whole.len() - 1].to_vec()), Some(vec![]), None] {
        match bytes {
            Some(bytes) => std::fs::write(&data, bytes).unwrap(),
            None => std::fs::remove_file(&data).unwrap(),
        }
        let before = files(dir.path());
        for text in ["get milk", "get other", "scan", "put a 1", "del a", "compact", "load"] {
            let out = command(dir.path(), &text.split(' ').map(str::as_bytes).collect::<Vec<_>>()).output().unwrap();
            assert!(String::from_utf8_lossy(&out.stderr).contains("minikv.data"));
            assert_eq!(answer(out), (vec![], 3), "{text}");
        }
        assert_eq!(files(dir.path()), before);
    }
    std::fs::write(&data, whole).unwrap();
    assert_eq!(say(dir.path(), "get milk"), ("2\n".into(), 0));
}
