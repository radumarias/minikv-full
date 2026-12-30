//! A value that is replaced only if it is still the one that somebody expects.

mod program;
use minikv::store::{Change, Error, Store, Write, MAX_KEY, MAX_VALUE};
use program::*;
use std::path::Path;
use std::process::Child;
use std::time::Duration;
use tempfile::tempdir;
use testkit::{Fault, Random, SimDisk};

fn no() -> (String, i32) {
    ("no\n".into(), 1)
}

fn put(key: &str, value: &str) -> Change {
    Change::Put(key.into(), value.into())
}

fn start_swap(dir: &Path, words: [&str; 3]) -> Child {
    command(dir, &[b"swap", words[0].as_bytes(), words[1].as_bytes(), words[2].as_bytes()]).spawn().unwrap()
}

// rule: S20 v1, S3 v1
#[test]
fn the_example_of_the_user() {
    let home = tempdir().unwrap();
    let dir = &home.path().join("shop");
    assert_eq!(say(dir, "put seat free"), ("ok 1\n".into(), 0));
    assert_eq!(say(dir, "swap seat free anna"), ("ok 2\n".into(), 0));
    let before = files(dir);
    // `say` sees to it that nothing stands on stderr.
    assert_eq!(say(dir, "swap seat free bob"), no());
    assert_eq!(say(dir, "swap nobody free bob"), no());
    assert!(files(dir) == before);
    assert_eq!(say(dir, "get seat"), ("anna\n".into(), 0));
    assert_eq!(say(dir, "put seat carl"), ("ok 3\n".into(), 0));
    assert_eq!(say(dir, "swap seat carl carl"), ("ok 4\n".into(), 0), "the same value again is a write too");
}

// rule: S20 v1, S4 v2
#[test]
fn any_bytes_can_be_swapped() {
    let dir = tempdir().unwrap();
    let (key, one, two) = (b"\xff \t\n-k".as_slice(), b"\x80\n ttl 5".as_slice(), b" two  words\r".as_slice());
    raw(dir.path(), &[b"put", key, one]);
    for almost in [&b""[..], b"\x80", b"\x80\n ttl 5 ", b"\x81\n ttl 5"] {
        assert_eq!(raw(dir.path(), &[b"swap", key, almost, two]), (b"no\n".to_vec(), 1));
    }
    assert_eq!(raw(dir.path(), &[b"swap", key, one, two]), (b"ok 2\n".to_vec(), 0));
    assert_eq!(raw(dir.path(), &[b"swap", key, two, b""]), (b"ok 3\n".to_vec(), 0));
    assert_eq!(raw(dir.path(), &[b"swap", key, b"", one]), (b"ok 4\n".to_vec(), 0), "an empty value is a value");
    assert_eq!(raw(dir.path(), &[b"get", key]), ([one, b"\n"].concat(), 0));
}

// rule: S20 v1, S8 v1
#[test]
fn where_no_store_is() {
    let home = tempdir().unwrap();
    let missing = &home.path().join("above/shop");
    assert_eq!(say(missing, "swap seat free anna"), no());
    assert_eq!(say(missing, "swap seat  anna"), no(), "an empty value isn't the same as no key");
    assert_eq!(say(home.path(), "swap seat free anna"), no());
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
    let file = &home.path().join("file");
    std::fs::write(file, "mine").unwrap();
    for dir in [file.clone(), file.join("below")] {
        assert_eq!(say(&dir, "swap a 1 2"), ("".into(), 3));
    }
    assert_eq!(std::fs::read(file).unwrap(), b"mine");
}

// rule: S20 v1, S7 v2, S5 v2, S17 v1
#[test]
fn typed_wrong() {
    let home = tempdir().unwrap();
    let missing = &home.path().join("shop");
    let there = &home.path().join("there");
    say(there, "put a 1");
    let (long, before) = ([b'k'; MAX_KEY + 1], files(there));
    let wrong: [&[&[u8]]; 8] = [
        &[b"swap"], &[b"swap", b"a"], &[b"swap", b"a", b"1"], &[b"swap", b"a", b"1", b"2", b"3"], &[b"swap", b"a", b"1", b"2", b"ttl", b"5"],
        &[b"swap", b"", b"1", b"2"], &[b"swap", &long, b"1", b"2"], &[b"Swap", b"a", b"1", b"2"],
    ];
    for args in wrong {
        for dir in [missing, there] {
            assert_eq!(raw(dir, args), (vec![], 2), "{args:?}");
        }
    }
    assert!(!missing.exists());
    assert_eq!(batch(there, b"put b 1\nswap a 1 2\n"), (vec![], 2));
    assert!(files(there) == before);
    assert_eq!(load(there, b"put b 1\nswap a 1 2\nput c 3\n"), (oks(2..3), 2));
    assert_eq!(say(there, "scan").0, "a\t1\nb\t1\n");
}

// rule: S20 v1, S7 v2, S12 v2
#[test]
fn limits_and_errors_of_the_call() {
    let disk = SimDisk::default();
    let mut store = Store::open(disk.clone()).unwrap();
    let (longest, longer) = (vec![b'v'; MAX_VALUE], vec![b'v'; MAX_VALUE + 1]);
    let long_key = vec![b'k'; MAX_KEY + 1];
    for (key, old, new) in [(&b"a"[..], &longer[..], &b"1"[..]), (b"a", b"1", &longer), (b"", b"1", b"2"), (&long_key, b"1", b"2")] {
        assert!(matches!(store.swap(key, old, new), Err(Error::Limit(_))));
    }
    assert_eq!(store.swap(b"a", b"1", b"2").unwrap(), None);
    assert!(disk.everything().is_empty());
    store.write(&[Change::Put(b"a".to_vec(), longest.clone())]).unwrap();
    assert_eq!(store.swap(b"a", &longest, b"1").unwrap(), Some(2));
    assert_eq!(store.swap(b"a", b"1", &longest).unwrap(), Some(3));
    assert_eq!(store.get(b"a").unwrap().unwrap(), longest);
    // After an error only looking goes on, also where the answer would be no.
    disk.fail_at(disk.calls() + 1, Fault::Once);
    assert!(matches!(store.swap(b"a", &longest, b"2"), Err(Error::Io(_))));
    disk.repair();
    for old in [&longest[..], b"other"] {
        assert!(matches!(store.swap(b"a", old, b"3"), Err(Error::Io(_))));
    }
    assert_eq!((store.number(), store.get(b"a").unwrap().unwrap()), (3, longest));
}

// rule: S20 v1, S14 v1
#[test]
fn the_time_of_a_value() {
    let disk = SimDisk::default();
    let mut store = Store::open(disk.clone()).unwrap();
    let put_for = |key: &str, value: &str, seconds| Write::PutFor(key.into(), value.into(), seconds);
    store.write_timed(&[put_for("s", "anna", 2), put_for("t", "x", 1), put_for("u", "y", 2)]).unwrap();
    assert_eq!(store.swap(b"s", b"anna", b"bob").unwrap(), Some(4));
    disk.wait(999);
    assert_eq!(store.swap(b"t", b"x", b"x").unwrap(), Some(5), "it is there until the last moment, and then it has no time any more");
    disk.wait(1001);
    // Nobody but the swap looks at the clock here, and the calls after it go by that.
    assert!(store.get(b"u").unwrap().is_some());
    assert_eq!(store.swap(b"u", b"y", b"z").unwrap(), None);
    assert_eq!(store.get(b"u").unwrap(), None);
    assert_eq!(store.keys(), [b"s", b"t"]);
    let store = Store::open(disk).unwrap();
    assert_eq!((store.get(b"s").unwrap().unwrap(), store.number()), (b"bob".to_vec(), 5));
}

// rule: S20 v1, S14 v1
#[test]
fn a_swap_ends_the_time() {
    let dir = tempdir().unwrap();
    say(dir.path(), "put s anna ttl 2");
    say(dir.path(), "put t x ttl 1");
    assert_eq!(say(dir.path(), "swap s anna bob"), ("ok 3\n".into(), 0));
    std::thread::sleep(Duration::from_millis(2100));
    assert_eq!(say(dir.path(), "swap t x y"), no());
    assert_eq!(say(dir.path(), "scan").0, "s\tbob\n");
}

// rule: S20 v1, S9 v1
#[test]
fn many_at_once_and_only_one_wins() {
    let dir = tempdir().unwrap();
    for round in 0..10u64 {
        say(dir.path(), "put seat free");
        let names: Vec<String> = (0..10).map(|n| format!("client{n}")).collect();
        let all: Vec<Child> = names.iter().map(|name| start_swap(dir.path(), ["seat", "free", name])).collect();
        let said: Vec<(Vec<u8>, i32)> = all.into_iter().map(|child| answer(child.wait_with_output().unwrap())).collect();
        let winners: Vec<usize> = (0..10).filter(|n| said[*n].1 == 0).collect();
        assert_eq!(winners.len(), 1, "{said:?}");
        assert_eq!(said[winners[0]].0, format!("ok {}\n", 2 * round + 2).into_bytes());
        assert!(said.iter().filter(|(out, code)| out == b"no\n" && *code == 1).count() == 9);
        assert_eq!(say(dir.path(), "get seat").0, format!("{}\n", names[winners[0]]));
    }
}

// rule: S20 v1, S9 v1
#[test]
fn four_programs_count_together() {
    let dir = tempdir().unwrap();
    say(dir.path(), "put n 0");
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                let (mut done, mut tries) = (0, 0);
                while done < 25 {
                    tries += 1;
                    assert!(tries < 1000, "somebody has to win each time");
                    let old: u64 = say(dir.path(), "get n").0.trim().parse().unwrap();
                    done += u64::from(say(dir.path(), &format!("swap n {old} {}", old + 1)).1 == 0);
                }
            });
        }
    });
    assert_eq!(say(dir.path(), "get n").0, "100\n");
    assert_eq!(say(dir.path(), "compact").0, "ok 101\n");
}

/// Whatever happens at whichever call: the old value or the new one is there, and the new one if there was an `ok`.
// rule: S20 v1, S1 v2, S2 v1, S12 v2
#[test]
fn trouble_at_every_call() {
    let free = |disk: &SimDisk| Store::open(disk.clone()).unwrap().write(&[put("other", "x"), put("seat", "free")]).unwrap();
    let swap = |disk: &SimDisk| Store::open(disk.clone())?.swap(b"seat", b"free", b"anna");
    let whole = SimDisk::default();
    free(&whole);
    let before = whole.calls();
    assert_eq!(swap(&whole).unwrap(), Some(3));
    let calls = whole.calls() - before;
    assert!(calls > 3);
    let (mut kept, mut done) = (0, 0);
    for call in 1..=calls {
        for (fault, seed) in [Fault::Killed, Fault::Once, Fault::Broken].into_iter().flat_map(|f| (0..20).map(move |seed| (f, seed))) {
            let disk = SimDisk::default();
            free(&disk);
            disk.fail_at(disk.calls() + call, fault);
            assert!(matches!(swap(&disk), Err(Error::Io(_))), "call {call} failed and nobody said so");
            disk.repair();
            if seed > 0 {
                disk.lose_power(&mut Random::new(seed));
            }
            let mut store = Store::open(disk.clone()).unwrap();
            let value = store.get(b"seat").unwrap().unwrap();
            let number = if value == b"free" { 2 } else { 3 };
            assert!(value == b"free" || value == b"anna");
            assert_eq!(store.number(), number);
            // Whoever asks again hears `no` if it was carried out.
            assert_eq!(store.swap(b"seat", b"free", b"bob").unwrap(), (number == 2).then_some(3));
            disk.lose_power(&mut Random::new(seed + 100));
            let last = Store::open(disk).unwrap().get(b"seat").unwrap().unwrap();
            // After an error of the disk a write without an `ok` may still go, though it was seen. The contract has that under
            // "Out of scope".
            let may_go = fault != Fault::Killed && number == 3 && last == b"free";
            assert!(may_go || last == if number == 2 { b"bob".to_vec() } else { b"anna".to_vec() }, "call {call}: {last:?}");
            (kept, done) = (kept + 3 - number, done + number - 2);
        }
    }
    assert!(kept > 0 && done > 0);
}

// rule: S20 v1, S1 v2, S2 v1
#[test]
fn killed_with_kill_9() {
    let dir = tempdir().unwrap();
    say(dir.path(), "put n 0");
    let mut n = 0;
    for round in 0..60u64 {
        let mut child = start_swap(dir.path(), ["n", &n.to_string(), &(n + 1).to_string()]);
        std::thread::sleep(Duration::from_micros(round * 97 % 5000));
        child.kill().unwrap();
        let had_ok = child.wait_with_output().unwrap().stdout.starts_with(b"ok ");
        let now: u64 = say(dir.path(), "get n").0.trim().parse().unwrap();
        assert!(now == n + 1 || now == n && !had_ok, "{n} became {now}, and ok: {had_ok}");
        n = now;
    }
    assert_eq!(say(dir.path(), "compact").0, format!("ok {}\n", n + 1));
}

// rule: S20 v1, S11 v1
#[test]
fn a_damaged_store_says_neither() {
    let dir = tempdir().unwrap();
    say(dir.path(), "put seat free");
    say(dir.path(), "put other x");
    let data = dir.path().join("minikv.data");
    let mut bytes = std::fs::read(&data).unwrap();
    let place = bytes.windows(4).position(|w| w == b"free").unwrap();
    bytes[place] ^= 1;
    std::fs::write(&data, &bytes).unwrap();
    let before = files(dir.path());
    for text in ["swap seat free anna", "swap seat taken anna", "swap nobody x y"] {
        assert_eq!(say(dir.path(), text), ("".into(), 3), "{text}");
    }
    std::fs::remove_file(&data).unwrap();
    assert_eq!(say(dir.path(), "swap seat free anna"), ("".into(), 3), "a store that was lost isn't an empty one");
    assert!(before.len() == 2 && files(dir.path()).len() == 1);
}

// rule: S20 v1, S18 v1
#[test]
fn swaps_keep_the_files_small() {
    let disk = SimDisk::default();
    let mut store = Store::open(disk.clone()).unwrap();
    let value = |n: usize| vec![b'0' + n as u8; 300_000];
    store.write(&[Change::Put(b"a".to_vec(), value(0))]).unwrap();
    for n in 0..30 {
        assert_eq!(store.swap(b"a", &value(n % 7), &value((n + 1) % 7)).unwrap(), Some(n as u64 + 2));
        assert!(disk.size() <= 2 * (10_000 + 300_033) + 2_000_000, "{} bytes", disk.size());
    }
}
