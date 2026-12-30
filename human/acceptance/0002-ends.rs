//! HUMAN PART, AI-SIMULATED. The hidden acceptance tests of issue 2, keys that end by themselves.
//!
//! Written from human/contracts/store.md and human/changes/0002-ends.md alone, before there was any code for them.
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

fn copy(change: &Change) -> Change {
    match change {
        Change::Put(k, v) => Change::Put(k.clone(), v.clone()),
        Change::Del(k) => Change::Del(k.clone()),
    }
}

fn crc(before: u64, bytes: &[u8]) -> u64 {
    static TABLE: std::sync::OnceLock<Vec<u64>> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let step = |v: u64| if v & 1 == 1 { (v >> 1) ^ 0xc96c_5795_d787_0f42 } else { v >> 1 };
        (0..256).map(|b| (0..8).fold(b, |v, _| step(v))).collect()
    });
    !bytes.iter().fold(!before, |sum, b| (sum >> 8) ^ table[((sum ^ u64::from(*b)) & 255) as usize])
}

/// Reads a file as the first version does, which knows nothing newer. Nothing if it would call the file damaged.
fn as_the_first_version(bytes: &[u8]) -> Option<(u64, Map)> {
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
        let to = at + 15 + key + value;
        let fits = (1..=1024).contains(&key) && value <= 1_000_000 && (kind == 1 || kind == 2 && value == 0) && to <= bytes.len();
        if !fits || crc(sum, &bytes[at + 8..to]) != number(at, 8) {
            return None;
        }
        sum = number(at, 8);
        let name = bytes[at + 15..at + 15 + key].to_vec();
        match kind {
            1 => map.insert(name, bytes[at + 15 + key..to].to_vec()),
            _ => map.remove(&name),
        };
        at = to;
    }
    (at as u64 == end && sum == last).then_some((count, map))
}

/// Every earlier version can read these files and go on with them, and shows the same.
#[track_caller]
fn goes_on_before(files: &BTreeMap<String, Vec<u8>>, what: &str) {
    assert_eq!(files.keys().map(String::as_str).collect::<Vec<_>>(), ["minikv.data", "minikv.txt"], "{what}");
    let (number, map) = as_the_first_version(&files["minikv.data"]).unwrap_or_else(|| panic!("{what}: the first version calls it damaged"));
    let store = open(&Sim::with(files));
    assert_eq!(number, store.number(), "{what}: the number");
    assert!(map == fine(holds(&store)), "{what}: the first version shows something else");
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
        goes_on_before(&files_in(dir), &format!("{args:?}"));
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

/// What a new start finds. `keys` and `get` have to agree about every key that was ever used.
#[track_caller]
fn finds(sim: &Sim, pairs: &[(&str, &str)]) {
    let store = open(sim);
    assert_eq!(fine(holds(&store)), map(pairs));
    for key in ["a", "b", "c", "keep", "milk", "session"] {
        let value = pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| v.as_bytes().to_vec());
        assert_eq!(fine(store.get(key.as_bytes())), value, "{key}");
    }
}

fn some_writes(dice: &mut Dice, now: u64) -> Vec<Sent> {
    (0..1 + dice.below(3))
        .map(|_| {
            let key = vec![b'a' + dice.below(4) as u8; 1 + dice.below(2)];
            if dice.one_in(5) {
                return Sent { key, value: None, seconds: None, ends: None };
            }
            let len = [0, 1, 1, 8, 9, 60, 700][dice.below(7)];
            let value = Some(vec![b'0' + dice.below(2) as u8; len]);
            let seconds = [None, Some(1), Some(2), Some(5), Some(30), Some(1000)][dice.below(6)];
            Sent { key, value, seconds, ends: seconds.map(|s| now + s * 1000) }
        })
        .collect()
}

/// All writes that were ever sent, as far as they may still count, and how many of them have to be there.
#[derive(Default)]
struct Past {
    sent: Vec<Sent>,
    sure: usize,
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
        Ok(map) => assert!(map == after(&past.sent, sim.clock()), "seed {seed}: not what the first {m} writes left"),
        Err(Error::Io(_)) => return None,
        Err(other) => panic!("seed {seed}: trouble is no damage, but: {other}"),
    }
    Some(store)
}

/// Writes, waits and compacts by chance until something stops it.
fn work(sim: &Sim, store: &mut Store<Sim>, past: &mut Past, dice: &mut Dice, steps: usize, seed: u64) -> bool {
    for _ in 0..steps {
        sim.wait([0, 1, 400, 999, 1000, 3000, 20_000][dice.below(7)]);
        let what = dice.below(6);
        let done = match what {
            0 => store.compact(),
            1 => store.refresh().map(|()| store.number()),
            _ => {
                let writes = some_writes(dice, sim.clock());
                past.sent.extend(writes.iter().cloned());
                store.write_timed(&writes.iter().map(Sent::as_write).collect::<Vec<_>>())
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

/// One long story: work, trouble, a new start, again and again. At the end the clock goes on to every end that is left.
fn story(seed: u64, troubles: &[Trouble]) {
    let sim = Sim::new(seed);
    let mut dice = Dice(seed ^ 0xABCD);
    let mut past = Past::default();
    for _ in 0..6 {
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
        sim.wait([0, 0, 700, 4000][dice.below(4)]);
    }
    let mut store = looked_at(&sim, &mut past, seed).expect("the disk works");
    assert!(work(&sim, &mut store, &mut past, &mut dice, 2, seed), "seed {seed}: nothing was in the way");
    drop(store);
    if dice.one_in(2) {
        sim.stop(true);
    }
    let now = sim.clock();
    let ends: BTreeSet<u64> = past.sent.iter().filter_map(|one| one.ends).filter(|end| *end > now).collect();
    for end in ends {
        for clock in [end - 1, end] {
            sim.set_clock(clock);
            looked_at(&sim, &mut past, seed).expect("the disk works");
        }
    }
}

fn stories(count: u64, first: u64, troubles: &[Trouble]) {
    (first..first + count).for_each(|seed| story(seed, troubles));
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

#[track_caller]
fn stays(dir: &Path, key: &str) {
    assert!(fine(open(&later(dir, 20 * MAX_SECONDS)).get(key.as_bytes())).is_some(), "{key} doesn't stay");
}

fn size_of(dir: &Path) -> usize {
    files_in(dir).values().map(Vec::len).sum()
}

fn pause(millis: u64) {
    thread::sleep(Duration::from_millis(millis));
}

// ================================================================ S14

/// Criterion 1.
// rule: S14 v1, S4 v2
#[test]
fn s14_a_login_is_gone_by_itself() {
    let room = Room::new();
    let dir = room.at("shop");
    quiet(&say(&dir, &["put", "session", "anna", "ttl", "2"]), 0, "ok 1\n");
    let answered = Instant::now();
    quiet(&say(&dir, &["get", "session"]), 0, "anna\n");
    quiet(&say(&dir, &["scan"]), 0, "session\tanna\n");
    thread::sleep(Duration::from_millis(2050).saturating_sub(answered.elapsed()));
    quiet(&say(&dir, &["get", "session"]), 1, "");
    quiet(&say(&dir, &["scan"]), 0, "");
    quiet(&say(&dir, &["put", "other", "1"]), 0, "ok 2\n");
    quiet(&say(&dir, &["scan"]), 0, "other\t1\n");
}

/// Criterion 2.
// rule: S14 v1
#[test]
fn s14_the_older_value_does_not_come_back() {
    let room = Room::new();
    let dir = room.at("shop");
    say(&dir, &["put", "milk", "2"]).is(0, "ok 1\n");
    say(&dir, &["put", "milk", "3", "ttl", "1"]).is(0, "ok 2\n");
    pause(1050);
    quiet(&say(&dir, &["get", "milk"]), 1, "");
    quiet(&say(&dir, &["compact"]), 0, "ok 2\n");
    quiet(&say(&dir, &["get", "milk"]), 1, "");
    quiet(&say(&dir, &["scan"]), 0, "");
    // The same, compacted before the end: the older one is away then, and the time is still there.
    let two = room.at("two");
    say(&two, &["put", "milk", "2"]).is(0, "ok 1\n");
    say(&two, &["put", "milk", "3", "ttl", "1"]).is(0, "ok 2\n");
    say(&two, &["compact"]).is(0, "ok 2\n");
    pause(1050);
    quiet(&say(&two, &["get", "milk"]), 1, "");
}

/// Criterion 3.
// rule: S14 v1
#[test]
fn s14_only_the_last_write_says_when() {
    let room = Room::new();
    let dir = room.at("shop");
    say(&dir, &["put", "a", "1", "ttl", "1"]).is(0, "ok 1\n");
    say(&dir, &["put", "a", "2"]).is(0, "ok 2\n");
    say(&dir, &["put", "b", "1", "ttl", "1"]).is(0, "ok 3\n");
    say(&dir, &["put", "b", "2", "ttl", "1000"]).is(0, "ok 4\n");
    pause(1050);
    quiet(&say(&dir, &["get", "a"]), 0, "2\n");
    quiet(&say(&dir, &["get", "b"]), 0, "2\n");
    lasts(&dir, "b", 1000);
    stays(&dir, "a");
    // And after it has ended, a key can be used again, for good or for a time.
    say(&dir, &["put", "c", "1", "ttl", "1"]).is(0, "ok 5\n");
    pause(1050);
    say(&dir, &["put", "c", "2"]).is(0, "ok 6\n");
    say(&dir, &["get", "c"]).is(0, "2\n");
    stays(&dir, "c");
}

/// By the calls, to the millisecond, for short and for the longest times, and not a moment longer after a new start or a compact.
// rule: S14 v1
#[test]
fn s14_the_moment_of_the_end() {
    for (seconds, compacts) in [1, 2, 60, 1800, 86_400, 4_294_967, 4_294_968, 1_000_000_000].into_iter().flat_map(|s| [(s, false), (s, true)]) {
        let sim = Sim::new(1);
        assert_eq!(say_to(&mut open(&sim), &[put("a", "old"), put_for("a", "1", seconds), put("keep", "2")]), 3);
        for part in [0, 1, 500, 999] {
            sim.set_clock(NOON + seconds * part);
            if compacts {
                assert_eq!(fine(open(&sim).compact()), 3);
            }
            finds(&sim, &[("a", "1"), ("keep", "2")]);
        }
        sim.set_clock(NOON + seconds * 1000 - 1);
        finds(&sim, &[("a", "1"), ("keep", "2")]);
        sim.set_clock(NOON + seconds * 1000);
        finds(&sim, &[("keep", "2")]);
        assert_eq!(open(&sim).number(), 3, "that a key ends is no write");
        sim.wait(1000 * MAX_SECONDS * 100);
        finds(&sim, &[("keep", "2")]);
        if compacts {
            assert_eq!(fine(open(&sim).compact()), 3);
            finds(&sim, &[("keep", "2")]);
        }
        assert_eq!(say_to(&mut open(&sim), &[del("a")]), 4);
    }
}

/// An open store goes by the moment at which it last looked: in `open`, `refresh`, `compact` or a write.
// rule: S14 v1
#[test]
fn s14_an_open_store_and_the_clock() {
    for how in 0..5 {
        let sim = Sim::new(2);
        let mut store = open(&sim);
        assert_eq!(say_to(&mut store, &[put("keep", "1"), put("a", "0"), put_for("a", "1", 10), put_for("b", "2", 30)]), 4);
        let mut store = if how % 2 == 0 { store } else { open(&sim) };
        sim.wait(10_000);
        assert_eq!(fine(holds(&store)), map(&[("a", "1"), ("b", "2"), ("keep", "1")]), "it hasn't looked yet");
        let number = match how {
            0 | 1 => {
                fine(store.refresh());
                store.number()
            }
            2 => fine(store.compact()),
            3 => fine(store.write(&[Change::Put(b"keep".to_vec(), b"1".to_vec())])),
            _ => say_to(&mut store, &[put_for("b", "2", 20)]),
        };
        assert_eq!(number, 4 + u64::from(how > 2));
        assert_eq!(fine(holds(&store)), map(&[("b", "2"), ("keep", "1")]), "{how}");
        assert_eq!(fine(store.get(b"a")), None);
        sim.wait(20_000);
        fine(store.refresh());
        assert_eq!(fine(holds(&store)), map(&[("keep", "1")]), "{how}");
        finds(&sim, &[("keep", "1")]);
    }
}

/// Several writes at once, with the same key more than once.
// rule: S14 v1
#[test]
fn s14_the_last_one_of_many_counts() {
    #[allow(clippy::type_complexity)]
    let cases: [(&[Sent], &[(&str, &str)], &[(&str, &str)]); 7] = [
        (&[put_for("a", "1", 5), put("a", "2")], &[("a", "2")], &[("a", "2")]),
        (&[put("a", "1"), put_for("a", "2", 5)], &[("a", "2")], &[]),
        (&[put_for("a", "1", 5), put_for("a", "2", 50)], &[("a", "2")], &[("a", "2")]),
        (&[put_for("a", "1", 50), put_for("a", "2", 5)], &[("a", "2")], &[]),
        (&[put_for("a", "1", 50), del("a")], &[], &[]),
        (&[put_for("a", "1", 5), del("a"), put("a", "2")], &[("a", "2")], &[("a", "2")]),
        (&[put_for("a", "", 50), put_for("b", "x", 5), put("c", "")], &[("a", ""), ("b", "x"), ("c", "")], &[("a", ""), ("c", "")]),
    ];
    for (writes, first, then) in cases {
        for apart in [false, true] {
            let sim = Sim::new(3);
            let mut store = open(&sim);
            if apart {
                for one in writes {
                    say_to(&mut store, std::slice::from_ref(one));
                }
            } else {
                assert_eq!(say_to(&mut store, writes), writes.len() as u64);
            }
            assert_eq!(fine(holds(&store)), map(first), "{writes:?}");
            finds(&sim, first);
            sim.wait(5000);
            finds(&sim, then);
            fine(open(&sim).compact());
            finds(&sim, then);
        }
    }
}

/// A clock that was changed: an older value never comes back, and a key without a time is never touched.
// rule: S14 v1
#[test]
fn s14_a_changed_clock_touches_nothing_else() {
    for (compacts, ahead) in [(false, 20_000), (true, 20_000), (false, 4_000_000_000_000), (true, 4_000_000_000_000)] {
        let sim = Sim::new(4);
        say_to(&mut open(&sim), &[put("milk", "old"), put("keep", "1"), put_for("milk", "new", 10), put_for("a", "2", 10), put("a", "3")]);
        sim.wait(ahead);
        if compacts {
            fine(open(&sim).compact());
        }
        finds(&sim, &[("a", "3"), ("keep", "1")]);
        for clock in [NOON, NOON - 1_000_000_000, 5000, 0] {
            sim.set_clock(clock);
            let store = open(&sim);
            assert_eq!(fine(store.get(b"keep")).as_deref(), Some(&b"1"[..]));
            assert_eq!(fine(store.get(b"a")).as_deref(), Some(&b"3"[..]));
            assert_ne!(fine(store.get(b"milk")).as_deref(), Some(&b"old"[..]));
            assert_eq!(store.number(), 5);
        }
        assert_eq!(say_to(&mut open(&sim), &[put_for("b", "4", 10)]), 6);
        assert_eq!(fine(open(&sim).get(b"b")).as_deref(), Some(&b"4"[..]));
        sim.wait(10_000);
        assert_eq!(fine(open(&sim).get(b"b")), None);
    }
}

/// A disk that says nothing about the clock has the one of the computer.
// rule: S14 v1
#[test]
fn s14_the_clock_of_the_computer() {
    struct Old(Sim);
    impl Disk for Old {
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
    let disk = Old(Sim::new(1));
    let (before, says, behind) = (computer_clock(), disk.now(), computer_clock());
    assert!((before..=behind).contains(&says), "{before} {says} {behind}");
    // The real program goes by the same clock.
    let room = Room::new();
    let dir = room.at("shop");
    for (key, seconds) in [("session", "1800"), ("long", "1000000000"), ("short", "10")] {
        assert_eq!(say(&dir, &["put", key, "anna", "ttl", seconds]).code, 0);
        lasts(&dir, key, seconds.parse().unwrap());
    }
}

/// A `scan` that is read slowly still shows what was there when it looked.
// rule: S14 v1
#[test]
fn s14_a_scan_goes_by_one_moment() {
    let room = Room::new();
    let dir = room.at("shop");
    let big = vec![b'x'; 50_000];
    let mut lines = Vec::new();
    for i in 0..40 {
        lines.extend_from_slice(format!("put k{i:02} ").as_bytes());
        lines.extend_from_slice(&big);
        lines.push(b'\n');
    }
    lines.extend_from_slice(b"put z last ttl 3\n");
    load(&dir, &lines).is(0, oks(1..=41));
    let mut child = command(&dir, &["scan"]).spawn().unwrap();
    pause(3100);
    let mut out = Vec::new();
    child.stdout.take().unwrap().read_to_end(&mut out).unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(0));
    assert!(out.ends_with(b"\nz\tlast\n"), "the answer changed while it was read");
    assert_eq!(out.len(), 40 * 50_005 + 7);
    say(&dir, &["get", "z"]).is(1, "");
}

/// A `load` that stays open: its lines go by the clock as it is then.
// rule: S14 v1
#[test]
fn s14_a_load_that_stays_open() {
    let room = Room::new();
    let dir = room.at("shop");
    let mut child = command(&dir, &["load"]).stdin(Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let hear = lines_of(&mut child);
    let mut tell = |line: &str| {
        stdin.write_all(line.as_bytes()).unwrap();
        hear.recv_timeout(SOON).expect("the answer comes before the next line")
    };
    assert_eq!(tell("put keep 1\n"), "ok 1\n");
    assert_eq!(tell("put a 1 ttl 1\n"), "ok 2\n");
    // Somebody else, in between.
    say(&dir, &["put", "b", "2", "ttl", "1"]).is(0, "ok 3\n");
    say(&dir, &["put", "c", "3", "ttl", "1000"]).is(0, "ok 4\n");
    pause(1100);
    say(&dir, &["scan"]).is(0, "c\t3\nkeep\t1\n");
    assert_eq!(tell("compact\n"), "ok 4\n");
    say(&dir, &["scan"]).is(0, "c\t3\nkeep\t1\n");
    lasts(&dir, "c", 999);
    let small = size_of(&dir);
    assert_eq!(tell("put a 4 ttl 1000\n"), "ok 5\n");
    lasts(&dir, "a", 1000);
    drop(tell);
    drop(stdin);
    assert_eq!(code_of(&mut child, LONG), 0);
    // What had ended took no room any more.
    let other = room.at("other");
    load(&other, b"put 1 1\ndel 1\nput keep 1\nput c 3 ttl 1000\ncompact\n").is(0, "ok 1\nok 2\nok 3\nok 4\nok 4\n");
    assert_eq!(size_of(&other), small);
}

/// The time is no part of the value, for whatever bytes.
// rule: S14 v1, S4 v2
#[test]
fn s14_any_bytes_with_a_time() {
    let room = Room::new();
    let dir = room.at("shop");
    let all: Vec<u8> = (1..=255).collect();
    let cases: [(&[u8], &[u8]); 6] =
        [(&all, &all), (b"ttl", b"ttl"), (b"k", b""), (b" ", b"1 ttl 5"), (b"\xff\xfe", b"\n\t"), (&[b'k'; 1024], b"longest")];
    for (n, (key, value)) in cases.iter().enumerate() {
        quiet(&say(&dir, &[b"put", *key, *value, b"ttl", b"1000"]), 0, format!("ok {}\n", n + 1));
        let mut wanted = value.to_vec();
        wanted.push(b'\n');
        quiet(&say(&dir, &[b"get", *key]), 0, &wanted);
    }
    let good: Map = cases.iter().map(|(k, v)| (k.to_vec(), v.to_vec())).collect();
    say(&dir, &["scan"]).is(0, as_scan(&good));
    say(&dir, &["compact"]).is(0, "ok 6\n");
    say(&dir, &["scan"]).is(0, as_scan(&good));
    assert_eq!(fine(holds(&open(&later(&dir, 900)))), good);
    assert_eq!(fine(holds(&open(&later(&dir, 1001)))), Map::new());
}

// ================================================================ S1, S2, S12

/// Criterion 4, by the program: a compact changes nothing about the time.
// rule: S1 v3, S14 v1
#[test]
fn s1_a_compact_keeps_the_time() {
    let room = Room::new();
    let dir = room.at("shop");
    say(&dir, &["put", "a", "1", "ttl", "3"]).is(0, "ok 1\n");
    let answered = Instant::now();
    say(&dir, &["put", "b", "2", "ttl", "1000"]).is(0, "ok 2\n");
    pause(1000);
    say(&dir, &["compact"]).is(0, "ok 2\n");
    say(&dir, &["get", "a"]).is(0, "1\n");
    thread::sleep(Duration::from_millis(3050).saturating_sub(answered.elapsed()));
    say(&dir, &["get", "a"]).is(1, "");
    say(&dir, &["compact"]).is(0, "ok 2\n");
    say(&dir, &["scan"]).is(0, "b\t2\n");
    lasts(&dir, "b", 996);
}

/// Criterion 4, on a disk that loses its power right after the `ok`.
// rule: S1 v3, S14 v1
#[test]
fn s1_the_time_survives_the_power() {
    for seed in 0..300u64 {
        let sim = Sim::new(seed);
        let mut store = open(&sim);
        assert_eq!(say_to(&mut store, &[put_for("a", "1", 3)]), 1);
        assert_eq!(say_to(&mut store, &[put_for("b", "2", 1000)]), 2);
        if seed % 3 == 0 {
            assert_eq!(fine(store.compact()), 2);
        }
        drop(store);
        sim.stop(true);
        // It is off for a while, and the time goes on.
        sim.wait(2000);
        finds(&sim, &[("a", "1"), ("b", "2")]);
        sim.stop(true);
        sim.wait(1000);
        finds(&sim, &[("b", "2")]);
        sim.set_clock(NOON + 1_000_000);
        finds(&sim, &[]);
    }
}

// rule: S1 v3, S2 v1
#[test]
fn s1_stories_with_kills_and_power_cuts() {
    stories(1500, 0, &[Trouble::Kill, Trouble::Power]);
}

/// A write of several, killed at every call: the first ones may be there with their times, and none by halves.
// rule: S2 v1, S14 v1
#[test]
fn s2_stopped_at_every_call() {
    for power in [false, true] {
        for at in 0..60 {
            let sim = Sim::new(at);
            let first = [put("milk", "2"), put_for("milk", "3", 50), put("keep", "1")];
            say_to(&mut open(&sim), &first);
            sim.wait(10_000);
            let then = [put_for("a", "1", 5), put("milk", "4"), put_for("keep", "5", 7), del("a"), put_for("b", "6", 9)];
            sim.plan(at, Trouble::Kill);
            let answered = Store::open(sim.clone()).and_then(|mut s| s.write_timed(&then.each_ref().map(Sent::as_write))).is_ok();
            sim.stop(power);
            let mut all: Vec<Sent> = first.into_iter().chain(then).collect();
            for (n, one) in all.iter_mut().enumerate() {
                one.ends = one.seconds.map(|s| NOON + if n < 3 { 0 } else { 10_000 } + s * 1000);
            }
            let m = open(&sim).number() as usize;
            assert!(m >= if answered { 8 } else { 3 });
            for wait in [0, 4999, 1, 2000, 2000, 31_000] {
                sim.wait(wait);
                assert_eq!(fine(holds(&open(&sim))), after(&all[..m], sim.clock()), "{m} writes, call {at}");
            }
            assert_eq!(say_to(&mut open(&sim), &[put_for("c", "1", 1)]), m as u64 + 1);
        }
    }
}

/// A disk that refuses something: no `ok` that isn't true, and whatever had one stays, with its time.
// rule: S12 v2, S1 v3
#[test]
fn s12_stories_with_a_disk_that_refuses() {
    stories(1200, 10_000, &[Trouble::Refuse, Trouble::Refuse, Trouble::Kill, Trouble::Power]);
}

/// After `Io` from a write with a time, this store refuses everything else but looking.
// rule: S12 v2
#[test]
fn s12_no_ok_after_an_error() {
    let mut refused = 0;
    for at in 0..12 {
        let sim = Sim::new(at);
        let mut store = open(&sim);
        assert_eq!(say_to(&mut store, &[put("keep", "1")]), 1);
        sim.plan(at, Trouble::Refuse);
        let result = store.write_timed(&[put_for("a", "2", 100).as_write()]);
        sim.stop(false);
        if result.is_ok() {
            continue;
        }
        refused += 1;
        assert!(matches!(result, Err(Error::Io(_))));
        assert!(matches!(store.write_timed(&[put_for("b", "2", 100).as_write()]), Err(Error::Io(_))));
        assert!(matches!(store.write(&[Change::Del(b"keep".to_vec())]), Err(Error::Io(_))));
        assert!(matches!(store.compact(), Err(Error::Io(_))));
        assert!(matches!(store.refresh(), Err(Error::Io(_))));
        assert_eq!(fine(store.get(b"keep")).as_deref(), Some(&b"1"[..]));
        let number = open(&sim).number();
        assert_eq!(say_to(&mut open(&sim), &[put_for("b", "2", 100)]), number + 1);
    }
    assert!(refused > 0, "something was in the way of at least one of them");
}

// ================================================================ S3, S6, S8, S9, S10

/// Each write with a time has a number, and an end has none.
// rule: S3 v2, S14 v1
#[test]
fn s3_an_end_is_no_write() {
    let sim = Sim::new(1);
    let mut store = open(&sim);
    for n in 0..20u64 {
        assert_eq!(say_to(&mut store, &[put_for("a", "1", 1), put_for("a", "1", 1)]), 2 * n + 2);
        sim.wait(5000);
        fine(store.refresh());
        assert_eq!((store.number(), store.keys().len()), (2 * n + 2, 0));
        if n % 5 == 0 {
            assert_eq!(fine(store.compact()), 2 * n + 2);
            store = open(&sim);
        }
    }
    assert_eq!(fine(store.write_timed(&[])), 40);
}

/// Criterion 7.
// rule: S6 v1, S14 v1
#[test]
fn s6_what_has_ended_takes_no_room() {
    let room = Room::new();
    let dir = room.at("shop");
    let mut lines = b"put keep 1\n".to_vec();
    for i in 0..1000 {
        lines.extend_from_slice(format!("put key-{i} {i:0100} ttl 1\n").as_bytes());
    }
    load(&dir, &lines).is(0, oks(1..=1001));
    pause(1100);
    assert!(size_of(&dir) > 100_000, "it only gets small by a compact");
    quiet(&say(&dir, &["compact"]), 0, "ok 1001\n");
    assert!(size_of(&dir) <= 10_037, "{} bytes", size_of(&dir));
    say(&dir, &["scan"]).is(0, "keep\t1\n");
    say(&dir, &["put", "more", "1"]).is(0, "ok 1002\n");
}

/// Keys that still have time are as small as others, and stay with their time.
// rule: S6 v1
#[test]
fn s6_small_with_times_too() {
    let sim = Sim::new(1);
    let mut store = open(&sim);
    let mut room = 10_000;
    let mut all = Map::new();
    let mut writes = vec![];
    for i in 0..3000u64 {
        let (key, value) = (format!("{i}"), "v".repeat((i % 3) as usize));
        writes.extend([put_for(&key, "something else", 9), put_for(&key, &value, 100 + i % 7)]);
        room += key.len() + value.len() + 32;
        all.insert(key.into_bytes(), value.into_bytes());
    }
    for some in writes.chunks(500) {
        say_to(&mut store, some);
    }
    let number = store.number();
    sim.wait(50_000);
    assert_eq!(fine(store.compact()), number);
    let size: usize = sim.files().values().map(Vec::len).sum();
    assert!(size <= room, "{size} bytes, and at most {room} are allowed");
    assert!(fine(holds(&store)) == all);
    sim.wait(50_000);
    let store = open(&sim);
    assert_eq!(store.keys().len(), 3000 - 3000usize.div_ceil(7));
    assert!(store.get(b"7").unwrap().is_none() && store.get(b"8").unwrap().is_some());
}

/// `get` and `scan` don't tidy up what has ended.
// rule: S8 v1, S14 v1
#[test]
fn s8_looking_at_what_has_ended_changes_nothing() {
    let room = Room::new();
    let dir = room.at("shop");
    load(&dir, b"put a 1 ttl 1\nput b 2 ttl 1\nput keep 3\n").is(0, "ok 1\nok 2\nok 3\n");
    pause(1100);
    let before = picture(&room.0);
    quiet(&say(&dir, &["get", "a"]), 1, "");
    quiet(&say(&dir, &["scan"]), 0, "keep\t3\n");
    quiet(&say(&dir, &["get", "keep"]), 0, "3\n");
    assert!(picture(&room.0) == before);
}

// rule: S9 v1, S14 v1
#[test]
fn s9_several_put_with_times() {
    let room = Room::new();
    let dir = room.at("shop");
    let numbers: BTreeSet<u64> = thread::scope(|s| {
        let all: Vec<_> = (0..8)
            .map(|who| {
                let dir = &dir;
                s.spawn(move || {
                    let mut mine = vec![];
                    for i in 0..10 {
                        let key = format!("{who}-{i}");
                        mine.push(number_in(&say(dir, &["put", &key, &key, "ttl", if i % 2 == 0 { "1000" } else { "5000" }])));
                        if i == who {
                            assert_eq!(say(dir, &["compact"]).code, 0);
                        }
                    }
                    mine
                })
            })
            .collect();
        all.into_iter().flat_map(|one| one.join().unwrap()).collect()
    });
    assert_eq!(numbers, (1..=80).collect());
    assert_eq!(open(&later(&dir, 0)).keys().len(), 80);
    assert_eq!(open(&later(&dir, 1001)).keys().len(), 40);
    assert_eq!(open(&later(&dir, 5001)).keys().len(), 0);
}

/// As quick with times as without.
// rule: S10 v1
#[test]
fn s10_a_hundred_thousand_with_times() {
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
        let end = ["", " ttl 100000"][(i % 2) as usize];
        lines.extend_from_slice(format!("put key-{:016} {i:0100}{end}\n", i.wrapping_mul(7_919_111) % 1_000_003).as_bytes());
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
    assert_eq!(timed(&["put", "one", "more", "ttl", "1000"], 5), b"ok 100001\n");
    assert_eq!(timed(&["del", "one"], 5), b"ok 100002\n");
    assert_eq!(timed(&["compact"], 5), b"ok 100002\n");
    assert!(timed(&["scan"], 5) == scan);
    let _ = fs::remove_dir_all(&target);
}

// ================================================================ S5

/// Criterion 5.
// rule: S5 v2
#[test]
fn s5_lines_with_a_time() {
    let room = Room::new();
    let dir = room.at("shop");
    let lines = b"put a x y ttl 1000\nput b 1 ttl 5s\nput c ttl 5\nput d  ttl 1000\nput e 1 ttl 7 ttl 1000\nput f 1 ttl 0\n";
    load(&dir, lines).is(2, "ok 1\nok 2\nok 3\nok 4\nok 5\n");
    say(&dir, &["scan"]).is(0, "a\tx y\nb\t1 ttl 5s\nc\tttl 5\nd\t\ne\t1 ttl 7\n");
    for key in ["a", "d", "e"] {
        lasts(&dir, key, 1000);
    }
    for key in ["b", "c"] {
        stays(&dir, key);
    }
}

/// What is a time and what isn't: spaces, signs, capitals, other digits, a carriage return.
// rule: S5 v2
#[test]
fn s5_almost_a_time_is_part_of_the_value() {
    let room = Room::new();
    let dir = room.at("shop");
    let mut lines = Vec::new();
    let mut good = Map::new();
    let values: [&[u8]; 24] = [
        b"1 TTL 5", b"1 Ttl 5", b"1 ttl 5 ", b"1 ttl 5\r", b"1 ttl -5", b"1 ttl +5", b"1 ttl 1.5", b"1 ttl 1,000", b"1 ttl", b"1 ttl ",
        b"1 ttl  5", b"1\tttl 5", b"1 ttl\t5", b"1ttl 5", b"1 attl 5", b"1 ttl5", b"ttl 5", b"ttl 0", b"ttl", b" ttl ", b"1 ttl 5 6x", b"1 ttl 0x10",
        "1 ttl \u{665}".as_bytes(), b"5",
    ];
    for (i, value) in values.iter().enumerate() {
        let key = format!("k{i:02}").into_bytes();
        lines.extend_from_slice(&[b"put ", &key[..], b" ", value, b"\n"].concat());
        good.insert(key, value.to_vec());
    }
    load(&dir, &lines).is(0, oks(1..=24));
    say(&dir, &["scan"]).is(0, as_scan(&good));
    assert!(fine(holds(&open(&later(&dir, 20 * MAX_SECONDS)))) == good, "all of them stay for good");
    // And these have one, with whatever stands before it.
    let two = room.at("two");
    let lines = b"put a 1  ttl 50\nput b   ttl 50\nput c 1 ttl ttl 50\nput d ttl 5 ttl 50\nput ttl ttl ttl 50\nput e 1\r ttl 50\nput f \xff\0\t ttl 0050\nput g 1 ttl 5s ttl 50";
    load(&two, lines).is(0, oks(1..=8));
    let good: Map = [("a", &b"1 "[..]), ("b", b" "), ("c", b"1 ttl"), ("d", b"ttl 5"), ("ttl", b"ttl"), ("e", b"1\r"), ("f", b"\xff\0\t"), ("g", b"1 ttl 5s")]
        .iter()
        .map(|(k, v)| (k.as_bytes().to_vec(), v.to_vec()))
        .collect();
    say(&two, &["scan"]).is(0, as_scan(&good));
    good.keys().for_each(|key| lasts(&two, std::str::from_utf8(key).unwrap(), 50));
}

/// Digits that aren't allowed make a wrong line, and nothing after it is carried out.
// rule: S5 v2
#[test]
fn s5_seconds_that_are_not_allowed() {
    let room = Room::new();
    let zeros = "0".repeat(400);
    let long = format!("put b 1 ttl {}", "9".repeat(400));
    let wrong = [
        "put b 1 ttl 0", "put b 1 ttl 000", "put b 1 ttl 1000000001", "put b 1 ttl 01000000001", "put b 1 ttl 4294967297", "put b 1 ttl 18446744073709551616",
        "put b 1 ttl 18446744073709551617", "put b 1 ttl 340282366920938463463374607431768211457", &long, &format!("put b 1 ttl {zeros}"), "put b  ttl 0",
        "put b 1 ttl 5 ttl 0", "put  1 ttl 5", "put  ttl 5", "put b", "del a ttl 5", "compact ttl 5", "get a ttl 5", "ttl 5", " put b 1 ttl 5", "PUT b 1 ttl 5",
    ];
    for (i, line) in wrong.iter().enumerate() {
        let dir = room.at(&format!("shop{i}"));
        let said = load(&dir, format!("put a 1 ttl 1000\n{line}\nput c 3 ttl 1000\n").as_bytes());
        said.is(2, "ok 1\n");
        assert!(!said.err.is_empty());
        say(&dir, &["scan"]).is(0, "a\t1\n");
    }
    let dir = room.at("right");
    let lines = format!("put a 1 ttl 1000000000\nput b 1 ttl 0001000000000\nput c 1 ttl 1\nput d 1 ttl {zeros}60\nput e 1 ttl 00000000060");
    load(&dir, lines.as_bytes()).is(0, oks(1..=5));
    for (key, seconds) in [("a", 1_000_000_000), ("b", 1_000_000_000), ("c", 1), ("d", 60), ("e", 60)] {
        lasts(&dir, key, seconds);
    }
}

/// The longest key and the longest value fit, and their time beside them.
// rule: S5 v2
#[test]
fn s5_the_longest_line_with_a_time() {
    let room = Room::new();
    let (key, value) = ("k".repeat(1024), "7".repeat(1_000_000));
    for (i, (seconds, end)) in [("1000000000", "\n"), ("1000000000", ""), ("00000000001000", "\nput b 2\n"), ("5", "\n")].into_iter().enumerate() {
        let dir = room.at(&format!("shop{i}"));
        let said = load(&dir, format!("put {key} {value} ttl {seconds}{end}").as_bytes());
        said.is(0, if end.len() > 1 { "ok 1\nok 2\n" } else { "ok 1\n" });
        assert_eq!(fine(open(&later(&dir, 0)).get(key.as_bytes())), Some(value.clone().into_bytes()));
        lasts(&dir, &key, seconds.parse().unwrap());
    }
    // The time doesn't make room for a longer value or key.
    for (i, line) in [format!("put a {value}7 ttl 5"), format!("put {key}k 1 ttl 5"), format!("put a {value} ttl 5s")].iter().enumerate() {
        for end in ["", "\n"] {
            let dir = room.at(&format!("wrong{i}{}", end.len()));
            load(&dir, format!("put b 1\n{line}{end}").as_bytes()).is(2, "ok 1\n");
            say(&dir, &["scan"]).is(0, "b\t1\n");
        }
    }
}

/// However many zeros stand in front.
// rule: S5 v2, S7 v2
#[test]
fn s5_very_many_zeros() {
    let room = Room::new();
    let dir = room.at("shop");
    let zeros = "0".repeat(2_500_000);
    load(&dir, format!("put a 1 ttl {zeros}60\nput b 2").as_bytes()).is(0, "ok 1\nok 2\n");
    lasts(&dir, "a", 60);
    say(&dir, &["scan"]).is(0, "a\t1\nb\t2\n");
}

// ================================================================ S7

/// Criterion 6.
// rule: S7 v2
#[test]
fn s7_times_that_are_typed_wrong() {
    let room = Room::new();
    let dir = room.at("shop");
    let (long, big) = ("k".repeat(1025), "v".repeat(100_000));
    let wrong: Vec<Vec<&str>> = vec![
        vec!["put", "a", "1", "ttl"],
        vec!["put", "a", "1", "TTL", "5"],
        vec!["put", "a", "1", "Ttl", "5"],
        vec!["put", "a", "1", " ttl", "5"],
        vec!["put", "a", "1", "", "5"],
        vec!["put", "a", "1", "5"],
        vec!["put", "a", "1", "5", "ttl"],
        vec!["put", "a", "ttl", "5"],
        vec!["put", "a", "1", "ttl", "5", "6"],
        vec!["put", "a", "1", "ttl", "5", ""],
        vec!["put", "a", "1", "ttl", "5", "ttl", "5"],
        vec!["put", "", "1", "ttl", "5"],
        vec!["put", &long, "1", "ttl", "5"],
        vec!["del", "a", "ttl", "5"],
        vec!["get", "a", "ttl", "5"],
        vec!["scan", "ttl", "5"],
        vec!["compact", "ttl", "5"],
        vec!["load", "ttl", "5"],
    ];
    let seconds = [
        "0", "1000000001", "-5", "+5", "1.5", "5s", "", " ", " 5", "5 ", "5\n", "1e3", "0x10", "1_000", "1,000", "000", "4294967297", "18446744073709551617",
        "99999999999999999999999999999999999999999999", "\u{665}", "ttl", "-0",
    ];
    let all = wrong.into_iter().chain(seconds.iter().map(|s| vec!["put", "a", "1", "ttl", s]));
    let all: Vec<Vec<&str>> = all.collect();
    for args in &all {
        let said = say(&dir, args);
        said.is(2, "");
        assert!(!said.err.is_empty(), "{args:?}");
        assert!(!dir.exists(), "{args:?}");
    }
    say(&dir, &["put", "a", "1", "ttl", "1000000000"]).is(0, "ok 1\n");
    lasts(&dir, "a", 1_000_000_000);
    say(&dir, &["put", "a", "1", "ttl", "00000000060"]).is(0, "ok 2\n");
    lasts(&dir, "a", 60);
    say(&dir, &["put", "a", "1", "ttl", &format!("{}1", "0".repeat(100_000))]).is(0, "ok 3\n");
    lasts(&dir, "a", 1);
    // These have no time.
    say(&dir, &["put", "b", "1 ttl 5"]).is(0, "ok 4\n");
    say(&dir, &["put", "c", "ttl"]).is(0, "ok 5\n");
    say(&dir, &["put", "ttl", &big]).is(0, "ok 6\n");
    ["b", "c", "ttl"].iter().for_each(|key| stays(&dir, key));
    let before = picture(&room.0);
    for args in &all {
        say(&dir, args).is(2, "");
    }
    assert!(picture(&room.0) == before, "nothing changes in a store that is there either");
}

/// The limits of the calls: one wrong write among others, and none of them is carried out. The store goes on after it.
// rule: S7 v2
#[test]
fn s7_the_calls_refuse_wrong_times() {
    assert_eq!(MAX_SECONDS, 1_000_000_000);
    let sim = Sim::new(1);
    let mut store = open(&sim);
    say_to(&mut store, &[put("keep", "1")]);
    let files = sim.files();
    let long = |n: usize| "x".repeat(n);
    let wrong = [
        put_for("a", "1", 0),
        put_for("a", "1", MAX_SECONDS + 1),
        put_for("a", "1", u64::MAX),
        put_for("a", "1", u64::MAX / 1000 + 2),
        put_for("", "1", 5),
        put_for(&long(1025), "1", 5),
        put_for("a", &long(1_000_001), 5),
        put("", "1"),
        put("a", &long(1_000_001)),
        del(&long(1025)),
    ];
    for one in &wrong {
        for all in [vec![one.clone()], vec![put_for("b", "1", 5), one.clone(), put("c", "1")]] {
            let result = store.write_timed(&all.iter().map(Sent::as_write).collect::<Vec<_>>());
            assert!(matches!(result, Err(Error::Limit(_))));
            assert!(sim.files() == files);
            assert_eq!((store.number(), store.keys()), (1, vec![b"keep".to_vec()]));
        }
    }
    let right = [put_for(&long(1024), &long(1_000_000), MAX_SECONDS), put_for("a", "", 1)];
    assert_eq!(say_to(&mut store, &right), 3);
    assert_eq!(fine(open(&sim).get(long(1024).as_bytes())).map(|v| v.len()), Some(1_000_000));
}

// ================================================================ S11

/// Files with keys that have a time, and one byte or several of them changed, cut or emptied: what is right, or that they are damaged.
/// Above all the time itself must not change without a word.
// rule: S11 v2, S1 v3
#[test]
fn s11_a_damaged_time_is_told() {
    let right_or_told = |files: &BTreeMap<String, Vec<u8>>, sent: &[Sent], clock: u64, what: &str| {
        let sim = Sim::with(files);
        sim.set_clock(clock);
        match Store::open(sim) {
            Err(Error::Damaged(text)) => assert!(text.contains("minikv.data"), "{what}: {text}"),
            Err(other) => panic!("{what}: {other}"),
            Ok(store) => {
                assert_eq!(store.number() as usize, sent.len(), "{what}: writes are missing, and nobody says so");
                match holds(&store) {
                    Ok(map) => assert!(map == after(sent, clock), "{what}: a wrong answer"),
                    Err(Error::Damaged(_)) => {}
                    Err(other) => panic!("{what}: {other}"),
                }
            }
        }
    };
    for seed in 0..12u64 {
        let sim = Sim::new(seed);
        let mut past = Past::default();
        let mut dice = Dice(seed);
        let mut store = open(&sim);
        assert!(work(&sim, &mut store, &mut past, &mut dice, 2 + seed as usize % 5, seed));
        let one = Sent { ends: Some(sim.clock() + 100_000), ..put_for("last", "1", 100) };
        say_to(&mut store, std::slice::from_ref(&one));
        past.sent.push(one);
        if seed % 4 == 0 {
            fine(store.compact());
        }
        let files = sim.files();
        let good = &files["minikv.data"];
        let clocks = [sim.clock(), sim.clock() + 99_999, sim.clock() + 100_000];
        let with = |bad: Vec<u8>, what: String| {
            let mut files = files.clone();
            files.insert("minikv.data".into(), bad);
            clocks.iter().for_each(|clock| right_or_told(&files, &past.sent, *clock, &what));
        };
        // Every byte of what was written last, and some of the rest.
        for at in (0..good.len()).filter(|at| at % 97 == seed as usize || at + 120 > good.len()) {
            for flip in [1, 0x80, 0xff] {
                let mut bad = good.clone();
                bad[at] ^= flip;
                with(bad, format!("seed {seed}, byte {at}"));
            }
            with(good[..at].to_vec(), format!("seed {seed}, cut after {at}"));
        }
        for case in 0..100 {
            let mut bad = good.clone();
            let (at, len) = (dice.below(bad.len()), 1 + dice.below(40));
            let end = bad.len().min(at + len);
            bad[at..end].fill(if case % 2 == 0 { 0 } else { dice.next() as u8 });
            if bad != *good {
                with(bad, format!("seed {seed}, bytes {at} to {end}"));
            }
        }
    }
}

// ================================================================ S15

/// Criterion 8, first half: files that the version before wrote, also those that it left behind when it was killed.
// rule: S15 v4
#[test]
fn s15_old_stores_go_on() {
    let ways: [(&str, &[&str]); 4] =
        [("put", &["put", "new", "1"]), ("ttl", &["put", "new", "1", "ttl", "1000"]), ("del", &["del", "milk"]), ("compact", &["compact"])];
    let room = Room::new();
    for (i, (files, number, scan)) in OLD.iter().enumerate() {
        for (way, args) in ways {
            let dir = room.at(&format!("{i}-{way}"));
            fs::create_dir(&dir).unwrap();
            for (name, len, parts) in *files {
                let mut bytes = vec![0; *len];
                for (at, hex) in *parts {
                    for n in 0..hex.len() / 2 {
                        bytes[at + n] = u8::from_str_radix(&hex[2 * n..2 * n + 2], 16).unwrap();
                    }
                }
                fs::write(dir.join(name), bytes).unwrap();
            }
            quiet(&say(&dir, &["scan"]), 0, scan);
            for line in scan.lines() {
                let (key, value) = line.split_once('\t').unwrap();
                quiet(&say(&dir, &["get", key]), 0, format!("{value}\n"));
            }
            let far = open(&later(&dir, 20 * MAX_SECONDS));
            assert_eq!(as_scan(&fine(holds(&far))), scan.as_bytes(), "nothing in it ends by itself");
            let next = number + u64::from(way != "compact");
            quiet(&say(&dir, args), 0, format!("ok {next}\n"));
            let mut all: BTreeMap<&str, &str> = scan.lines().map(|line| line.split_once('\t').unwrap()).collect();
            match way {
                "put" | "ttl" => drop(all.insert("new", "1")),
                "del" => drop(all.remove("milk")),
                _ => {}
            }
            let wanted: String = all.iter().map(|(k, v)| format!("{k}\t{v}\n")).collect();
            quiet(&say(&dir, &["scan"]), 0, wanted);
            if way == "ttl" {
                lasts(&dir, "new", 1000);
            }
        }
    }
}

/// Criterion 8, second half: without a time, every version can go on with the files.
// rule: S15 v4
#[test]
fn s15_the_same_files_without_a_time() {
    let room = Room::new();
    plain_commands(&room.at("shop"));
    for seed in 0..24u64 {
        let (one, two) = (Sim::new(seed), Sim::new(seed));
        plain_life(&one, seed, |store, changes| store.write(changes));
        goes_on_before(&one.files(), &format!("life {seed}, with write"));
        plain_life(&two, seed, |store, changes| store.write_timed(&changes.iter().map(|c| Timed::Plain(copy(c))).collect::<Vec<_>>()));
        assert!(two.files() == one.files(), "life {seed}, with write_timed");
    }
}
