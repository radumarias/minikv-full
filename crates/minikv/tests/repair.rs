//! A damaged store that is made to work again: by the program, by the calls, and with trouble at every call.

mod program;
use minikv::store::{Change, Disk, Error, Store, Write};
use program::*;
use std::io::{self, BufRead, BufReader, Write as _};
use std::path::Path;
use std::time::{Duration, Instant};
use tempfile::tempdir;
use testkit::{records, repair_story, Fault, Lived, Random, Repaired, SimDisk, MARK};

const DATA: &str = "minikv.data";
const PAGES: usize = 8192;

fn put(key: &str, value: &str) -> Write {
    Write::Plain(Change::Put(key.into(), value.into()))
}

/// What `repair` prints on stdout, its exit code, and what it says on stderr.
fn repair(dir: &Path) -> (String, i32, String) {
    let out = command(dir, &[b"repair"]).output().unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    (text(out.stdout), out.status.code().unwrap(), text(out.stderr))
}

/// Changes a byte in the middle of the last place where this text stands in the file.
fn change(dir: &Path, text: &str) {
    let path = dir.join(DATA);
    let mut bytes = std::fs::read(&path).unwrap();
    let at = place(&bytes, text);
    bytes[at] ^= 1;
    std::fs::write(path, bytes).unwrap();
}

fn place(bytes: &[u8], text: &str) -> usize {
    bytes.windows(text.len()).rposition(|w| w == text.as_bytes()).expect("the text is in the file") + text.len() / 2
}

/// Ten writes, each with a command of its own.
fn ten(dir: &Path) {
    for n in 1..=10 {
        assert_eq!(say(dir, &format!("put key{n} value-{n}-value")), (format!("ok {n}\n"), 0));
    }
}

fn first(n: usize) -> String {
    let mut lines: Vec<String> = (1..=n).map(|n| format!("key{n}\tvalue-{n}-value\n")).collect();
    lines.sort();
    lines.concat()
}

// rule: S21 v1, S11 v2, S13 v2
#[test]
fn the_example_of_the_user() {
    let home = tempdir().unwrap();
    let shop = &home.path().join("shop");
    ten(shop);
    change(shop, "value-7-value");
    let damaged = std::fs::read(shop.join(DATA)).unwrap();
    for text in ["get key1", "scan", "put a 1"] {
        assert_eq!(say(shop, text), ("".into(), 3), "{text}");
    }
    let (out, code, said) = repair(shop);
    assert_eq!((out.as_str(), code), ("ok 6\n", 0));
    assert_eq!(said.lines().count(), 1, "{said}");
    assert!(said.contains("7 to 10") && said.contains("lost") && said.contains("minikv.damaged-1"), "{said}");
    assert_eq!(say(shop, "scan"), (first(6), 0));
    assert_eq!(say(shop, "get key6"), ("value-6-value\n".into(), 0));
    assert_eq!(say(shop, "get key7"), ("".into(), 1));
    assert_eq!(say(shop, "put k 1"), ("ok 7\n".into(), 0));
    assert_eq!(std::fs::read(shop.join("minikv.damaged-1")).unwrap(), damaged);
    assert_eq!(repair(shop), ("ok 7\n".into(), 0, "".into()), "now it is fine");
}

// rule: S21 v1
#[test]
fn a_file_that_was_cut_short() {
    let dir = &tempdir().unwrap().keep();
    let lines: String = (1..=10).map(|n| format!("put key{n} value-{n}-value\n")).collect();
    assert_eq!(load(dir, lines.as_bytes()), (oks(1..11), 0));
    for n in 11..14 {
        assert_eq!(say(dir, &format!("put more{n} 1")).1, 0);
    }
    let whole = std::fs::read(dir.join(DATA)).unwrap();
    std::fs::write(dir.join(DATA), &whole[..place(&whole, "value-7-value")]).unwrap();
    assert_eq!(repair(dir).0, "ok 6\n");
    assert_eq!(say(dir, "scan"), (first(6), 0));
    // The very first write.
    std::fs::write(dir.join(DATA), &whole).unwrap();
    change(dir, "value-1-value");
    let (out, code, said) = repair(dir);
    assert_eq!((out.as_str(), code), ("ok 0\n", 0));
    assert!(said.contains("1 to 13") && said.contains("minikv.damaged-2"), "{said}");
    assert_eq!(say(dir, "scan"), ("".into(), 0));
    assert_eq!(say(dir, "put a 1"), ("ok 1\n".into(), 0));
    std::fs::remove_dir_all(dir).unwrap();
}

// rule: S21 v1, S16 v1
#[test]
fn a_batch_is_kept_whole_or_not() {
    let dir = tempdir().unwrap();
    let dir = dir.path();
    assert_eq!(say(dir, "put a first-value").1, 0);
    assert_eq!(batch(dir, b"put a 2\nput b other-value\nput c third-value\n"), (oks(4..5), 0));
    assert_eq!(say(dir, "put d fourth-value").1, 0);
    let whole = std::fs::read(dir.join(DATA)).unwrap();
    for (text, answer, scan) in [
        ("third-value", "ok 1\n", "a\tfirst-value\n"),
        ("other-value", "ok 1\n", "a\tfirst-value\n"),
        ("fourth-value", "ok 4\n", "a\t2\nb\tother-value\nc\tthird-value\n"),
    ] {
        std::fs::write(dir.join(DATA), &whole).unwrap();
        change(dir, text);
        let (out, _, said) = repair(dir);
        assert_eq!(out, answer, "{text}");
        assert_eq!(say(dir, "scan"), (scan.into(), 0), "an older value is there again");
        assert!(text != "fourth-value" || said.contains("write 5 is lost"), "{said}");
    }
}

// rule: S21 v1, S22 v1
#[test]
fn what_a_compact_left() {
    let dir = tempdir().unwrap();
    let dir = dir.path();
    for text in ["put a aaaa-1", "put a aaaa-2", "put b bbbb-1", "compact", "put c cccc-1", "put a aaaa-3", "put d dddd-1"] {
        assert_eq!(say(dir, text).1, 0);
    }
    let whole = std::fs::read(dir.join(DATA)).unwrap();
    change(dir, "aaaa-3");
    assert_eq!(repair(dir).0, "ok 4\n");
    assert_eq!(say(dir, "scan").0, "a\taaaa-2\nb\tbbbb-1\nc\tcccc-1\n");
    std::fs::write(dir.join(DATA), &whole).unwrap();
    change(dir, "bbbb-1");
    let before = files(dir);
    let (out, code, said) = repair(dir);
    assert_eq!((out.as_str(), code), ("", 3));
    assert!(said.contains("compact") && said.lines().count() == 1, "{said}");
    assert_eq!(files(dir), before);
    // Without the file there is nothing to go back to.
    std::fs::remove_file(dir.join(DATA)).unwrap();
    assert_eq!((repair(dir).0, repair(dir).1), ("".into(), 3));
}

/// The two pages, and the first record, which says what number the store had when the file was made.
// rule: S21 v1
#[test]
fn places_that_belong_to_no_write() {
    let dir = tempdir().unwrap();
    let dir = dir.path();
    ten(dir);
    let whole = std::fs::read(dir.join(DATA)).unwrap();
    let mut blows: Vec<(usize, usize)> = (PAGES..PAGES + MARK).map(|at| (at, at + 1)).collect();
    blows.extend([(0, PAGES), (0, 4096), (4096, PAGES), (100, 101), (5000, 5001), (PAGES, PAGES + MARK), (PAGES + 5, PAGES + 30)]);
    for (from, to) in blows {
        let mut bytes = whole.clone();
        bytes[from..to].iter_mut().for_each(|b| *b = b.wrapping_add(77));
        std::fs::write(dir.join(DATA), bytes).unwrap();
        let (out, code, said) = repair(dir);
        assert_eq!((out.as_str(), code), ("ok 10\n", 0), "{from}..{to}: {said}");
        if from >= 4096 && to <= PAGES {
            // The newest page. It looks as if a write had been cut short, and the rest of the file makes up for it.
            assert_eq!(said, "", "this is no damage");
        } else {
            assert!(said.contains("no write") && said.lines().count() == 1, "{from}..{to}: {said}");
            assert_eq!(said.contains("nobody can see"), from < PAGES, "{said}");
        }
        assert_eq!(say(dir, "scan"), (first(10), 0));
        for n in 1.. {
            if std::fs::remove_file(dir.join(format!("minikv.damaged-{n}"))).is_err() {
                break;
            }
        }
    }
    // Everything together, and the number is nowhere any more.
    let mut bytes = whole.clone();
    bytes[..PAGES + 10].fill(0);
    std::fs::write(dir.join(DATA), bytes).unwrap();
    assert_eq!(repair(dir).1, 3);
}

/// The record at the beginning is worked out again also behind a `compact`, whatever stands there.
// rule: S21 v1
#[test]
fn the_first_record_after_a_compact() {
    for (kept, more) in [(0, 0), (0, 3), (1, 0), (5, 1), (5, 4)] {
        let mut lived = Lived::default();
        lived.put("gone", "1");
        lived.write(&[Write::Plain(Change::Del(b"gone".to_vec()))], false);
        (0..kept).for_each(|n| lived.put(&format!("key{n}"), "value"));
        lived.compact();
        (0..more).for_each(|n| lived.put(&format!("more{n}"), "value"));
        let mut bytes = lived.bytes();
        bytes[PAGES + 3..PAGES + 40].fill(9);
        assert_eq!(lived.check(bytes.clone(), None).unwrap().brought_back, 1, "{kept} {more}");
        let disk = SimDisk::default();
        disk.damage(DATA, Some(bytes));
        assert_eq!(Store::repair(disk.clone()).unwrap().0.number(), 2 + kept + more);
        assert_eq!(disk.bytes(DATA).unwrap(), {
            // What it leaves is as good as new: both pages say the same.
            let (mut right, all) = (lived.bytes(), disk.bytes(DATA).unwrap());
            right[..PAGES].copy_from_slice(&all[..PAGES]);
            right
        });
    }
}

// rule: S22 v1, S6 v1, S18 v2
#[test]
fn what_is_put_aside_stays() {
    let dir = tempdir().unwrap();
    let dir = dir.path();
    ten(dir);
    change(dir, "value-9-value");
    let one = std::fs::read(dir.join(DATA)).unwrap();
    assert_eq!(repair(dir).0, "ok 8\n");
    change(dir, "value-4-value");
    let two = std::fs::read(dir.join(DATA)).unwrap();
    let (out, _, said) = repair(dir);
    assert_eq!(out, "ok 3\n", "what is kept can be repaired again, write by write");
    assert!(said.contains("minikv.damaged-2") && said.contains("4 to 8"), "{said}");
    assert_eq!(say(dir, "compact").0, "ok 3\n");
    load(dir, b"put a 1\nput b 2\ncompact\ndel a\n");
    assert_eq!(std::fs::read(dir.join("minikv.damaged-1")).unwrap(), one);
    assert_eq!(std::fs::read(dir.join("minikv.damaged-2")).unwrap(), two);
    assert_eq!(files(dir).len(), 4, "minikv.data, minikv.txt, and the two");
}

// rule: S22 v1, S7 v2, S8 v1, S13 v2
#[test]
fn nothing_to_repair() {
    let home = tempdir().unwrap();
    let none = &home.path().join("none");
    let (out, code, said) = repair(none);
    assert_eq!((out.as_str(), code), ("", 3));
    assert!(!said.is_empty() && !none.exists());
    let empty = &home.path().join("empty");
    std::fs::create_dir(empty).unwrap();
    assert_eq!((repair(empty).0, repair(empty).1), ("".into(), 3));
    std::fs::write(empty.join("other"), "mine").unwrap();
    assert_eq!((repair(empty).0, repair(empty).1), ("".into(), 3));
    assert_eq!(files(empty), [("other".to_string(), b"mine".to_vec())]);
    assert_eq!(repair(&empty.join("other")).1, 3, "a file is no folder");
    // A store that is fine, also one in which nothing was written yet, and one that was killed.
    let shop = &home.path().join("shop");
    assert_eq!(say(shop, "compact").0, "ok 0\n");
    let before = files(shop);
    assert_eq!(repair(shop), ("ok 0\n".into(), 0, "".into()));
    assert_eq!(files(shop), before);
    ten(shop);
    let mut bytes = std::fs::read(shop.join(DATA)).unwrap();
    bytes.extend(b"what a killed write left");
    std::fs::write(shop.join(DATA), bytes).unwrap();
    std::fs::write(shop.join("minikv.repair"), "left over").unwrap();
    let before = files(shop);
    assert_eq!(repair(shop), ("ok 10\n".into(), 0, "".into()));
    assert_eq!(files(shop), before);
    assert_eq!(say(shop, "put a 1").0, "ok 11\n");
    assert!(!shop.join("minikv.repair").exists(), "the next command that writes takes it away");
    assert_eq!(say(shop, "repair now"), ("".into(), 2));
    assert_eq!(load(shop, b"repair\n"), (vec![], 2));
    assert_eq!(batch(shop, b"repair\n"), (vec![], 2));
}

// rule: S21 v1, S14 v1
#[test]
fn a_time_runs_on() {
    let mut lived = Lived::default();
    lived.put("a", "1");
    lived.write(&[Write::PutFor(b"b".to_vec(), b"1".to_vec(), 2)], false);
    lived.write(&[Write::PutFor(b"a".to_vec(), b"other".to_vec(), 9)], false);
    lived.disk.wait(3000);
    let mut bytes = lived.bytes();
    *bytes.last_mut().unwrap() ^= 1;
    lived.disk.damage(DATA, Some(bytes));
    let (store, lost) = Store::repair(lived.disk.clone()).unwrap();
    assert_eq!((store.number(), store.keys(), store.get(b"a").unwrap()), (2, vec![b"a".to_vec()], Some(b"1".to_vec())));
    assert!(lost.unwrap().contains("write 3 is lost"));
}

/// Every byte that can change, in stores of all kinds, and every length.
// rule: S21 v1, S22 v1
#[test]
fn every_byte_and_every_length() {
    let mut plain = Lived::default();
    plain.put("milk", "2");
    plain.write(&[put("bread", "3"), put("milk", "4")], false);
    plain.write(&[put("x", "1"), Write::Plain(Change::Del(b"milk".to_vec())), put("y", "2")], true);
    plain.put("eggs", "6");
    plain.write(&[put("z", "7"), put("eggs", "8")], false);
    let mut small = plain.clone();
    small.disk = copy(&plain.disk);
    small.compact();
    small.put("milk", "5");
    small.write(&[Write::PutFor(b"a".to_vec(), b"1".to_vec(), 1000), put("b", "2")], false);
    small.put("c", "3");
    let mut old = plain.clone();
    old.disk = copy(&plain.disk);
    old.make_old();
    for (which, lived) in [plain, small, old].iter().enumerate() {
        let whole = lived.bytes();
        let mut all = Repaired::default();
        for at in (0..PAGES).step_by(61).chain(PAGES..whole.len()) {
            for bits in [1, 0x80, 0xff] {
                let mut bytes = whole.clone();
                bytes[at] ^= bits;
                all.add(lived.check(bytes, None).unwrap_or_else(|e| panic!("store {which}, byte {at}: {e}")));
            }
            all.add(lived.check(whole[..at].to_vec(), None).unwrap_or_else(|e| panic!("store {which}, cut to {at}: {e}")));
        }
        assert!(all.brought_back > 500, "store {which}: {all:?}");
    }
}

fn copy(disk: &SimDisk) -> SimDisk {
    let other = SimDisk::default();
    disk.everything().into_iter().for_each(|(name, bytes)| other.damage(&name, Some(bytes)));
    other
}

/// A store of the version before: ten single writes, and one that was loaded.
// rule: S21 v1, S15 v4
#[test]
fn stores_of_the_version_before() {
    let mut old = Lived::default();
    (1..=10).for_each(|n| old.put(&format!("key{n}"), &format!("value-{n}-value")));
    old.make_old();
    for n in 1..=10usize {
        let mut bytes = old.bytes();
        let at = place(&bytes, &format!("value-{n}-value"));
        bytes[at] ^= 1;
        assert_eq!(old.check(bytes, None).unwrap().brought_back, 1, "write {n}");
        let mut bytes = old.bytes();
        let from = records(&bytes)[n - 1].from;
        bytes[from..from + 8].fill(0);
        assert_eq!(old.check(bytes, None).unwrap().brought_back, 1, "the checksum of write {n}");
        // Cut short before what was written last, nobody can say the number for sure.
        assert_eq!(old.check(old.bytes()[..at].to_vec(), None).unwrap().refused, u64::from(n < 10), "cut in write {n}");
    }
    let mut loaded = Lived::default();
    let writes: Vec<Write> = (1..=9).map(|n| put(&format!("key{n}"), "value")).collect();
    loaded.write(&writes, false);
    loaded.make_old();
    let hit = |lived: &Lived, n: usize| {
        let mut bytes = lived.bytes();
        let at = records(&bytes)[n].to - 1;
        bytes[at] ^= 1;
        lived.check(bytes, None).unwrap().brought_back
    };
    assert_eq!(hit(&loaded, 4), 1, "what was written last");
    loaded.put("more", "1");
    loaded.put("more", "2");
    assert_eq!(hit(&loaded, 4), 0, "it could be what a compact left");
    assert_eq!(hit(&loaded, 9), 1);
    // A compact that dropped nothing looks like a load. The first of its records is not the first write.
    let mut small = Lived::default();
    small.put("b", "1");
    small.put("a", "1");
    small.compact();
    small.put("c", "1");
    small.put("d", "1");
    small.make_old();
    assert_eq!((hit(&small, 0), hit(&small, 1), hit(&small, 3)), (0, 0, 1));
}

/// Whatever happens at whatever call, the store is damaged as before or repaired, and there is always a way on.
// rule: S22 v1, S21 v1
#[test]
fn trouble_at_every_call() {
    let mut lived = Lived::default();
    (1..=10).for_each(|n| lived.put(&format!("key{n}"), &"value".repeat(n)));
    let mut damaged = lived.bytes();
    let at = records(&damaged)[7].to - 1;
    damaged[at] ^= 1;
    let mut hit = 0;
    for call in 1..=20 {
        for fault in [Fault::Killed, Fault::Once, Fault::Broken] {
            for power in std::iter::once(None).chain((0..30).map(Some)) {
                let told = lived.check(damaged.clone(), Some((call, fault, power))).unwrap_or_else(|e| panic!("call {call}, {fault:?}, {power:?}: {e}"));
                hit += told.hit_while_repairing;
            }
        }
    }
    assert!(hit > 700, "only {hit} times something happened");
}

/// Whatever has the next name already, `repair` takes the next one that is free.
// rule: S22 v1
#[test]
fn names_that_are_taken() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let dir = tempdir().unwrap();
    let dir = dir.path();
    ten(dir);
    let aside = |n: u32| dir.join(format!("minikv.damaged-{n}"));
    std::fs::create_dir(aside(1)).unwrap();
    symlink("nowhere", aside(2)).unwrap();
    std::fs::write(aside(3), "mine").unwrap();
    std::fs::set_permissions(aside(3), PermissionsExt::from_mode(0o444)).unwrap();
    std::fs::write(aside(4), "secret").unwrap();
    std::fs::set_permissions(aside(4), PermissionsExt::from_mode(0o0)).unwrap();
    change(dir, "value-9-value");
    let damaged = std::fs::read(dir.join(DATA)).unwrap();
    // Whoever may read every file isn't stopped by `chmod`, so somebody else says it, if there is somebody else.
    std::fs::set_permissions(dir, PermissionsExt::from_mode(0o777)).unwrap();
    for name in [DATA, "minikv.txt"] {
        std::fs::set_permissions(dir.join(name), PermissionsExt::from_mode(0o666)).unwrap();
    }
    let program = dir.join("program");
    std::fs::copy(EXE, &program).unwrap();
    let mut other = std::process::Command::new(&program);
    other.arg(dir).arg("repair");
    if std::fs::metadata("/proc/self").is_ok_and(|me| std::os::unix::fs::MetadataExt::uid(&me) == 0) {
        std::os::unix::process::CommandExt::uid(&mut other, 65534);
    }
    assert_eq!(answer_with_words(other.output().unwrap()), ("ok 8\n".into(), 0));
    assert_eq!(std::fs::read(aside(5)).unwrap(), damaged);
    assert_eq!(std::fs::read(aside(3)).unwrap(), b"mine");
}

fn answer_with_words(out: std::process::Output) -> (String, i32) {
    let said = String::from_utf8(out.stderr).unwrap();
    assert_eq!(said.lines().count(), 1, "{said}");
    (String::from_utf8(out.stdout).unwrap(), out.status.code().unwrap())
}

/// The second name comes last, so a repair that is killed while it writes the new file leaves the damaged file with one name.
/// Otherwise whoever then puts a good copy into `minikv.data` would write into both.
// rule: S22 v1
#[test]
fn the_second_name_comes_last() {
    let mut lived = Lived::default();
    (1..=5).for_each(|n| lived.put(&format!("key{n}"), "value"));
    let mut damaged = lived.bytes();
    *damaged.last_mut().unwrap() ^= 1;
    let fresh = || {
        let disk = copy(&lived.disk);
        disk.damage(DATA, Some(damaged.clone()));
        disk
    };
    let whole = fresh();
    let before = whole.calls();
    Store::repair(whole.clone()).unwrap();
    let mut with_both = 0;
    for call in 1..=whole.calls() - before {
        let disk = fresh();
        disk.fail_at(disk.calls() + call, Fault::Killed);
        let _ = Store::repair(disk.clone());
        with_both += u32::from(disk.bytes("minikv.damaged-1").is_some() && disk.bytes(DATA).unwrap() == damaged);
    }
    assert_eq!(with_both, 2, "only while the name is made safe, and before the new file gets its own");
}

/// A copy that the user made already is as good as a second name, once it is safe.
// rule: S22 v1
#[test]
fn a_copy_that_is_there_already() {
    let mut lived = Lived::default();
    (1..=5).for_each(|n| lived.put(&format!("key{n}"), "value"));
    let mut damaged = lived.bytes();
    *damaged.last_mut().unwrap() ^= 1;
    lived.disk.damage(DATA, Some(damaged.clone()));
    for seed in 0..20 {
        let mut disk = copy(&lived.disk);
        disk.write("minikv.damaged-1", 0, &damaged).unwrap();
        assert_eq!(Store::repair(disk.clone()).unwrap().0.number(), 4);
        disk.lose_power(&mut Random::new(seed));
        assert_eq!(disk.bytes("minikv.damaged-1").as_ref(), Some(&damaged));
        assert_eq!(disk.bytes("minikv.damaged-2"), None);
    }
}

/// The bytes that did the damage may not be safe yet themselves.
// rule: S22 v1
#[test]
fn damage_that_only_just_happened() {
    let mut lived = Lived::default();
    (1..=5).for_each(|n| lived.put(&format!("key{n}"), "value"));
    for seed in 0..20 {
        let mut disk = copy(&lived.disk);
        let at = lived.bytes().len() as u64 - 1;
        disk.write(DATA, at, b"?").unwrap();
        let damaged = disk.bytes(DATA).unwrap();
        assert_eq!(Store::repair(disk.clone()).unwrap().0.number(), 4);
        disk.lose_power(&mut Random::new(seed));
        assert_eq!(disk.bytes("minikv.damaged-1").unwrap(), damaged);
    }
}

/// `repair` needs as much room as the damaged file has, and not more. Without it everything stays as it is.
// rule: S22 v1
#[test]
fn as_much_room_as_the_file() {
    let mut lived = Lived::default();
    (1..=10).for_each(|n| lived.put(&format!("key{n}"), &"v".repeat(1_000_000)));
    let mut damaged = lived.bytes();
    let len = damaged.len();
    damaged[len - 1] ^= 1;
    lived.disk.damage(DATA, Some(damaged));
    let before = lived.disk.everything();
    lived.disk.set_room(Some(lived.disk.size() + len - 2_000_000));
    assert!(matches!(Store::repair(lived.disk.clone()), Err(Error::Io(_))));
    assert_eq!(lived.disk.everything(), before);
    lived.disk.set_room(Some(lived.disk.size() + len));
    let copied = copy(&lived.disk);
    assert_eq!(Store::repair(lived.disk.clone()).unwrap().0.number(), 9);
    // Where a file has only one name, the copy takes as much again.
    copied.set_room(Some(copied.size() + len + 1000));
    assert!(matches!(Store::repair(OneName(copied.clone())), Err(Error::Io(_))));
    assert_eq!(copied.everything(), before);
}

/// A disk on which a file can't have two names.
struct OneName(SimDisk);

impl Disk for OneName {
    fn len(&self, name: &str) -> io::Result<Option<u64>> {
        self.0.len(name)
    }
    fn read(&self, name: &str, at: u64, into: &mut [u8]) -> io::Result<usize> {
        self.0.read(name, at, into)
    }
    fn write(&mut self, name: &str, at: u64, bytes: &[u8]) -> io::Result<()> {
        self.0.write(name, at, bytes)
    }
    fn cut(&mut self, name: &str, len: u64) -> io::Result<()> {
        self.0.cut(name, len)
    }
    fn sync(&mut self, name: &str) -> io::Result<()> {
        self.0.sync(name)
    }
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()> {
        self.0.rename(from, to)
    }
    fn remove(&mut self, name: &str) -> io::Result<()> {
        self.0.remove(name)
    }
    fn sync_folder(&mut self) -> io::Result<()> {
        self.0.sync_folder()
    }
}

// rule: S22 v1
#[test]
fn a_disk_without_second_names() {
    let mut lived = Lived::default();
    (1..=10).for_each(|n| lived.put(&format!("key{n}"), "value"));
    let mut damaged = lived.bytes();
    *damaged.last_mut().unwrap() ^= 1;
    let calls = |disk: &SimDisk| {
        let before = disk.calls();
        assert_eq!(Store::repair(OneName(disk.clone())).unwrap().0.number(), 9);
        disk.calls() - before
    };
    let fresh = || {
        let disk = copy(&lived.disk);
        disk.damage(DATA, Some(damaged.clone()));
        disk
    };
    for call in 1..=calls(&fresh()) {
        for (fault, seed) in [(Fault::Killed, 0), (Fault::Killed, 1), (Fault::Once, 2), (Fault::Broken, 3)] {
            let disk = fresh();
            disk.fail_at(disk.calls() + call, fault);
            let _ = Store::repair(OneName(disk.clone()));
            disk.repair();
            if seed > 0 {
                disk.lose_power(&mut Random::new(seed));
            }
            assert!(disk.bytes(DATA).unwrap() == damaged || Store::open(disk.clone()).is_ok(), "call {call}");
            assert_eq!(Store::repair(OneName(disk.clone())).unwrap().0.number(), 9);
            disk.lose_power(&mut Random::new(seed));
            let aside: Vec<_> = disk.everything().into_iter().filter(|(name, _)| name.contains("damaged")).collect();
            assert_eq!(aside, [("minikv.damaged-1".to_string(), damaged.clone())], "call {call}, {fault:?}");
        }
    }
}

// rule: S22 v1
#[test]
fn a_repair_that_is_killed() {
    let dir = tempdir().unwrap();
    let dir = dir.path();
    let text: String = (0..40_000).map(|n| format!("put k{n:05} {n:0200}\n")).collect();
    assert_eq!(load(dir, text.as_bytes()).1, 0);
    change(dir, &format!("{:0200}", 39_990));
    let damaged = std::fs::read(dir.join(DATA)).unwrap();
    for wait in (0..40).step_by(3) {
        let mut child = command(dir, &[b"repair"]).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(wait));
        child.kill().unwrap();
        child.wait().unwrap();
        let now = std::fs::read(dir.join(DATA)).unwrap();
        assert!(now == damaged || say(dir, "get k00001").1 == 0);
        std::fs::write(dir.join("again"), &damaged).unwrap();
        std::fs::rename(dir.join("again"), dir.join(DATA)).unwrap();
    }
    assert_eq!(repair(dir).0, "ok 39990\n");
    let names: Vec<String> = files(dir).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["minikv.damaged-1", DATA, "minikv.txt"]);
}

// rule: S21 v1, S9 v1, S3 v2
#[test]
fn a_load_that_waits_meanwhile() {
    let dir = tempdir().unwrap();
    let dir = dir.path();
    let mut child = start_load(dir);
    let mut stdin = child.stdin.take().unwrap();
    let mut answers = BufReader::new(child.stdout.take().unwrap()).lines();
    for n in 1..=10 {
        stdin.write_all(format!("put key{n} value-{n}-value\n").as_bytes()).unwrap();
        assert_eq!(answers.next().unwrap().unwrap(), format!("ok {n}"));
    }
    change(dir, "value-7-value");
    assert_eq!(repair(dir).0, "ok 6\n");
    stdin.write_all(b"put after 1\n").unwrap();
    assert_eq!(answers.next().unwrap().unwrap(), "ok 7");
    drop(stdin);
    assert!(child.wait().unwrap().success());
    assert_eq!(say(dir, "scan").0, format!("after\t1\n{}", first(6)));
}

// rule: S21 v1, S10 v1
#[test]
fn a_hundred_thousand_keys_are_repaired_soon() {
    let dir = tempdir().unwrap();
    let dir = dir.path();
    let text: String = (0..100_000).map(|n| format!("put key-{n:016} {n:0100}\n")).collect();
    assert_eq!(load(dir, text.as_bytes()).1, 0);
    change(dir, &format!("{:0100}", 70_000));
    let start = Instant::now();
    assert_eq!(repair(dir).0, "ok 70000\n");
    assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
}

// rule: S21 v1, S22 v1
#[test]
fn stories_of_repairs() {
    let mut all = Repaired::default();
    for seed in 0..3000 {
        all.add(repair_story(seed).unwrap_or_else(|e| panic!("seed {seed}: the repair {e}")));
    }
    assert!(all.brought_back > 5000 && all.refused > 500 && all.hit_while_repairing > 1000, "{all:?}");
}
