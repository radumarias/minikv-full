//! HUMAN PART, AI-SIMULATED. The hidden acceptance tests of issue 1, the store.
//!
//! Written from human/contracts/store.md and human/changes/0001-store.md alone, before there was any code.
//! The name of each test starts with its rule. Only the standard library is used.
#![cfg(not(loom))]

use minikv::store::{Change, Disk, Error, Store};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsStr;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

type Map = BTreeMap<Vec<u8>, Vec<u8>>;

// ---------------------------------------------------------------- the program, as a person types it

const PROGRAM: &str = env!("CARGO_BIN_EXE_minikv");
const LONG: Duration = Duration::from_secs(120);
const SOON: Duration = Duration::from_secs(20);

/// A folder of its own for each test. It goes away at the end.
struct Room(PathBuf);

impl Room {
    fn new() -> Room {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!("minikv-hidden-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst));
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(&path).unwrap();
        Room(path)
    }
    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug)]
struct Said {
    code: i32,
    out: Vec<u8>,
    err: String,
}

impl Said {
    #[track_caller]
    fn is(&self, code: i32, out: impl AsRef<[u8]>) {
        let out = out.as_ref();
        assert!(
            self.code == code && self.out == out,
            "wanted code {code} and {:?}, got {} and {:?}, stderr: {}",
            short(out),
            self.code,
            short(&self.out),
            self.err
        );
    }
}

fn short(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]).into_owned();
    if bytes.len() > 200 { format!("{text}... ({} bytes)", bytes.len()) } else { text }
}

fn command<A: AsRef<[u8]>>(dir: &Path, args: &[A]) -> Command {
    let mut c = Command::new(PROGRAM);
    c.arg(dir);
    for a in args {
        c.arg(OsStr::from_bytes(a.as_ref()));
    }
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    c
}

/// Waits for the end, but not for ever.
#[track_caller]
fn end_of(mut child: Child, within: Duration) -> Said {
    let mut o = child.stdout.take();
    let mut e = child.stderr.take();
    let out = thread::spawn(move || {
        let mut b = Vec::new();
        if let Some(o) = o.as_mut() {
            let _ = o.read_to_end(&mut b);
        }
        b
    });
    let err = thread::spawn(move || {
        let mut b = Vec::new();
        if let Some(e) = e.as_mut() {
            let _ = e.read_to_end(&mut b);
        }
        b
    });
    let code = code_of(&mut child, within);
    Said { code, out: out.join().unwrap(), err: String::from_utf8_lossy(&err.join().unwrap()).into_owned() }
}

#[track_caller]
fn code_of(child: &mut Child, within: Duration) -> i32 {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status.code().unwrap_or(-1);
        }
        if start.elapsed() > within {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the program didn't end within {within:?}");
        }
        thread::sleep(Duration::from_millis(1));
    }
}

#[track_caller]
fn say<A: AsRef<[u8]>>(dir: &Path, args: &[A]) -> Said {
    end_of(command(dir, args).spawn().unwrap(), LONG)
}

#[track_caller]
fn load(dir: &Path, lines: &[u8]) -> Said {
    let mut child = command(dir, &["load"]).stdin(Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let lines = lines.to_vec();
    // It may stop reading at a wrong line, that is no fault.
    let feed = thread::spawn(move || {
        let _ = stdin.write_all(&lines);
    });
    let said = end_of(child, LONG);
    feed.join().unwrap();
    said
}

/// The program, started by a shell that first changes something, such as a limit or where stdout goes.
#[track_caller]
fn by_shell(before: &str, after: &str, dir: &Path, args: &[&str]) -> Said {
    let mut c = Command::new("sh");
    c.arg("-c").arg(format!("{before} exec \"$0\" \"$@\" {after}")).arg(PROGRAM).arg(dir).args(args);
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    end_of(c.spawn().unwrap(), LONG)
}

/// The lines that the program prints, as they come.
fn lines_of(child: &mut Child) -> mpsc::Receiver<String> {
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let (tell, hear) = mpsc::channel();
    thread::spawn(move || loop {
        let mut line = String::new();
        if stdout.read_line(&mut line).unwrap_or(0) == 0 || tell.send(line).is_err() {
            return;
        }
    });
    hear
}

fn oks(numbers: impl IntoIterator<Item = u64>) -> Vec<u8> {
    numbers.into_iter().map(|n| format!("ok {n}\n")).collect::<String>().into_bytes()
}

fn as_scan(map: &Map) -> Vec<u8> {
    let mut all = Vec::new();
    for (k, v) in map {
        all.extend_from_slice(k);
        all.push(b'\t');
        all.extend_from_slice(v);
        all.push(b'\n');
    }
    all
}

/// Every file below a folder with what is in it, and every folder.
fn picture(folder: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut all = BTreeMap::new();
    let mut open = vec![folder.to_path_buf()];
    while let Some(at) = open.pop() {
        for entry in fs::read_dir(&at).into_iter().flatten() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                all.insert(path.clone(), None);
                open.push(path);
            } else {
                all.insert(path.clone(), Some(fs::read(&path).unwrap()));
            }
        }
    }
    all
}

fn number_in(said: &Said) -> u64 {
    let text = String::from_utf8_lossy(&said.out).into_owned();
    let number = text.strip_prefix("ok ").and_then(|t| t.strip_suffix('\n')).and_then(|t| t.parse().ok());
    number.unwrap_or_else(|| panic!("no ok with a number: {said:?}"))
}

// ---------------------------------------------------------------- numbers by chance, always the same ones

struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }
}

// ---------------------------------------------------------------- a disk that does what the contract allows

#[derive(Clone, Copy, PartialEq)]
enum State {
    /// Safe: here and on the disk.
    Safe,
    /// Written since the last sync.
    Fresh,
    /// Written before a sync that failed. Later syncs don't help it.
    Lost,
}

#[derive(Clone, Default)]
struct Body {
    /// What every reader sees now.
    seen: Vec<u8>,
    state: Vec<State>,
    /// What is on the disk for sure, as long as nothing newer was written over it.
    disk: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Trouble {
    /// The program is killed at this call. What it wrote stays visible.
    Kill,
    /// The power goes at this call.
    Power,
    /// This call fails, and the disk works again afterwards.
    Refuse,
}

struct Inner {
    bodies: HashMap<u64, Body>,
    names: BTreeMap<String, u64>,
    /// For each name what it may be after a loss of power, the safe one first.
    maybe: BTreeMap<String, Vec<Option<u64>>>,
    next: u64,
    dice: Dice,
    calls: u64,
    /// At which call something happens.
    plan: Option<(u64, Trouble)>,
    dead: bool,
    refused_a_sync: bool,
    room: usize,
}

#[derive(Clone)]
struct Sim(Rc<RefCell<Inner>>);

fn fails(why: &str) -> io::Error {
    io::Error::other(why.to_string())
}

impl Inner {
    /// Says whether this call goes well, fails, or whether all is over.
    fn call(&mut self) -> Option<Trouble> {
        if self.dead {
            return Some(Trouble::Kill);
        }
        self.calls += 1;
        match self.plan {
            Some((at, what)) if at == self.calls => {
                self.plan = None;
                self.dead = what != Trouble::Refuse;
                Some(what)
            }
            _ => None,
        }
    }
    fn put(&mut self, name: &str, at: usize, bytes: &[u8]) {
        if bytes.is_empty() && self.names.contains_key(name) {
            return;
        }
        let id = match self.names.get(name) {
            Some(id) => *id,
            None => {
                self.next += 1;
                self.bodies.insert(self.next, Body::default());
                self.name(name, Some(self.next));
                self.next
            }
        };
        let body = self.bodies.get_mut(&id).unwrap();
        let end = at + bytes.len();
        if body.seen.len() < end {
            body.seen.resize(end, 0);
            body.state.resize(end, State::Fresh);
        }
        body.seen[at..end].copy_from_slice(bytes);
        body.state[at..end].fill(State::Fresh);
    }
    fn name(&mut self, name: &str, id: Option<u64>) {
        let before = self.names.get(name).copied();
        let maybe = self.maybe.entry(name.to_string()).or_insert_with(|| vec![before]);
        maybe.push(id);
        match id {
            Some(id) => self.names.insert(name.to_string(), id),
            None => self.names.remove(name),
        };
    }
    fn sync(&mut self, name: &str, well: bool) -> io::Result<()> {
        let id = *self.names.get(name).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        let body = self.bodies.get_mut(&id).unwrap();
        if well {
            body.disk.resize(body.seen.len(), 0);
        }
        for i in 0..body.seen.len() {
            if body.state[i] != State::Fresh {
                continue;
            }
            if well {
                body.disk[i] = body.seen[i];
                body.state[i] = State::Safe;
            } else {
                body.state[i] = State::Lost;
            }
        }
        if well { Ok(()) } else { Err(fails("the disk refused a sync")) }
    }
    fn used(&self) -> usize {
        self.names.values().collect::<BTreeSet<_>>().iter().map(|id| self.bodies[id].seen.len()).sum()
    }
    /// What is there after the power came back.
    fn power_returns(&mut self) {
        let maybe = std::mem::take(&mut self.maybe);
        for (name, ids) in maybe {
            match ids[self.dice.below(ids.len())] {
                Some(id) => self.names.insert(name, id),
                None => self.names.remove(&name),
            };
        }
        let ids: Vec<u64> = self.names.values().copied().collect::<BTreeSet<_>>().into_iter().collect();
        for id in ids {
            let mut body = self.bodies[&id].clone();
            self.settle(&mut body);
            self.bodies.insert(id, body);
        }
    }
    fn settle(&mut self, body: &mut Body) {
        let (a, b) = (body.seen.len().min(body.disk.len()), body.seen.len().max(body.disk.len()));
        let how = self.dice.below(5);
        let len = match how {
            0 => body.disk.len(),
            1 => body.seen.len(),
            _ => a + self.dice.below(b - a + 1),
        };
        let mut now = Vec::with_capacity(len);
        for i in 0..len {
            let old = body.disk.get(i).copied().unwrap_or(0);
            if i < body.seen.len() && body.state[i] == State::Safe {
                now.push(body.seen[i]);
                continue;
            }
            let new = body.seen.get(i).copied().unwrap_or(old);
            let pick = match how {
                0 => 0,
                1 => 1,
                2 => self.dice.below(3),
                3 => self.dice.below(2),
                _ => usize::from(!self.dice.one_in(40)),
            };
            now.push(match pick {
                0 => old,
                1 => new,
                _ => self.dice.next() as u8,
            });
        }
        *body = Body { state: vec![State::Safe; now.len()], disk: now.clone(), seen: now };
    }
}

impl Sim {
    fn new(seed: u64) -> Sim {
        Sim(Rc::new(RefCell::new(Inner {
            bodies: HashMap::new(),
            names: BTreeMap::new(),
            maybe: BTreeMap::new(),
            next: 0,
            dice: Dice(seed),
            calls: 0,
            plan: None,
            dead: false,
            refused_a_sync: false,
            room: usize::MAX,
        })))
    }
    fn plan(&self, after: u64, what: Trouble) {
        let mut d = self.0.borrow_mut();
        d.plan = Some((d.calls + 1 + after, what));
    }
    /// No program runs any more. `power` says whether the power goes as well.
    fn stop(&self, power: bool) {
        let mut d = self.0.borrow_mut();
        d.plan = None;
        d.dead = false;
        if power {
            d.power_returns();
        }
    }
    /// A disk that holds just these files, all safe.
    fn with(files: &BTreeMap<String, Vec<u8>>) -> Sim {
        let sim = Sim::new(7);
        for (name, bytes) in files {
            let mut d = sim.0.borrow_mut();
            d.put(name, 0, bytes);
            d.sync(name, true).unwrap();
        }
        sim.0.borrow_mut().maybe.clear();
        sim
    }
    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        let d = self.0.borrow();
        d.names.iter().map(|(name, id)| (name.clone(), d.bodies[id].seen.clone())).collect()
    }
}

impl Disk for Sim {
    fn len(&self, name: &str) -> io::Result<Option<u64>> {
        let mut d = self.0.borrow_mut();
        if d.call().is_some() {
            return Err(fails("no length"));
        }
        Ok(d.names.get(name).map(|id| d.bodies[id].seen.len() as u64))
    }
    fn read(&self, name: &str, at: u64, room: &mut [u8]) -> io::Result<usize> {
        let mut d = self.0.borrow_mut();
        if d.call().is_some() {
            return Err(fails("can't read"));
        }
        let id = *d.names.get(name).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        // Behind the end there is nothing to read, and that is no error.
        let at = (at as usize).min(d.bodies[&id].seen.len());
        let left = (d.bodies[&id].seen.len() - at).min(room.len());
        // It may give less than there is room for.
        let n = if left > 1 && d.dice.one_in(6) { 1 + d.dice.below(left) } else { left };
        room[..n].copy_from_slice(&d.bodies[&id].seen[at..][..n]);
        Ok(n)
    }
    fn write(&mut self, name: &str, at: u64, bytes: &[u8]) -> io::Result<()> {
        let mut d = self.0.borrow_mut();
        if d.dead {
            return Err(fails("over"));
        }
        let trouble = d.call();
        let here = d.names.get(name).map_or(0, |id| d.bodies[id].seen.len());
        let more = (at as usize + bytes.len()).saturating_sub(here);
        let full = d.used().saturating_add(more) > d.room;
        if trouble.is_some() || full {
            // Any part of it may be written.
            let part = d.dice.below(bytes.len() + 1).min(if full { bytes.len().saturating_sub(more) } else { usize::MAX });
            if part > 0 || !full {
                d.put(name, at as usize, &bytes[..part]);
            }
            return Err(io::Error::from(if full { io::ErrorKind::StorageFull } else { io::ErrorKind::Other }));
        }
        d.put(name, at as usize, bytes);
        Ok(())
    }
    fn cut(&mut self, name: &str, len: u64) -> io::Result<()> {
        let mut d = self.0.borrow_mut();
        if d.call().is_some() {
            return Err(fails("can't cut"));
        }
        let id = *d.names.get(name).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        let body = d.bodies.get_mut(&id).unwrap();
        body.seen.resize(len as usize, 0);
        body.state.resize(len as usize, State::Fresh);
        Ok(())
    }
    fn sync(&mut self, name: &str) -> io::Result<()> {
        let mut d = self.0.borrow_mut();
        match d.call() {
            None => d.sync(name, true),
            Some(Trouble::Refuse) => {
                d.refused_a_sync = true;
                d.sync(name, false)
            }
            Some(_) => Err(fails("over")),
        }
    }
    fn rename(&mut self, old: &str, new: &str) -> io::Result<()> {
        let mut d = self.0.borrow_mut();
        if d.call().is_some() {
            return Err(fails("can't rename"));
        }
        let id = *d.names.get(old).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        d.name(new, Some(id));
        d.name(old, None);
        Ok(())
    }
    fn remove(&mut self, name: &str) -> io::Result<()> {
        let mut d = self.0.borrow_mut();
        if d.call().is_some() {
            return Err(fails("can't remove"));
        }
        if !d.names.contains_key(name) {
            return Err(io::ErrorKind::NotFound.into());
        }
        d.name(name, None);
        Ok(())
    }
    fn sync_folder(&mut self) -> io::Result<()> {
        let mut d = self.0.borrow_mut();
        if d.call().is_some() {
            return Err(fails("the folder can't be synced"));
        }
        d.maybe.clear();
        Ok(())
    }
}

// ---------------------------------------------------------------- what a store has to hold

/// All writes that were ever sent, as far as they may still count, and how many of them have to be there.
#[derive(Default)]
struct Past {
    sent: Vec<Change>,
    sure: usize,
}

fn after(changes: &[Change]) -> Map {
    let mut map = Map::new();
    for change in changes {
        match change {
            Change::Put(k, v) => {
                map.insert(k.clone(), v.clone());
            }
            Change::Del(k) => {
                map.remove(k);
            }
        }
    }
    map
}

fn copy(change: &Change) -> Change {
    match change {
        Change::Put(k, v) => Change::Put(k.clone(), v.clone()),
        Change::Del(k) => Change::Del(k.clone()),
    }
}

fn holds<D: Disk>(store: &Store<D>) -> Result<Map, Error> {
    let mut map = Map::new();
    for key in store.keys() {
        let value = store.get(&key)?.unwrap_or_else(|| panic!("a key without a value: {key:?}"));
        map.insert(key, value);
    }
    Ok(map)
}

fn some_changes(dice: &mut Dice) -> Vec<Change> {
    let n = 1 + dice.below(3);
    (0..n)
        .map(|_| {
            let key = vec![b'a' + dice.below(4) as u8; 1 + dice.below(2)];
            if dice.one_in(4) {
                Change::Del(key)
            } else {
                // Few lengths and few contents, so that new writes look like the leftovers of old ones.
                let len = [0, 1, 1, 9, 60, 700][dice.below(6)];
                Change::Put(key, vec![b'0' + dice.below(2) as u8; len])
            }
        })
        .collect()
}

/// Opens the store after some trouble and checks that it holds what the first M writes left. `None` if the disk refused.
fn looked_at(sim: &Sim, past: &mut Past, seed: u64) -> Option<Store<Sim>> {
    let store = match Store::open(sim.clone()) {
        Ok(store) => store,
        Err(Error::Io(_)) => return None,
        Err(other) => panic!("seed {seed}: trouble is no damage, but: {other}"),
    };
    let m = store.number() as usize;
    assert!(m >= past.sure, "seed {seed}: {} writes were sure, and only {m} are there", past.sure);
    assert!(m <= past.sent.len(), "seed {seed}: number {m}, but only {} writes were sent", past.sent.len());
    past.sent.truncate(m);
    match holds(&store) {
        Ok(map) => assert!(map == after(&past.sent), "seed {seed}: not what the first {m} writes left"),
        Err(Error::Io(_)) => return None,
        Err(other) => panic!("seed {seed}: trouble is no damage, but: {other}"),
    }
    Some(store)
}

/// Writes and compacts by chance until something stops it.
fn work(store: &mut Store<Sim>, past: &mut Past, dice: &mut Dice, steps: usize, seed: u64) -> bool {
    for _ in 0..steps {
        let done = if dice.one_in(5) {
            store.compact()
        } else {
            let changes = some_changes(dice);
            past.sent.extend(changes.iter().map(copy));
            store.write(&changes)
        };
        match done {
            Ok(n) => {
                assert_eq!(n as usize, past.sent.len(), "seed {seed}: the number of a write that was answered");
                past.sure = past.sent.len();
            }
            Err(Error::Io(_)) => return false,
            Err(other) => panic!("seed {seed}: {other}"),
        }
    }
    true
}

/// One long story: work, trouble, a new start, again and again.
fn story(seed: u64, troubles: &[Trouble], rounds: usize) -> (Sim, Past) {
    let sim = Sim::new(seed);
    let mut dice = Dice(seed ^ 0xABCD);
    let mut past = Past::default();
    for _ in 0..rounds {
        let what = troubles[dice.below(troubles.len())];
        let far = [6, 25, 60][dice.below(3)];
        sim.plan(dice.below(far) as u64, what);
        if let Some(mut store) = looked_at(&sim, &mut past, seed) {
            // What was looked at was shown. It has to stay, unless the disk refused a sync.
            if !sim.0.borrow().refused_a_sync {
                past.sure = past.sent.len();
            }
            let steps = 1 + dice.below(5);
            work(&mut store, &mut past, &mut dice, steps, seed);
        }
        sim.stop(what == Trouble::Power || dice.one_in(3));
    }
    (sim, past)
}

fn stories(count: u64, first: u64, troubles: &[Trouble]) {
    for seed in first..first + count {
        let (sim, mut past) = story(seed, troubles, 6);
        let mut store = looked_at(&sim, &mut past, seed).expect("the disk works");
        assert!(work(&mut store, &mut past, &mut Dice(seed), 2, seed), "seed {seed}: nothing was in the way");
        drop(store);
        looked_at(&sim, &mut past, seed).expect("the disk works");
    }
}

// ================================================================ S1

/// Criterion 1, first half.
// rule: S1 v3
#[test]
fn s1_a_killed_load_keeps_every_ok() {
    for round in 0..6u64 {
        let room = Room::new();
        let dir = room.at("shop");
        let mut dice = Dice(round);
        let mut lines = Vec::new();
        let mut sent = Vec::new();
        for i in 0..200_000u64 {
            let key = format!("k{}", dice.below(300)).into_bytes();
            if dice.one_in(5) {
                lines.extend_from_slice(&[b"del ", &key[..], b"\n"].concat());
                sent.push(Change::Del(key));
            } else {
                let value = format!("{i} {}", "x".repeat(dice.below(90))).into_bytes();
                lines.extend_from_slice(&[b"put ", &key[..], b" ", &value[..], b"\n"].concat());
                sent.push(Change::Put(key, value));
            }
        }
        let mut child = command(&dir, &["load"]).stdin(Stdio::piped()).spawn().unwrap();
        let mut stdin = child.stdin.take().unwrap();
        let feed = thread::spawn(move || {
            // In pieces of all sizes, so that lines arrive cut in two.
            let mut at = 0;
            while at < lines.len() {
                let n = (1 + dice.below(9000)).min(lines.len() - at);
                if stdin.write_all(&lines[at..at + n]).is_err() {
                    return;
                }
                at += n;
            }
        });
        let mut answers = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut last = 0u64;
        while last < 500 + round * 1700 {
            last += 1;
            assert_eq!(answers.next().unwrap().unwrap(), format!("ok {last}"));
        }
        child.kill().unwrap();
        // What was printed before the end counts too. The last line may be cut.
        let rest: Vec<String> = answers.map_while(Result::ok).collect();
        for line in &rest {
            if *line == format!("ok {}", last + 1) {
                last += 1;
            }
        }
        child.wait().unwrap();
        feed.join().unwrap();
        let seen = say(&dir, &["scan"]);
        let next = say(&dir, &["put", "zz", "end"]);
        assert_eq!((seen.code, next.code), (0, 0), "{seen:?} {next:?}");
        let m = number_in(&next) - 1;
        assert!(m >= last && m as usize <= sent.len(), "ok {last} was printed, and {m} are there");
        seen.is(0, as_scan(&after(&sent[..m as usize])));
    }
}

/// The program is killed at any place, somebody looks, then the power goes: what was shown stays.
// rule: S1 v3
#[test]
fn s1_what_was_shown_or_answered_survives_the_power() {
    for seed in 0..1500u64 {
        let sim = Sim::new(seed);
        let mut dice = Dice(seed + 77);
        let mut past = Past::default();
        for _ in 0..3 {
            let mut store = looked_at(&sim, &mut past, seed).unwrap();
            sim.plan(dice.below(30) as u64, Trouble::Kill);
            work(&mut store, &mut past, &mut dice, 4, seed);
            drop(store);
            sim.stop(false);
            let mut store = looked_at(&sim, &mut past, seed).unwrap();
            past.sure = past.sent.len();
            if dice.one_in(2) {
                assert!(work(&mut store, &mut past, &mut dice, 1, seed));
            }
            drop(store);
            sim.stop(true);
        }
        looked_at(&sim, &mut past, seed).unwrap();
    }
}

/// Each single write, with the power gone right after its answer.
// rule: S1 v3
#[test]
fn s1_the_power_goes_right_after_an_ok() {
    for seed in 5000..5400u64 {
        let sim = Sim::new(seed);
        let mut dice = Dice(seed);
        let mut past = Past::default();
        for _ in 0..8 {
            let mut store = looked_at(&sim, &mut past, seed).unwrap();
            assert_eq!(past.sent.len(), past.sure, "seed {seed}: nothing was cut short");
            let steps = 1 + dice.below(2);
            assert!(work(&mut store, &mut past, &mut dice, steps, seed));
            drop(store);
            sim.stop(true);
        }
    }
}

// ================================================================ S2

/// Criterion 1, second half.
// rule: S2 v1
#[test]
fn s2_a_killed_compact_changes_nothing() {
    let room = Room::new();
    let dir = room.at("shop");
    let mut lines = Vec::new();
    let mut map = Map::new();
    for i in 0..30_000u64 {
        let (k, v) = (format!("key{}", i % 3000), format!("{i} {}", "v".repeat(100)));
        lines.extend_from_slice(format!("put {k} {v}\n").as_bytes());
        map.insert(k.into_bytes(), v.into_bytes());
    }
    assert_eq!(load(&dir, &lines).code, 0);
    let whole = {
        let copy = room.at("copy");
        fs::create_dir(&copy).unwrap();
        for (path, bytes) in picture(&dir) {
            fs::write(copy.join(path.file_name().unwrap()), bytes.unwrap()).unwrap();
        }
        let start = Instant::now();
        assert_eq!(say(&copy, &["compact"]).code, 0);
        start.elapsed()
    };
    let mut number = 30_000;
    let big = fs::metadata(dir.join("minikv.data")).unwrap().len();
    for i in 0..60u32 {
        let mut child = command(&dir, &["compact"]).spawn().unwrap();
        thread::sleep(whole * i / 55);
        let _ = child.kill();
        child.wait().unwrap();
        let seen = say(&dir, &["scan"]);
        seen.is(0, as_scan(&map));
        assert_eq!(seen.err, "");
        if i % 5 == 0 {
            number += 1;
            say(&dir, &["put", "next", "1"]).is(0, oks([number]));
            map.insert(b"next".to_vec(), b"1".to_vec());
        }
        if fs::metadata(dir.join("minikv.data")).unwrap().len() < big / 2 {
            // It got through. Make it big again.
            assert_eq!(load(&dir, &lines).code, 0);
            number += 30_000;
        }
    }
}

// rule: S2 v1
#[test]
fn s2_the_power_goes_at_any_moment() {
    stories(1500, 10_000, &[Trouble::Power]);
}

// rule: S2 v1
#[test]
fn s2_kills_and_power_cuts_by_turns() {
    stories(1500, 20_000, &[Trouble::Kill, Trouble::Power]);
}

/// The first writes of a new store, stopped at every single call.
// rule: S2 v1
#[test]
fn s2_a_new_store_stopped_at_every_call() {
    for what in [Trouble::Kill, Trouble::Power] {
        for seed in 0..8u64 {
            for at in 0..120 {
                let sim = Sim::new(seed * 1000 + at);
                let mut past = Past::default();
                sim.plan(at, what);
                if let Some(mut store) = looked_at(&sim, &mut past, seed) {
                    for change in [Change::Put(b"milk".to_vec(), b"2".to_vec()), Change::Del(b"milk".to_vec())] {
                        past.sent.push(copy(&change));
                        match store.write(&[change]) {
                            Ok(n) => past.sure = n as usize,
                            Err(_) => break,
                        }
                    }
                }
                sim.stop(what == Trouble::Power);
                let mut store = looked_at(&sim, &mut past, seed).unwrap();
                let n = store.write(&[Change::Put(b"eggs".to_vec(), b"6".to_vec())]).unwrap();
                assert_eq!(n as usize, past.sent.len() + 1);
            }
        }
    }
}

/// A `minikv.new` that somebody finds there never counts.
// rule: S2 v1
#[test]
fn s2_a_leftover_new_file_never_counts() {
    let room = Room::new();
    let (dir, other) = (room.at("shop"), room.at("other"));
    say(&dir, &["put", "milk", "2"]).is(0, "ok 1\n");
    for i in 1..=3u64 {
        say(&other, &["put", "milk", "wrong"]).is(0, oks([i]));
    }
    for leftover in [fs::read(other.join("minikv.data")).unwrap(), b"half".to_vec(), Vec::new(), vec![0; 50_000]] {
        fs::write(dir.join("minikv.new"), &leftover).unwrap();
        let seen = say(&dir, &["scan"]);
        seen.is(0, "milk\t2\n");
        assert_eq!(seen.err, "");
        let made = say(&dir, &["compact"]);
        made.is(0, "ok 1\n");
        assert_eq!(made.err, "");
        say(&dir, &["get", "milk"]).is(0, "2\n");
    }
    fs::write(dir.join("minikv.new"), b"half").unwrap();
    say(&dir, &["put", "bread", "3"]).is(0, "ok 2\n");
    say(&dir, &["scan"]).is(0, "bread\t3\nmilk\t2\n");
    // Nor in a folder that has nothing else.
    let fresh = room.at("fresh");
    fs::create_dir(&fresh).unwrap();
    fs::write(fresh.join("minikv.new"), fs::read(other.join("minikv.data")).unwrap()).unwrap();
    say(&fresh, &["get", "milk"]).is(1, "");
    say(&fresh, &["put", "a", "1"]).is(0, "ok 1\n");
    say(&fresh, &["scan"]).is(0, "a\t1\n");
}

// ================================================================ S3, S4

/// Criterion 2.
// rule: S3 v2
#[test]
fn s3_the_first_numbers_of_a_new_store() {
    let room = Room::new();
    let dir = room.at("shop");
    say(&dir, &["put", "milk", "2"]).is(0, "ok 1\n");
    say(&dir, &["put", "milk", "3"]).is(0, "ok 2\n");
    say(&dir, &["del", "bread"]).is(0, "ok 3\n");
    say(&dir, &["get", "milk"]).is(0, "3\n");
    say(&dir, &["get", "bread"]).is(1, "");
}

// rule: S3 v2
#[test]
fn s3_what_counts_and_what_does_not() {
    let room = Room::new();
    // The folders above are made too.
    let dir = room.at("one/two/three");
    say(&dir, &["del", "nothing"]).is(0, "ok 1\n");
    say(&dir, &["compact"]).is(0, "ok 1\n");
    say(&dir, &["put", "a", "1"]).is(0, "ok 2\n");
    say(&dir, &["put", "a", "1"]).is(0, "ok 3\n");
    say(&dir, &["get", "a"]).is(0, "1\n");
    say(&dir, &["get", "zz"]).is(1, "");
    say(&dir, &["del", "a"]).is(0, "ok 4\n");
    say(&dir, &["del", "a"]).is(0, "ok 5\n");
    // Nothing is left, and the number stays.
    say(&dir, &["compact"]).is(0, "ok 5\n");
    say(&dir, &["compact"]).is(0, "ok 5\n");
    load(&dir, b"put b 1\ncompact\ncompact\ndel q\nput b 1\n").is(0, "ok 6\nok 6\nok 6\nok 7\nok 8\n");
    say(&dir, &["put", "c", ""]).is(0, "ok 9\n");
    let empty = room.at("empty");
    say(&empty, &["compact"]).is(0, "ok 0\n");
    say(&empty, &["put", "a", "1"]).is(0, "ok 1\n");
}

/// All kinds of bytes, by commands. Compared with a plain map after every step.
// rule: S4 v2
#[test]
fn s4_every_byte_comes_back() {
    let room = Room::new();
    let dir = room.at("shop");
    let keys: Vec<Vec<u8>> = vec![
        b"a".to_vec(),
        b"ab".to_vec(),
        b"B".to_vec(),
        b"two words".to_vec(),
        b"line\nbreak".to_vec(),
        b"tab\there".to_vec(),
        b"--help".to_vec(),
        b"-".to_vec(),
        b"\xff\xfe".to_vec(),
        b"\x80".to_vec(),
        b"\x01".to_vec(),
        "käse".as_bytes().to_vec(),
        b" ".to_vec(),
        vec![b'k'; 1024],
        vec![0xff; 1024],
    ];
    let values: Vec<Vec<u8>> =
        vec![Vec::new(), b"2".to_vec(), b"\r\n".to_vec(), b" x ".to_vec(), (1..=255).collect(), vec![0xfe; 100_000], b"\n".to_vec()];
    let mut dice = Dice(4);
    let mut map = Map::new();
    for i in 0..120u64 {
        let key = keys[if i < 15 { i as usize } else { dice.below(keys.len()) }].clone();
        if i >= 15 && dice.one_in(3) {
            say(&dir, &[b"del", &key[..]]).is(0, oks([i + 1]));
            map.remove(&key);
        } else {
            let value = values[dice.below(values.len())].clone();
            say(&dir, &[b"put", &key[..], &value[..]]).is(0, oks([i + 1]));
            map.insert(key.clone(), value);
        }
        match map.get(&key) {
            Some(value) => say(&dir, &[b"get", &key[..]]).is(0, [&value[..], b"\n"].concat()),
            None => say(&dir, &[b"get", &key[..]]).is(1, ""),
        }
        if i % 10 == 0 {
            say(&dir, &["scan"]).is(0, as_scan(&map));
        }
        if i % 37 == 36 {
            say(&dir, &["compact"]).is(0, oks([i + 1]));
        }
    }
    say(&dir, &["scan"]).is(0, as_scan(&map));
}

/// By the calls, where keys and values can also hold a zero byte, and the longest ones fit.
// rule: S4 v2
#[test]
fn s4_calls_against_a_plain_map() {
    let sim = Sim::new(3);
    let mut map = Map::new();
    let mut number = 0;
    let mut dice = Dice(99);
    let mut store = Store::open(sim.clone()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(store.number(), 0);
    assert!(store.keys().is_empty());
    for step in 0..400 {
        let changes: Vec<Change> = (0..1 + dice.below(4))
            .map(|_| {
                let key: Vec<u8> = (0..1 + dice.below(3)).map(|_| [0, 1, 9, 10, 32, 255][dice.below(6)]).collect();
                let long = if dice.one_in(150) { 1_000_000 } else { dice.below(40) };
                if dice.one_in(3) { Change::Del(key) } else { Change::Put(key, (0..long).map(|_| dice.next() as u8).collect()) }
            })
            .collect();
        for change in &changes {
            match change {
                Change::Put(k, v) => map.insert(k.clone(), v.clone()),
                Change::Del(k) => map.remove(k),
            };
        }
        number += changes.len() as u64;
        assert_eq!(store.write(&changes).unwrap_or_else(|e| panic!("{e}")), number);
        if step % 50 == 13 {
            assert_eq!(store.compact().unwrap_or_else(|e| panic!("{e}")), number);
        }
        if step % 40 == 7 {
            store = Store::open(sim.clone()).unwrap_or_else(|e| panic!("{e}"));
        }
        assert_eq!(store.number(), number);
        if step % 10 == 0 {
            assert!(holds(&store).unwrap_or_else(|e| panic!("{e}")) == map, "step {step}");
        }
        assert!(store.get(b"never").unwrap_or_else(|e| panic!("{e}")).is_none());
    }
    assert_eq!(store.keys(), map.keys().cloned().collect::<Vec<_>>());
}

// ================================================================ S5

/// Criterion 3, first part.
// rule: S5 v2
#[test]
fn s5_stops_at_the_first_wrong_line() {
    let room = Room::new();
    let dir = room.at("shop");
    load(&dir, b"put a 1\nput b two words\nputt c 3\nput d 4\n").is(2, "ok 1\nok 2\n");
    say(&dir, &["get", "b"]).is(0, "two words\n");
    say(&dir, &["get", "c"]).is(1, "");
    say(&dir, &["get", "d"]).is(1, "");
}

/// Criterion 3, second part: the answer comes while stdin stays open.
// rule: S5 v2
#[test]
fn s5_answers_before_it_waits() {
    let room = Room::new();
    let dir = room.at("shop");
    let mut child = command(&dir, &["load"]).stdin(Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let hear = lines_of(&mut child);
    let answer = || hear.recv_timeout(SOON).expect("no answer while stdin is open");
    stdin.write_all(b"put milk 2\n").unwrap();
    assert_eq!(answer(), "ok 1\n");
    stdin.write_all(b"del milk\ncompact\nput bread 3\nput half").unwrap();
    assert_eq!([answer(), answer(), answer()].concat(), "ok 2\nok 2\nok 3\n");
    say(&dir, &["scan"]).is(0, "bread\t3\n");
    stdin.write_all(b" a line").unwrap();
    assert!(hear.recv_timeout(Duration::from_millis(300)).is_err(), "answered a line that isn't whole");
    stdin.write_all(b"\n").unwrap();
    assert_eq!(answer(), "ok 4\n");
    say(&dir, &["get", "half"]).is(0, "a line\n");
    // It stops at a wrong line, also when nobody closes stdin.
    stdin.write_all(b"wrong\n").unwrap();
    assert_eq!(code_of(&mut child, Duration::from_secs(20)), 2);
    drop(stdin);
}

/// Criterion 3, third and fourth part.
// rule: S5 v2
#[test]
fn s5_an_empty_line_and_no_last_line_break() {
    let room = Room::new();
    let one = room.at("one");
    load(&one, b"put a 1\n\nput b 2\n").is(2, "ok 1\n");
    say(&one, &["scan"]).is(0, "a\t1\n");
    let two = room.at("two");
    load(&two, b"put a 1").is(0, "ok 1\n");
    say(&two, &["scan"]).is(0, "a\t1\n");
    load(&two, b"put b 2\nput c").is(2, "ok 2\n");
    load(&two, b"put b 2\ncompact").is(0, "ok 3\nok 3\n");
}

// rule: S5 v2
#[test]
fn s5_every_kind_of_wrong_line() {
    let room = Room::new();
    let long = |k: usize, v: usize| [b"put ", &vec![b'k'; k][..], b" ", &vec![b'v'; v][..]].concat();
    let wrong: Vec<Vec<u8>> = vec![
        b"put".to_vec(),
        b"put ".to_vec(),
        b"put k".to_vec(),
        b"put  v".to_vec(),
        b"del".to_vec(),
        b"del ".to_vec(),
        b"del a b".to_vec(),
        b"del a ".to_vec(),
        b"compact ".to_vec(),
        b"compact now".to_vec(),
        b"compact\r".to_vec(),
        b"get a".to_vec(),
        b"scan".to_vec(),
        b"PUT a 1".to_vec(),
        b" put a 1".to_vec(),
        b"put\ta 1".to_vec(),
        b"\r".to_vec(),
        b" ".to_vec(),
        b"\xff\xfe".to_vec(),
        long(1025, 1),
        long(1, 1_000_001),
        [b"del ", &[b'k'; 1025][..]].concat(),
    ];
    for (i, line) in wrong.iter().enumerate() {
        let dir = room.at(&format!("shop{i}"));
        let said = load(&dir, &[b"put a 1\n", &line[..], b"\nput z 9\n"].concat());
        assert!(said.code == 2 && said.out == b"ok 1\n", "{}: {} {}", short(line), said.code, short(&said.out));
        assert!(!said.err.is_empty(), "{}: no message", short(line));
        say(&dir, &["scan"]).is(0, "a\t1\n");
        say(&dir, &["put", "b", "2"]).is(0, "ok 2\n");
    }
}

// rule: S5 v2
#[test]
fn s5_lines_that_are_right() {
    let room = Room::new();
    let dir = room.at("shop");
    let (key, value) = (vec![b'k'; 1024], vec![0xfe; 1_000_000]);
    let lines = [
        b"put a \nput b  two  spaces \nput c x\r\nput \xff \x00\x01\nput t \t\nput ",
        &key[..],
        b" ",
        &value[..],
        b"\ndel a\nput a compact\nput r\r 1\ndel r\r\nput put del\n",
    ]
    .concat();
    load(&dir, &lines).is(0, oks(1..=11));
    let mut map = Map::new();
    for (k, v) in [(&b"b"[..], &b" two  spaces "[..]), (b"c", b"x\r"), (b"\xff", b"\x00\x01"), (b"t", b"\t"), (&key, &value), (b"a", b"compact"), (b"put", b"del")] {
        map.insert(k.to_vec(), v.to_vec());
    }
    say(&dir, &["scan"]).is(0, as_scan(&map));
    // No line at all is fine, and the folder is made.
    let none = room.at("none");
    load(&none, b"").is(0, "");
    assert!(none.is_dir());
    say(&none, &["put", "a", "1"]).is(0, "ok 1\n");
}

// ================================================================ S6

fn size_of_store(dir: &Path) -> u64 {
    ["minikv.data", "minikv.txt", "minikv.new"].iter().filter_map(|n| fs::metadata(dir.join(n)).ok()).map(|m| m.len()).sum()
}

fn room_for(map: &Map) -> u64 {
    10_000 + map.iter().map(|(k, v)| (k.len() + v.len() + 32) as u64).sum::<u64>()
}

/// Criterion 4.
// rule: S6 v1
#[test]
fn s6_a_hundred_keys_a_thousand_times() {
    let room = Room::new();
    let dir = room.at("shop");
    let mut lines = Vec::new();
    let mut map = Map::new();
    for i in 0..100_000 {
        let (k, v) = (format!("key-{:02}", i % 100), format!("{i:0100}"));
        lines.extend_from_slice(format!("put {k} {v}\n").as_bytes());
        map.insert(k.into_bytes(), v.into_bytes());
    }
    let said = load(&dir, &lines);
    assert!(said.code == 0 && said.out.ends_with(b"\nok 100000\n"), "{} {}", said.code, said.err);
    say(&dir, &["scan"]).is(0, as_scan(&map));
    say(&dir, &["compact"]).is(0, "ok 100000\n");
    say(&dir, &["scan"]).is(0, as_scan(&map));
    assert!(size_of_store(&dir) <= room_for(&map), "{} bytes", size_of_store(&dir));
    say(&dir, &["put", "one", "more"]).is(0, "ok 100001\n");
    say(&dir, &["get", "key-07"]).is(0, format!("{:0100}\n", 99_907));
}

/// Small keys, long keys, no keys, and a compact in a load, with things in the folder that aren't ours.
// rule: S6 v1
#[test]
fn s6_small_in_every_shape() {
    let room = Room::new();
    let dir = room.at("shop");
    fs::create_dir_all(dir.join("mine")).unwrap();
    fs::write(dir.join("mine/notes"), "keep").unwrap();
    fs::write(dir.join("minikv.data.old"), "keep this too").unwrap();
    fs::write(dir.join("shopping"), "").unwrap();
    let mine = picture(&dir);
    let mut map = Map::new();
    let mut lines = Vec::new();
    for i in 0..20_000 {
        lines.extend_from_slice(format!("put {i} \n").as_bytes());
        map.insert(i.to_string().into_bytes(), Vec::new());
    }
    for i in 0..5000 {
        lines.extend_from_slice(format!("del {i}\n").as_bytes());
        map.remove(i.to_string().as_bytes());
    }
    lines.extend_from_slice(b"compact\n");
    let said = load(&dir, &lines);
    assert!(said.code == 0 && said.out.ends_with(b"\nok 25000\nok 25000\n"), "{} {}", said.code, said.err);
    assert!(size_of_store(&dir) <= room_for(&map), "{} bytes", size_of_store(&dir));
    say(&dir, &["scan"]).is(0, as_scan(&map));
    let mut lines = Vec::new();
    for key in map.keys() {
        lines.extend_from_slice(&[b"del ", &key[..], b"\n"].concat());
    }
    map.clear();
    for i in 0..50u8 {
        let key = vec![b'A' + i % 26 + i / 26 * 32; 1000 + usize::from(i % 20)];
        lines.extend_from_slice(&[b"put ", &key[..], b" ", &[i | 128][..], b"\n"].concat());
        map.insert(key, vec![i | 128]);
    }
    assert_eq!(load(&dir, &lines).code, 0);
    say(&dir, &["compact"]).is(0, "ok 40050\n");
    assert!(size_of_store(&dir) <= room_for(&map), "{} bytes", size_of_store(&dir));
    say(&dir, &["scan"]).is(0, as_scan(&map));
    for (path, bytes) in mine {
        assert_eq!(picture(&dir).get(&path), Some(&bytes), "{path:?} isn't ours");
    }
    let empty = room.at("empty");
    say(&empty, &["compact"]).is(0, "ok 0\n");
    assert!(size_of_store(&empty) <= 10_000);
    say(&empty, &["scan"]).is(0, "");
}

// ================================================================ S7, S8

/// Criterion 5: what is typed wrong, without a store and with one.
// rule: S7 v2
#[test]
fn s7_typed_wrong_changes_nothing() {
    let room = Room::new();
    let dir = room.at("shop");
    let too_long = "k".repeat(1025);
    let wrong: Vec<Vec<&str>> = vec![
        vec![],
        vec!["put"],
        vec!["put", "milk"],
        vec!["put", "milk", "2", "3"],
        vec!["put", "", "2"],
        vec!["put", &too_long, "2"],
        vec!["del"],
        vec!["del", "a", "b"],
        vec!["del", ""],
        vec!["del", &too_long],
        vec!["get"],
        vec!["get", "a", "b"],
        vec!["get", ""],
        vec!["get", &too_long],
        vec!["scan", "a"],
        vec!["compact", "now"],
        vec!["load", "file"],
        vec!["list"],
        vec![""],
        vec!["PUT", "a", "1"],
        vec!["--help"],
    ];
    for there in [false, true] {
        if there {
            say(&dir, &["put", "milk", "2"]).is(0, "ok 1\n");
        }
        let before = picture(&room.0);
        for args in &wrong {
            let said = say(&dir, args);
            said.is(2, "");
            assert!(!said.err.is_empty(), "no message for {}", args.join(" "));
            assert!(picture(&room.0) == before, "something changed by {}", short(args.join(" ").as_bytes()));
        }
        assert_eq!(dir.exists(), there);
    }
    say(&dir, &["get", "milk"]).is(0, "2\n");
    say(&dir, &["put", "k", "v"]).is(0, "ok 2\n");
}

/// An empty name for the folder, and no words at all.
// rule: S7 v2
#[test]
fn s7_no_name_for_the_folder() {
    let room = Room::new();
    let runs: [&[&str]; 8] =
        [&[], &[""], &["", "put", "a", "1"], &["", "get", "a"], &["", "del", "a"], &["", "scan"], &["", "load"], &["", "compact"]];
    for args in runs {
        let mut c = Command::new(PROGRAM);
        c.args(args).current_dir(&room.0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let said = end_of(c.spawn().unwrap(), LONG);
        said.is(2, "");
        assert!(!said.err.is_empty());
        assert!(picture(&room.0).is_empty(), "{args:?} made something");
    }
}

/// The limits of the calls: a wrong change anywhere among others, and none of them is carried out.
// rule: S7 v2
#[test]
fn s7_the_calls_refuse_what_is_too_long() {
    let sim = Sim::new(1);
    let mut store = Store::open(sim.clone()).unwrap_or_else(|e| panic!("{e}"));
    let good = || Change::Put(b"a".to_vec(), b"1".to_vec());
    assert!(matches!(store.write(&[good()]), Ok(1)));
    let before = sim.files();
    let wrong = [
        Change::Put(Vec::new(), b"1".to_vec()),
        Change::Put(vec![1; 1025], b"1".to_vec()),
        Change::Put(b"b".to_vec(), vec![1; 1_000_001]),
        Change::Del(Vec::new()),
        Change::Del(vec![1; 1025]),
    ];
    for change in wrong {
        let all = [Change::Put(b"a".to_vec(), b"other".to_vec()), change, good()];
        assert!(matches!(store.write(&all), Err(Error::Limit(_))));
        assert_eq!(store.number(), 1);
        assert!(sim.files() == before, "the files changed");
    }
    assert!(matches!(store.get(&[]), Err(Error::Limit(_))));
    assert!(matches!(store.get(&[1; 1025]), Err(Error::Limit(_))));
    assert_eq!(store.get(b"a").unwrap_or_else(|e| panic!("{e}")), Some(b"1".to_vec()));
    // The longest ones are fine, and a refused write stops nothing.
    let longest = Change::Put(vec![7; 1024], vec![8; 1_000_000]);
    assert!(matches!(store.write(&[longest]), Ok(2)));
    let store = Store::open(sim).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(store.get(&[7; 1024]).unwrap_or_else(|e| panic!("{e}")).map(|v| v.len()), Some(1_000_000));
}

/// Criterion 5: looking, where there is nothing, something else, or a store.
// rule: S8 v1
#[test]
fn s8_looking_changes_nothing() {
    let room = Room::new();
    let dir = room.at("up/shop");
    let look = |dir: &Path| {
        let before = picture(&room.0);
        say(dir, &["get", "milk"]).is(1, "");
        say(dir, &["scan"]).is(0, "");
        assert!(picture(&room.0) == before, "looking changed something");
    };
    look(&dir);
    assert!(!room.at("up").exists());
    fs::create_dir_all(&dir).unwrap();
    look(&dir);
    fs::write(dir.join("other"), "mine").unwrap();
    look(&dir);
    say(&dir, &["put", "bread", "3"]).is(0, "ok 1\n");
    let times = |dir: &Path| -> Vec<_> {
        let mut all: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
        all.sort();
        all.push(dir.to_path_buf());
        all.iter().map(|p| fs::metadata(p).unwrap().modified().unwrap()).collect()
    };
    let (before, at) = (picture(&room.0), times(&dir));
    thread::sleep(Duration::from_millis(20));
    say(&dir, &["get", "milk"]).is(1, "");
    say(&dir, &["get", "bread"]).is(0, "3\n");
    say(&dir, &["scan"]).is(0, "bread\t3\n");
    assert!(picture(&room.0) == before && times(&dir) == at, "looking changed something");
    // Also when only the note is missing.
    fs::remove_file(dir.join("minikv.txt")).unwrap();
    let before = picture(&room.0);
    say(&dir, &["scan"]);
    say(&dir, &["get", "bread"]);
    assert!(picture(&room.0) == before, "looking changed something");
}

// rule: S8 v1
#[test]
fn s8_the_folder_is_a_file() {
    let room = Room::new();
    let dir = room.at("shop");
    fs::write(&dir, "a shopping list").unwrap();
    let commands: [&[&str]; 6] = [&["get", "a"], &["scan"], &["put", "a", "1"], &["del", "a"], &["compact"], &["load"]];
    for args in commands {
        let said = say(&dir, args);
        said.is(3, "");
        assert!(!said.err.is_empty());
        assert_eq!(fs::read(&dir).unwrap(), b"a shopping list");
        assert_eq!(picture(&room.0).len(), 1);
    }
}

// ================================================================ S9

/// Criterion 6.
// rule: S9 v1
#[test]
fn s9_ten_programs_in_a_new_folder() {
    for round in 0..3 {
        let room = Room::new();
        let dir = room.at(&format!("deep/shop{round}"));
        let hands: Vec<_> = (0..10)
            .map(|who| {
                let dir = dir.clone();
                thread::spawn(move || {
                    let mut numbers = Vec::new();
                    for i in 0..20 {
                        let said = say(&dir, &["put", &format!("{who}-{i}"), &format!("v{i}")]);
                        assert_eq!(said.code, 0, "{said:?}");
                        numbers.push(number_in(&said));
                    }
                    numbers
                })
            })
            .collect();
        let mut numbers: Vec<u64> = hands.into_iter().flat_map(|h| h.join().unwrap()).collect();
        numbers.sort();
        assert_eq!(numbers, (1..=200).collect::<Vec<u64>>());
        let map: Map = (0..10).flat_map(|w| (0..20).map(move |i| (format!("{w}-{i}").into_bytes(), format!("v{i}").into_bytes()))).collect();
        say(&dir, &["scan"]).is(0, as_scan(&map));
    }
}

/// Loads, puts, compacts and scans at the same time. Each number is given once, and nothing gets lost.
// rule: S9 v1
#[test]
fn s9_loads_and_compacts_at_the_same_time() {
    let room = Room::new();
    let dir = room.at("shop");
    say(&dir, &["put", "start", "0"]).is(0, "ok 1\n");
    let mut hands = Vec::new();
    for who in 0..4u64 {
        let dir = dir.clone();
        hands.push(thread::spawn(move || {
            let mut child = command(&dir, &["load"]).stdin(Stdio::piped()).spawn().unwrap();
            let mut stdin = child.stdin.take().unwrap();
            let feed = thread::spawn(move || {
                for i in 0..40u64 {
                    let mut lines = Vec::new();
                    for j in 0..10 {
                        lines.extend_from_slice(format!("put {who}:{} {}\n", j % 7, i * 10 + j).as_bytes());
                    }
                    stdin.write_all(&lines).unwrap();
                    thread::sleep(Duration::from_millis(2));
                }
            });
            let said = end_of(child, LONG);
            feed.join().unwrap();
            assert_eq!(said.code, 0, "{said:?}");
            let text = String::from_utf8(said.out).unwrap();
            let numbers: Vec<u64> = text.lines().map(|l| l.strip_prefix("ok ").unwrap().parse().unwrap()).collect();
            assert!(numbers.windows(2).all(|w| w[0] < w[1]), "the numbers of one load go up");
            assert_eq!(numbers.len(), 400);
            numbers
        }));
    }
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let others: Vec<_> = (0..2)
        .map(|what| {
            let (dir, done) = (dir.clone(), done.clone());
            thread::spawn(move || {
                while !done.load(Ordering::SeqCst) {
                    let said = say(&dir, &[["compact", "scan"][what]]);
                    assert_eq!((said.code, said.err.as_str()), (0, ""));
                    if what == 1 {
                        assert!(said.out.ends_with(b"start\t0\n"));
                    }
                    say(&dir, &["get", "start"]).is(0, "0\n");
                }
            })
        })
        .collect();
    let mut numbers: Vec<u64> = hands.into_iter().flat_map(|h| h.join().unwrap()).collect();
    done.store(true, Ordering::SeqCst);
    others.into_iter().for_each(|h| h.join().unwrap());
    numbers.sort();
    assert_eq!(numbers, (2..=1601).collect::<Vec<u64>>());
    let mut map: Map = (0..4u64)
        .flat_map(|w| (0..7u64).map(move |k| (w, k)))
        .map(|(w, k)| (format!("{w}:{k}").into_bytes(), (390 + if k < 3 { k + 7 } else { k }).to_string().into_bytes()))
        .collect();
    map.insert(b"start".to_vec(), b"0".to_vec());
    say(&dir, &["scan"]).is(0, as_scan(&map));
}

/// The program after it printed its first byte, which is taken away.
#[track_caller]
fn begun(mut child: Child) -> Child {
    let mut out = child.stdout.take().unwrap();
    let (tell, hear) = mpsc::channel();
    thread::spawn(move || {
        if out.read_exact(&mut [0]).is_ok() {
            let _ = tell.send(out);
        }
    });
    child.stdout = hear.recv_timeout(SOON).ok();
    assert!(child.stdout.is_some(), "it is held up, or prints nothing");
    child
}

/// Four programs that wait, and none of them is in the way.
// rule: S9 v1
#[test]
fn s9_whoever_waits_holds_up_nobody() {
    let room = Room::new();
    let dir = room.at("shop");
    let mut lines = Vec::new();
    let mut map = Map::new();
    for i in 0..400 {
        let (k, v) = (format!("k{i:03}"), format!("{i}").repeat(300));
        lines.extend_from_slice(format!("put {k} {v}\n").as_bytes());
        map.insert(k.into_bytes(), v.into_bytes());
    }
    let big = "b".repeat(1_000_000);
    lines.extend_from_slice(format!("put big {big}\n").as_bytes());
    map.insert(b"big".to_vec(), big.into_bytes());
    load(&dir, &lines).is(0, oks(1..=401));
    let before = as_scan(&map);
    // Nobody reads what these print.
    let scan = begun(command(&dir, &["scan"]).spawn().unwrap());
    let get = begun(command(&dir, &["get", "big"]).spawn().unwrap());
    // This one waits for its next line.
    let mut idle = command(&dir, &["load"]).stdin(Stdio::piped()).spawn().unwrap();
    let mut idle_in = idle.stdin.take().unwrap();
    let hear = lines_of(&mut idle);
    let answer = || hear.recv_timeout(SOON).expect("the load is held up");
    idle_in.write_all(b"put idle 1\n").unwrap();
    assert_eq!(answer(), "ok 402\n");
    thread::sleep(Duration::from_millis(500));
    let soon = SOON;
    let quick = |args: &[&str]| end_of(command(&dir, args).spawn().unwrap(), soon);
    quick(&["put", "k000", "new"]).is(0, "ok 403\n");
    quick(&["del", "k001"]).is(0, "ok 404\n");
    quick(&["get", "idle"]).is(0, "1\n");
    quick(&["compact"]).is(0, "ok 404\n");
    quick(&["put", "late", "1"]).is(0, "ok 405\n");
    // The idle one knows of all that when it goes on.
    idle_in.write_all(b"put idle 2\n").unwrap();
    assert_eq!(answer(), "ok 406\n");
    drop(idle_in);
    assert_eq!(code_of(&mut idle, soon), 0);
    // Those that waited show the store as it was when it was their turn.
    let seen = end_of(scan, soon);
    seen.is(0, &before[1..]);
    assert_eq!(seen.err, "");
    let seen = end_of(get, soon);
    assert_eq!((seen.code, seen.out.len()), (0, 1_000_000));
    map.insert(b"k000".to_vec(), b"new".to_vec());
    map.remove(&b"k001"[..]);
    map.insert(b"late".to_vec(), b"1".to_vec());
    map.insert(b"idle".to_vec(), b"2".to_vec());
    say(&dir, &["scan"]).is(0, as_scan(&map));
}

/// A load whose answers nobody reads.
// rule: S9 v1
#[test]
fn s9_a_load_that_nobody_reads() {
    let room = Room::new();
    let dir = room.at("shop");
    let mut child = command(&dir, &["load"]).stdin(Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let feed = thread::spawn(move || {
        let lines: String = (0..60_000).map(|i| format!("put a {i}\n")).collect();
        let _ = stdin.write_all(lines.as_bytes());
    });
    // Until it stands still.
    let size = || fs::metadata(dir.join("minikv.data")).map(|m| m.len()).unwrap_or(0);
    let (mut last, start) = (0, Instant::now());
    loop {
        thread::sleep(Duration::from_millis(1500));
        if size() == last && last > 0 {
            break;
        }
        last = size();
        assert!(start.elapsed() < LONG);
    }
    let quick = |args: &[&str]| end_of(command(&dir, args).spawn().unwrap(), Duration::from_secs(20));
    let mine = number_in(&quick(&["put", "b", "1"]));
    quick(&["get", "b"]).is(0, "1\n");
    let said = end_of(child, LONG);
    feed.join().unwrap();
    assert_eq!(said.code, 0, "{}", said.err);
    assert_eq!(said.out, oks((1..=60_001).filter(|n| *n != mine)));
    say(&dir, &["scan"]).is(0, "a\t59999\nb\t1\n");
}

/// The same by the calls: two stores on one disk.
// rule: S9 v1
#[test]
fn s9_refresh_catches_up() {
    let sim = Sim::new(11);
    let open = || Store::open(sim.clone()).unwrap_or_else(|e| panic!("{e}"));
    let mut both = [open(), open()];
    let mut dice = Dice(12);
    let mut sent: Vec<Change> = Vec::new();
    for step in 0..400 {
        let me = &mut both[dice.below(2)];
        me.refresh().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(me.number() as usize, sent.len(), "step {step}");
        assert!(holds(me).unwrap_or_else(|e| panic!("{e}")) == after(&sent), "step {step}");
        for _ in 0..dice.below(3) {
            if dice.one_in(6) {
                me.compact().unwrap_or_else(|e| panic!("{e}"));
            } else {
                let changes = some_changes(&mut dice);
                sent.extend(changes.iter().map(copy));
                assert_eq!(me.write(&changes).unwrap_or_else(|e| panic!("{e}")) as usize, sent.len(), "step {step}");
            }
        }
    }
}

// ================================================================ S10

/// With the release build, as the contract says.
// rule: S10 v1
#[test]
fn s10_a_hundred_thousand_keys() {
    let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let target = std::env::temp_dir().join(format!("minikv-hidden-release-{}", std::process::id()));
    let built = Command::new(env!("CARGO"))
        .args(["build", "--release", "-q", "-p", "minikv", "--target-dir"])
        .arg(&target)
        .current_dir(&top)
        .status()
        .unwrap();
    assert!(built.success());
    let program = target.join("release/minikv");
    let room = Room::new();
    let (dir, file) = (room.at("shop"), room.at("lines"));
    let mut lines = Vec::new();
    for i in 0..100_000u64 {
        lines.extend_from_slice(format!("put key-{:016} {i:0100}\n", i.wrapping_mul(7_919_111) % 1_000_003).as_bytes());
    }
    fs::write(&file, &lines).unwrap();
    let timed = |args: &[&str], within: u64| {
        let mut c = Command::new(&program);
        c.arg(&dir).args(args).stdin(fs::File::open(&file).unwrap()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let start = Instant::now();
        let said = end_of(c.spawn().unwrap(), Duration::from_secs(within + 30));
        let took = start.elapsed();
        assert!(took < Duration::from_secs(within), "{args:?} took {took:?}");
        assert_eq!((said.code, said.err.as_str()), (0, ""), "{args:?}");
        said.out
    };
    assert!(timed(&["load"], 300).ends_with(b"\nok 100000\n"));
    let scan = timed(&["scan"], 5);
    assert_eq!(scan.iter().filter(|b| **b == b'\n').count(), 100_000);
    assert_eq!(timed(&["get", "key-0000000000000000"], 5), format!("{:0100}\n", 0).into_bytes());
    assert_eq!(timed(&["put", "one", "more"], 5), b"ok 100001\n");
    assert_eq!(timed(&["del", "one"], 5), b"ok 100002\n");
    assert_eq!(timed(&["compact"], 5), b"ok 100002\n");
    assert!(timed(&["scan"], 5) == scan);
    let _ = fs::remove_dir_all(&target);
}

// ================================================================ S11

/// Whatever was done to the files: each command does what it would have done without that, or it says exit code 3 and changes nothing.
#[track_caller]
fn right_or_told(dir: &Path, args: &[&str], good: (i32, &[u8]), what: &str) -> bool {
    let before = picture(dir);
    let said = say(dir, args);
    if said.code == good.0 && said.out == good.1 && said.err.is_empty() {
        return true;
    }
    assert!(said.code == 3 && said.out.is_empty(), "{what}: {args:?} gave {said:?}");
    let file = if what == "the note" { "minikv.txt" } else { "minikv.data" };
    assert!(said.err.contains(file), "{what}: {args:?} doesn't name the file: {}", said.err);
    assert!(picture(dir) == before, "{what}: {args:?} changed a file");
    false
}

/// Does this for all numbers below `n`, on four threads, each with a copy of the store.
fn on_copies(from: &Path, n: usize, each: impl Fn(&Path, usize) + Sync) {
    let next = AtomicU64::new(0);
    let files = picture(from);
    thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                let room = Room::new();
                loop {
                    let i = next.fetch_add(1, Ordering::SeqCst) as usize;
                    if i >= n {
                        return;
                    }
                    let dir = room.at("shop");
                    let _ = fs::remove_dir_all(&dir);
                    fs::create_dir(&dir).unwrap();
                    for (path, bytes) in &files {
                        fs::write(dir.join(path.file_name().unwrap()), bytes.as_ref().unwrap()).unwrap();
                    }
                    each(&dir, i);
                }
            });
        }
    });
}

fn milk_and_bread(room: &Room) -> PathBuf {
    let dir = room.at("shop");
    say(&dir, &["put", "milk", "2"]).is(0, "ok 1\n");
    say(&dir, &["put", "bread", "3"]).is(0, "ok 2\n");
    dir
}

/// Criterion 7: any one byte.
// rule: S11 v2
#[test]
fn s11_any_one_byte_is_changed() {
    let room = Room::new();
    let dir = milk_and_bread(&room);
    let good = fs::read(dir.join("minikv.data")).unwrap();
    on_copies(&dir, good.len(), |dir, i| {
        let mut bad = good.clone();
        bad[i] ^= [1, 0xff, 0x80, 0x10][i % 4];
        fs::write(dir.join("minikv.data"), &bad).unwrap();
        let what = format!("byte {i}");
        right_or_told(dir, &["get", "milk"], (0, b"2\n"), &what);
        right_or_told(dir, &["scan"], (0, b"bread\t3\nmilk\t2\n"), &what);
        if (i + 8192).is_multiple_of(5) || i >= 8192 {
            let went = right_or_told(dir, &["put", "eggs", "6"], (0, b"ok 3\n"), &what);
            if went {
                say(dir, &["scan"]).is(0, "bread\t3\neggs\t6\nmilk\t2\n");
            }
        }
    });
}

/// Criterion 7: cut at any place, emptied, removed.
// rule: S11 v2
#[test]
fn s11_cut_emptied_or_removed() {
    let room = Room::new();
    let dir = milk_and_bread(&room);
    let good = fs::read(dir.join("minikv.data")).unwrap();
    on_copies(&dir, good.len() + 1, |dir, i| {
        let what = if i == good.len() { "removed".to_string() } else { format!("cut after {i} bytes") };
        if i == good.len() {
            fs::remove_file(dir.join("minikv.data")).unwrap();
        } else {
            fs::write(dir.join("minikv.data"), &good[..i]).unwrap();
        }
        right_or_told(dir, &["get", "milk"], (0, b"2\n"), &what);
        right_or_told(dir, &["get", "bread"], (0, b"3\n"), &what);
        if i % 9 == 0 || i > good.len() - 100 {
            right_or_told(dir, &["scan"], (0, b"bread\t3\nmilk\t2\n"), &what);
            right_or_told(dir, &["put", "eggs", "6"], (0, b"ok 3\n"), &what);
        }
    });
}

/// Every command, on a store that can't be read, and on one whose data file is gone.
// rule: S11 v2
#[test]
fn s11_every_command_tells() {
    let room = Room::new();
    let dir = milk_and_bread(&room);
    let good = fs::read(dir.join("minikv.data")).unwrap();
    let commands: [&[&str]; 7] =
        [&["get", "milk"], &["get", "none"], &["scan"], &["put", "a", "1"], &["del", "milk"], &["compact"], &["load"]];
    for what in 0..4 {
        match what {
            0 => fs::remove_file(dir.join("minikv.data")).unwrap(),
            1 => fs::write(dir.join("minikv.data"), b"").unwrap(),
            2 => fs::write(dir.join("minikv.data"), vec![0; good.len()]).unwrap(),
            _ => fs::write(dir.join("minikv.data"), b"something else, from another program\n").unwrap(),
        }
        let before = picture(&dir);
        for args in commands {
            let mut child = command(&dir, args).stdin(Stdio::piped()).spawn().unwrap();
            let _ = child.stdin.take().unwrap().write_all(b"put a 1\n");
            let said = end_of(child, LONG);
            said.is(3, "");
            assert!(said.err.contains("minikv.data"), "{args:?}: {}", said.err);
            assert!(picture(&dir) == before, "{args:?} changed something");
        }
        // Typed wrong stays typed wrong.
        say(&dir, &["put", "a"]).is(2, "");
    }
}

/// The small file for people: changed, emptied or removed, nothing wrong is said, and the next write makes a missing one again.
// rule: S11 v2
#[test]
fn s11_the_note_is_damaged() {
    let room = Room::new();
    let dir = milk_and_bread(&room);
    let note = dir.join("minikv.txt");
    let good = fs::read(&note).unwrap();
    assert!(!good.is_empty());
    let mut other = good.clone();
    other[0] ^= 1;
    for bad in [Vec::new(), other, b"\xff".to_vec()] {
        fs::write(&note, &bad).unwrap();
        right_or_told(&dir, &["get", "milk"], (0, b"2\n"), "the note");
        right_or_told(&dir, &["scan"], (0, b"bread\t3\nmilk\t2\n"), "the note");
    }
    fs::remove_file(&note).unwrap();
    say(&dir, &["get", "milk"]).is(0, "2\n");
    say(&dir, &["put", "eggs", "6"]).is(0, "ok 3\n");
    assert!(note.exists(), "the next write makes it again");
    fs::remove_file(dir.join("minikv.data")).unwrap();
    say(&dir, &["get", "milk"]).is(3, "");
}

fn a_life(seed: u64) -> (Sim, Vec<Change>) {
    let sim = Sim::new(seed);
    let mut store = Store::open(sim.clone()).unwrap_or_else(|e| panic!("{e}"));
    let mut dice = Dice(seed);
    let first = some_changes(&mut dice);
    let mut past = Past { sure: 0, sent: first.iter().map(copy).collect() };
    store.write(&first).unwrap_or_else(|e| panic!("{e}"));
    let steps = dice.below(6);
    assert!(work(&mut store, &mut past, &mut dice, steps, seed));
    (sim, past.sent)
}

fn told_or_same(files: &BTreeMap<String, Vec<u8>>, sent: &[Change], what: &str) {
    match Store::open(Sim::with(files)) {
        Err(Error::Damaged(text)) => assert!(text.contains("minikv.data"), "{what}: {text}"),
        Err(other) => panic!("{what}: {other}"),
        Ok(store) => {
            assert_eq!(store.number() as usize, sent.len(), "{what}: writes are missing, and nobody says so");
            match holds(&store) {
                Ok(map) => assert!(map == after(sent), "{what}: a wrong answer"),
                Err(Error::Damaged(_)) => {}
                Err(other) => panic!("{what}: {other}"),
            }
        }
    }
}

/// By the calls: one place, several places, and whole blocks, in stores of many shapes.
// rule: S11 v2
#[test]
fn s11_blocks_and_several_bytes_in_many_stores() {
    for seed in 0..40u64 {
        let (sim, sent) = a_life(seed);
        let files = sim.files();
        let good = &files["minikv.data"];
        let mut dice = Dice(seed + 1000);
        for case in 0..150 {
            let mut bad = good.clone();
            match case % 5 {
                0 => {
                    let at = dice.below(bad.len());
                    bad[at] = bad[at].wrapping_add(1 + dice.below(255) as u8);
                }
                1 => {
                    for _ in 0..2 + dice.below(4) {
                        let at = dice.below(bad.len());
                        bad[at] ^= 1 << dice.below(8);
                    }
                }
                2 => {
                    // A block that the disk lost.
                    let size = [512, 4096][dice.below(2)];
                    let at = dice.below(bad.len().div_ceil(size)) * size;
                    let end = (at + size).min(bad.len());
                    let with = [0, 0xff][dice.below(2)];
                    bad[at..end].fill(with);
                }
                3 => {
                    // One page in place of the other.
                    let (from, to) = [(0, 4096), (4096, 0)][dice.below(2)];
                    if good.len() >= 8192 {
                        bad.copy_within(from..from + 4096, to);
                    }
                }
                _ => {
                    if bad.len() > 8200 {
                        let at = 8192 + dice.below(bad.len() - 8192);
                        bad[at] ^= 0x40;
                    }
                }
            }
            let mut files = files.clone();
            files.insert("minikv.data".into(), bad);
            told_or_same(&files, &sent, &format!("seed {seed}, case {case}"));
        }
        for case in 0..60 {
            let mut files = files.clone();
            let len = if case < 40 && good.len() > 8192 { 8192 + dice.below(good.len() - 8192) } else { dice.below(good.len()) };
            files.insert("minikv.data".into(), good[..len].to_vec());
            told_or_same(&files, &sent, &format!("seed {seed}, cut after {len} of {}", good.len()));
        }
    }
}

/// A store that had power cuts and kills behind it, was written once more with an `ok`, and then gets damaged.
// rule: S11 v2
#[test]
fn s11_damage_after_a_hard_life() {
    for seed in 40_000..40_250u64 {
        let (sim, mut past) = story(seed, &[Trouble::Kill, Trouble::Power], 4);
        let mut store = looked_at(&sim, &mut past, seed).unwrap();
        let mut dice = Dice(seed);
        // With its ok, everything in the store counts.
        past.sent.push(Change::Put(b"z".to_vec(), b"1".to_vec()));
        store.write(&[Change::Put(b"z".to_vec(), b"1".to_vec())]).unwrap_or_else(|e| panic!("{e}"));
        let steps = dice.below(3);
        assert!(work(&mut store, &mut past, &mut dice, steps, seed));
        let files = sim.files();
        let good = &files["minikv.data"];
        for _ in 0..40 {
            let mut bad = good.clone();
            let at = if dice.one_in(3) { dice.below(good.len()) } else { (dice.below(2) * 4096 + dice.below(120)).min(good.len() - 1) };
            bad[at] ^= 1 << dice.below(8);
            let mut files = files.clone();
            files.insert("minikv.data".into(), bad);
            told_or_same(&files, &past.sent, &format!("seed {seed}, byte {at}"));
        }
    }
}

// ================================================================ S12

const LIMITED: &str = "trap '' XFSZ; ulimit -f";

/// Criterion 8, with a real limit: no file may get bigger than that.
// rule: S12 v2
#[test]
fn s12_no_room_for_a_put_or_a_compact() {
    let room = Room::new();
    let dir = room.at("shop");
    say(&dir, &["put", "milk", "2"]).is(0, "ok 1\n");
    let big = "x".repeat(120_000);
    for _ in 0..2 {
        // 60 blocks of 512 or 1024 bytes.
        let said = by_shell(&format!("{LIMITED} 60;"), "", &dir, &["put", "bread", &big]);
        said.is(3, "");
        assert!(!said.err.is_empty());
        let seen = say(&dir, &["get", "milk"]);
        seen.is(0, "2\n");
        assert_eq!(seen.err, "");
        say(&dir, &["get", "bread"]).is(1, "");
    }
    say(&dir, &["put", "bread", "3"]).is(0, "ok 2\n");
    say(&dir, &["scan"]).is(0, "bread\t3\nmilk\t2\n");
    let mut map = Map::from([(b"bread".to_vec(), b"3".to_vec()), (b"milk".to_vec(), b"2".to_vec())]);
    for i in 0..4u64 {
        say(&dir, &["put", &format!("big{i}"), &big]).is(0, oks([3 + i]));
        map.insert(format!("big{i}").into_bytes(), big.clone().into_bytes());
    }
    let said = by_shell(&format!("{LIMITED} 60;"), "", &dir, &["compact"]);
    said.is(3, "");
    assert!(!said.err.is_empty());
    say(&dir, &["scan"]).is(0, as_scan(&map));
    say(&dir, &["compact"]).is(0, "ok 6\n");
    say(&dir, &["scan"]).is(0, as_scan(&map));
    // A new store that finds no room.
    let none = room.at("none");
    by_shell(&format!("{LIMITED} 0;"), "", &none, &["put", "a", "1"]).is(3, "");
    say(&none, &["get", "a"]).is(1, "");
    say(&none, &["put", "a", "1"]).is(0, "ok 1\n");
}

/// Criterion 8 by the calls, with a disk that has no byte more than this.
// rule: S12 v2
#[test]
fn s12_a_full_disk_by_the_calls() {
    for seed in 0..60u64 {
        let (sim, sent) = a_life(seed + 300);
        let used = sim.0.borrow().used();
        let mut dice = Dice(seed);
        let mut past = Past { sure: sent.len(), sent };
        for _ in 0..4 {
            sim.0.borrow_mut().room = used + dice.below(300);
            let mut store = looked_at(&sim, &mut past, seed).expect("looking needs no room");
            let changes = [Change::Put(b"small".to_vec(), b"1".to_vec()), Change::Put(b"big".to_vec(), vec![5; 40_000])];
            past.sent.extend(changes.iter().map(copy));
            assert!(matches!(store.write(&changes), Err(Error::Io(_))), "seed {seed}: there is no room for that");
            assert!(store.write(&changes[..1]).is_err(), "seed {seed}: it refuses the rest");
            assert!(store.compact().is_err() && store.refresh().is_err(), "seed {seed}: it refuses the rest");
            drop(store);
            sim.stop(dice.one_in(2));
            let store = looked_at(&sim, &mut past, seed).expect("looking needs no room");
            assert!(store.get(b"big").unwrap_or_else(|e| panic!("{e}")).is_none(), "seed {seed}");
        }
        sim.0.borrow_mut().room = usize::MAX;
        let mut store = looked_at(&sim, &mut past, seed).unwrap();
        assert!(work(&mut store, &mut past, &mut dice, 3, seed), "seed {seed}: there is room again");
        drop(store);
        sim.stop(true);
        looked_at(&sim, &mut past, seed).unwrap();
    }
}

/// Calls that fail once, at any place, with kills and power cuts between them. What had its ok stays.
// rule: S12 v2
#[test]
fn s12_a_disk_that_refuses_at_any_call() {
    stories(1200, 50_000, &[Trouble::Refuse]);
    stories(1200, 60_000, &[Trouble::Refuse, Trouble::Refuse, Trouble::Kill, Trouble::Power]);
}

/// After an error the same store answers what it had, and takes no more writes.
// rule: S12 v2
#[test]
fn s12_no_ok_after_an_error() {
    for at in 0..40 {
        let (sim, sent) = a_life(900 + at);
        let mut store = Store::open(sim.clone()).unwrap_or_else(|e| panic!("{e}"));
        sim.plan(at, Trouble::Refuse);
        let one = [Change::Put(b"new".to_vec(), b"1".to_vec())];
        let mut ok = 0;
        let mut failed = false;
        for _ in 0..12 {
            match store.write(&one) {
                Ok(n) => {
                    assert!(!failed, "a write went well after one that failed");
                    ok += 1;
                    assert_eq!(n as usize, sent.len() + ok);
                }
                Err(_) => failed = true,
            }
        }
        if failed {
            assert!(store.compact().is_err() && store.refresh().is_err());
            assert!(store.number() as usize >= sent.len() + ok);
        }
        drop(store);
        sim.stop(true);
        let store = Store::open(sim).unwrap_or_else(|e| panic!("{e}"));
        assert!(store.number() as usize >= sent.len() + ok, "{ok} had their ok");
    }
}

/// Answers that can't be printed.
// rule: S12 v2
#[test]
fn s12_stdout_is_full_gone_or_closed() {
    let room = Room::new();
    let dir = room.at("shop");
    say(&dir, &["put", "milk", "2"]).is(0, "ok 1\n");
    for args in [&["get", "milk"][..], &["scan"], &["compact"]] {
        let said = by_shell("", ">/dev/full", &dir, args);
        said.is(3, "");
        assert!(!said.err.is_empty(), "{args:?}");
    }
    // A load stops by itself then, although more lines could come.
    let full = fs::File::options().write(true).open("/dev/full").unwrap();
    let mut child = command(&dir, &["load"]).stdin(Stdio::piped()).stdout(full).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"put bread 3\n").unwrap();
    assert_eq!(code_of(&mut child, Duration::from_secs(20)), 3);
    drop(stdin);
    let next = number_in(&say(&dir, &["put", "bread", "4"]));
    say(&dir, &["scan"]).is(0, "bread\t4\nmilk\t2\n");
    // The reader has gone.
    say(&dir, &["put", "big", &"b".repeat(120_000)]).is(0, oks([next + 1]));
    for args in [&["scan"][..], &["get", "big"]] {
        let mut child = command(&dir, args).spawn().unwrap();
        drop(child.stdout.take());
        assert_eq!(end_of(child, LONG).code, 3, "{args:?}");
    }
    // Closed before the start: as usual, and nobody sees it.
    for (args, code) in [(&["put", "eggs", "6"][..], 0), (&["get", "eggs"], 0), (&["get", "none"], 1), (&["put", "eggs"], 2)] {
        let said = by_shell("", ">&-", &dir, args);
        assert_eq!(said.code, code, "{args:?} {}", said.err);
        assert_eq!(said.err.is_empty(), code < 2, "{args:?} {}", said.err);
    }
    say(&dir, &["get", "eggs"]).is(0, "6\n");
}

// ================================================================ S13

// rule: S13 v2
#[test]
fn s13_nothing_else_is_printed() {
    let room = Room::new();
    let dir = room.at("shop");
    let quiet = |said: Said, code: i32, out: &str| {
        said.is(code, out);
        assert_eq!(said.err, "");
    };
    quiet(say(&dir, &["get", "a"]), 1, "");
    quiet(say(&dir, &["scan"]), 0, "");
    quiet(say(&dir, &["del", "a"]), 0, "ok 1\n");
    quiet(say(&dir, &["put", "a", "1"]), 0, "ok 2\n");
    quiet(say(&dir, &["get", "a"]), 0, "1\n");
    quiet(say(&dir, &["get", "b"]), 1, "");
    quiet(load(&dir, b"put b 2\ncompact\ndel b\n"), 0, "ok 3\nok 3\nok 4\n");
    quiet(load(&dir, b""), 0, "");
    quiet(say(&dir, &["compact"]), 0, "ok 4\n");
    quiet(say(&dir, &["scan"]), 0, "a\t1\n");
    // Killed at many moments, and nobody speaks of it.
    for i in 0..25u64 {
        let mut child = command(&dir, &["load"]).stdin(Stdio::piped()).spawn().unwrap();
        let mut stdin = child.stdin.take().unwrap();
        let feed = thread::spawn(move || {
            let _ = stdin.write_all("put c 3\nput d 4\ncompact\n".repeat(3000).as_bytes());
        });
        let mut out = child.stdout.take().unwrap();
        let drain = thread::spawn(move || {
            let _ = io::copy(&mut out, &mut io::sink());
        });
        thread::sleep(Duration::from_millis(i));
        child.kill().unwrap();
        child.wait().unwrap();
        feed.join().unwrap();
        drain.join().unwrap();
        quiet(say(&dir, &["get", "a"]), 0, "1\n");
    }
}

// rule: S13 v2
#[test]
fn s13_no_help_and_no_version() {
    let room = Room::new();
    for word in ["--help", "-h", "help", "--version", "-V", "version"] {
        for args in [&[word][..], &["shop", word]] {
            let mut c = Command::new(PROGRAM);
            c.args(args).current_dir(&room.0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
            let said = end_of(c.spawn().unwrap(), LONG);
            said.is(2, "");
            assert!(said.err.contains("put") && said.err.contains("scan"), "{args:?} doesn't say how to type it: {}", said.err);
            assert!(!said.err.contains('\x1b'), "no colors");
            assert!(picture(&room.0).is_empty());
        }
    }
}
