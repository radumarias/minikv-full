//! Copies of a store: what is in them, that there is never half of one, and who can read them.

mod program;
#[allow(dead_code)]
#[path = "program/group.rs"]
mod group;
use group::Group;
use minikv::store::{Change, Error, Store, Write};
use program::*;
use std::collections::BTreeSet;
use std::fs::{self, Permissions};
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use tempfile::tempdir;
use testkit::{Fault, Random, SimDisk};

fn put(key: &str, value: &str) -> Write {
    Write::Plain(Change::Put(key.into(), value.into()))
}

fn backup(dir: &Path, to: &Path) -> (String, i32) {
    let (out, code) = answer(Command::new(EXE).arg(dir).arg("backup").arg(to).output().unwrap());
    (String::from_utf8(out).unwrap(), code)
}

fn ok(n: u64) -> (String, i32) {
    (format!("ok {n}\n"), 0)
}

fn refused() -> (String, i32) {
    (String::new(), 3)
}

/// Every file and folder below this one, with the bytes of the files.
fn tree(dir: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut all = vec![];
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            all.extend(tree(&path));
            all.push((path, None));
        } else {
            all.push((path.clone(), fs::read(&path).ok()));
        }
    }
    all.sort();
    all
}

fn unfinished(to: &Path) -> PathBuf {
    let mut name = to.file_name().unwrap().to_owned();
    name.push(".unfinished");
    to.with_file_name(name)
}

/// What a `backup` leaves that is killed while it copies.
fn begun(to: &Path) {
    fs::create_dir(unfinished(to)).unwrap();
    let text = "In this folder the program minikv makes a copy of a store. The copy is whole once the file minikv.data is here, and before that it is good for nothing.\n";
    fs::write(unfinished(to).join("minikv.txt"), text).unwrap();
    fs::write(unfinished(to).join("minikv.new"), "half a file").unwrap();
}

// rule: S23 v1, S3 v2
#[test]
fn the_example_of_the_user() {
    let home = tempdir().unwrap();
    let (dir, copy) = (&home.path().join("mydir"), &home.path().join("monday"));
    for n in 1..=8 {
        assert_eq!(say(dir, &format!("put k{n} value{n}")).1, 0);
    }
    say(dir, "del k2");
    assert_eq!(say(dir, "put k3 other"), ok(10));
    let before = files(dir);
    assert_eq!(backup(dir, copy), ok(10));
    assert_eq!(files(dir), before);
    assert_eq!(say(copy, "get k3"), ("other\n".into(), 0));
    assert_eq!(say(copy, "scan"), say(dir, "scan"));
    assert_eq!(files(copy).into_iter().map(|(name, _)| name).collect::<Vec<_>>(), ["minikv.data", "minikv.txt"]);
    assert_eq!(files(copy)[1], before[1], "the sentence for people is the usual one");
    assert!(!files(copy)[0].1.windows(6).any(|w| w == b"value2"), "what was deleted isn't in it");
    assert_eq!(say(dir, "put other 2"), ok(11));
    assert_eq!(say(copy, "put k 1"), ok(11));
    assert_eq!(say(copy, "get other"), ("".into(), 1));
    assert_eq!(say(dir, "get k"), ("".into(), 1));
    assert_eq!(say(copy, "compact"), ok(11));
    assert_eq!(tree(home.path()).len(), 6, "nothing else is left");
}

// rule: S23 v1, S14 v1
#[test]
fn times_go_on_in_the_copy() {
    let (from, to) = (SimDisk::default(), SimDisk::default());
    let put_for = |key: &str, seconds| Write::PutFor(key.into(), b"1".to_vec(), seconds);
    let mut store = Store::open(from.clone()).unwrap();
    store.write_timed(&[put("a", "1"), put_for("b", 3), put_for("c", 1000), put("d", "old"), put_for("d", 1)]).unwrap();
    from.wait(1000);
    to.wait(1000);
    store.refresh().unwrap();
    assert_eq!(store.backup(to.clone()).unwrap(), 5);
    let keys = |disk: &SimDisk| Store::open(disk.clone()).unwrap().keys().concat();
    assert_eq!((keys(&from), keys(&to)), (b"abc".to_vec(), b"abc".to_vec()));
    to.wait(1999);
    assert_eq!(keys(&to), b"abc");
    to.wait(1);
    assert_eq!(keys(&to), b"ac");
    assert_eq!(Store::open(to).unwrap().write_timed(&[put("e", "1")]).unwrap(), 6);
}

// rule: S24 v1, S7 v2
#[test]
fn a_folder_that_can_not_be_taken() {
    let home = tempdir().unwrap();
    let dir = &home.path().join("mydir");
    say(dir, "put a 1");
    let at = |name: &str| home.path().join(name);
    say(&at("store"), "put b 1");
    fs::create_dir(at("empty")).unwrap();
    fs::create_dir(at("full")).unwrap();
    fs::write(at("full").join("mine"), "1").unwrap();
    fs::write(at("file"), "1").unwrap();
    symlink("nowhere", at("link")).unwrap();
    symlink("mydir", at("same")).unwrap();
    let long = "x".repeat(250);
    let before = tree(home.path());
    for to in ["store", "empty", "full", "file", "link", "mydir", "mydir/", "mydir/copy", "mydir/deep/copy", "same", "same/copy", "none/copy", "file/copy", "empty/../mydir/copy", ".", "..", &long] {
        assert_eq!(backup(dir, &at(to)), refused(), "{to}");
        assert_eq!(tree(home.path()), before, "{to}");
    }
    let run = |args: &[&str]| answer(Command::new(EXE).current_dir(home.path()).args(args).output().unwrap()).1;
    assert_eq!(run(&["mydir", "backup", ""]), 2);
    assert_eq!(run(&["mydir", "backup"]), 2);
    assert_eq!(run(&["mydir", "backup", "a", "b"]), 2);
    assert_eq!(run(&["mydir", "backup", "/"]), 3);
    assert_eq!(tree(home.path()), before);
    assert_eq!(run(&["mydir", "backup", "monday//"]), 0, "slashes at the end don't count");
    assert_eq!(run(&["mydir", "backup", "monday"]), 3);
    assert_eq!(say(&at("monday"), "scan"), ("a\t1\n".into(), 0));
    assert_eq!(load(dir, b"backup copy\n"), (vec![], 2));
}

// rule: S24 v1, S11 v2
#[test]
fn stores_of_which_there_is_no_copy() {
    let home = tempdir().unwrap();
    let copy = &home.path().join("copy");
    let at = |name: &str| home.path().join(name);
    fs::create_dir(at("empty")).unwrap();
    fs::create_dir(at("other")).unwrap();
    fs::write(at("other").join("mine"), "1").unwrap();
    load(&at("damaged"), b"put a first\nput b second\nput c third\n");
    let mut bytes = fs::read(at("damaged").join("minikv.data")).unwrap();
    let place = bytes.windows(6).position(|w| w == b"second").unwrap();
    bytes[place] ^= 1;
    fs::write(at("damaged").join("minikv.data"), bytes).unwrap();
    say(&at("gone"), "put a 1");
    fs::remove_file(at("gone").join("minikv.data")).unwrap();
    let before = tree(home.path());
    for dir in ["none", "empty", "other", "damaged", "gone", "other/mine"] {
        assert_eq!(backup(&at(dir), copy), refused(), "{dir}");
        assert_eq!(tree(home.path()), before, "{dir}");
    }
    // A store without any write is one.
    assert_eq!(say(&at("new"), "compact"), ok(0));
    assert_eq!(backup(&at("new"), copy), ok(0));
    assert_eq!(say(copy, "scan"), ("".into(), 0));
    assert_eq!(say(copy, "put a 1"), ok(1));
}

// rule: S24 v1
#[test]
fn what_is_left_over() {
    let home = tempdir().unwrap();
    let (dir, copy) = (&home.path().join("mydir"), &home.path().join("copy"));
    say(dir, "put a 1");
    begun(copy);
    for command in ["get a", "scan", "put a 1", "del a", "compact", "repair", "swap a 1 2", "load", "batch", &format!("backup {}", home.path().join("x").display())] {
        assert_eq!(say(&unfinished(copy), command), refused(), "{command}");
    }
    assert_eq!(backup(dir, copy), ok(1), "the next one goes on with it");
    assert!(!unfinished(copy).exists());
    // One that was killed at its first step.
    let two = &home.path().join("two");
    fs::create_dir(unfinished(two)).unwrap();
    assert_eq!(backup(dir, two), ok(1));
    // Anything that no backup has begun is left alone.
    let three = &home.path().join("three");
    let mine: [&dyn Fn(&Path); 7] = [
        &|at| fs::write(at.join("mine"), "1").unwrap(),
        &|at| fs::write(at.join("minikv.txt"), "my own text").unwrap(),
        &|at| fs::remove_file(at.join("minikv.txt")).unwrap(),
        &|at| fs::write(at.join("minikv.node"), "1").unwrap(),
        &|at| {
            fs::remove_file(at.join("minikv.new")).unwrap();
            symlink("/etc/hostname", at.join("minikv.new")).unwrap();
        },
        &|at| {
            fs::remove_dir_all(at).unwrap();
            fs::write(at, "a file").unwrap();
        },
        &|at| {
            // A whole copy, with a write that somebody has made since then.
            fs::remove_dir_all(at).unwrap();
            assert_eq!(backup(dir, at), ok(1));
            assert_eq!(say(at, "put more 1"), ok(2));
        },
    ];
    for (n, change) in mine.iter().enumerate() {
        begun(three);
        change(&unfinished(three));
        let before = tree(home.path());
        assert_eq!(backup(dir, three), refused(), "{n}");
        assert_eq!(tree(home.path()), before, "{n}");
        if n == 6 {
            assert_eq!(backup(&unfinished(three), three), refused());
            assert_eq!(tree(home.path()), before);
        }
        fs::remove_dir_all(unfinished(three)).or_else(|_| fs::remove_file(unfinished(three))).unwrap();
    }
}

/// Another program holds the folder that a `backup` works in.
// rule: S24 v1
#[test]
fn two_at_once_for_the_same_copy() {
    let home = tempdir().unwrap();
    let (dir, copy) = (&home.path().join("mydir"), &home.path().join("copy"));
    say(dir, "put a 1");
    begun(copy);
    let held = fs::File::open(unfinished(copy)).unwrap();
    held.lock().unwrap();
    let before = tree(home.path());
    assert_eq!(backup(dir, copy), refused());
    assert_eq!(tree(home.path()), before);
    drop(held);
    // Of many at the same moment one makes it.
    let text: String = (0..3000).map(|n| format!("put k{n} {n:0100}\n")).collect();
    load(dir, text.as_bytes());
    for _ in 0..5 {
        let all: Vec<_> = (0..6).map(|_| copy_off(dir, copy)).collect();
        let codes: Vec<i32> = all.into_iter().map(|child| answer(child.wait_with_output().unwrap()).1).collect();
        assert_eq!(codes.iter().filter(|c| **c == 0).count(), 1, "{codes:?}");
        assert_eq!(say(copy, "scan"), say(dir, "scan"));
        assert!(!unfinished(copy).exists());
        fs::remove_dir_all(copy).unwrap();
    }
}

/// Everything that can go wrong at every call on the disk of the copy.
// rule: S24 v1, S12 v2, S1 v3
#[test]
fn trouble_at_every_call() {
    let from = SimDisk::default();
    let mut store = Store::open(from.clone()).unwrap();
    let large = "v".repeat(700_000);
    store.write_batch(&[put("a", &large), put("b", "1"), put("c", &large), put("d", &large)]).unwrap();
    let shown = |disk: &SimDisk| match Store::open(disk.clone()) {
        Err(Error::Damaged(_)) => None,
        other => {
            let store = other.unwrap();
            Some((store.number(), store.keys().concat()))
        }
    };
    let whole = SimDisk::default();
    assert_eq!(store.backup(whole.clone()).unwrap(), 4);
    let calls = whole.calls();
    let right = Some((4, b"abcd".to_vec()));
    assert_eq!(shown(&whole), right);
    assert!(matches!(store.backup(whole), Err(Error::Io(_))), "there is a store already");
    for seed in 0..30 {
        let to = SimDisk::default();
        store.backup(to.clone()).unwrap();
        to.lose_power(&mut Random::new(seed));
        assert_eq!((shown(&to), to.bytes("minikv.txt")), (right.clone(), from.bytes("minikv.txt")), "it is safe");
    }
    assert!(calls > 7, "{calls}");
    for call in 1..=calls {
        for (fault, power) in [Fault::Killed, Fault::Once, Fault::Broken].into_iter().flat_map(|f| std::iter::once((f, None)).chain((0..15).map(move |s| (f, Some(s))))) {
            let to = SimDisk::default();
            to.fail_at(call, fault);
            assert!(matches!(store.backup(to.clone()), Err(Error::Io(_))), "call {call}");
            to.repair();
            if let Some(seed) = power {
                to.lose_power(&mut Random::new(seed));
            }
            let there = shown(&to);
            assert!(there.is_none() || there == right || there == Some((0, vec![])) && to.size() == 0, "call {call}, {fault:?}: {there:?}");
        }
    }
    let to = SimDisk::default();
    to.set_room(Some(2_000_000));
    assert!(matches!(store.backup(to.clone()), Err(Error::Io(_))));
    assert_eq!(shown(&to), None);
}

/// A byte that changes after the store was read is told, and nothing of the copy stays.
// rule: S24 v1, S11 v2
#[test]
fn damage_that_the_copying_finds() {
    let from = SimDisk::default();
    let mut store = Store::open(from.clone()).unwrap();
    store.write_timed(&[put("a", "1"), put("b", "2")]).unwrap();
    let mut bytes = from.bytes("minikv.data").unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    from.damage("minikv.data", Some(bytes));
    let to = SimDisk::default();
    assert!(matches!(store.backup(to.clone()), Err(Error::Damaged(_))));
    assert!(matches!(Store::open(to), Err(Error::Damaged(_))));
}

fn shell(home: &Path, line: &str) -> (Vec<u8>, i32) {
    answer(Command::new("sh").args(["-c", line, EXE]).current_dir(home).output().unwrap())
}

// rule: S24 v1, S12 v2
#[test]
fn no_room_for_the_copy() {
    let home = tempdir().unwrap();
    let dir = &home.path().join("mydir");
    let text: String = (0..100).map(|n| format!("put k{n} {n:01000}\n")).collect();
    load(dir, text.as_bytes());
    let before = tree(home.path());
    // No file may get longer than 64 kB, and the program gets an error and no signal.
    assert_eq!(shell(home.path(), r#"trap '' XFSZ; ulimit -f 64; "$0" mydir backup copy"#), (vec![], 3));
    assert_eq!(tree(home.path()), before, "it takes away what it had made");
    begun(&home.path().join("copy"));
    assert_eq!(shell(home.path(), r#"trap '' XFSZ; ulimit -f 64; "$0" mydir backup copy"#), (vec![], 3));
    assert_eq!(shell(home.path(), r#""$0" mydir backup copy"#), (b"ok 100\n".to_vec(), 0));
}

// rule: S24 v1
#[test]
fn killed_at_any_moment() {
    let home = tempdir().unwrap();
    let (dir, copy) = (&home.path().join("mydir"), &home.path().join("copy"));
    let text: String = (0..50).map(|n| format!("put k{n:02} {}\n", format!("{n:02}").repeat(500_000))).collect();
    assert_eq!(load(dir, text.as_bytes()).1, 0);
    let scan = say(dir, "scan");
    let start = Instant::now();
    assert_eq!(backup(dir, copy), ok(50));
    let whole = start.elapsed();
    fs::remove_dir_all(copy).unwrap();
    let mut killed = 0;
    for n in 0..30 {
        let mut child = copy_off(dir, copy);
        std::thread::sleep(whole * n / 28);
        child.kill().unwrap();
        killed += u32::from(!child.wait().unwrap().success());
        if copy.exists() {
            assert!(say(copy, "scan") == scan, "a copy that isn't whole");
            fs::remove_dir_all(copy).unwrap();
        }
        if unfinished(copy).join("minikv.data").exists() {
            assert!(say(&unfinished(copy), "scan") == scan);
            assert_eq!(backup(dir, copy), refused());
            fs::remove_dir_all(unfinished(copy)).unwrap();
        }
    }
    assert!(killed > 5, "only {killed} were killed");
    assert_eq!(backup(dir, copy), ok(50));
    assert!(say(copy, "scan") == scan);
}

struct Stops<'a>(&'a std::sync::atomic::AtomicBool);

impl Drop for Stops<'_> {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

// rule: S23 v1, S9 v1, S16 v1
#[test]
fn while_others_write() {
    let home = tempdir().unwrap();
    let dir = &home.path().join("mydir");
    // Each batch writes the same number under two keys at both ends, and there is a lot between them.
    let text: String = (0..20_000).map(|n| format!("put k{n:05} {n:0100}\n")).collect();
    assert_eq!(load(dir, text.as_bytes()).1, 0);
    let stop = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        let writer = scope.spawn(|| {
            let mut round = 0;
            while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                round += 1;
                assert_eq!(batch(dir, format!("put a {round}\nput k10000 {}\nput z {round}\n", "x".repeat(300_000)).as_bytes()), (oks(20_000 + 3 * round..20_001 + 3 * round), 0));
            }
            round
        });
        // Also if something here is wrong, the other one has to end.
        let _stops = Stops(&stop);
        let mut last = 0;
        for n in 0..8 {
            let copy = &home.path().join(format!("copy{n}"));
            let (out, code) = backup(dir, copy);
            assert_eq!(code, 0);
            let number: u64 = out.trim_end().strip_prefix("ok ").unwrap().parse().unwrap();
            assert_eq!((number - 20_000) % 3, 0, "a batch by halves");
            assert!(number >= last);
            last = number;
            let round = (number - 20_000) / 3;
            let of = |key: &str| say(copy, &format!("get {key}")).0;
            if round > 0 {
                assert_eq!((of("a"), of("z")), (format!("{round}\n"), format!("{round}\n")));
            }
            assert_eq!(say(copy, "scan").0.lines().count(), 20_000 + if round > 0 { 2 } else { 0 });
        }
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        let rounds = writer.join().unwrap();
        assert!(rounds > 3 && last > 20_003, "{rounds} batches, and the last copy has number {last}");
        assert_eq!(say(dir, "get z").0, format!("{rounds}\n"));
    });
}

fn copy_off(dir: &Path, to: &Path) -> Child {
    Command::new(EXE).arg(dir).arg("backup").arg(to).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()
}

/// Does something while a `backup` stands still in the middle of its work. Returns its answer.
fn meanwhile(dir: &Path, to: &Path, step: impl FnOnce()) -> (Vec<u8>, i32) {
    let mut child = copy_off(dir, to);
    while !unfinished(to).join("minikv.new").exists() {
        std::thread::sleep(Duration::from_millis(1));
        assert!(child.try_wait().unwrap().is_none(), "it ended before anybody saw it work");
    }
    let signal = |what: &str| assert!(Command::new("kill").args([what, &child.id().to_string()]).status().unwrap().success());
    signal("-STOP");
    step();
    signal("-CONT");
    answer(child.wait_with_output().unwrap())
}

// rule: S23 v1, S24 v1, S9 v1
#[test]
fn what_others_do_meanwhile() {
    let home = tempdir().unwrap();
    let (dir, copy) = (&home.path().join("mydir"), &home.path().join("copy"));
    let text: String = (0..60).map(|n| format!("put k{n:02} {}\n", format!("{n:02}").repeat(500_000))).collect();
    assert_eq!(load(dir, text.as_bytes()).1, 0);
    let scan = say(dir, "scan");
    let write = || {
        assert_eq!(say(dir, "put k00 new"), ok(61), "nobody waits");
        assert_eq!(say(dir, "compact"), ok(61));
    };
    assert_eq!(meanwhile(dir, copy, write), (b"ok 60\n".to_vec(), 0));
    assert!(say(copy, "scan") == scan, "it still copies what was there at its moment");
    // Somebody makes a folder with this name.
    let other = &home.path().join("other");
    assert_eq!(meanwhile(dir, other, || fs::create_dir(other).unwrap()), (vec![], 3));
    assert!(files(other).is_empty() && !unfinished(other).exists());
}

/// Copies the program to where everybody can run it, and runs it as somebody else, if we may.
fn as_somebody_else(home: &Path, args: &[&str]) -> Option<i32> {
    let program = home.join("program");
    if !program.exists() {
        fs::copy(EXE, &program).unwrap();
    }
    let mut command = Command::new(program);
    command.current_dir(home).args(args);
    if fs::metadata("/proc/self").unwrap().uid() != 0 {
        return None;
    }
    std::os::unix::process::CommandExt::uid(&mut command, 65534);
    std::os::unix::process::CommandExt::gid(&mut command, 65534);
    command.output().unwrap().status.code()
}

// rule: S25 v1
#[test]
fn who_can_read_the_copy() {
    let home = tempdir().unwrap();
    let home = home.path();
    let set = |path: &Path, mode: u32| fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
    let mode = |path: &Path| fs::metadata(path).unwrap().mode() & 0o777;
    set(home, 0o755);
    let (outer, copy) = (home.join("outer"), home.join("copy"));
    let dir = &outer.join("mydir");
    fs::create_dir(&outer).unwrap();
    say(dir, "put a 1");
    let run = |umask: &str| assert_eq!(shell(home, &format!(r#"umask {umask}; "$0" outer/mydir backup copy"#)), (b"ok 1\n".to_vec(), 0));
    // The rights of: the folder above, the folder, its file, the umask, and then what the copy has to have.
    for (above, folder, file, umask, right) in [
        (0o755, 0o755, 0o644, "022", (0o755, 0o644)),
        (0o777, 0o777, 0o666, "022", (0o755, 0o644)),
        (0o777, 0o777, 0o666, "000", (0o777, 0o666)),
        (0o755, 0o755, 0o644, "077", (0o700, 0o600)),
        (0o700, 0o755, 0o644, "022", (0o700, 0o600)),
        (0o755, 0o700, 0o644, "022", (0o700, 0o600)),
        (0o755, 0o755, 0o600, "022", (0o700, 0o600)),
        (0o755, 0o750, 0o644, "022", (0o750, 0o640)),
        (0o750, 0o755, 0o644, "022", (0o750, 0o640)),
        (0o755, 0o755, 0o640, "022", (0o750, 0o640)),
        (0o755, 0o500, 0o400, "022", (0o700, 0o600)),
        (0o711, 0o755, 0o644, "022", (0o755, 0o644)),
    ] {
        set(&dir.join("minikv.data"), file);
        set(dir, folder);
        set(&outer, above);
        run(umask);
        let has = (mode(&copy), mode(&copy.join("minikv.data")));
        assert_eq!(has, right, "{above:o} {folder:o} {file:o} {umask}: {:o} {:o}", has.0, has.1);
        assert_eq!(mode(&copy.join("minikv.txt")), right.1);
        if let Some(code) = as_somebody_else(home, &["copy", "get", "a"]) {
            assert_eq!(code == 0, right.0 & 5 == 5 && right.1 & 4 == 4);
        }
        set(dir, 0o755);
        fs::remove_dir_all(&copy).unwrap();
    }
    // While it works, only we can open the folder, whatever is there and however open it was left.
    let text: String = (0..60).map(|n| format!("put k{n:02} {}\n", "v".repeat(1_000_000))).collect();
    load(dir, text.as_bytes());
    for is_begun in [true, false] {
        if is_begun {
            begun(&copy);
            set(&unfinished(&copy), 0o777);
        }
        let mut child = copy_off(dir, &copy);
        while !fs::metadata(unfinished(&copy).join("minikv.new")).is_ok_and(|m| m.len() != 11) && child.try_wait().unwrap().is_none() {}
        child.kill().unwrap();
        assert!(!child.wait().unwrap().success(), "it was too fast for this test");
        assert_eq!(mode(&unfinished(&copy)), 0o700);
        fs::remove_dir_all(unfinished(&copy)).unwrap();
    }
    // Somebody else who left an open folder there could read what comes into it.
    if fs::metadata("/proc/self").unwrap().uid() == 0 {
        begun(&copy);
        set(&unfinished(&copy), 0o777);
        std::os::unix::fs::chown(unfinished(&copy), Some(65534), Some(65534)).unwrap();
        assert_eq!(backup(dir, &copy), refused());
    }
}

/// The folder gets the wider rights only once it has its name, so that a kill leaves nothing behind that others can open.
// rule: S24 v1, S25 v1
#[test]
fn nobody_can_open_it_before_it_has_its_name() {
    let home = tempdir().unwrap();
    let (dir, copy) = (&home.path().join("mydir"), &home.path().join("copy"));
    say(dir, "put a 1");
    fs::set_permissions(home.path(), Permissions::from_mode(0o755)).unwrap();
    let is_over = AtomicBool::new(false);
    let path = unfinished(copy);
    std::thread::scope(|s| {
        // It looks all the time.
        let looks = s.spawn(|| {
            let mut seen = BTreeSet::new();
            while !is_over.load(Relaxed) {
                seen.extend(fs::symlink_metadata(&path).map(|m| m.mode() & 0o777));
            }
            seen
        });
        let codes: Vec<_> = (0..100).map(|n| (backup(dir, copy), fs::rename(copy, home.path().join(n.to_string())).is_ok())).collect();
        is_over.store(true, Relaxed);
        assert!(codes.iter().all(|all| *all == (ok(1), true)), "{codes:?}");
        assert_eq!(looks.join().unwrap(), BTreeSet::from([0o700]));
    });
    let modes: BTreeSet<u32> = (0..100).map(|n| fs::metadata(home.path().join(n.to_string())).unwrap().mode() & 0o777).collect();
    assert_eq!(modes, BTreeSet::from([fs::metadata(dir).unwrap().mode() & 0o777]), "in the end it has the rights of the store");
}

// rule: S23 v1, N9 v5, S14 v1
#[test]
fn from_the_folder_of_a_node() {
    let mut group = Group::started(1);
    let dir = group.dir(0);
    let copy = &dir.with_file_name("copy");
    for line in ["put milk 1", "put bread 3", "put milk 2", "put eggs 6 ttl 1000", "put soon 1 ttl 1", "del bread"] {
        group.ask_all(line);
    }
    assert_eq!(backup(&dir, copy), refused(), "it runs");
    assert!(!copy.exists() && !unfinished(copy).exists());
    std::thread::sleep(Duration::from_secs(5));
    group.kill(0);
    let before = files(&dir);
    assert_eq!(backup(&dir, copy), ok(6));
    assert_eq!(files(&dir), before);
    assert_eq!(say(copy, "scan"), ("eggs\t6\nmilk\t2\n".into(), 0));
    assert_eq!(say(copy, "scan"), say(&dir, "scan"));
    assert_eq!(say(copy, "put bread 4"), ok(7));
    assert_eq!(files(copy).into_iter().map(|(name, _)| name).collect::<Vec<_>>(), ["minikv.data", "minikv.txt"]);
    assert_eq!(files(copy)[1].1, {
        let other = &dir.with_file_name("other");
        say(other, "put a 1");
        files(other)[1].1.clone()
    });
    // Nobody ever wrote into this one.
    let mut group = Group::started(1);
    group.ask_all("get nothing");
    group.kill(0);
    assert_eq!(backup(&group.dir(0), &group.dir(0).with_file_name("copy")), ok(0));
    assert_eq!(say(&group.dir(0).with_file_name("copy"), "put a 1"), ok(1));
}

// rule: S23 v1, S10 v1, S6 v1
#[test]
fn a_hundred_thousand_keys_are_copied_soon() {
    let home = tempdir().unwrap();
    let (dir, copy) = (&home.path().join("mydir"), &home.path().join("copy"));
    let text: String = (0..200_000).map(|n| format!("put key-{:016} {n:0100}\n", n % 100_000)).collect();
    assert_eq!(load(dir, text.as_bytes()).1, 0);
    let start = Instant::now();
    assert_eq!(backup(dir, copy), ok(200_000));
    assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
    assert!(say(copy, "scan") == say(dir, "scan"));
    let size: usize = files(copy).iter().map(|(_, bytes)| bytes.len()).sum();
    assert!(size <= 10_000 + 100_000 * (20 + 100 + 32), "{size}");
}
