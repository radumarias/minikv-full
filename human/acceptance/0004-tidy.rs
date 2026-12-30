//! HUMAN PART, AI-SIMULATED. The hidden acceptance tests of issue 4, files that stay small by themselves.
//!
//! Written from human/contracts/store.md and human/changes/0004-tidy.md alone, before there was any code for them.
//! The name of each test starts with its rule. Only the standard library is used.
#![cfg(not(loom))]

use minikv::store::{Change, Disk, Error, Store, Write as Timed};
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
    /// Everything that isn't safe lies in here.
    fresh: std::ops::Range<usize>,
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
    /// The most bytes that all files had together at any moment.
    peak: usize,
    /// How often another file became `minikv.data`.
    made: usize,
    /// All that is refused about `minikv.new`: "write", "sync" or "rename", and how often it was.
    refuses: &'static str,
    refused: usize,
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
    fn refuse(&mut self, name: &str, what: &str) -> io::Result<()> {
        if name == "minikv.new" && self.refuses == what && !self.dead {
            self.refused += 1;
            return Err(fails("not with this file"));
        }
        Ok(())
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
        let gap = at.min(body.seen.len());
        if body.seen.len() < end {
            body.seen.resize(end, 0);
            body.state.resize(end, State::Fresh);
        }
        body.seen[at..end].copy_from_slice(bytes);
        body.state[at..end].fill(State::Fresh);
        body.fresh = if body.fresh.is_empty() { gap..end } else { body.fresh.start.min(gap)..body.fresh.end.max(end) };
        self.peak = self.peak.max(self.used());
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
        let fresh = std::mem::take(&mut body.fresh);
        for i in fresh.start..fresh.end.min(body.seen.len()) {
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
        *body = Body { fresh: 0..0, state: vec![State::Safe; now.len()], disk: now.clone(), seen: now };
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
            peak: 0,
            made: 0,
            refuses: "",
            refused: 0,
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
        d.refuse(name, "write")?;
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
        body.fresh.end = body.fresh.end.max(len as usize);
        Ok(())
    }
    fn sync(&mut self, name: &str) -> io::Result<()> {
        let mut d = self.0.borrow_mut();
        d.refuse(name, "sync").or_else(|e| d.sync(name, false).and(Err(e)))?;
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
        d.refuse(old, "rename")?;
        let id = *d.names.get(old).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        d.made += usize::from(new == "minikv.data");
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

/// One number for all files, their names and every byte.
fn fingerprint(files: &BTreeMap<String, Vec<u8>>) -> u64 {
    let mut sum = 0xcbf2_9ce4_8422_2325u64;
    for (name, bytes) in files {
        for b in name.bytes().chain((bytes.len() as u64).to_le_bytes()).chain(bytes.iter().copied()) {
            sum = (sum ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    sum
}

/// The files of a folder, by their names.
fn files_in(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let name = |path: &Path| path.file_name().unwrap().to_str().unwrap().to_string();
    picture(dir).iter().map(|(path, bytes)| (name(path), bytes.clone().unwrap())).collect()
}

/// What the first version wrote into `minikv.txt`.
const NOTE: &str = "5468697320666f6c6465722062656c6f6e677320746f207468652070726f6772616d206d696e696b762c207768696368206b65657073206b65797320616e642076616c75657320696e207468652066696c65206d696e696b762e646174612e20436f7079206f72206d6f7665207468652077686f6c6520666f6c6465722c20616e64206368616e6765206e6f7468696e6720696e2069742062792068616e642e0a";
/// The fingerprint of the files of `old_and_big`, made by the first version.
const OLD_AND_BIG: u64 = 0x2904_88a3_1981_1c38;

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

// ---------------------------------------------------------------- how big the files are

const MOST: usize = 10_000_000;

fn size(files: &BTreeMap<String, Vec<u8>>) -> usize {
    files.values().map(Vec::len).sum()
}

/// How big the files would be right after a `compact` at this moment.
fn compacted(files: &BTreeMap<String, Vec<u8>>, clock: u64) -> usize {
    let sim = Sim::with(files);
    sim.set_clock(clock);
    fine(open(&sim).compact());
    size(&sim.files())
}

/// What S18 allows after an `ok`.
#[track_caller]
fn small(files: &BTreeMap<String, Vec<u8>>, clock: u64) {
    let (now, least) = (size(files), compacted(files, clock));
    assert!(now <= 2_000_000 + 2 * least, "{now} bytes, and {least} after a compact");
}

fn size_of(dir: &Path) -> usize {
    size(&files_in(dir))
}

#[track_caller]
fn small_in(dir: &Path) {
    small(&files_in(dir), computer_clock());
}

/// Looks at the folder all the time while something works, and says what the most was that it saw.
fn watched(dir: &Path, work: impl FnOnce()) -> usize {
    let done = std::sync::atomic::AtomicBool::new(false);
    thread::scope(|s| {
        let watcher = s.spawn(|| {
            let mut most = 0;
            while !done.load(Ordering::SeqCst) {
                let sizes = fs::read_dir(dir).into_iter().flatten().filter_map(|e| Some(e.ok()?.metadata().ok()?.len() as usize));
                most = most.max(sizes.sum());
                thread::sleep(Duration::from_micros(200));
            }
            most
        });
        // The watcher has to end, also if this fails.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
        done.store(true, Ordering::SeqCst);
        let most = watcher.join().unwrap();
        if let Err(e) = result {
            std::panic::resume_unwind(e);
        }
        most
    })
}

/// A value of this length that differs for each `n`.
fn value(n: usize, len: usize) -> String {
    let mut text = format!("{n:010}").repeat(len / 10 + 1);
    text.truncate(len);
    text
}

/// A `load` that stays open.
struct Open(Child, std::process::ChildStdin, mpsc::Receiver<String>);

impl Open {
    fn new(dir: &Path) -> Open {
        let mut child = command(dir, &["load"]).stdin(Stdio::piped()).spawn().unwrap();
        let stdin = child.stdin.take().unwrap();
        let hear = lines_of(&mut child);
        Open(child, stdin, hear)
    }
    /// The answer to a line, or nothing if the program ends instead.
    fn say(&mut self, line: &str) -> Option<u64> {
        let _ = self.1.write_all(line.as_bytes()).and_then(|()| self.1.write_all(b"\n"));
        let answer = self.2.recv_timeout(LONG).ok()?;
        Some(answer.trim_end().strip_prefix("ok ").unwrap().parse().unwrap())
    }
    fn end(self) -> Said {
        let Open(child, stdin, _) = self;
        drop(stdin);
        end_of(child, LONG)
    }
}

// ---------------------------------------------------------------- files as the first version wrote them

fn crc(before: u64, bytes: &[u8]) -> u64 {
    static TABLE: std::sync::OnceLock<Vec<u64>> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let step = |v: u64| if v & 1 == 1 { (v >> 1) ^ 0xc96c_5795_d787_0f42 } else { v >> 1 };
        (0..256).map(|b| (0..8).fold(b, |v, _| step(v))).collect()
    });
    !bytes.iter().fold(!before, |sum, b| (sum >> 8) ^ table[((sum ^ u64::from(*b)) & 255) as usize])
}

/// The files of a store in which the first version wrote these values, one after the other, and never said `compact`.
fn old_store(writes: impl Iterator<Item = (String, Option<String>)>) -> BTreeMap<String, Vec<u8>> {
    let mut bytes = vec![0; 8192];
    let page = |number: u64, end: u64, sum: u64, which: u8| {
        let mut page = b"minikv 1".to_vec();
        [number, end, sum].iter().for_each(|n| page.extend(n.to_le_bytes()));
        page.push(which);
        page.resize(4088, 0);
        page.extend(crc(0, &page).to_le_bytes());
        page
    };
    let mut pages = [page(0, 8192, 0, 0), page(0, 8192, 0, 1)];
    let mut sum = 0;
    for (n, (key, value)) in writes.enumerate() {
        let mut record = vec![128 + if value.is_some() { 1 } else { 2 }];
        let value = value.unwrap_or_default();
        record.extend((key.len() as u16).to_le_bytes());
        record.extend((value.len() as u32).to_le_bytes());
        record.extend(key.bytes().chain(value.bytes()));
        sum = crc(sum, &record);
        bytes.extend(sum.to_le_bytes());
        bytes.extend(record);
        pages[n % 2] = page(n as u64 + 1, bytes.len() as u64, sum, (n % 2) as u8);
    }
    bytes[..4096].copy_from_slice(&pages[0]);
    bytes[4096..8192].copy_from_slice(&pages[1]);
    let note = (0..NOTE.len() / 2).map(|n| u8::from_str_radix(&NOTE[2 * n..2 * n + 2], 16).unwrap()).collect();
    BTreeMap::from([("minikv.data".into(), bytes), ("minikv.txt".into(), note)])
}

/// 40 values of 500,000 bytes under two keys, one of them deleted at the end.
fn old_and_big() -> BTreeMap<String, Vec<u8>> {
    let writes = (0..40).map(|n| (["a", "b"][n % 2].to_string(), Some(value(n, 500_000))));
    old_store(writes.chain([("milk".into(), Some("2".into())), ("b".into(), None)]))
}

fn lay_out(dir: &Path, files: &BTreeMap<String, Vec<u8>>) {
    fs::create_dir(dir).unwrap();
    files.iter().for_each(|(name, bytes)| fs::write(dir.join(name), bytes).unwrap());
}

// ---------------------------------------------------------------- big stories on a simulated disk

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
    fn send(&mut self, writes: &[Sent], now: u64, together: bool) {
        let before = self.sent.len();
        self.sent.extend(writes.iter().map(|one| Sent { ends: one.seconds.map(|s| now + s * 1000), ..one.clone() }));
        let first = if together { self.sent.len() } else { before + 1 };
        self.whole.extend(first..=self.sent.len());
    }
}

/// Opens the store after some trouble and checks that it holds what the first M writes left. `None` if the disk refused.
fn looked_at(sim: &Sim, past: &mut Past, what: &str) -> Option<Store<Sim>> {
    let store = match Store::open(sim.clone()) {
        Ok(store) => store,
        Err(Error::Io(_)) => return None,
        Err(other) => panic!("{what}: trouble is no damage, but: {other}"),
    };
    let m = store.number() as usize;
    assert!(m >= past.sure, "{what}: {} writes were sure, and only {m} are there", past.sure);
    assert!(m <= past.sent.len(), "{what}: number {m}, but only {} writes were sent", past.sent.len());
    assert!(m == 0 || past.whole.contains(&m), "{what}: number {m} is in the middle of a batch");
    past.sent.truncate(m);
    past.whole.split_off(&(m + 1));
    match holds(&store) {
        Ok(map) => assert!(map == after(&past.sent, sim.clock()), "{what}: not what the first {m} writes left"),
        Err(Error::Io(_)) => return None,
        Err(other) => panic!("{what}: trouble is no damage, but: {other}"),
    }
    Some(store)
}

fn send_to(store: &mut Store<Sim>, writes: &[Sent], together: bool) -> Result<u64, Error> {
    let writes: Vec<Timed> = writes.iter().map(Sent::as_write).collect();
    if together { store.write_batch(&writes) } else { store.write_timed(&writes) }
}

fn big_writes(dice: &mut Dice) -> Vec<Sent> {
    (0..1 + dice.below(3))
        .map(|_| {
            let key = ["a", "b", "c", "dd"][dice.below(4)];
            let len = [0, 9, 700, 100_000, 250_000, 400_000][dice.below(6)];
            match dice.below(8) {
                0 => del(key),
                1 => put_for(key, &value(dice.below(1000), len), 1 + dice.below(5) as u64),
                _ => put(key, &value(dice.below(1000), len)),
            }
        })
        .collect()
}

/// Long stories in which the file gets too big again and again. If nothing ever refuses, it is small after each `ok`,
/// and there are never more than 10,000,000 bytes, however often something is killed.
fn big_stories(count: u64, first: u64, troubles: &[Trouble]) {
    let refuses = troubles.contains(&Trouble::Refuse);
    for seed in first..first + count {
        let what = format!("seed {seed}");
        let sim = Sim::new(seed);
        let mut dice = Dice(seed ^ 0x7171);
        let mut past = Past::default();
        for round in 0..9 {
            if round < 8 {
                sim.plan([12, 40, 90][dice.below(3)] + dice.below(30) as u64, troubles[dice.below(troubles.len())]);
            }
            let mut power = dice.one_in(2);
            if let Some(mut store) = looked_at(&sim, &mut past, &what) {
                for _ in 0..9 {
                    sim.wait([0, 0, 1000, 3000][dice.below(4)]);
                    let (writes, together) = (big_writes(&mut dice), dice.one_in(2));
                    past.send(&writes, sim.clock(), together);
                    match send_to(&mut store, &writes, together) {
                        Ok(n) => {
                            assert_eq!(n as usize, past.sent.len(), "{what}: the number of a write that was answered");
                            past.sure = past.sent.len();
                            if let Ok(map) = holds(&store) {
                                assert!(map == after(&past.sent, sim.clock()), "{what}: an open store shows something else");
                            }
                            if !refuses && dice.one_in(6) {
                                small(&sim.files(), sim.clock());
                            }
                        }
                        Err(Error::Io(_)) => break,
                        Err(other) => panic!("{what}: {other}"),
                    }
                }
            } else {
                power = false;
            }
            sim.stop(power);
        }
        let mut store = looked_at(&sim, &mut past, &what).expect("the disk works");
        past.send(&[put("end", "1")], sim.clock(), false);
        assert_eq!(fine(send_to(&mut store, &[put("end", "1")], false)) as usize, past.sent.len(), "{what}");
        past.sure = past.sent.len();
        small(&sim.files(), sim.clock());
        drop(store);
        looked_at(&sim, &mut past, &what).expect("the disk works");
        if !refuses {
            assert!(sim.0.borrow().peak <= MOST, "{what}: {} bytes at some moment", sim.0.borrow().peak);
        }
    }
}

/// A store with 200,000 bytes in it whose file is just below the limit. The next write of 200,000 bytes is too much.
fn nearly_too_big(seed: u64) -> (Sim, Past) {
    static MADE: std::sync::OnceLock<BTreeMap<String, Vec<u8>>> = std::sync::OnceLock::new();
    let writes: Vec<Sent> = (0..12).map(|n| put("a", &value(n, 200_000))).chain([put("keep", "1"), put_for("later", "x", 1000)]).collect();
    let files = MADE.get_or_init(|| {
        let sim = Sim::new(0);
        writes.iter().for_each(|one| assert!(fine(send_to(&mut open(&sim), std::slice::from_ref(one), false)) > 0));
        sim.files()
    });
    let sim = Sim::with(files);
    sim.0.borrow_mut().dice = Dice(seed);
    let mut past = Past::default();
    past.send(&writes, NOON, false);
    past.sure = past.sent.len();
    (sim, past)
}

// ================================================================ S18

/// Criterion 1.
// rule: S18 v2
#[test]
fn s18_the_same_megabyte_all_day_long() {
    let room = Room::new();
    let dir = room.at("shop");
    let most = watched(&dir, || {
        for n in 0..100 {
            quiet(&say(&dir, &["put", "big", &value(n, 100_000)]), 0, oks([n as u64 + 1]));
            assert!(size_of(&dir) <= 2_000_000 + 2 * 108_400, "after {n}: {}", size_of(&dir));
        }
        small_in(&dir);
    });
    assert!(most <= 3_000_000, "{most} bytes at some moment");
    let most = watched(&dir, || {
        let lines: String = (0..100).map(|n| format!("put big {}\n", value(n, 1_000_000))).collect();
        quiet(&load(&dir, lines.as_bytes()), 0, oks(101..=200));
    });
    assert!(most <= MOST, "{most} bytes at some moment");
    small_in(&dir);
    quiet(&say(&dir, &["get", "big"]), 0, value(99, 1_000_000) + "\n");
    // Line by line, and small after each ok.
    let mut open = Open::new(&dir);
    for n in 0..12 {
        assert_eq!(open.say(&format!("put big {}", value(n, 1_000_000))), Some(201 + n as u64));
        assert!(size_of(&dir) <= 2_000_000 + 2 * 1_008_400, "after {n}: {}", size_of(&dir));
    }
    quiet(&open.end(), 0, "");
}

/// Criterion 2.
// rule: S18 v2
#[test]
fn s18_ten_thousand_keys_over_and_over() {
    let room = Room::new();
    let dir = room.at("shop");
    let all = |round: usize, keys: std::ops::Range<usize>| keys.map(|k| format!("put key{k} {}\n", value(round + k, 100))).collect::<String>();
    let most = watched(&dir, || {
        let lines: String = (0..50).map(|round| all(round, 0..10_000)).collect();
        let said = load(&dir, lines.as_bytes());
        assert_eq!((said.code, said.err.as_str()), (0, ""));
        assert!(said.out.ends_with(b"\nok 500000\n"));
        small_in(&dir);
        for n in 0..60 {
            quiet(&batch(&dir, all(n, 0..1000)), 0, oks([500_000 + 1000 * (n as u64 + 1)]));
            small_in(&dir);
        }
    });
    assert!(most <= MOST, "{most} bytes at some moment");
    let good: Map = (0..10_000).map(|k| (format!("key{k}").into_bytes(), value(k + if k < 1000 { 59 } else { 49 }, 100).into_bytes())).collect();
    assert!(say(&dir, &["scan"]).out == as_scan(&good));
}

/// Criterion 3, in three ways, and what is left is small also if keys end by themselves.
// rule: S18 v2, S14 v1
#[test]
fn s18_what_was_deleted_takes_no_room() {
    let room = Room::new();
    let fill: String = (0..100).map(|n| format!("put k{n} {}\n", value(n, 100_000))).collect();
    let dels: String = (0..100).map(|n| format!("del k{n}\n")).collect();
    for way in ["del", "load", "batch"] {
        let dir = room.at(way);
        load(&dir, fill.as_bytes()).is(0, oks(1..=100));
        assert!(size_of(&dir) > MOST);
        match way {
            "del" => (0..100).for_each(|n| quiet(&say(&dir, &["del", &format!("k{n}")]), 0, oks([101 + n]))),
            "load" => quiet(&load(&dir, dels.as_bytes()), 0, oks(101..=200)),
            _ => quiet(&batch(&dir, &dels), 0, "ok 200\n"),
        }
        assert!(size_of(&dir) <= 2_020_000, "{way}: {}", size_of(&dir));
        quiet(&say(&dir, &["scan"]), 0, "");
    }
    let sim = Sim::new(1);
    let mut store = open(&sim);
    let writes: Vec<Sent> = (0..30).map(|n| put_for(&format!("k{n}"), &value(n, 100_000), 10)).collect();
    say_to(&mut store, &writes);
    say_to(&mut store, &[put_for("later", &value(1, 1000), 100)]);
    sim.wait(9999);
    say_to(&mut store, &[put("a", "1")]);
    assert_eq!(open(&sim).keys().len(), 32);
    sim.wait(1);
    say_to(&mut store, &[put("a", "2")]);
    small(&sim.files(), sim.clock());
    assert_eq!(fine(holds(&store)).len(), 2);
    // A time isn't made longer or shorter by that.
    sim.wait(89_999);
    assert_eq!(open(&sim).keys().len(), 2);
    sim.wait(1);
    assert_eq!(open(&sim).keys(), [b"a"]);
}

/// By the calls, where every single moment counts: one more file as big as after a `compact`, and no more.
// rule: S18 v2
#[test]
fn s18_at_every_moment() {
    for (len, keys, count) in [(1000, 5, 6000), (90_000, 11, 200), (300_000, 3, 60), (990_000, 1, 20)] {
        let sim = Sim::new(len as u64);
        let mut store = open(&sim);
        let mut most_after = 0;
        for n in 0..count {
            let writes = [put(&format!("k{}", n % keys), &value(n, len))];
            assert_eq!(fine(send_to(&mut store, &writes, false)), n as u64 + 1);
            let now = sim.0.borrow().used();
            most_after = most_after.max(now);
            if n % 100 == 0 || len > 10_000 {
                small(&sim.files(), sim.clock());
            }
        }
        let full = 8192 + 200 + keys * (len + 40);
        assert!(most_after <= 2_000_000 + 2 * full);
        assert!(sim.0.borrow().peak <= 2_000_000 + 3 * full, "{len}: {} at some moment", sim.0.borrow().peak);
        // And it isn't done all the time: about as much as the new file has, and 2,000,000 more, comes in between.
        let (written, made) = (count * (len + 20), sim.0.borrow().made);
        assert!(made <= 2 + 2 * written / (2_000_000 + full), "{made} times for {written} bytes");
        assert!(made >= written / (2_000_000 + 2 * full) / 2, "only {made} times");
    }
}

/// The write before was cut short at any place, and nothing had to be tidied yet. Making up for that takes no more room.
// rule: S18 v2
#[test]
fn s18_after_a_write_that_was_cut_short() {
    for call in 0..40 {
        let (sim, mut past) = nearly_too_big(call);
        let full = compacted(&sim.files(), sim.clock());
        for n in 0..3 {
            sim.plan(call, Trouble::Kill);
            past.send(&[put("b", "1")], sim.clock(), false);
            if Store::open(sim.clone()).and_then(|mut s| send_to(&mut s, &[put("b", "1")], false)).is_ok() {
                past.sure = past.sent.len();
            }
            sim.stop(false);
            drop(looked_at(&sim, &mut past, "cut short").expect("the disk works"));
            if n == 1 {
                past.send(&[put("c", "1")], sim.clock(), false);
                assert_eq!(fine(send_to(&mut open(&sim), &[put("c", "1")], false)) as usize, past.sent.len());
                past.sure = past.sent.len();
                small(&sim.files(), sim.clock());
            }
        }
        let peak = sim.0.borrow().peak;
        assert!(peak <= 2_000_000 + 3 * (full + 100), "killed at {call}: {peak} bytes at some moment, and {full} after a compact");
    }
}

/// Criterion 7: a big store of the first version. Looking changes nothing, and any kind of write makes it small.
// rule: S18 v2, S19 v1, S15 v4
#[test]
fn s18_an_old_store_gets_small() {
    let room = Room::new();
    let old = old_and_big();
    assert_eq!(fingerprint(&old), OLD_AND_BIG, "these are the files that the first version wrote");
    let scan = format!("a\t{}\nmilk\t2\n", value(38, 500_000));
    let ways: [(&str, &str, u64); 5] =
        [("put", "put aa 1", 43), ("del", "del nothing", 43), ("load", "put aa 1\n", 43), ("batch", "put aa 1\nput zz 2\n", 44), ("ttl", "put aa 1 ttl 1000", 43)];
    for (way, words, number) in ways {
        let dir = room.at(way);
        lay_out(&dir, &old);
        let before = picture(&dir);
        quiet(&say(&dir, &["scan"]), 0, &scan);
        quiet(&say(&dir, &["get", "milk"]), 0, "2\n");
        quiet(&say(&dir, &["get", "b"]), 1, "");
        // A batch without any line changes nothing either.
        quiet(&batch(&dir, ""), 0, "ok 42\n");
        assert!(picture(&dir) == before, "{way}");
        let most = watched(&dir, || {
            let said = match way {
                "load" | "batch" => feed(&dir, way, words.as_bytes()),
                _ => say(&dir, &words.split(' ').collect::<Vec<_>>()),
            };
            quiet(&said, 0, oks([number]));
        });
        assert!(most <= size(&old) + 600_000, "{way}: {most}");
        small_in(&dir);
        let mut wanted = scan.clone();
        if way != "del" {
            wanted = wanted.replace("milk", "aa\t1\nmilk");
        }
        if way == "batch" {
            wanted += "zz\t2\n";
        }
        quiet(&say(&dir, &["scan"]), 0, wanted);
        assert_eq!(files_in(&dir).keys().collect::<Vec<_>>(), ["minikv.data", "minikv.txt"]);
    }
}

/// What a killed command left there is taken away by the next one that writes, and by nobody else. Other files stay.
// rule: S18 v2, S8 v1
#[test]
fn s18_leftovers_and_other_files() {
    let room = Room::new();
    let dir = room.at("shop");
    say(&dir, &["put", "a", "1"]).is(0, "ok 1\n");
    fs::write(dir.join("mine.txt"), "mine").unwrap();
    fs::create_dir(dir.join("minikv.old")).unwrap();
    let mut number = 1;
    for (way, words) in [("put", "put b 2"), ("del", "del b"), ("load", "put b 3\n"), ("batch", "put b 4\ndel c\n"), ("compact", "compact"), ("big", "")] {
        fs::write(dir.join("minikv.new"), vec![7; 3_000_000]).unwrap();
        let before = picture(&dir);
        assert_eq!(say(&dir, &["get", "a"]).out, b"1\n");
        assert_eq!(say(&dir, &["scan"]).code, 0);
        assert!(picture(&dir) == before);
        let said = match way {
            "load" | "batch" => feed(&dir, way, words.as_bytes()),
            "big" => load(&dir, (0..4).map(|n| format!("put a {}\n", value(n, 900_000))).collect::<String>().as_bytes()),
            _ => say(&dir, &words.split(' ').collect::<Vec<_>>()),
        };
        assert_eq!((said.code, said.err.as_str()), (0, ""), "{way}");
        number += match way { "compact" => 0, "batch" => 2, "big" => 4, _ => 1 };
        assert!(said.out.ends_with(format!("ok {number}\n").as_bytes()), "{way}");
        assert!(!dir.join("minikv.new").exists(), "{way}");
        assert_eq!(fs::read(dir.join("mine.txt")).unwrap(), b"mine");
        assert!(dir.join("minikv.old").is_dir());
        fs::write(dir.join("mine.txt"), "mine").unwrap();
    }
    fs::remove_file(dir.join("mine.txt")).unwrap();
    fs::remove_dir(dir.join("minikv.old")).unwrap();
    small_in(&dir);
}

// ================================================================ S19

/// Criterion 4: many megabytes of all kinds of commands, and every answer as it always was.
// rule: S19 v1, S3 v2, S13 v2
#[test]
fn s19_every_answer_is_the_same() {
    let room = Room::new();
    let dir = room.at("shop");
    let mut dice = Dice(4);
    let mut there = Map::new();
    let mut number = 0;
    let most = watched(&dir, || {
        for step in 0..140 {
            let mut one = |there: &mut Map| {
                let key = format!("k{}", dice.below(6));
                if dice.one_in(5) {
                    there.remove(key.as_bytes());
                    return format!("del {key}\n");
                }
                let value = value(dice.below(1000), [3, 5000, 90_000, 180_000][dice.below(4)]);
                there.insert(key.clone().into_bytes(), value.clone().into_bytes());
                format!("put {key} {value}\n")
            };
            match step % 7 {
                0..=2 => {
                    let line = one(&mut there);
                    number += 1;
                    if line.len() < 100_000 {
                        quiet(&say(&dir, &line.trim_end().splitn(3, ' ').collect::<Vec<_>>()), 0, oks([number]));
                    } else {
                        quiet(&load(&dir, line.as_bytes()), 0, oks([number]));
                    }
                }
                3 | 4 => {
                    let lines: String = (0..8).map(|_| one(&mut there)).collect();
                    quiet(&load(&dir, lines.as_bytes()), 0, oks(number + 1..=number + 8));
                    number += 8;
                }
                5 => {
                    let lines: String = (0..5).map(|_| one(&mut there)).collect();
                    number += 5;
                    quiet(&batch(&dir, &lines), 0, oks([number]));
                }
                _ => {
                    quiet(&say(&dir, &["scan"]), 0, as_scan(&there));
                    let key = format!("k{}", step % 6);
                    match there.get(key.as_bytes()) {
                        Some(value) => quiet(&say(&dir, &["get", &key]), 0, [&value[..], b"\n"].concat()),
                        None => quiet(&say(&dir, &["get", &key]), 1, ""),
                    }
                }
            }
            if step % 7 < 6 {
                assert!(size_of(&dir) <= 2_000_000 + 2 * (8400 + as_scan(&there).len() + 40 * there.len()), "step {step}");
            }
        }
    });
    assert!(most <= MOST, "{most}");
    // `compact` is as it was: as small as it can be.
    quiet(&say(&dir, &["compact"]), 0, oks([number]));
    assert!(size_of(&dir) <= 10_000 + as_scan(&there).len() + 32 * there.len());
    quiet(&say(&dir, &["scan"]), 0, as_scan(&there));
}

/// Criterion 5, with the real program: killed at any moment, again and again, and never tidied up in between.
// rule: S19 v1, S18 v2, S1 v3, S2 v1
#[test]
fn s19_killed_again_and_again() {
    let room = Room::new();
    let dir = room.at("shop");
    let mut dice = Dice(5);
    say(&dir, &["put", "first", "1"]).is(0, "ok 1\n");
    let mut sure = 1u64;
    let most = watched(&dir, || {
        for round in 0..90usize {
            let kind = ["load", "batch", "put"][round % 3];
            let lines: Vec<String> = (0..4).map(|n| format!("put k{} {}\n", n % 2, value(round * 4 + n, 480_000))).collect();
            let mut child = if kind == "put" {
                command(&dir, &["put", "k0", &value(round * 4, 100_000)]).spawn().unwrap()
            } else {
                command(&dir, &[kind]).stdin(Stdio::piped()).spawn().unwrap()
            };
            let stdin = child.stdin.take();
            let feed = thread::spawn(move || {
                if let Some(mut stdin) = stdin {
                    let _ = stdin.write_all(lines.concat().as_bytes());
                }
            });
            pause(dice.below(25) as u64);
            let _ = child.kill();
            let said = end_of(child, LONG);
            feed.join().unwrap();
            let text = String::from_utf8(said.out).unwrap();
            let answered = text.lines().filter_map(|l| l.strip_prefix("ok ")?.parse().ok()).max().unwrap_or(sure);
            // Another command that is killed right away, so that nobody gets to an `ok`.
            let sim = Sim::with(&files_in(&dir));
            let store = open(&sim);
            let number = store.number();
            let writes = match kind { "put" => 1, _ => 4 };
            assert!(number >= answered && number <= sure + writes, "round {round}: {number}, and {answered} were answered");
            assert!(kind != "batch" || number == sure || number == sure + 4, "round {round}: half of a batch");
            if number > sure {
                let (last, len) = if kind == "put" { (0, 100_000) } else { ((number - sure) as usize - 1, 480_000) };
                let found = fine(store.get(format!("k{}", last % 2).as_bytes())).unwrap();
                assert!(found == value(round * 4 + last, len).into_bytes(), "round {round}");
            }
            assert_eq!(fine(store.get(b"first")).as_deref(), Some(&b"1"[..]));
            sure = number;
            if round % 15 == 14 {
                sure += 1;
                quiet(&say(&dir, &["put", "next", "1"]), 0, oks([sure]));
                small_in(&dir);
            }
        }
    });
    assert!(most <= MOST, "{most} bytes at some moment");
}

/// Killed at the same place every time, right before it would be done: the folder doesn't grow, and the next one that isn't killed is quick and right.
// rule: S19 v1, S18 v2
#[test]
fn s19_always_killed_at_the_same_call() {
    for at in 0..34 {
        let (sim, mut past) = nearly_too_big(at);
        for round in 0..12 {
            sim.plan(at, Trouble::Kill);
            let writes = [put("a", &value(round, 200_000)), put("b", &value(round, 150_000))];
            past.send(&writes, sim.clock(), round % 2 == 0);
            let done = Store::open(sim.clone()).and_then(|mut s| send_to(&mut s, &writes, round % 2 == 0));
            sim.stop(round % 4 == 3);
            if done.is_ok() {
                past.sure = past.sent.len();
            }
            let what = format!("killed at {at}, round {round}");
            looked_at(&sim, &mut past, &what).expect("the disk works");
            past.sure = past.sent.len();
        }
        let peak = sim.0.borrow().peak;
        assert!(peak <= 2_000_000 + 3 * 370_000, "killed at {at}: {peak} bytes at some moment");
        past.send(&[put("c", "1")], sim.clock(), false);
        assert_eq!(fine(send_to(&mut open(&sim), &[put("c", "1")], false)) as usize, past.sent.len());
        past.sure = past.sent.len();
        small(&sim.files(), sim.clock());
        looked_at(&sim, &mut past, "at the end").expect("the disk works");
    }
}

/// While it tidies: every kind of trouble at every call, for every kind of write.
// rule: S19 v1, S1 v3, S2 v1, S12 v2, S16 v1
#[test]
fn s19_trouble_at_every_call() {
    let last = value(99, 200_000);
    let kinds: [(Vec<Sent>, bool); 3] =
        [(vec![put("a", &last)], false), (vec![put("a", &last), del("keep"), put("b", "2")], true), (vec![put_for("a", &last, 50), put("a", &last), del("b")], false)];
    for (writes, together) in &kinds {
        for (what, power) in [(Trouble::Kill, false), (Trouble::Power, true), (Trouble::Refuse, false), (Trouble::Refuse, true)] {
            for call in 0..36 {
                let (sim, mut past) = nearly_too_big(call);
                let what_text = format!("{what:?} at {call}, {} writes", writes.len());
                let Ok(mut store) = Store::open(sim.clone()) else { panic!("nothing was in the way") };
                sim.plan(call, what);
                past.send(writes, sim.clock(), *together);
                let mut answered = send_to(&mut store, writes, *together);
                if let Ok(n) = answered {
                    assert_eq!(n as usize, past.sent.len(), "{what_text}");
                    past.sure = past.sent.len();
                    // It goes on as if nothing had been.
                    past.send(&[put("more", "1")], sim.clock(), false);
                    answered = send_to(&mut store, &[put("more", "1")], false);
                    if answered.is_ok() {
                        past.sure = past.sent.len();
                    }
                }
                assert!(matches!(answered, Ok(_) | Err(Error::Io(_))), "{what_text}");
                sim.stop(power);
                let mut store = looked_at(&sim, &mut past, &what_text).expect("the disk works");
                past.send(writes, sim.clock(), *together);
                assert_eq!(fine(send_to(&mut store, writes, *together)) as usize, past.sent.len(), "{what_text}");
                past.sure = past.sent.len();
                sim.stop(true);
                looked_at(&sim, &mut past, &what_text).expect("the disk works");
                small(&sim.files(), sim.clock());
            }
        }
    }
}

// rule: S19 v1, S18 v2, S1 v3, S2 v1
#[test]
fn s19_big_stories_with_kills() {
    big_stories(50, 0, &[Trouble::Kill, Trouble::Power]);
}

// rule: S19 v1, S18 v2, S1 v3, S2 v1
#[test]
fn s19_big_stories_with_power_cuts() {
    big_stories(50, 500, &[Trouble::Power]);
}

// rule: S19 v1, S12 v2
#[test]
fn s19_big_stories_with_a_disk_that_refuses() {
    big_stories(70, 1000, &[Trouble::Refuse, Trouble::Refuse, Trouble::Power]);
}

/// Criterion 6: room for the write and not for another file. It answers with `ok`, and tries again later.
// rule: S19 v1, S12 v2, S18 v2
#[test]
fn s19_no_room_to_tidy() {
    for way in ["room", "write", "sync", "rename"] {
        let (sim, mut past) = nearly_too_big(5);
        let block = |on: bool| {
            let mut d = sim.0.borrow_mut();
            match way {
                "room" => d.room = if on { d.used() + 150_000 } else { usize::MAX },
                _ => d.refuses = if on { way } else { "" },
            }
        };
        let mut store = open(&sim);
        let mut write = |store: &mut Store<Sim>, one: Sent| {
            past.send(std::slice::from_ref(&one), sim.clock(), false);
            let answered = send_to(store, &[one], false);
            assert_eq!(answered.unwrap_or_else(|e| panic!("{way}: {e}")) as usize, past.sent.len(), "{way}");
            past.sure = past.sent.len();
        };
        // Small writes until it is too much, and then more.
        block(true);
        let before = sim.0.borrow().used();
        for n in 0..90 {
            write(&mut store, put("x", &value(n, 1000)));
        }
        assert!(sim.0.borrow().used() > before + 90_000, "{way}: it can't have got small");
        assert!(way == "room" || (1..10).contains(&sim.0.borrow().refused), "{way}: tried {} times", sim.0.borrow().refused);
        assert_eq!(fine(holds(&store)).len(), 4);
        assert!(!sim.files().contains_key("minikv.new"), "{way}: a part of a new file takes room");
        // The next command is no better off. Then there is room again, and the one after it makes the files small.
        let mut other = open(&sim);
        write(&mut other, put("b", "1"));
        block(false);
        let copy = Sim::with(&sim.files());
        assert_eq!(fine(send_to(&mut open(&copy), &[del("nothing")], false)) as usize, 14 + 90 + 1 + 1);
        small(&copy.files(), copy.clock());
        assert!(size(&copy.files()) < 300_000);
        // The one that is still open does it after 2,000,000 more bytes at the latest.
        for n in 0..23 {
            write(&mut other, put("c", &value(n, 100_000)));
        }
        small(&sim.files(), sim.clock());
        sim.stop(true);
        drop(looked_at(&sim, &mut past, way).expect("the disk works"));
    }
}

/// Criterion 9: damage that comes while a `load` is open.
// rule: S19 v1, S11 v2
#[test]
fn s19_damage_is_told_while_it_tidies() {
    let room = Room::new();
    for (n, place) in [0usize, 50_000, 99_999].into_iter().enumerate() {
        let dir = room.at(&format!("shop{n}"));
        let precious = value(777, 100_000);
        let mut open = Open::new(&dir);
        assert_eq!(open.say(&format!("put precious {precious}")), Some(1));
        assert_eq!(open.say(&format!("put big {}", value(0, 300_000))), Some(2));
        let mut bytes = fs::read(dir.join("minikv.data")).unwrap();
        let start = bytes.windows(8).position(|w| w == b"precious").unwrap() + 8;
        bytes[start + place] ^= 4;
        let one = fs::File::options().write(true).open(dir.join("minikv.data")).unwrap();
        std::os::unix::fs::FileExt::write_all_at(&one, &bytes[start + place..=start + place], (start + place) as u64).unwrap();
        let mut before = files_in(&dir);
        let mut last = 2;
        loop {
            assert!(last < 40, "it tidied a damaged store, or never");
            match open.say(&format!("put big {}", value(last as usize, 300_000))) {
                Some(number) => assert_eq!(number, last + 1),
                None => break,
            }
            last += 1;
            before = files_in(&dir);
        }
        assert!(last > 5, "it was told before anybody looked at it");
        let said = open.end();
        assert_eq!(said.code, 3);
        assert!(said.err.contains("minikv.data"), "{}", said.err);
        assert!(files_in(&dir) == before, "a file is not as it was after the last ok");
        // The next command says it too.
        let said = say(&dir, &["put", "a", "1"]);
        said.is(3, "");
        assert!(files_in(&dir) == before);
    }
    // By the calls.
    let (sim, _) = nearly_too_big(1);
    let mut store = open(&sim);
    say_to(&mut store, &[put("precious", &value(5, 1000)), put("a", &value(1, 100_000))]);
    let at = {
        let mut d = sim.0.borrow_mut();
        let id = d.names["minikv.data"];
        let seen = &mut d.bodies.get_mut(&id).unwrap().seen;
        let at = seen.windows(8).rposition(|w| w == b"precious").unwrap() + 500;
        seen[at] ^= 1;
        at
    };
    let files = sim.files();
    let mut result = Ok(0);
    for n in 0..40 {
        let before = sim.files();
        result = send_to(&mut store, &[put("a", &value(n, 100_000))], false);
        if result.is_err() {
            assert!(sim.files() == before, "its write isn't carried out");
            break;
        }
    }
    assert!(matches!(result, Err(Error::Damaged(_))), "nobody said that byte {at} of {} is damaged", files["minikv.data"].len());
}

/// Others who look, wait or write at the same time notice nothing either.
// rule: S19 v1, S9 v1
#[test]
fn s19_others_at_the_same_time() {
    let room = Room::new();
    let dir = room.at("shop");
    let fixed: String = (0..20).map(|n| format!("put fixed{n:02} {}\n", value(n, 20_000))).collect();
    load(&dir, fixed.as_bytes()).is(0, oks(1..=20));
    // Somebody reads very slowly what is there now.
    let mut slow = command(&dir, &["scan"]).spawn().unwrap();
    let mut out = vec![0];
    slow.stdout.as_mut().unwrap().read_exact(&mut out).unwrap();
    let mut open = Open::new(&dir);
    assert_eq!(open.say("put mine 1"), Some(21));
    pause(300);
    let most = watched(&dir, || {
        thread::scope(|s| {
            for who in 0..3 {
                let dir = &dir;
                s.spawn(move || {
                    for n in 0..8 {
                        let lines: String = (0..4).map(|i| format!("put w{who} {}\n", value(n * 4 + i, 200_000))).collect();
                        let said = if n % 2 == 0 { load(dir, lines.as_bytes()) } else { batch(dir, &lines) };
                        assert_eq!((said.code, said.err.as_str()), (0, ""));
                    }
                });
            }
            for _ in 0..25 {
                let said = say(&dir, &["scan"]);
                assert_eq!((said.code, said.err.as_str()), (0, ""));
                let text = String::from_utf8(said.out).unwrap();
                assert_eq!(text.lines().filter(|l| l.starts_with("fixed") && l.len() == 20_008).count(), 20);
                assert!(text.contains("mine\t1\n"));
            }
        });
    });
    assert!(most <= MOST, "{most}");
    // The one that was open all the time goes on with the new file.
    assert_eq!(open.say("put mine 2"), Some(21 + 96 + 1));
    quiet(&open.end(), 0, "");
    small_in(&dir);
    quiet(&say(&dir, &["get", "mine"]), 0, "2\n");
    slow.stdout.take().unwrap().read_to_end(&mut out).unwrap();
    assert_eq!(slow.wait().unwrap().code(), Some(0));
    let text = String::from_utf8(out).unwrap();
    assert!(text == (0..20).map(|n| format!("fixed{n:02}\t{}\n", value(n, 20_000))).collect::<String>());
}

/// Criterion 8.
// rule: S10 v1, S18 v2
#[test]
fn s10_a_hundred_thousand_keys_that_are_tidied() {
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
    let some = |round: usize, keys: usize| (0..keys).map(|k| format!("put key-{k:016} {}\n", value(round + k, 100))).collect::<String>();
    fs::write(&file, some(0, 100_000)).unwrap();
    assert!(timed(&["load"], 300).ends_with(b"\nok 100000\n"));
    fs::write(&file, (1..8).map(|round| some(round, 50_000)).collect::<String>()).unwrap();
    assert!(timed(&["load"], 300).ends_with(b"\nok 450000\n"));
    let whole = 8400 + 100_000 * (20 + 100 + 15);
    assert!(size_of(&dir) <= 2_000_000 + 2 * whole);
    // Batches of 1000 lines bring it near the limit, and single writes over it.
    fs::write(&file, some(8, 1000)).unwrap();
    let (mut number, mut shrank) = (450_000, 0);
    for _ in 0..130 {
        let before = size_of(&dir);
        number += 1000;
        assert_eq!(timed(&["batch"], 5), oks([number]));
        shrank += usize::from(size_of(&dir) < before);
        if size_of(&dir) > 2_000_000 + 2 * whole - 140_000 {
            break;
        }
    }
    for n in 0..6 {
        let before = size_of(&dir);
        number += 1;
        assert_eq!(timed(&["put", "one", &value(n, 100_000)], 5), oks([number]));
        shrank += usize::from(size_of(&dir) < before);
        assert!(size_of(&dir) <= 2_000_000 + 2 * (whole + 100_100));
    }
    assert!(shrank > 0, "nothing was tidied while somebody looked at the clock");
    let scan = timed(&["scan"], 5);
    assert_eq!(scan.iter().filter(|b| **b == b'\n').count(), 100_001);
    let _ = fs::remove_dir_all(&target);
}
