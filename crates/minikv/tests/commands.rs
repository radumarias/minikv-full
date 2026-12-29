//! The program as a person or a script uses it.

mod program;
use program::*;
use std::io::{BufRead, BufReader, Write};
use tempfile::tempdir;

// rule: S3 v1, S4 v1, S13 v1
#[test]
fn the_example_of_the_user() {
    let home = tempdir().unwrap();
    let shop = &home.path().join("shop");
    assert_eq!(say(shop, "put milk 2"), ("ok 1\n".into(), 0));
    assert_eq!(say(shop, "get milk"), ("2\n".into(), 0));
    assert_eq!(say(shop, "put milk 3"), ("ok 2\n".into(), 0));
    assert_eq!(say(shop, "del bread"), ("ok 3\n".into(), 0));
    assert_eq!(say(shop, "get milk"), ("3\n".into(), 0));
    assert_eq!(say(shop, "get bread"), ("".into(), 1));
    assert_eq!(say(shop, "put bread 1"), ("ok 4\n".into(), 0));
    assert_eq!(say(shop, "compact"), ("ok 4\n".into(), 0));
    assert_eq!(say(shop, "scan"), ("bread\t1\nmilk\t3\n".into(), 0));
    let names: Vec<_> = files(shop).into_iter().map(|f| f.0).collect();
    assert_eq!(names, ["minikv.data", "minikv.txt"]);
}

// rule: S4 v1
#[test]
fn any_bytes_come_back_as_they_went_in() {
    let dir = tempdir().unwrap();
    let (key, value) = (b"\xff \t\n-k".as_slice(), b"\x80\n\r\t \xfe".as_slice());
    assert_eq!(raw(dir.path(), &[b"put", key, value]), (b"ok 1\n".to_vec(), 0));
    assert_eq!(raw(dir.path(), &[b"put", b"--", b""]), (b"ok 2\n".to_vec(), 0));
    assert_eq!(raw(dir.path(), &[b"get", key]), ([value, b"\n"].concat(), 0));
    assert_eq!(raw(dir.path(), &[b"scan"]), ([b"--\t\n", key, b"\t", value, b"\n"].concat(), 0));
}

// rule: S5 v1
#[test]
fn load_stops_at_the_first_wrong_line() {
    let home = tempdir().unwrap();
    let dir = &home.path().join("a");
    assert_eq!(load(dir, b"put a 1\nput b two  words \nputt c 3\nput d 4\n"), (oks(1..3), 2));
    assert_eq!(raw(dir, &[b"scan"]).0, b"a\t1\nb\ttwo  words \n");
    let long_key = [b"put ".as_slice(), &[b'k'; 1025], b" v"].concat();
    let long_value = [b"put k ".as_slice(), &vec![b'v'; 1_000_001]].concat();
    let wrong: [&[u8]; 18] = [
        b"", b" ", b"put", b"put ", b"put k", b"put  v", b"del", b"del ", b"del a b", b"del a ", b"compact ", b"compact x",
        b"compact\r", b"get a", b"PUT a 1", b" put a 1", &long_key, &long_value,
    ];
    for (n, line) in wrong.iter().enumerate() {
        let dir = &home.path().join(format!("wrong{n}"));
        let text = [b"put a 1\n", *line, b"\nput b 2\n"].concat();
        assert_eq!(load(dir, &text), (oks(1..2), 2), "line {n}");
        assert_eq!(raw(dir, &[b"scan"]).0, b"a\t1\n");
    }
}

// rule: S5 v1
#[test]
fn the_edges_of_a_line() {
    let home = tempdir().unwrap();
    let dir = &home.path().join("above/dir");
    assert_eq!(load(dir, b""), (vec![], 0));
    assert!(dir.is_dir(), "load makes the folder even if no line comes");
    assert_eq!(load(dir, b"put a \nput b x\r\ndel c\ncompact\nput d  4"), (b"ok 1\nok 2\nok 3\nok 3\nok 4\n".to_vec(), 0));
    assert_eq!(raw(dir, &[b"scan"]).0, b"a\t\nb\tx\r\nd\t 4\n");
    let longest = [b"put ".as_slice(), &[b'k'; 1024], b" ", &vec![b'v'; 1_000_000], b"\n"].concat();
    assert_eq!(load(dir, &longest), (oks(5..6), 0));
    assert_eq!(raw(dir, &[b"get", &[b'k'; 1024]]).0.len(), 1_000_001);
}

// rule: S5 v1, S9 v1
#[test]
fn load_answers_before_it_waits_and_lets_others_in() {
    let dir = tempdir().unwrap();
    let mut child = start_load(dir.path());
    let mut stdin = child.stdin.take().unwrap();
    let mut answers = BufReader::new(child.stdout.take().unwrap());
    let mut next = || {
        let mut line = String::new();
        answers.read_line(&mut line).unwrap();
        line
    };
    stdin.write_all(b"put a 1\nput b").unwrap();
    assert_eq!(next(), "ok 1\n");
    assert_eq!(say(dir.path(), "put c other"), ("ok 2\n".into(), 0));
    assert_eq!(say(dir.path(), "get a"), ("1\n".into(), 0));
    stdin.write_all(b" 2\ncompact\n").unwrap();
    assert_eq!((next(), next()), ("ok 3\n".into(), "ok 3\n".into()));
    assert_eq!(say(dir.path(), "compact"), ("ok 3\n".into(), 0));
    assert_eq!(say(dir.path(), "del a"), ("ok 4\n".into(), 0));
    stdin.write_all(b"put d 4").unwrap();
    drop(stdin);
    assert_eq!(next(), "ok 5\n");
    assert_eq!(child.wait().unwrap().code(), Some(0));
    assert_eq!(say(dir.path(), "scan").0, "b\t2\nc\tother\nd\t4\n");
}

// rule: S6 v1
#[test]
fn compact_after_many_changes() {
    let dir = tempdir().unwrap();
    let mut text = String::new();
    for round in 0..200 {
        for key in 0..100 {
            text += &format!("put key{key} {round:0100}\n");
        }
    }
    assert_eq!(load(dir.path(), text.as_bytes()), (oks(1..20_001), 0));
    let before = raw(dir.path(), &[b"scan"]);
    assert_eq!(say(dir.path(), "compact"), ("ok 20000\n".into(), 0));
    assert_eq!(raw(dir.path(), &[b"scan"]), before);
    let room: usize = files(dir.path()).iter().map(|f| f.1.len()).sum();
    let limit: usize = 10_000 + (0..100).map(|k| format!("key{k}").len() + 100 + 32).sum::<usize>();
    assert!(room <= limit, "{room} bytes, and {limit} are allowed");
}

// rule: S7 v1, S13 v1
#[test]
fn typed_wrong_changes_nothing() {
    let home = tempdir().unwrap();
    let missing = &home.path().join("shop");
    let there = &home.path().join("there");
    say(there, "put a 1");
    let (long, before) = ([b'k'; 1025], files(there));
    let wrong: [&[&[u8]]; 19] = [
        &[], &[b""], &[b"put"], &[b"put", b"milk"], &[b"put", b"a", b"b", b"c"], &[b"del"], &[b"del", b"a", b"b"], &[b"get"],
        &[b"get", b"a", b"b"], &[b"scan", b"x"], &[b"compact", b"x"], &[b"load", b"x"], &[b"--help"], &[b"Put", b"a", b"1"],
        &[b"put", b"", b"1"], &[b"get", b""], &[b"put", &long, b"1"], &[b"get", &long], &[b"del", &long],
    ];
    for args in wrong {
        for dir in [missing, there] {
            assert_eq!(raw(dir, args), (vec![], 2), "{args:?}");
        }
    }
    let nameless = std::path::Path::new("");
    assert_eq!(say(nameless, "put a 1"), ("".into(), 2));
    assert_eq!(say(nameless, "scan"), ("".into(), 2));
    assert_eq!(answer(std::process::Command::new(EXE).output().unwrap()), (vec![], 2));
    assert_eq!(answer(std::process::Command::new(EXE).arg("--version").output().unwrap()), (vec![], 2));
    assert!(!missing.exists());
    assert_eq!(files(there), before);
}

// rule: S8 v1
#[test]
fn looking_changes_nothing() {
    let home = tempdir().unwrap();
    let missing = &home.path().join("no/shop");
    for dir in [missing, &home.path().to_path_buf()] {
        assert_eq!(say(dir, "get milk"), ("".into(), 1));
        assert_eq!(say(dir, "scan"), ("".into(), 0));
    }
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
    let shop = &home.path().join("shop");
    say(shop, "put a 1");
    std::fs::write(shop.join("mine"), "keep me").unwrap();
    let before = files(shop);
    say(shop, "get a");
    say(shop, "scan");
    assert_eq!(files(shop), before);
    say(shop, "compact");
    assert_eq!(std::fs::read(shop.join("mine")).unwrap(), b"keep me");
}

// rule: S8 v1
#[test]
fn a_file_is_no_folder() {
    let home = tempdir().unwrap();
    let file = &home.path().join("file");
    std::fs::write(file, "mine").unwrap();
    for dir in [file.clone(), file.join("below")] {
        for text in ["get a", "scan", "put a 1", "del a", "compact", "load"] {
            assert_eq!(say(&dir, text), ("".into(), 3), "{text}");
        }
    }
    assert_eq!(std::fs::read(file).unwrap(), b"mine");
}
