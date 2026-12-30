//! HUMAN PART, AI-SIMULATED. The hidden acceptance tests of issue 3, a batch that is all or nothing.
//!
//! Written from human/contracts/store.md and human/changes/0003-batch.md alone, before there was any code for them.
//! The name of each test starts with its rule. Only the standard library is used.
#![cfg(not(loom))]

use minikv::store::{Change, Disk, Error, Store, Write as Timed, MAX_SECONDS};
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

/// Where the clock of a test stands at first: some moment in 2027.
const NOON: u64 = 1_800_000_000_000;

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
    feed(dir, "load", lines)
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
    /// What the clock says. Only a test moves it.
    clock: u64,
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
            clock: NOON,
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
    fn wait(&self, millis: u64) {
        self.0.borrow_mut().clock += millis;
    }
    fn set_clock(&self, clock: u64) {
        self.0.borrow_mut().clock = clock;
    }
    fn clock(&self) -> u64 {
        self.0.borrow().clock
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
    fn now(&self) -> u64 {
        self.0.borrow().clock
    }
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

// ---------------------------------------------------------------- lives without a time, the same in both versions

fn fine<T>(result: Result<T, Error>) -> T {
    result.unwrap_or_else(|e| panic!("{e}"))
}

fn crc(before: u64, bytes: &[u8]) -> u64 {
    static TABLE: std::sync::OnceLock<Vec<u64>> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let step = |v: u64| if v & 1 == 1 { (v >> 1) ^ 0xc96c_5795_d787_0f42 } else { v >> 1 };
        (0..256).map(|b| (0..8).fold(b, |v, _| step(v))).collect()
    });
    !bytes.iter().fold(!before, |sum, b| (sum >> 8) ^ table[((sum ^ u64::from(*b)) & 255) as usize])
}

/// Reads a file as an earlier version does: the first one, or with `times` the one that knows keys that end, and when it is now.
/// Nothing if it would call the file damaged.
fn as_an_earlier_version(bytes: &[u8], times: Option<u64>) -> Option<(u64, Map)> {
    let number = |at: usize, len: usize| bytes[at..at + len].iter().rev().fold(0u64, |all, b| all << 8 | u64::from(*b));
    if bytes.len() < 8192 {
        return None;
    }
    let mut pages = vec![];
    for which in 0..2 {
        let at = which * 4096;
        let right = bytes[at..].starts_with(b"minikv 1")
            && bytes[at + 32] == which as u8
            && bytes[at + 33..at + 4088].iter().all(|b| *b == 0)
            && crc(0, &bytes[at..at + 4088]) == number(at + 4088, 8);
        pages.push(right.then(|| (number(at + 8, 8), number(at + 16, 8), number(at + 24, 8)))?);
    }
    let (count, end, last) = *pages.iter().max_by_key(|page| page.0)?;
    let (mut at, mut sum, mut map) = (8192, 0, Map::new());
    while at < bytes.len() {
        if at + 15 > bytes.len() {
            return None;
        }
        let (kind, key, value) = (bytes[at + 8] & 127, number(at + 9, 2) as usize, number(at + 11, 4) as usize);
        let head = if kind == 3 { 23 } else { 15 };
        let to = at + head + key + value;
        let fits = (1..=1024).contains(&key) && value <= 1_000_000 && (kind == 1 || kind == 2 && value == 0 || kind == 3 && times.is_some()) && to <= bytes.len();
        if !fits || crc(sum, &bytes[at + 8..to]) != number(at, 8) {
            return None;
        }
        sum = number(at, 8);
        let name = bytes[at + head..at + head + key].to_vec();
        match kind {
            3 if times.is_some_and(|now| number(at + 15, 8) <= now) => map.remove(&name),
            1 | 3 => map.insert(name, bytes[at + head + key..to].to_vec()),
            _ => map.remove(&name),
        };
        at = to;
    }
    (at as u64 == end && sum == last).then_some((count, map))
}

/// An earlier version can read these files and go on with them, and shows the same: the first one, or with `times` the one that
/// knows keys that end, and when it is now.
#[track_caller]
fn goes_on_before(files: &BTreeMap<String, Vec<u8>>, times: Option<u64>, what: &str) {
    assert_eq!(files.keys().map(String::as_str).collect::<Vec<_>>(), ["minikv.data", "minikv.txt"], "{what}");
    let (number, map) = as_an_earlier_version(&files["minikv.data"], times).unwrap_or_else(|| panic!("{what}: the version before calls it damaged"));
    let sim = Sim::with(files);
    sim.0.borrow_mut().clock = times.unwrap_or(sim.clock());
    let store = open(&sim);
    assert_eq!(number, store.number(), "{what}: the number");
    assert!(map == fine(holds(&store)), "{what}: the version before shows something else");
}

fn plain_changes(dice: &mut Dice) -> Vec<Change> {
    (0..1 + dice.below(4))
        .map(|_| {
            let key = vec![b'a' + dice.below(6) as u8; 1 + dice.below(3)];
            if dice.one_in(5) {
                return Change::Del(key);
            }
            let value = match dice.below(6) {
                0 => vec![],
                1 => b"see you ttl 5".to_vec(),
                2 => b" ttl 1".to_vec(),
                3 => vec![dice.next() as u8; 1 + dice.below(5000)],
                _ => format!("v{}", dice.below(1000)).into_bytes(),
            };
            Change::Put(key, value)
        })
        .collect()
}

/// Works on this disk without any time: writes, compacts, new starts.
fn plain_life(sim: &Sim, seed: u64, write: impl Fn(&mut Store<Sim>, &[Change]) -> Result<u64, Error>) {
    let mut dice = Dice(seed);
    let mut store = fine(Store::open(sim.clone()));
    for _ in 0..4 + seed % 20 {
        match dice.below(8) {
            0 => drop(fine(store.compact())),
            1 => store = fine(Store::open(sim.clone())),
            2 => fine(store.refresh()),
            _ => drop(fine(write(&mut store, &plain_changes(&mut dice)))),
        }
    }
}

const PLAIN_COMMANDS: [&[&str]; 14] = [
    &["put", "milk", "2"],
    &["put", "bread", "3"],
    &["load"],
    &["put", "milk", "see you ttl 5"],
    &["del", "bread"],
    &["put", "ttl", "ttl"],
    &["get", "milk"],
    &["load"],
    &["compact"],
    &["scan"],
    &["put", "empty", ""],
    &["load"],
    &["del", "never"],
    &["put", "last", " ttl 1000"],
];
const PLAIN_LINES: &[u8] = b"put a 1\nput b two words\ndel a\nput c ttl 5\nput d 1 ttl 5s\nput e 1 TTL 5\nput f x ttl \ncompact\nput g 1 ttl -5\nput h \nput h  5\n";

/// The files of a folder, by their names.
fn files_in(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let name = |path: &Path| path.file_name().unwrap().to_str().unwrap().to_string();
    picture(dir).iter().map(|(path, bytes)| (name(path), bytes.clone().unwrap())).collect()
}

/// The same commands as a person would type them, and after each of them an earlier version can go on.
fn plain_commands(dir: &Path) {
    for args in PLAIN_COMMANDS {
        let said = if args[0] == "load" { load(dir, PLAIN_LINES) } else { say(dir, args) };
        assert_eq!((said.code, said.err.as_str()), (0, ""), "{args:?}");
        goes_on_before(&files_in(dir), None, &format!("{args:?}"));
    }
}

/// The same with times: `write_timed`, compacts, new starts, and a clock that goes on.
fn timed_life(sim: &Sim, seed: u64) {
    let mut dice = Dice(seed + 77);
    let mut store = fine(Store::open(sim.clone()));
    for _ in 0..6 + seed % 15 {
        sim.0.borrow_mut().clock += [0, 700, 5000][dice.below(3)];
        match dice.below(8) {
            0 => drop(fine(store.compact())),
            1 => store = fine(Store::open(sim.clone())),
            2 => fine(store.refresh()),
            _ => {
                let changes = plain_changes(&mut dice).into_iter();
                let writes: Vec<Timed> = changes
                    .map(|change| match change {
                        Change::Put(k, v) if dice.one_in(2) => Timed::PutFor(k, v, 1 + dice.below(12) as u64),
                        other => Timed::Plain(other),
                    })
                    .collect();
                fine(store.write_timed(&writes));
            }
        }
    }
}

/// Files, the number of the last write, and what `scan` prints, as the version before says it.
#[allow(clippy::type_complexity)]
const OLD: &[(&[(&str, usize, &[(usize, &str)])], u64, &str)] = &[
    (&[("minikv.data", 8388, &[(0, "6d696e696b762031060000000000000087200000000000004a21853cd938146b"), (4088, "a64f7fecd991e5a36d696e696b7620310900000000000000c42000000000000085a206632e5a1ae701"), (8184, "f23ee0651ce4c42f7c1edbeac16afa6d010400010000006d696c6b321398122def9608650104000d0000006e6f746573656520796f752074746c203567e4afccd1fc26c1810300010000006f6c64315a394d82903ab2f8020300000000006f6c64a22a476bc8960175810400070000006d696c6b332074746c20314a21853cd938146b810500000000006272656164730bb56287f0d7e20101000100000061311b30f5c4e327ff68010400060000006d696c6b2074746c203785a206632e5a1ae7820400000000006e6f7465")]), ("minikv.new", 8241, &[(8192, "15f929825cac65cd0101000100000061316abb391ce45768c3010500000000006272656164595449fd701aa52001040006")]), ("minikv.txt", 161, &[(0, "5468697320666f6c6465722062656c6f6e677320746f207468652070726f6772616d206d696e696b762c207768696368206b65657073206b65797320616e642076616c75657320696e207468652066696c65206d696e696b762e646174612e20436f7079206f72206d6f7665207468652077686f6c6520666f6c6465722c20616e64206368616e6765206e6f7468696e6720696e2069742062792068616e642e0a")])], 9, "a\t1\nbread\t\nmilk\t ttl 7\n"),
    (&[("minikv.data", 8374, &[(0, "6d696e696b762031060000000000000087200000000000004a21853cd938146b"), (4088, "a64f7fecd991e5a36d696e696b76203105000000000000007320000000000000a22a476bc896017501"), (8184, "730fc27ab0a53afe7c1edbeac16afa6d010400010000006d696c6b321398122def9608650104000d0000006e6f746573656520796f752074746c203567e4afccd1fc26c1810300010000006f6c64315a394d82903ab2f8020300000000006f6c64a22a476bc8960175810400070000006d696c6b332074746c20314a21853cd938146b810500000000006272656164730bb56287f0d7e20101000100000061311b30f5c4e327ff68010400060000006d696c6b2074746c203785a206632e")]), ("minikv.txt", 161, &[(0, "5468697320666f6c6465722062656c6f6e677320746f207468652070726f6772616d206d696e696b762c207768696368206b65657073206b65797320616e642076616c75657320696e207468652066696c65206d696e696b762e646174612e20436f7079206f72206d6f7665207468652077686f6c6520666f6c6465722c20616e64206368616e6765206e6f7468696e6720696e2069742062792068616e642e0a")])], 8, "a\t1\nbread\t\nmilk\t ttl 7\nnote\tsee you ttl 5\n"),
    (&[("minikv.data", 8388, &[(0, "6d696e696b762031060000000000000087200000000000004a21853cd938146b"), (4088, "a64f7fecd991e5a36d696e696b7620310900000000000000c42000000000000085a206632e5a1ae701"), (8184, "f23ee0651ce4c42f7c1edbeac16afa6d010400010000006d696c6b321398122def9608650104000d0000006e6f746573656520796f752074746c203567e4afccd1fc26c1810300010000006f6c64315a394d82903ab2f8020300000000006f6c64a22a476bc8960175810400070000006d696c6b332074746c20314a21853cd938146b810500000000006272656164730bb56287f0d7e20101000100000061311b30f5c4e327ff68010400060000006d696c6b2074746c203785a206632e5a1ae7820400000000006e6f7465")]), ("minikv.new", 8254, &[(0, "6d696e696b76203109000000000000003e20000000000000595449fd701aa520"), (4088, "2f2a7841e56ec99f6d696e696b76203109000000000000003e20000000000000595449fd701aa52001"), (8184, "1c3960c02c84ee0115f929825cac65cd0101000100000061316abb391ce45768c3010500000000006272656164595449fd701aa520010400060000006d696c6b2074746c2037")]), ("minikv.txt", 161, &[(0, "5468697320666f6c6465722062656c6f6e677320746f207468652070726f6772616d206d696e696b762c207768696368206b65657073206b65797320616e642076616c75657320696e207468652066696c65206d696e696b762e646174612e20436f7079206f72206d6f7665207468652077686f6c6520666f6c6465722c20616e64206368616e6765206e6f7468696e6720696e2069742062792068616e642e0a")])], 9, "a\t1\nbread\t\nmilk\t ttl 7\n"),
    (&[("minikv.data", 8254, &[(0, "6d696e696b76203109000000000000003e20000000000000595449fd701aa520"), (4088, "2f2a7841e56ec99f6d696e696b76203109000000000000003e20000000000000595449fd701aa52001"), (8184, "1c3960c02c84ee0115f929825cac65cd0101000100000061316abb391ce45768c3010500000000006272656164595449fd701aa520010400060000006d696c6b2074746c2037")]), ("minikv.txt", 161, &[(0, "5468697320666f6c6465722062656c6f6e677320746f207468652070726f6772616d206d696e696b762c207768696368206b65657073206b65797320616e642076616c75657320696e207468652066696c65206d696e696b762e646174612e20436f7079206f72206d6f7665207468652077686f6c6520666f6c6465722c20616e64206368616e6765206e6f7468696e6720696e2069742062792068616e642e0a")])], 9, "a\t1\nbread\t\nmilk\t ttl 7\n"),
    (&[("minikv.data", 8388, &[(0, "6d696e696b762031060000000000000087200000000000004a21853cd938146b"), (4088, "a64f7fecd991e5a36d696e696b76203105000000000000007320000000000000a22a476bc896017501"), (8184, "730fc27ab0a53afe7c1edbeac16afa6d010400010000006d696c6b321398122def9608650104000d0000006e6f746573656520796f752074746c203567e4afccd1fc26c1810300010000006f6c64315a394d82903ab2f8020300000000006f6c64a22a476bc8960175810400070000006d696c6b332074746c20314a21853cd938146b810500000000006272656164730bb56287f0d7e20101000100000061311b30f5c4e327ff68010400060000006d696c6b2074746c203785a206632e5a1ae7820400000000006e6f7465")]), ("minikv.txt", 161, &[(0, "5468697320666f6c6465722062656c6f6e677320746f207468652070726f6772616d206d696e696b762c207768696368206b65657073206b65797320616e642076616c75657320696e207468652066696c65206d696e696b762e646174612e20436f7079206f72206d6f7665207468652077686f6c6520666f6c6465722c20616e64206368616e6765206e6f7468696e6720696e2069742062792068616e642e0a")])], 9, "a\t1\nbread\t\nmilk\t ttl 7\n"),
    (&[("minikv.data", 8388, &[(0, "6d696e696b762031060000000000000087200000000000004a21853cd938146b"), (4088, "a64f7fecd991e5a36d696e696b7620310900000000000000c42000000000000085a206632e5a1ae701"), (8184, "730fc27ab0a53afe7c1edbeac16afa6d010400010000006d696c6b321398122def9608650104000d0000006e6f746573656520796f752074746c203567e4afccd1fc26c1810300010000006f6c64315a394d82903ab2f8020300000000006f6c64a22a476bc8960175810400070000006d696c6b332074746c20314a21853cd938146b810500000000006272656164730bb56287f0d7e20101000100000061311b30f5c4e327ff68010400060000006d696c6b2074746c203785a206632e5a1ae7820400000000006e6f7465")]), ("minikv.txt", 161, &[(0, "5468697320666f6c6465722062656c6f6e677320746f207468652070726f6772616d206d696e696b762c207768696368206b65657073206b65797320616e642076616c75657320696e207468652066696c65206d696e696b762e646174612e20436f7079206f72206d6f7665207468652077686f6c6520666f6c6465722c20616e64206368616e6765206e6f7468696e6720696e2069742062792068616e642e0a")])], 9, "a\t1\nbread\t\nmilk\t ttl 7\n"),
    (&[("minikv.data", 8327, &[(0, "6d696e696b762031060000000000000087200000000000004a21853cd938146b"), (4088, "a64f7fecd991e5a36d696e696b76203105000000000000007320000000000000a22a476bc896017501"), (8184, "730fc27ab0a53afe7c1edbeac16afa6d010400010000006d696c6b321398122def9608650104000d0000006e6f746573656520796f752074746c203567e4afccd1fc26c1810300010000006f6c64315a394d82903ab2f8020300000000006f6c64a22a476bc8960175810400070000006d696c6b332074746c20314a21853cd938146b810500000000006272656164")]), ("minikv.txt", 161, &[(0, "5468697320666f6c6465722062656c6f6e677320746f207468652070726f6772616d206d696e696b762c207768696368206b65657073206b65797320616e642076616c75657320696e207468652066696c65206d696e696b762e646174612e20436f7079206f72206d6f7665207468652077686f6c6520666f6c6465722c20616e64206368616e6765206e6f7468696e6720696e2069742062792068616e642e0a")])], 6, "bread\t\nmilk\t3 ttl 1\nnote\tsee you ttl 5\n"),
    (&[("minikv.data", 8388, &[(0, "6d696e696b762031060000000000000087200000000000004a21853cd938146b"), (4088, "a64f7fecd991e5a36d696e696b7620310900000000000000c42000000000000085a206632e5a1ae701"), (8184, "f23ee0651ce4c42f7c1edbeac16afa6d010400010000006d696c6b321398122def9608650104000d0000006e6f746573656520796f752074746c203567e4afccd1fc26c1810300010000006f6c64315a394d82903ab2f8020300000000006f6c64a22a476bc8960175810400070000006d696c6b332074746c20314a21853cd938146b810500000000006272656164730bb56287f0d7e20101000100000061311b30f5c4e327ff68010400060000006d696c6b2074746c203785a206632e5a1ae7820400000000006e6f7465")]), ("minikv.new", 8254, &[(0, "6d696e696b76203109000000000000003e20000000000000595449fd701aa520"), (4088, "2f2a7841e56ec99f6d696e696b76203109000000000000003e20000000000000595449fd701aa52001"), (8192, "15f929825cac65cd0101000100000061316abb391ce45768c3010500000000006272656164595449fd701aa520010400060000006d696c6b2074746c2037")]), ("minikv.txt", 161, &[(0, "5468697320666f6c6465722062656c6f6e677320746f207468652070726f6772616d206d696e696b762c207768696368206b65657073206b65797320616e642076616c75657320696e207468652066696c65206d696e696b762e646174612e20436f7079206f72206d6f7665207468652077686f6c6520666f6c6465722c20616e64206368616e6765206e6f7468696e6720696e2069742062792068616e642e0a")])], 9, "a\t1\nbread\t\nmilk\t ttl 7\n"),
    (&[("minikv.data", 8388, &[(0, "6d696e696b762031060000000000000087200000000000004a21853cd938146b"), (4088, "a64f7fecd991e5a36d696e696b7620310900000000000000c42000000000000085a206632e5a1ae701"), (8184, "f23ee0651ce4c42f7c1edbeac16afa6d010400010000006d696c6b321398122def9608650104000d0000006e6f746573656520796f752074746c203567e4afccd1fc26c1810300010000006f6c64315a394d82903ab2f8020300000000006f6c64a22a476bc8960175810400070000006d696c6b332074746c20314a21853cd938146b810500000000006272656164730bb56287f0d7e20101000100000061311b30f5c4e327ff68010400060000006d696c6b2074746c203785a206632e5a1ae7820400000000006e6f7465")]), ("minikv.txt", 161, &[(0, "5468697320666f6c6465722062656c6f6e677320746f207468652070726f6772616d206d696e696b762c207768696368206b65657073206b65797320616e642076616c75657320696e207468652066696c65206d696e696b762e646174612e20436f7079206f72206d6f7665207468652077686f6c6520666f6c6465722c20616e64206368616e6765206e6f7468696e6720696e2069742062792068616e642e0a")])], 9, "a\t1\nbread\t\nmilk\t ttl 7\n"),
];

// Made by the second version.
/// Files of the second version, most of them killed in the middle of a write of five. Then as in `OLD`.
#[allow(clippy::type_complexity)]
const OLD_TIMED: &[(&[(&str, usize, &[(usize, &str)])], u64, &str)] = &[
    (&[("minikv.data", 8311, &[(0, "6d696e696b76203103000000000000004920000000000000ef1a08e3f7e104ff"), (4088, "95a84eadd0c59e226d696e696b7620310500000000000000772000000000000060e7d3bb4523410501"), (8184, "0fd2f6c3cf989dc17c1edbeac16afa6d010400010000006d696c6b32125f3067c5f5089803040007000000006001ed8b0200006e6f746573656520796f75ef1a08e3f7e104ff810300010000006f6c643154edd1e37d997a57020300000000006f6c6460e7d3bb4523410583040001000000006001ed8b0200006d696c6b33")]), ("minikv.txt", 161, &[(0, "5468697320666f6c6465722062656c6f6e677320746f207468652070726f6772616d206d696e696b762c207768696368206b65657073206b65797320616e642076616c75657320696e207468652066696c65206d696e696b762e646174612e20436f7079206f72206d6f7665207468652077686f6c6520666f6c6465722c20616e64206368616e6765206e6f7468696e6720696e2069742062792068616e642e0a")])], 5, "milk\t3\nnote\tsee you\n"),
    (&[("minikv.data", 8332, &[(0, "6d696e696b76203103000000000000004920000000000000ef1a08e3f7e104ff"), (4088, "95a84eadd0c59e226d696e696b7620310500000000000000772000000000000060e7d3bb4523410501"), (8184, "0fd2f6c3cf989dc17c1edbeac16afa6d010400010000006d696c6b32125f3067c5f5089803040007000000006001ed8b0200006e6f746573656520796f75ef1a08e3f7e104ff810300010000006f6c643154edd1e37d997a57020300000000006f6c6460e7d3bb4523410583040001000000006001ed8b0200006d696c6b33b7e8b47632895015010100010000006131710e9634")]), ("minikv.txt", 161, &[(0, "5468697320666f6c6465722062656c6f6e677320746f207468652070726f6772616d206d696e696b762c207768696368206b65657073206b65797320616e642076616c75657320696e207468652066696c65206d696e696b762e646174612e20436f7079206f72206d6f7665207468652077686f6c6520666f6c6465722c20616e64206368616e6765206e6f7468696e6720696e2069742062792068616e642e0a")])], 6, "a\t1\nmilk\t3\nnote\tsee you\n"),
    (&[("minikv.data", 8366, &[(0, "6d696e696b76203103000000000000004920000000000000ef1a08e3f7e104ff"), (4088, "95a84eadd0c59e226d696e696b7620310500000000000000772000000000000060e7d3bb4523410501"), (8184, "0fd2f6c3cf989dc17c1edbeac16afa6d010400010000006d696c6b32125f3067c5f5089803040007000000006001ed8b0200006e6f746573656520796f75ef1a08e3f7e104ff810300010000006f6c643154edd1e37d997a57020300000000006f6c6460e7d3bb4523410583040001000000006001ed8b0200006d696c6b33b7e8b47632895015010100010000006131710e963471f43f8c03010003000000006001ed8b0200006274776f18e068952639a8530104")]), ("minikv.txt", 161, &[(0, "5468697320666f6c6465722062656c6f6e677320746f207468652070726f6772616d206d696e696b762c207768696368206b65657073206b65797320616e642076616c75657320696e207468652066696c65206d696e696b762e646174612e20436f7079206f72206d6f7665207468652077686f6c6520666f6c6465722c20616e64206368616e6765206e6f7468696e6720696e2069742062792068616e642e0a")])], 7, "a\t1\nb\ttwo\nmilk\t3\nnote\tsee you\n"),
    (&[("minikv.data", 8380, &[(0, "6d696e696b76203103000000000000004920000000000000ef1a08e3f7e104ff"), (4088, "95a84eadd0c59e226d696e696b7620310500000000000000772000000000000060e7d3bb4523410501"), (8184, "0fd2f6c3cf989dc17c1edbeac16afa6d010400010000006d696c6b32125f3067c5f5089803040007000000006001ed8b0200006e6f746573656520796f75ef1a08e3f7e104ff810300010000006f6c643154edd1e37d997a57020300000000006f6c6460e7d3bb4523410583040001000000006001ed8b0200006d696c6b33b7e8b47632895015010100010000006131710e963471f43f8c03010003000000006001ed8b0200006274776f18e068952639a853010400010000006d696c6b34ee6a6d0d82")]), ("minikv.txt", 161, &[(0, "5468697320666f6c6465722062656c6f6e677320746f207468652070726f6772616d206d696e696b762c207768696368206b65657073206b65797320616e642076616c75657320696e207468652066696c65206d696e696b762e646174612e20436f7079206f72206d6f7665207468652077686f6c6520666f6c6465722c20616e64206368616e6765206e6f7468696e6720696e2069742062792068616e642e0a")])], 8, "a\t1\nb\ttwo\nmilk\t4\nnote\tsee you\n"),
    (&[("minikv.data", 8395, &[(0, "6d696e696b76203103000000000000004920000000000000ef1a08e3f7e104ff"), (4088, "95a84eadd0c59e226d696e696b7620310500000000000000772000000000000060e7d3bb4523410501"), (8184, "0fd2f6c3cf989dc17c1edbeac16afa6d010400010000006d696c6b32125f3067c5f5089803040007000000006001ed8b0200006e6f746573656520796f75ef1a08e3f7e104ff810300010000006f6c643154edd1e37d997a57020300000000006f6c6460e7d3bb4523410583040001000000006001ed8b0200006d696c6b33b7e8b47632895015010100010000006131710e963471f43f8c03010003000000006001ed8b0200006274776f18e068952639a853010400010000006d696c6b34ee6a6d0d82d7bd4f020400000000006e6f7465ac")]), ("minikv.txt", 161, &[(0, "5468697320666f6c6465722062656c6f6e677320746f207468652070726f6772616d206d696e696b762c207768696368206b65657073206b65797320616e642076616c75657320696e207468652066696c65206d696e696b762e646174612e20436f7079206f72206d6f7665207468652077686f6c6520666f6c6465722c20616e64206368616e6765206e6f7468696e6720696e2069742062792068616e642e0a")])], 9, "a\t1\nb\ttwo\nmilk\t4\n"),
    (&[("minikv.data", 8415, &[(0, "6d696e696b76203103000000000000004920000000000000ef1a08e3f7e104ff"), (4088, "95a84eadd0c59e226d696e696b7620310500000000000000772000000000000060e7d3bb4523410501"), (8184, "0fd2f6c3cf989dc17c1edbeac16afa6d010400010000006d696c6b32125f3067c5f5089803040007000000006001ed8b0200006e6f746573656520796f75ef1a08e3f7e104ff810300010000006f6c643154edd1e37d997a57020300000000006f6c6460e7d3bb4523410583040001000000006001ed8b0200006d696c6b33b7e8b47632895015010100010000006131710e963471f43f8c03010003000000006001ed8b0200006274776f18e068952639a853010400010000006d696c6b34ee6a6d0d82d7bd4f020400000000006e6f7465ac7f51ad396116fe8101000500000063782079207a")]), ("minikv.txt", 161, &[(0, "5468697320666f6c6465722062656c6f6e677320746f207468652070726f6772616d206d696e696b762c207768696368206b65657073206b65797320616e642076616c75657320696e207468652066696c65206d696e696b762e646174612e20436f7079206f72206d6f7665207468652077686f6c6520666f6c6465722c20616e64206368616e6765206e6f7468696e6720696e2069742062792068616e642e0a")])], 10, "a\t1\nb\ttwo\nc\tx y z\nmilk\t4\n"),
];

// ---------------------------------------------------------------- what a store has to hold, with times

/// A write that was sent, and when what it put ends. `value` is nothing for a `del`.
#[derive(Clone, Debug)]
struct Sent {
    key: Vec<u8>,
    value: Option<Vec<u8>>,
    seconds: Option<u64>,
    ends: Option<u64>,
}

fn put(key: &str, value: &str) -> Sent {
    Sent { key: key.into(), value: Some(value.into()), seconds: None, ends: None }
}

fn put_for(key: &str, value: &str, seconds: u64) -> Sent {
    Sent { seconds: Some(seconds), ..put(key, value) }
}

fn del(key: &str) -> Sent {
    Sent { key: key.into(), value: None, seconds: None, ends: None }
}

impl Sent {
    fn as_write(&self) -> Timed {
        match (&self.value, self.seconds) {
            (None, _) => Timed::Plain(Change::Del(self.key.clone())),
            (Some(v), None) => Timed::Plain(Change::Put(self.key.clone(), v.clone())),
            (Some(v), Some(s)) => Timed::PutFor(self.key.clone(), v.clone(), s),
        }
    }
}

/// What is there at this moment, after these writes.
fn after(sent: &[Sent], now: u64) -> Map {
    let mut last = BTreeMap::new();
    for one in sent {
        last.insert(&one.key, one);
    }
    let there = last.into_values().filter(|one| one.ends.is_none_or(|end| now < end));
    there.filter_map(|one| one.value.clone().map(|v| (one.key.clone(), v))).collect()
}

fn holds<D: Disk>(store: &Store<D>) -> Result<Map, Error> {
    let mut map = Map::new();
    for key in store.keys() {
        let value = store.get(&key)?.unwrap_or_else(|| panic!("a key without a value: {key:?}"));
        map.insert(key, value);
    }
    Ok(map)
}

fn open(sim: &Sim) -> Store<Sim> {
    fine(Store::open(sim.clone()))
}

fn say_to(store: &mut Store<Sim>, writes: &[Sent]) -> u64 {
    fine(store.write_timed(&writes.iter().map(Sent::as_write).collect::<Vec<_>>()))
}

fn map(pairs: &[(&str, &str)]) -> Map {
    pairs.iter().map(|(k, v)| (k.as_bytes().to_vec(), v.as_bytes().to_vec())).collect()
}

// ---------------------------------------------------------------- the real program and time

/// Nothing on stderr either.
#[track_caller]
fn quiet(said: &Said, code: i32, out: impl AsRef<[u8]>) {
    said.is(code, out);
    assert_eq!(said.err, "");
}

fn computer_clock() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64
}

/// The files that the program made, on a disk whose clock is as much later than now. So nobody has to wait.
fn later(dir: &Path, seconds: u64) -> Sim {
    let sim = Sim::with(&files_in(dir));
    sim.set_clock(computer_clock() + seconds * 1000);
    sim
}

/// The key was put just now, and is there for this long, give or take three seconds for a slow computer.
#[track_caller]
fn lasts(dir: &Path, key: &str, seconds: u64) {
    if seconds > 3 {
        assert!(fine(open(&later(dir, seconds - 3)).get(key.as_bytes())).is_some(), "{key} is gone too early");
    }
    assert!(fine(open(&later(dir, seconds + 1)).get(key.as_bytes())).is_none(), "{key} is there too long");
}

fn pause(millis: u64) {
    thread::sleep(Duration::from_millis(millis));
}

// ---------------------------------------------------------------- batches

/// `batch` with these lines on stdin.
#[track_caller]
fn batch(dir: &Path, lines: impl AsRef<[u8]>) -> Said {
    feed(dir, "batch", lines.as_ref())
}

#[track_caller]
fn feed(dir: &Path, what: &str, lines: &[u8]) -> Said {
    let mut child = command(dir, &[what]).stdin(Stdio::piped()).spawn().unwrap();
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

/// `batch` with these lines in a file, started by a shell that first sets a limit or says where stdout goes.
#[track_caller]
fn batch_by_shell(before: &str, after: &str, dir: &Path, lines: &Path) -> Said {
    let mut c = Command::new("sh");
    c.arg("-c").arg(format!("{before} exec \"$0\" \"$1\" batch {after}")).arg(PROGRAM).arg(dir);
    c.stdin(fs::File::open(lines).unwrap()).stdout(Stdio::piped()).stderr(Stdio::piped());
    end_of(c.spawn().unwrap(), LONG)
}

/// Whether the message has exactly this number in it somewhere, and not as a part of a longer one.
fn names(said: &Said, number: usize) -> bool {
    said.err.split(|c: char| !c.is_ascii_digit()).any(|word| word == number.to_string())
}

fn batch_to(store: &mut Store<Sim>, writes: &[Sent]) -> Result<u64, Error> {
    store.write_batch(&writes.iter().map(Sent::as_write).collect::<Vec<_>>())
}

/// These writes, as they are carried out at this moment.
fn at(writes: &[Sent], now: u64) -> Vec<Sent> {
    writes.iter().map(|one| Sent { ends: one.seconds.map(|s| now + s * 1000), ..one.clone() }).collect()
}

fn some_writes(dice: &mut Dice, n: usize) -> Vec<Sent> {
    (0..n)
        .map(|_| {
            let key = vec![b'a' + dice.below(4) as u8; 1 + dice.below(2)];
            if dice.one_in(4) {
                return Sent { key, value: None, seconds: None, ends: None };
            }
            let len = [0, 1, 1, 8, 9, 60, 700][dice.below(7)];
            let value = Some(vec![b'0' + dice.below(2) as u8; len]);
            Sent { key, value, seconds: [None, None, Some(1), Some(5), Some(1000)][dice.below(5)], ends: None }
        })
        .collect()
}

/// All writes that were ever sent, as far as they may still count.
#[derive(Default)]
struct Past {
    sent: Vec<Sent>,
    /// After how many writes the store may have been left: not in the middle of a batch.
    whole: BTreeSet<usize>,
    /// As many have to be there.
    sure: usize,
}

impl Past {
    fn send(&mut self, writes: Vec<Sent>, together: bool) {
        let before = self.sent.len();
        self.sent.extend(writes);
        let first = if together { self.sent.len() } else { before + 1 };
        self.whole.extend(first..=self.sent.len());
    }
}

/// Opens the store after some trouble and checks that it holds what the first M writes left, and no half of a batch.
/// `None` if the disk refused.
fn looked_at(sim: &Sim, past: &mut Past, seed: u64) -> Option<Store<Sim>> {
    let before = sim.files();
    let store = match Store::open(sim.clone()) {
        Ok(store) => store,
        Err(Error::Io(_)) => return None,
        Err(other) => panic!("seed {seed}: trouble is no damage, but: {other}"),
    };
    assert!(sim.files() == before, "seed {seed}: looking changed a file");
    let m = store.number() as usize;
    assert!(m >= past.sure, "seed {seed}: {} writes were sure, and only {m} are there", past.sure);
    assert!(m <= past.sent.len(), "seed {seed}: number {m}, but only {} writes were sent", past.sent.len());
    assert!(m == 0 || past.whole.contains(&m), "seed {seed}: number {m} is in the middle of a batch");
    past.sent.truncate(m);
    past.whole.split_off(&(m + 1));
    match holds(&store) {
        Ok(map) => assert!(map == after(&past.sent, sim.clock()), "seed {seed}: not what the first {m} writes left"),
        Err(Error::Io(_)) => return None,
        Err(other) => panic!("seed {seed}: trouble is no damage, but: {other}"),
    }
    Some(store)
}

/// Batches, other writes, waiting and compacts by chance until something stops it.
fn work(sim: &Sim, store: &mut Store<Sim>, past: &mut Past, dice: &mut Dice, steps: usize, seed: u64) -> bool {
    for _ in 0..steps {
        sim.wait([0, 1, 999, 1000, 4000][dice.below(5)]);
        let n = 1 + dice.below(4);
        let writes = some_writes(dice, n);
        let what = dice.below(9);
        let done = match what {
            0 => store.compact(),
            1 => store.refresh().map(|()| store.number()),
            2 | 3 => {
                past.send(at(&writes, sim.clock()), false);
                store.write_timed(&writes.iter().map(Sent::as_write).collect::<Vec<_>>())
            }
            _ => {
                past.send(at(&writes, sim.clock()), true);
                batch_to(store, &writes)
            }
        };
        match done {
            Ok(n) => {
                assert_eq!(n as usize, past.sent.len(), "seed {seed}: the number of a write that was answered");
                // A `refresh` (1) only looks. If the disk refused a sync before, what was shown can still vanish.
                if what != 1 || !sim.0.borrow().refused_a_sync {
                    past.sure = past.sent.len();
                }
            }
            Err(Error::Io(_)) => return false,
            Err(other) => panic!("seed {seed}: {other}"),
        }
        if let Ok(map) = holds(store) {
            assert!(map == after(&past.sent, sim.clock()), "seed {seed}: an open store shows something else");
        }
    }
    true
}

/// Long stories: work, trouble, a new start, again and again.
fn stories(count: u64, first: u64, troubles: &[Trouble]) {
    for seed in first..first + count {
        let sim = Sim::new(seed);
        let mut dice = Dice(seed ^ 0xABCD);
        let mut past = Past::default();
        for _ in 0..7 {
            let what = troubles[dice.below(troubles.len())];
            let far = [6, 25, 60][dice.below(3)];
            sim.plan(dice.below(far) as u64, what);
            if let Some(mut store) = looked_at(&sim, &mut past, seed) {
                // What was looked at was shown. It has to stay, unless the disk refused a sync.
                if !sim.0.borrow().refused_a_sync {
                    past.sure = past.sent.len();
                }
                let steps = 1 + dice.below(5);
                work(&sim, &mut store, &mut past, &mut dice, steps, seed);
            }
            sim.stop(what == Trouble::Power || dice.one_in(3));
        }
        let mut store = looked_at(&sim, &mut past, seed).expect("the disk works");
        assert!(work(&sim, &mut store, &mut past, &mut dice, 2, seed), "seed {seed}: nothing was in the way");
        drop(store);
        looked_at(&sim, &mut past, seed).expect("the disk works");
    }
}

/// Puts these files into a new folder.
#[allow(clippy::type_complexity)]
fn lay_down(dir: &Path, files: &[(&str, usize, &[(usize, &str)])]) {
    fs::create_dir(dir).unwrap();
    for (name, len, parts) in files {
        let mut bytes = vec![0; *len];
        for (at, hex) in *parts {
            for n in 0..hex.len() / 2 {
                bytes[at + n] = u8::from_str_radix(&hex[2 * n..2 * n + 2], 16).unwrap();
            }
        }
        fs::write(dir.join(name), bytes).unwrap();
    }
}

// ================================================================ S16

/// Criterion 1.
// rule: S16 v1, S3 v2, S13 v2
#[test]
fn s16_a_customer_moves() {
    let room = Room::new();
    let dir = room.at("shop");
    say(&dir, &["put", "old:7", "anna"]).is(0, "ok 1\n");
    quiet(&batch(&dir, "del old:7\nput new:7 anna\n"), 0, "ok 3\n");
    quiet(&say(&dir, &["scan"]), 0, "new:7\tanna\n");
    say(&dir, &["get", "old:7"]).is(1, "");
    say(&dir, &["put", "more", "1"]).is(0, "ok 4\n");
    // The same key more than once, one that was never there, and a time. The last line has no line feed.
    quiet(&batch(&dir, "put a 1\nput a 2\ndel never\nput b x ttl 1000"), 0, "ok 8\n");
    quiet(&say(&dir, &["scan"]), 0, "a\t2\nb\tx\nmore\t1\nnew:7\tanna\n");
    lasts(&dir, "b", 1000);
    // In a new folder, whose folders above are missing too.
    let deep = room.at("one/two/three");
    quiet(&batch(&deep, "put a 1\ndel a\nput a 3\n"), 0, "ok 3\n");
    quiet(&say(&deep, &["scan"]), 0, "a\t3\n");
}

/// Criterion 2, with the real program: killed at any moment, from the first line to the last sync.
// rule: S16 v1, S2 v1
#[test]
fn s16_killed_at_any_moment() {
    let room = Room::new();
    let value = "v".repeat(900);
    let lines: String = (0..1000).map(|i| if i % 4 == 3 { format!("del old-{i}\n") } else { format!("put new-{i} {value}\n") }).collect();
    let file = room.at("lines");
    fs::write(&file, &lines).unwrap();
    let first: String = (0..1000).map(|i| format!("put old-{i} {i}\n")).collect();
    let count = |dir: &Path| {
        let said = say(dir, &["scan"]);
        quiet(&said, 0, &said.out);
        let text = String::from_utf8(said.out).unwrap();
        (text.lines().filter(|l| l.starts_with("old-")).count(), text.lines().filter(|l| l.starts_with("new-")).count())
    };
    let start = |dir: &Path| command(dir, &["batch"]).stdin(fs::File::open(&file).unwrap()).spawn().unwrap();
    let whole = room.at("whole");
    load(&whole, first.as_bytes()).is(0, oks(1..=1000));
    let begun = Instant::now();
    end_of(start(&whole), LONG).is(0, "ok 2000\n");
    let takes = begun.elapsed();
    assert_eq!(count(&whole), (750, 750));
    for round in 0..40u32 {
        let dir = room.at(&format!("shop{round}"));
        fs::create_dir(&dir).unwrap();
        load(&dir, first.as_bytes()).is(0, oks(1..=1000));
        let mut child = start(&dir);
        thread::sleep(takes * round / 36);
        let _ = child.kill();
        let said = end_of(child, LONG);
        let found = count(&dir);
        let all = found == (750, 750);
        assert!(all || found == (1000, 0), "a part of it: {found:?}");
        assert!(all || said.out.is_empty(), "it said ok");
        quiet(&say(&dir, &["put", "next", "1"]), 0, if all { "ok 2001\n" } else { "ok 1001\n" });
        assert_eq!(count(&dir), found);
        fs::remove_dir_all(&dir).unwrap();
    }
}

/// Criterion 2, on a simulated disk: stopped at every call, for batches of all sizes, on new stores and on others.
// rule: S16 v1, S2 v1, S12 v2
#[test]
fn s16_stopped_at_every_call() {
    for (size, before) in [1, 2, 3, 40].into_iter().flat_map(|size| [0, 1, 2, 3].map(|before| (size, before))) {
        let mut writes = vec![put("a", "2"), put_for("b", "3", 50), del("c"), put("a", "4")];
        writes.extend((0..36).map(|i| put(&format!("k{i}"), "x")));
        writes.truncate(size);
        for (what, power, at_call) in (0..45).flat_map(|call| {
            [(Trouble::Kill, false, call), (Trouble::Kill, true, call), (Trouble::Power, true, call), (Trouble::Refuse, false, call), (Trouble::Refuse, true, call)]
        }) {
            let sim = Sim::new(at_call * 7 + size as u64);
            let mut past = Past::default();
            for n in 0..before {
                let some = [put("a", "old"), put("c", "1"), put_for("z", "9", 3)];
                past.send(at(&some, sim.clock()), n == 1);
                let mut store = open(&sim);
                assert_eq!(if n == 1 { fine(batch_to(&mut store, &some)) } else { say_to(&mut store, &some) }, 3 * (n + 1));
            }
            past.sure = past.sent.len();
            past.send(at(&writes, sim.clock()), true);
            sim.plan(at_call, what);
            let answered = Store::open(sim.clone()).and_then(|mut store| batch_to(&mut store, &writes));
            sim.stop(power);
            match answered {
                Ok(n) => {
                    assert_eq!(n as usize, past.sent.len());
                    past.sure = past.sent.len();
                }
                Err(Error::Io(_)) => {}
                Err(other) => panic!("{other}"),
            }
            // Only a name for the messages.
            let what = size as u64 * 100_000 + before * 1000 + at_call;
            let mut store = looked_at(&sim, &mut past, what).expect("the disk works");
            // What was shown stays, and the numbers go on from there.
            past.sure = past.sent.len();
            sim.stop(true);
            let next = [put("next", "1"), del("a")];
            past.send(at(&next, sim.clock()), true);
            assert_eq!(fine(batch_to(&mut store, &next)) as usize, past.sent.len());
            past.sure = past.sent.len();
            sim.stop(true);
            looked_at(&sim, &mut past, what).expect("the disk works");
        }
    }
}

// rule: S16 v1, S1 v3, S2 v1
#[test]
fn s16_stories_with_kills_and_power_cuts() {
    stories(1500, 0, &[Trouble::Kill, Trouble::Power]);
}

// rule: S16 v1, S12 v2
#[test]
fn s16_stories_with_a_disk_that_refuses() {
    stories(1200, 10_000, &[Trouble::Refuse, Trouble::Refuse, Trouble::Kill, Trouble::Power]);
}

/// Criterion 6, and a `load` that looks and writes in between.
// rule: S16 v1, S9 v1
#[test]
fn s16_a_scan_never_finds_both_or_none() {
    let room = Room::new();
    let dir = room.at("shop");
    say(&dir, &["put", "a", "anna"]).is(0, "ok 1\n");
    let end = Instant::now() + Duration::from_secs(4);
    thread::scope(|s| {
        s.spawn(|| {
            let mut n = 0u64;
            while Instant::now() < end {
                let (from, to) = if n.is_multiple_of(2) { ("a", "b") } else { ("b", "a") };
                let said = batch(&dir, format!("del {from}\nput {to} anna\n"));
                assert_eq!((said.code, said.err.as_str()), (0, ""));
                n += 1;
                if n.is_multiple_of(10) {
                    assert_eq!(say(&dir, &["compact"]).code, 0);
                }
            }
            assert!(n > 5);
        });
        for who in 0..3 {
            let dir = &dir;
            s.spawn(move || {
                let mut seen = BTreeSet::new();
                while Instant::now() < end {
                    let said = say(dir, &["scan"]);
                    assert_eq!((said.code, said.err.as_str()), (0, ""));
                    let text = String::from_utf8(said.out).unwrap();
                    let found: Vec<&str> = text.lines().filter(|l| !l.starts_with("other")).collect();
                    assert!(found == ["a\tanna"] || found == ["b\tanna"], "{found:?}");
                    seen.insert(text);
                    if who == 0 {
                        assert_eq!(load(dir, b"put other 1\nput other 2\n").code, 0);
                    }
                }
                assert!(seen.len() > 1, "nothing moved");
            });
        }
    });
}

/// Criterion 7, with a real limit for the size of a file, and by the calls with every size.
// rule: S16 v1, S12 v2
#[test]
fn s16_no_room_for_all_of_it() {
    let room = Room::new();
    let (dir, file) = (room.at("shop"), room.at("lines"));
    say(&dir, &["put", "milk", "2"]).is(0, "ok 1\n");
    let big = "x".repeat(30_000);
    fs::write(&file, format!("del milk\nput a {big}\nput b {big}\nput c {big}\nput d {big}\n")).unwrap();
    for _ in 0..2 {
        // 60 blocks of 512 or 1024 bytes, so there is room for some of the lines.
        let said = batch_by_shell("trap '' XFSZ; ulimit -f 60;", "", &dir, &file);
        said.is(3, "");
        assert!(!said.err.is_empty());
        quiet(&say(&dir, &["scan"]), 0, "milk\t2\n");
    }
    quiet(&batch_by_shell("", "", &dir, &file), 0, "ok 6\n");
    assert_eq!(fine(open(&later(&dir, 0)).get(b"d")).unwrap().len(), 30_000);
    say(&dir, &["get", "milk"]).is(1, "");
    let writes: Vec<Sent> = (0..5).map(|i| put(&format!("k{i}"), &"y".repeat(50))).chain([del("keep")]).collect();
    let mut refused = 0;
    for more in (0..700).step_by(7) {
        let sim = Sim::new(more as u64);
        let mut store = open(&sim);
        say_to(&mut store, &[put("keep", "1")]);
        sim.0.borrow_mut().room = sim.files().values().map(Vec::len).sum::<usize>() + more;
        let result = batch_to(&mut store, &writes);
        if result.is_ok() {
            continue;
        }
        refused += 1;
        assert!(matches!(result, Err(Error::Io(_))));
        assert_eq!(fine(holds(&open(&sim))), map(&[("keep", "1")]), "room for {more} more bytes");
        sim.0.borrow_mut().room = usize::MAX;
        assert_eq!(fine(batch_to(&mut open(&sim), &writes)), 7);
        assert_eq!(open(&sim).keys().len(), 5);
    }
    assert!(refused > 20);
}

/// If only the `ok` can't be written, all of it is there.
// rule: S16 v1, S12 v2
#[test]
fn s16_an_ok_that_nobody_gets() {
    let room = Room::new();
    let (dir, file) = (room.at("shop"), room.at("lines"));
    fs::write(&file, "put a 1\nput b 2\n").unwrap();
    let said = batch_by_shell("", ">/dev/full", &dir, &file);
    said.is(3, "");
    assert!(!said.err.is_empty());
    quiet(&say(&dir, &["scan"]), 0, "a\t1\nb\t2\n");
    // Closed before the start: as usual.
    fs::write(&file, "del a\nput c 3\n").unwrap();
    quiet(&batch_by_shell("", ">&-", &dir, &file), 0, "");
    quiet(&say(&dir, &["scan"]), 0, "b\t2\nc\t3\n");
    say(&dir, &["put", "d", "4"]).is(0, "ok 5\n");
}

/// All times of a batch count from the same moment, and that is after stdin has ended.
// rule: S16 v1, S17 v1, S14 v1
#[test]
fn s16_the_times_begin_together() {
    let room = Room::new();
    let dir = room.at("shop");
    let mut child = command(&dir, &["batch"]).stdin(Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"put first x ttl 2\n").unwrap();
    pause(2300);
    let lines: String = (0..2000).map(|i| format!("put k{i} {i} ttl 100\n")).collect();
    stdin.write_all(lines.as_bytes()).unwrap();
    pause(300);
    drop(stdin);
    quiet(&end_of(child, LONG), 0, "ok 2001\n");
    quiet(&say(&dir, &["get", "first"]), 0, "x\n");
    lasts(&dir, "first", 2);
    // The moment at which they end, to the millisecond.
    let sim = later(&dir, 0);
    let there = |clock: u64| {
        sim.set_clock(clock);
        open(&sim).keys().len()
    };
    let (mut low, mut high) = (sim.clock() + 90_000, sim.clock() + 100_001);
    assert_eq!((there(low), there(high)), (2000, 0));
    while high - low > 1 {
        let middle = (low + high) / 2;
        match there(middle) {
            2000 => low = middle,
            0 => high = middle,
            some => panic!("{some} of 2000 are there"),
        }
    }
}

/// By the calls: numbers, limits, the empty batch, and what goes on after an error.
// rule: S16 v1, S3 v2, S7 v2
#[test]
fn s16_the_calls() {
    let sim = Sim::new(1);
    let mut store = open(&sim);
    assert_eq!(fine(store.write_batch(&[])), 0);
    assert!(sim.files().is_empty(), "nothing changes");
    assert_eq!(fine(batch_to(&mut store, &[put("a", "1"), put("a", "2"), del("a"), del("b")])), 4);
    assert_eq!(fine(holds(&store)), Map::new());
    assert_eq!(fine(batch_to(&mut store, &[put("a", "1"), put_for("b", "2", 5), put("c", "3"), del("c")])), 8);
    assert_eq!(fine(holds(&store)), map(&[("a", "1"), ("b", "2")]));
    let files = sim.files();
    assert_eq!(fine(store.write_batch(&[])), 8);
    assert!(sim.files() == files, "nothing changes");
    let long = |n: usize| "x".repeat(n);
    for wrong in [put("", "1"), put(&long(1025), "1"), put("a", &long(1_000_001)), del(""), put_for("a", "1", 0), put_for("a", "1", MAX_SECONDS + 1)] {
        for all in [vec![wrong.clone()], vec![put("x", "1"), wrong.clone()], vec![wrong.clone(), put("x", "1")]] {
            assert!(matches!(batch_to(&mut store, &all), Err(Error::Limit(_))));
            assert!(sim.files() == files);
            assert_eq!((store.number(), store.keys().len()), (8, 2));
        }
    }
    // Another one, opened before, catches up with all of it.
    let mut other = open(&sim);
    sim.wait(5000);
    assert_eq!(fine(batch_to(&mut store, &[put("d", "4"), del("a")])), 10);
    assert_eq!(fine(holds(&store)), map(&[("d", "4")]), "a batch looks at the clock");
    assert_eq!(fine(holds(&other)), map(&[("a", "1"), ("b", "2")]));
    fine(other.refresh());
    assert_eq!((other.number(), fine(holds(&other))), (10, map(&[("d", "4")])));
    // After an error this store refuses everything else but looking.
    sim.plan(0, Trouble::Refuse);
    assert!(matches!(batch_to(&mut store, &[put("e", "5"), put("f", "6")]), Err(Error::Io(_))));
    sim.stop(false);
    assert!(matches!(batch_to(&mut store, &[put("e", "5")]), Err(Error::Io(_))));
    assert!(matches!(store.write(&[Change::Del(b"d".to_vec())]), Err(Error::Io(_))));
    assert_eq!(fine(holds(&store)), map(&[("d", "4")]));
}

/// After a compact nothing in the file says that there was a batch, and the times are as they were.
// rule: S6 v1, S16 v1
#[test]
fn s6_a_compact_after_a_batch() {
    let (one, two) = (Sim::new(1), Sim::new(2));
    let writes: Vec<Sent> = (0..300).map(|i| if i % 3 == 0 { put_for(&format!("{}", i % 100), "v", 50) } else { put(&format!("{}", i % 100), &format!("{i}")) }).collect();
    let mut store = open(&one);
    assert_eq!(fine(batch_to(&mut store, &writes)), 300);
    assert_eq!(fine(store.compact()), 300);
    for one in &writes {
        say_to(&mut open(&two), std::slice::from_ref(one));
    }
    fine(open(&two).compact());
    assert!(one.files() == two.files());
    let size: usize = one.files().values().map(Vec::len).sum();
    assert!(size <= 10_000 + 100 * (2 + 3 + 32));
    let sent = at(&writes, NOON);
    for clock in [NOON, NOON + 49_999, NOON + 50_000] {
        one.set_clock(clock);
        assert!(fine(holds(&open(&one))) == after(&sent, clock));
    }
}

// ================================================================ S17

/// Criterion 3: whatever is wrong, wherever it stands, nothing happens, and the message says where.
// rule: S17 v1, S7 v2
#[test]
fn s17_one_wrong_line_and_nothing_happens() {
    let room = Room::new();
    let (none, dir) = (room.at("above/shop"), room.at("shop"));
    say(&dir, &["put", "a", "0"]).is(0, "ok 1\n");
    let before = picture(&room.0);
    for lines in ["put a 1\nputt b 2\nput c 3\n", "put a 1\ncompact\n", "put a 1\n\n", "put a 1\n\nput b 2\n", "put a 1\ncompact"] {
        for dir in [&none, &dir] {
            let said = batch(dir, lines);
            said.is(2, "");
            assert!(names(&said, 2), "{lines:?}: {}", said.err);
        }
        assert!(picture(&room.0) == before, "{lines:?}");
    }
    let (long, big) = (format!("put {} 1", "k".repeat(1025)), format!("put a {}", "v".repeat(1_000_001)));
    let wrong = [
        "", " ", "compact", "compact ", "put", "put ", "put b", "put  1", "put  1 ttl 5", "del", "del ", "del a b", "del a ", " del a", "get a", "scan", "batch", "load",
        "PUT b 1", "putt b 1", "put\tb\t1", "put b 1 ttl 0", "put b 1 ttl 1000000001", "put b 1 ttl 18446744073709551617", "del a ttl 5", "ok 1", "#", "\r", &long, &big,
    ];
    for (n, line) in wrong.iter().enumerate() {
        for (place, behind) in [(1, 3), (43, 0), (777, 100)] {
            let right = |from: usize, n: usize| (from..from + n).map(|i| format!("put k{i} 1\n")).collect::<String>();
            // A second wrong line comes later. Only the first one is named.
            let mut lines = format!("{}{line}\n{}putt second 1\n", right(0, place - 1), right(place, behind));
            if behind == 0 {
                lines = format!("{}{line}", right(0, place - 1));
                if line.is_empty() {
                    lines.push('\n');
                }
            }
            let said = batch(if n % 2 == 0 { &none } else { &dir }, &lines);
            said.is(2, "");
            assert!(names(&said, place), "{line:?} in line {place}: {}", short(said.err.as_bytes()));
            assert!(!names(&said, place + behind + 1) || behind == 0, "{line:?}: {}", short(said.err.as_bytes()));
        }
        assert!(picture(&room.0) == before, "{line:?}");
    }
    quiet(&batch(&dir, "put a 1\ndel b"), 0, "ok 3\n");
}

/// Criterion 4.
// rule: S17 v1
#[test]
fn s17_how_much_fits() {
    let room = Room::new();
    let dir = room.at("shop");
    // 1000 lines of 1000 bytes, line feeds and all.
    let lines: String = (0..1000).map(|i| format!("put key-{i:04} {i:0986}\n")).collect();
    assert_eq!(lines.len(), 1_000_000);
    quiet(&batch(&dir, &lines), 0, "ok 1000\n");
    let good: Map = (0..1000).map(|i| (format!("key-{i:04}").into_bytes(), format!("{i:0986}").into_bytes())).collect();
    quiet(&say(&dir, &["scan"]), 0, as_scan(&good));
    // Two lines can have as many bytes too.
    let two = room.at("two");
    let value = "v".repeat(499_992);
    let lines = format!("put a {value}\nput b {value}\n");
    assert!(lines.len() <= 1_000_000);
    quiet(&batch(&two, &lines), 0, "ok 2\n");
    let before = picture(&room.0);
    let too_many = "put a 1\n".repeat(100_001);
    let too_big = format!("put a {}\n", "v".repeat(1_000_000)).repeat(100);
    assert!(too_big.len() > 100_000_000);
    let without_end = format!("put a 1 ttl {}", "0".repeat(100_000_001));
    for lines in [&too_many, &too_big, &without_end] {
        for dir in [&dir, &room.at("none")] {
            let said = batch(dir, lines);
            said.is(2, "");
            assert!(!said.err.is_empty());
        }
        assert!(picture(&room.0) == before);
    }
}

/// Criterion 5: until stdin ends, nothing is there, no folder is made, and nobody waits.
// rule: S17 v1, S9 v1
#[test]
fn s17_nothing_before_stdin_has_ended() {
    let room = Room::new();
    let dir = room.at("shop");
    let mut child = command(&dir, &["batch"]).stdin(Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"put a 1\nput b 2\n").unwrap();
    pause(300);
    assert!(picture(&room.0).is_empty(), "it made something before it began");
    let start = Instant::now();
    quiet(&say(&dir, &["put", "c", "3"]), 0, "ok 1\n");
    quiet(&say(&dir, &["scan"]), 0, "c\t3\n");
    say(&dir, &["compact"]).is(0, "ok 1\n");
    assert!(start.elapsed() < Duration::from_secs(5), "somebody had to wait");
    assert!(child.try_wait().unwrap().is_none());
    drop(stdin);
    quiet(&end_of(child, LONG), 0, "ok 3\n");
    quiet(&say(&dir, &["scan"]), 0, "a\t1\nb\t2\nc\t3\n");
    // Killed while it waits: nothing.
    let mut child = command(&dir, &["batch"]).stdin(Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"del a\ndel b\n").unwrap();
    pause(200);
    let before = picture(&room.0);
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(picture(&room.0) == before);
    quiet(&say(&dir, &["scan"]), 0, "a\t1\nb\t2\nc\t3\n");
    // A command that is typed wrong doesn't wait for stdin.
    let mut child = command(&dir, &["batch", "more"]).stdin(Stdio::piped()).spawn().unwrap();
    let stdin = child.stdin.take().unwrap();
    assert_eq!(code_of(&mut child, SOON), 2);
    drop(stdin);
}

/// No line at all, and a stdin that can't be read.
// rule: S17 v1
#[test]
fn s17_no_lines() {
    let room = Room::new();
    let dir = room.at("shop");
    quiet(&batch(&dir, ""), 0, "ok 0\n");
    say(&dir, &["scan"]).is(0, "");
    say(&dir, &["put", "a", "1"]).is(0, "ok 1\n");
    quiet(&batch(&dir, ""), 0, "ok 1\n");
    quiet(&batch(&dir, "del a\nput a 2"), 0, "ok 3\n");
    quiet(&batch(&dir, ""), 0, "ok 3\n");
    say(&dir, &["scan"]).is(0, "a\t2\n");
    let before = picture(&room.0);
    for dir in [&dir, &room.at("none")] {
        // To read a folder like a file is an error.
        let child = command(dir, &["batch"]).stdin(fs::File::open(&room.0).unwrap()).spawn().unwrap();
        let said = end_of(child, LONG);
        said.is(3, "");
        assert!(!said.err.is_empty());
        assert!(picture(&room.0) == before);
    }
}

/// A line means the same as in a `load`, for lines of all kinds.
// rule: S17 v1, S5 v2
#[test]
fn s17_lines_like_those_of_a_load() {
    let room = Room::new();
    let mut dice = Dice(42);
    let parts: [&[u8]; 16] =
        [b"put ", b"del ", b"a", b"b", b" ", b" ", b"1", b" ttl ", b"ttl", b" ttl 1000", b" ttl 5s", b" ttl 0", b"\r", b"\xff\0", b"\t", b" ttl 000900"];
    let (mut right, mut wrong) = (0, 0);
    for round in 0..150 {
        let (one, two) = (room.at(&format!("load{round}")), room.at(&format!("batch{round}")));
        let mut lines = Vec::new();
        for _ in 0..1 + dice.below(5) {
            lines.extend_from_slice([&b"put a "[..], b"put b ", b"put ab ", b"del a", b"put "][dice.below(5)]);
            for _ in 0..dice.below(4) {
                lines.extend_from_slice(parts[2 + dice.below(14)]);
            }
            lines.push(b'\n');
        }
        if dice.one_in(3) {
            lines.pop();
        }
        let loaded = load(&one, &lines);
        let said = batch(&two, &lines);
        if loaded.code == 0 {
            right += 1;
            let n = loaded.out.iter().filter(|b| **b == b'\n').count();
            quiet(&said, 0, format!("ok {n}\n"));
            assert!(say(&two, &["scan"]).out == say(&one, &["scan"]).out, "{}", short(&lines));
            let far = |dir: &Path| fine(holds(&open(&later(dir, 5000))));
            assert_eq!(far(&two), far(&one), "{}", short(&lines));
        } else {
            wrong += 1;
            said.is(2, "");
            let n = loaded.out.iter().filter(|b| **b == b'\n').count();
            assert!(names(&said, n + 1), "{}: {}", short(&lines), said.err);
            assert!(!two.exists());
        }
    }
    assert!(right > 20 && wrong > 20, "{right} {wrong}");
}

// ================================================================ S9, S11, S15

/// Ten batches at once in a new folder: each is there whole, and its numbers stand together.
// rule: S9 v1, S16 v1, S3 v2
#[test]
fn s9_ten_batches_at_once() {
    let room = Room::new();
    let dir = room.at("shop");
    let numbers: BTreeSet<u64> = thread::scope(|s| {
        let all: Vec<_> = (0..10)
            .map(|who| {
                let dir = &dir;
                let lines: String = (0..20).map(|i| format!("put {who}-{i} 1\nput last {who}\n")).collect();
                s.spawn(move || number_in(&batch(dir, lines)))
            })
            .collect();
        all.into_iter().map(|one| one.join().unwrap()).collect()
    });
    assert_eq!(numbers, (1..=10).map(|n| n * 40).collect());
    assert_eq!(open(&later(&dir, 0)).keys().len(), 201);
    // A `load` that is open finds all of a batch before its next line.
    let mut child = command(&dir, &["load"]).stdin(Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let hear = lines_of(&mut child);
    stdin.write_all(b"put x 1\n").unwrap();
    assert_eq!(hear.recv_timeout(SOON).unwrap(), "ok 401\n");
    quiet(&batch(&dir, "del x\nput y 2\nput z 3\n"), 0, "ok 404\n");
    stdin.write_all(b"compact\n").unwrap();
    assert_eq!(hear.recv_timeout(SOON).unwrap(), "ok 404\n");
    drop(stdin);
    assert_eq!(code_of(&mut child, LONG), 0);
    assert_eq!(open(&later(&dir, 0)).keys().len(), 203);
}

/// A store with a batch in it, and its bytes changed or cut: all of what was answered, or that it is damaged. Never a part of the batch.
// rule: S11 v2, S16 v1
#[test]
fn s11_a_damaged_batch_is_told() {
    for (seed, last) in [(0, 1), (1, 2), (2, 5), (3, 5)] {
        let sim = Sim::new(seed);
        let mut store = open(&sim);
        let first = [put("a", "1"), put("b", "2"), put_for("c", "3", 1000)];
        let then: Vec<Sent> = [del("a"), put("b", "4"), put("d", "5"), put("e", ""), put("f", "6")].into_iter().take(last).collect();
        if seed == 3 {
            say_to(&mut store, &first);
        } else {
            fine(batch_to(&mut store, &first));
        }
        fine(batch_to(&mut store, &then));
        let sent: Vec<Sent> = first.iter().chain(&then).cloned().collect();
        let (files, good) = (sim.files(), after(&at(&sent, NOON), NOON));
        let bytes = &files["minikv.data"];
        let check = |bad: Vec<u8>, what: String| {
            let mut files = files.clone();
            files.insert("minikv.data".into(), bad);
            match Store::open(Sim::with(&files)) {
                Err(Error::Damaged(text)) => assert!(text.contains("minikv.data"), "{what}: {text}"),
                Err(other) => panic!("{what}: {other}"),
                Ok(store) => {
                    assert_eq!(store.number() as usize, sent.len(), "{what}: writes are missing, and nobody says so");
                    match holds(&store) {
                        Ok(map) => assert!(map == good, "{what}: a wrong answer"),
                        Err(Error::Damaged(_)) => {}
                        Err(other) => panic!("{what}: {other}"),
                    }
                }
            }
        };
        for at in (0..bytes.len()).filter(|at| at % 61 == 0 || at % 4096 < 40 || *at >= 8192) {
            for flip in [1, 0x20, 0x40, 0x80, 0xc0, 0xff] {
                let mut bad = bytes.clone();
                bad[at] ^= flip;
                check(bad, format!("{seed}: byte {at} ^ {flip}"));
            }
            check(bytes[..at].to_vec(), format!("{seed}: cut after {at}"));
            // Both at once: the newest page and the end.
            for page in [0, 4096] {
                let mut bad = bytes[..at.max(8192)].to_vec();
                bad[page + 9] ^= 1;
                check(bad, format!("{seed}: page {page}, and cut after {at}"));
            }
        }
    }
}

/// Criterion 8: files of both earlier versions, also those that they left behind when they were killed in the middle of a write.
// rule: S15 v4, S16 v1
#[test]
fn s15_old_stores_and_a_batch() {
    let room = Room::new();
    assert!(OLD_TIMED.iter().any(|(_, number, _)| *number == 7), "one of them holds a part of a write");
    for (i, (files, number, scan)) in OLD.iter().chain(OLD_TIMED).enumerate() {
        for (way, lines, more) in [("batch", "del milk\nput new 1\nput newer 2 ttl 1000\n", 3), ("one", "del milk", 1), ("none", "", 0)] {
            let dir = room.at(&format!("{i}-{way}"));
            lay_down(&dir, files);
            quiet(&say(&dir, &["scan"]), 0, scan);
            for line in scan.lines() {
                let (key, value) = line.split_once('\t').unwrap();
                quiet(&say(&dir, &["get", key]), 0, format!("{value}\n"));
            }
            quiet(&batch(&dir, lines), 0, format!("ok {}\n", number + more));
            let mut all: BTreeMap<&str, &str> = scan.lines().map(|line| line.split_once('\t').unwrap()).collect();
            if more > 0 {
                all.remove("milk");
            }
            if more > 1 {
                all.extend([("new", "1"), ("newer", "2")]);
            }
            let wanted: String = all.iter().map(|(k, v)| format!("{k}\t{v}\n")).collect();
            quiet(&say(&dir, &["scan"]), 0, &wanted);
            quiet(&say(&dir, &["compact"]), 0, format!("ok {}\n", number + more));
            quiet(&say(&dir, &["scan"]), 0, &wanted);
        }
    }
}

/// If nobody says `batch`, or only one with a single line, the versions before can go on with the files.
// rule: S15 v4
#[test]
fn s15_the_same_files_without_a_batch() {
    let room = Room::new();
    plain_commands(&room.at("shop"));
    for seed in 0..24u64 {
        let sim = Sim::new(seed);
        plain_life(&sim, seed, |store, changes| store.write(changes));
        goes_on_before(&sim.files(), None, &format!("life {seed}"));
        let sim = Sim::new(seed);
        timed_life(&sim, seed);
        goes_on_before(&sim.files(), Some(sim.clock()), &format!("life {seed} with times"));
        // One by one, as batches and as single writes.
        let (one, two) = (Sim::new(seed), Sim::new(seed));
        let mut dice = Dice(seed);
        for write in some_writes(&mut dice, 12) {
            assert_eq!(fine(batch_to(&mut open(&one), std::slice::from_ref(&write))), say_to(&mut open(&two), &[write]));
            assert!(one.files() == two.files(), "life {seed}");
        }
    }
    let (one, two) = (room.at("one"), room.at("two"));
    batch(&one, "put a 1").is(0, "ok 1\n");
    batch(&one, "del b\n").is(0, "ok 2\n");
    say(&two, &["put", "a", "1"]).is(0, "ok 1\n");
    say(&two, &["del", "b"]).is(0, "ok 2\n");
    assert!(files_in(&one) == files_in(&two));
}
