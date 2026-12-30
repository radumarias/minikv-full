//! HUMAN PART, AI-SIMULATED. The hidden acceptance tests of issue 6, only if nobody was faster: `swap`.
//!
//! Written from human/contracts/ and human/changes/0006-swap.md alone, before there was any code for them.
//! The name of each test starts with its rule. Only the standard library is used. The helpers come from the tests of issue 5.
#![cfg(not(loom))]

use minikv::nodes::{Node, Out};
use minikv::store::{Change, Disk, Error, Store, Write as Timed};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::thread;
use std::time::{Duration, Instant};


// ---------------------------------------------------------------- the program, as a person types it

const PROGRAM: &str = env!("CARGO_BIN_EXE_minikv");
const LONG: Duration = Duration::from_secs(60);
/// The 10 seconds of N5, and a little more for a computer that runs many tests at once.
const SOON: Duration = Duration::from_millis(11_500);
/// The 5 seconds of N3, with the same.
const AT_ONCE: Duration = Duration::from_millis(5_700);

/// A folder of its own for each test. It goes away at the end.
struct Room(PathBuf);

impl Room {
    fn new() -> Room {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!("minikv-hidden6-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst));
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
    /// An exit code with a message on stderr and nothing on stdout.
    #[track_caller]
    fn refuses(&self, code: i32) {
        self.is(code, "");
        assert!(!self.err.trim().is_empty(), "there is no message on stderr");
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
    let (mut o, mut e) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let out = thread::spawn(move || {
        let mut b = Vec::new();
        let _ = o.read_to_end(&mut b);
        b
    });
    let err = thread::spawn(move || {
        let mut b = Vec::new();
        let _ = e.read_to_end(&mut b);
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
        thread::sleep(Duration::from_millis(2));
    }
}

#[track_caller]
fn say<A: AsRef<[u8]>>(dir: &Path, args: &[A]) -> Said {
    end_of(command(dir, args).spawn().unwrap(), LONG)
}

#[track_caller]
fn feed(dir: &Path, what: &str, lines: &[u8]) -> Said {
    let mut child = command(dir, &[what]).stdin(Stdio::piped()).spawn().unwrap();
    // Nobody has to read them.
    let _ = child.stdin.take().unwrap().write_all(lines);
    end_of(child, LONG)
}

/// Every file below a folder with what is in it, and every folder.
fn picture(folder: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut all = BTreeMap::new();
    let mut open = vec![folder.to_path_buf()];
    while let Some(at) = open.pop() {
        for entry in fs::read_dir(&at).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                all.insert(path.clone(), None);
                open.push(path);
            } else if let Ok(bytes) = fs::read(&path) {
                all.insert(path.clone(), Some(bytes));
            }
        }
    }
    all
}

fn pause(millis: u64) {
    thread::sleep(Duration::from_millis(millis));
}

// ---------------------------------------------------------------- nodes that really run

type Heard = Arc<Mutex<Vec<(Instant, String)>>>;

struct Running {
    child: Child,
    out: Heard,
    err: Heard,
}

fn listen_to(from: impl Read + Send + 'static) -> Heard {
    let heard = Heard::default();
    let tell = heard.clone();
    thread::spawn(move || {
        let mut from = BufReader::new(from);
        loop {
            let mut line = Vec::new();
            if from.read_until(b'\n', &mut line).unwrap_or(0) == 0 {
                return;
            }
            tell.lock().unwrap().push((Instant::now(), String::from_utf8_lossy(&line).into_owned()));
        }
    });
    heard
}

impl Running {
    fn new(dir: &Path, id: usize, list: &str) -> Running {
        let mut child = command(dir, &["node", &id.to_string(), list]).spawn().unwrap();
        let (out, err) = (listen_to(child.stdout.take().unwrap()), listen_to(child.stderr.take().unwrap()));
        Running { child, out, err }
    }
    fn stderr(&self) -> String {
        self.err.lock().unwrap().iter().map(|(_, line)| line.as_str()).collect()
    }
    fn runs(&mut self) -> bool {
        self.child.try_wait().unwrap().is_none()
    }
    fn signal(&self, what: &str) {
        assert!(Command::new("kill").args([what, &self.child.id().to_string()]).status().unwrap().success());
    }
    /// Nothing on stdout, and nothing twice on stderr within 10 seconds.
    #[track_caller]
    fn is_quiet(&self) {
        assert!(self.out.lock().unwrap().is_empty(), "a node printed something on stdout: {:?}", self.out.lock().unwrap());
        let mut last: HashMap<String, Instant> = HashMap::new();
        for (at, line) in self.err.lock().unwrap().iter() {
            if let Some(before) = last.insert(line.clone(), *at) {
                let gap = at.duration_since(before);
                assert!(gap >= Duration::from_millis(9_000), "said the same thing again after {gap:?}: {line}");
            }
        }
        assert!(last.len() <= 20, "too many messages: {:?}", last.keys());
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Some computers in one: each node has an address of its own that begins with 127, and a folder.
struct Group {
    room: Room,
    addrs: Vec<String>,
    list: String,
    nodes: Vec<Option<Running>>,
}

fn addresses(n: usize) -> Vec<String> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let (pid, next) = (u64::from(std::process::id()), NEXT.fetch_add(1, Ordering::SeqCst));
    (0..n).map(|i| format!("127.{}.{}.{}:{}", 1 + pid % 200, next, i + 1, 7000 + pid / 200 % 500)).collect()
}

impl Group {
    fn new(n: usize) -> Group {
        let addrs = addresses(n);
        Group { room: Room::new(), list: addrs.join(","), addrs, nodes: (0..n).map(|_| None).collect() }
    }
    /// All of them run.
    fn running(n: usize) -> Group {
        let mut group = Group::new(n);
        group.start_all();
        group
    }
    fn dir(&self, id: usize) -> PathBuf {
        self.room.at(&format!("n{id}"))
    }
    fn start(&mut self, id: usize) {
        assert!(self.nodes[id].is_none());
        self.nodes[id] = Some(Running::new(&self.dir(id), id, &self.list));
    }
    fn start_all(&mut self) {
        (0..self.addrs.len()).filter(|id| self.nodes[*id].is_none()).collect::<Vec<_>>().into_iter().for_each(|id| self.start(id));
    }
    /// `kill -9`, and what it said.
    #[track_caller]
    fn kill(&mut self, id: usize) {
        let mut node = self.nodes[id].take().unwrap();
        assert!(node.runs(), "node {id} has ended by itself: {}", node.stderr());
        node.is_quiet();
    }
    fn others(&self, id: usize) -> Vec<usize> {
        (0..self.addrs.len()).filter(|other| *other != id).collect()
    }
    /// Asks all nodes in turn, again and again, until one says something else than `retry`. Which one, and what.
    #[track_caller]
    fn ask_within(&self, line: &str, within: Duration) -> (usize, String) {
        let start = Instant::now();
        // What a computer that doesn't answer at all takes doesn't count.
        let mut silent = Duration::ZERO;
        loop {
            for (id, addr) in self.addrs.iter().enumerate() {
                let asked = Instant::now();
                match Client::new(addr).and_then(|mut client| client.ask(line)) {
                    Ok(answer) if answer == "retry" => {}
                    Ok(answer) => return (id, answer),
                    Err(_) => silent += asked.elapsed(),
                }
                assert!(start.elapsed() - silent < within, "nobody answered `{}` within {within:?}. {}", short(line.as_bytes()), self.stderr());
            }
            pause(30);
        }
    }
    #[track_caller]
    fn ask(&self, line: &str) -> String {
        self.ask_within(line, SOON).1
    }
    /// The number of a write that got its `ok`.
    #[track_caller]
    fn write(&self, line: &str) -> u64 {
        ok(&self.ask(line))
    }
    /// The node that answers at the moment, with a new connection to it.
    #[track_caller]
    fn leader(&self) -> (usize, Client) {
        let id = self.ask_within("get nobody-ever-puts-this", SOON).0;
        (id, Client::new(&self.addrs[id]).unwrap())
    }
    fn stderr(&self) -> String {
        self.nodes.iter().enumerate().filter_map(|(id, n)| Some(format!("\nstderr of node {id}: {}", n.as_ref()?.stderr()))).collect()
    }
}

#[track_caller]
fn ok(answer: &str) -> u64 {
    answer.strip_prefix("ok ").and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("wanted `ok N` and got {}", short(answer.as_bytes())))
}

struct Client {
    stream: TcpStream,
    answers: BufReader<TcpStream>,
}

impl Client {
    fn new(addr: &str) -> io::Result<Client> {
        let stream = TcpStream::connect_timeout(&addr.parse().unwrap(), Duration::from_secs(5))?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(Duration::from_secs(8)))?;
        Ok(Client { answers: BufReader::new(stream.try_clone()?), stream })
    }
    fn send(&mut self, bytes: impl AsRef<[u8]>) -> io::Result<()> {
        self.stream.write_all(bytes.as_ref())
    }
    /// One line without its line break. An error if there is none any more.
    fn hear(&mut self) -> io::Result<Vec<u8>> {
        let mut line = Vec::new();
        self.answers.read_until(b'\n', &mut line)?;
        if line.pop() != Some(b'\n') {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(line)
    }
    fn ask_bytes(&mut self, line: impl AsRef<[u8]>) -> io::Result<Vec<u8>> {
        self.send([line.as_ref(), b"\n"].concat())?;
        self.hear()
    }
    fn ask(&mut self, line: &str) -> io::Result<String> {
        self.ask_bytes(line).map(|a| String::from_utf8_lossy(&a).into_owned())
    }
    /// Sends all lines at once and then reads the answers.
    fn ask_many(&mut self, lines: &[String]) -> io::Result<Vec<String>> {
        let all: String = lines.iter().map(|l| format!("{l}\n")).collect();
        let mut stream = self.stream.try_clone()?;
        let sends = thread::spawn(move || stream.write_all(all.as_bytes()));
        let answers = lines.iter().map(|_| self.hear().map(|a| String::from_utf8_lossy(&a).into_owned())).collect();
        let _ = sends.join().unwrap();
        answers
    }
}

// ---------------------------------------------------------------- S20, with the real program

/// How a `swap` prints `no`.
#[track_caller]
fn is_no(said: &Said) {
    said.is(1, "no\n");
    assert_eq!(said.err, "", "`no` says nothing on stderr");
}

#[track_caller]
fn is_ok(said: &Said, number: u64) {
    said.is(0, format!("ok {number}\n"));
    assert_eq!(said.err, "");
}

// rule: S20 v1, S3 v1
#[test]
fn s20_the_example_of_the_user() {
    let room = Room::new();
    let dir = room.at("shop");
    is_ok(&say(&dir, &["put", "seat", "free"]), 1);
    is_ok(&say(&dir, &["swap", "seat", "free", "anna"]), 2);
    let before = picture(&dir);
    is_no(&say(&dir, &["swap", "seat", "free", "bob"]));
    is_no(&say(&dir, &["swap", "table", "free", "bob"]));
    is_no(&say(&dir, &["swap", "seat", "", "bob"]));
    assert!(picture(&dir) == before, "a `no` has changed a file");
    say(&dir, &["get", "seat"]).is(0, "anna\n");
    is_ok(&say(&dir, &["put", "x", "1"]), 3);
    // From there on it goes like with any other value.
    is_ok(&say(&dir, &["swap", "seat", "anna", "free"]), 4);
    is_ok(&say(&dir, &["swap", "seat", "free", "bob"]), 5);
    is_ok(&say(&dir, &["del", "seat"]), 6);
    is_no(&say(&dir, &["swap", "seat", "bob", "free"]));
    is_no(&say(&dir, &["swap", "seat", "", "free"]));
    say(&dir, &["scan"]).is(0, "x\t1\n");
    is_ok(&say(&dir, &["compact"]), 6);
    is_ok(&say(&dir, &["swap", "x", "1", "2"]), 7);
}

// rule: S20 v1, S8 v1
#[test]
fn s20_where_there_is_no_store() {
    let room = Room::new();
    let dir = room.at("shop");
    is_no(&say(&dir, &["swap", "seat", "free", "anna"]));
    is_no(&say(&dir, &["swap", "seat", "", ""]));
    is_no(&say(&dir.join("a/b"), &["swap", "seat", "", "anna"]));
    assert!(!dir.exists(), "a `no` has made the folder");
    fs::create_dir(&dir).unwrap();
    is_no(&say(&dir, &["swap", "seat", "free", "anna"]));
    is_no(&say(&dir, &["swap", "seat", "", "anna"]));
    assert!(picture(&dir).is_empty(), "a `no` has made a file");
    // Somebody else's files don't matter, and stay.
    fs::write(dir.join("notes"), "mine").unwrap();
    is_no(&say(&dir, &["swap", "notes", "mine", "anna"]));
    assert_eq!(picture(&dir).len(), 1);
    is_ok(&say(&dir, &["put", "seat", "free"]), 1);
    is_ok(&say(&dir, &["swap", "seat", "free", "anna"]), 2);
    // A file that isn't a folder is trouble for every command.
    let file = room.at("file");
    fs::write(&file, "text").unwrap();
    say(&file, &["swap", "seat", "free", "anna"]).refuses(3);
    assert_eq!(fs::read(&file).unwrap(), b"text");
}

// rule: S7 v2, S20 v1
#[test]
fn s7_a_swap_that_is_typed_wrong() {
    let room = Room::new();
    let (no_folder, dir) = (room.at("none"), room.at("shop"));
    let long = "k".repeat(1025);
    for line in ["put a 1", "put b 1", "put ttl 5"] {
        feed(&dir, "load", line.as_bytes()).is(0, format!("ok {}\n", ["put a 1", "put b 1", "put ttl 5"].iter().position(|l| *l == line).unwrap() + 1));
    }
    let before = picture(&room.0);
    let wrong: Vec<Vec<&str>> = vec![
        vec!["swap"],
        vec!["swap", "a"],
        vec!["swap", "a", "1"],
        vec!["swap", "a", "1", "2", "3"],
        vec!["swap", "a", "1", "2", "ttl", "5"],
        vec!["swap", "a", "1", "2", "ttl"],
        vec!["swap", "", "1", "2"],
        vec!["swap", "", "", ""],
        vec!["swap", &long, "1", "2"],
        vec!["SWAP", "a", "1", "2"],
        vec!["swap ", "a", "1", "2"],
    ];
    for args in &wrong {
        for at in [&no_folder, &dir] {
            say(at, args).refuses(2);
        }
    }
    say(Path::new(""), &["swap", "a", "1", "2"]).refuses(2);
    assert!(picture(&room.0) == before, "something was made or changed");
    // These only look wrong. The longest key is fine, too.
    is_ok(&say(&dir, &["swap", "ttl", "5", "ttl"]), 4);
    say(&dir, &["get", "ttl"]).is(0, "ttl\n");
    is_ok(&say(&dir, &["put", &long[1..], ""]), 5);
    is_ok(&say(&dir, &["swap", &long[1..], "", "1"]), 6);
}

// rule: S20 v1, S4 v2
#[test]
fn s20_byte_by_byte() {
    let room = Room::new();
    let dir = room.at("shop");
    // Every byte but 0, which no command can be given.
    let all: Vec<u8> = (1..=255).collect();
    let mut number = 1;
    is_ok(&say(&dir, &[&b"put"[..], &all, &all]), number);
    let near: Vec<Vec<u8>> = vec![all[1..].to_vec(), all[..254].to_vec(), [&all[..], b" "].concat(), [&all[..], b"\n"].concat(), [&all[..254], b"\xfe"].concat(), vec![]];
    for other in &near {
        is_no(&say(&dir, &[&b"swap"[..], &all, other, b"x"]));
    }
    // From each to the next, and only the right one fits.
    let mut now = all.clone();
    for next in near.iter().chain([&all, &b"ttl 5".to_vec(), &b"a ttl 5".to_vec(), &b"no".to_vec(), &b"\n".to_vec(), &vec![b'v'; 120_000]]) {
        number += 1;
        is_ok(&say(&dir, &[&b"swap"[..], &all, &now, next]), number);
        assert!(*next == now || say(&dir, &[&b"swap"[..], &all, &now, b"x"]).code == 1);
        say(&dir, &[&b"get"[..], &all]).is(0, [&next[..], b"\n"].concat());
        now = next.clone();
    }
    let mut other = now.clone();
    *other.last_mut().unwrap() = b'w';
    is_no(&say(&dir, &[&b"swap"[..], &all, &other, b"x"]));
    is_no(&say(&dir, &["swap", "\u{1}", "x", "y"]));
}

// rule: S5 v2, S17 v1, S20 v1
#[test]
fn s5_no_swap_in_a_load_or_a_batch() {
    let room = Room::new();
    let dir = room.at("shop");
    say(&dir, &["put", "a", "1"]).is(0, "ok 1\n");
    let said = feed(&dir, "load", b"put b 1\nswap a 1 2\nput c 1\n");
    said.is(2, "ok 2\n");
    assert!(!said.err.is_empty());
    let before = picture(&dir);
    for lines in ["swap a 1 2\n", "swap a 1 2", "put d 1\nswap a 1 2\n", "swap a 1 2\nput d 1\n", "put d 1\nswap b 1 2 ttl 5\n", "swap a 1 2 ttl 5"] {
        feed(&dir, "batch", lines.as_bytes()).refuses(2);
    }
    feed(&dir, "load", b"swap a 1 2 ttl 5\n").refuses(2);
    assert!(picture(&dir) == before);
    say(&dir, &["scan"]).is(0, "a\t1\nb\t1\n");
    // As a command it is fine.
    is_ok(&say(&dir, &["swap", "a", "1", "2"]), 3);
}

// rule: S14 v1, S20 v1
#[test]
fn s14_a_swap_ends_the_time() {
    let room = Room::new();
    let dir = room.at("shop");
    is_ok(&say(&dir, &["put", "u", "old"]), 1);
    is_ok(&say(&dir, &["put", "u", "x", "ttl", "1"]), 2);
    is_ok(&say(&dir, &["put", "t", "x", "ttl", "1"]), 3);
    is_ok(&say(&dir, &["put", "s", "anna", "ttl", "4"]), 4);
    is_ok(&say(&dir, &["put", "r", "same", "ttl", "4"]), 5);
    is_ok(&say(&dir, &["swap", "s", "anna", "bob"]), 6);
    is_ok(&say(&dir, &["swap", "r", "same", "same"]), 7);
    pause(1_500);
    let before = picture(&dir);
    is_no(&say(&dir, &["swap", "t", "x", "y"]));
    is_no(&say(&dir, &["swap", "u", "x", "y"]));
    // What was there before the time doesn't come back either.
    is_no(&say(&dir, &["swap", "u", "old", "y"]));
    is_no(&say(&dir, &["swap", "u", "", "y"]));
    assert!(picture(&dir) == before);
    say(&dir, &["get", "t"]).is(1, "");
    pause(3_500);
    say(&dir, &["scan"]).is(0, "r\tsame\ns\tbob\n");
    is_ok(&say(&dir, &["swap", "r", "same", "new"]), 8);
}

/// Some programs that all begin at the same moment.
fn all_at_once<T: Send + 'static>(n: usize, each: impl Fn(usize) -> T + Send + Sync + 'static) -> Vec<T> {
    let (gate, each) = (Arc::new(Barrier::new(n)), Arc::new(each));
    let all: Vec<_> = (0..n)
        .map(|i| {
            let (gate, each) = (gate.clone(), each.clone());
            thread::spawn(move || {
                gate.wait();
                each(i)
            })
        })
        .collect();
    all.into_iter().map(|t| t.join().unwrap()).collect()
}

// rule: S20 v1, S9 v1
#[test]
fn s20_ten_programs_want_the_same_seat() {
    let room = Room::new();
    let dir = room.at("shop");
    for round in 0..12 {
        is_ok(&say(&dir, &["put", "seat", "free"]), 2 * round + 1);
        let at = dir.clone();
        let said = all_at_once(10, move |i| say(&at, &["swap", "seat", "free", &format!("client{i}")]));
        let winners: Vec<usize> = (0..10).filter(|i| said[*i].code == 0).collect();
        assert_eq!(winners.len(), 1, "round {round}: {winners:?} heard ok");
        for (i, said) in said.iter().enumerate() {
            if i == winners[0] { is_ok(said, 2 * round + 2) } else { is_no(said) }
        }
        say(&dir, &["get", "seat"]).is(0, format!("client{}\n", winners[0]));
    }
}

// rule: S20 v1, S9 v1
#[test]
fn s20_four_programs_count() {
    let room = Room::new();
    let dir = room.at("shop");
    is_ok(&say(&dir, &["put", "n", "0"]), 1);
    let at = dir.clone();
    // Somebody else writes all the time, and one more tidies.
    let tries = all_at_once(5, move |i| {
        let mut tries = 0;
        for step in 0..25 {
            if i == 4 {
                let args: &[&str] = if step % 2 == 0 { &["compact"] } else { &["put", "other", "1"] };
                assert_eq!(say(&at, args).code, 0);
                continue;
            }
            loop {
                tries += 1;
                let now = String::from_utf8(say(&at, &["get", "n"]).out).unwrap();
                let next = (now.trim().parse::<u32>().unwrap() + 1).to_string();
                let said = say(&at, &["swap", "n", now.trim(), &next]);
                assert_eq!(said.err, "");
                match said.code {
                    0 => break,
                    1 => assert_eq!(said.out, b"no\n"),
                    code => panic!("exit code {code}"),
                }
            }
        }
        tries
    });
    assert!(tries.iter().sum::<u32>() >= 100);
    say(&dir, &["get", "n"]).is(0, "100\n");
    is_ok(&say(&dir, &["compact"]), 1 + 100 + 12);
}

// rule: S9 v1, S20 v1
#[test]
fn s9_a_swap_beside_a_load_that_waits() {
    let room = Room::new();
    let dir = room.at("shop");
    let mut child = command(&dir, &["load"]).stdin(Stdio::piped()).spawn().unwrap();
    let (mut lines, mut answers) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()));
    let mut load = |line: &str| {
        lines.write_all(format!("{line}\n").as_bytes()).unwrap();
        let mut answer = String::new();
        answers.read_line(&mut answer).unwrap();
        answer
    };
    assert_eq!(load("put seat free"), "ok 1\n");
    is_ok(&say(&dir, &["swap", "seat", "free", "anna"]), 2);
    is_no(&say(&dir, &["swap", "seat", "free", "bob"]));
    assert_eq!(load("put seat carl"), "ok 3\n");
    is_no(&say(&dir, &["swap", "seat", "anna", "bob"]));
    is_ok(&say(&dir, &["swap", "seat", "carl", "bob"]), 4);
    assert_eq!(load("compact"), "ok 4\n");
    is_ok(&say(&dir, &["swap", "seat", "bob", "free"]), 5);
    assert_eq!(load("del x"), "ok 6\n");
    let _ = child.kill();
    let _ = child.wait();
    say(&dir, &["scan"]).is(0, "seat\tfree\n");
}

// rule: S12 v2, S20 v1
#[test]
fn s12_an_answer_that_nobody_can_get() {
    let room = Room::new();
    let dir = room.at("shop");
    is_ok(&say(&dir, &["put", "a", "1"]), 1);
    let full = |args: &[&str]| {
        let out = fs::File::options().write(true).open("/dev/full").unwrap();
        let mut child = command(&dir, args).stdout(out).stderr(Stdio::null()).spawn().unwrap();
        code_of(&mut child, LONG)
    };
    assert_eq!(full(&["swap", "a", "2", "3"]), 3);
    say(&dir, &["get", "a"]).is(0, "1\n");
    assert_eq!(full(&["swap", "a", "1", "2"]), 3);
    // It may be there or not, and the numbers fit.
    let now = say(&dir, &["get", "a"]).out;
    let next = if now == b"2\n" { 3 } else { 2 };
    assert!(now == b"2\n" || now == b"1\n");
    is_ok(&say(&dir, &["put", "b", "1"]), next);
}

// rule: S20 v1, S19 v1
#[test]
fn s20_no_leaves_everything_as_it_is() {
    let room = Room::new();
    let dir = room.at("shop");
    is_ok(&say(&dir, &["put", "a", "1"]), 1);
    // What somebody left who was killed while tidying never counts, and only a write takes it away.
    fs::write(dir.join("minikv.new"), "half of a file").unwrap();
    let times = |dir: &Path| -> Vec<_> { ["minikv.data", "minikv.txt", "minikv.new"].iter().map(|f| fs::metadata(dir.join(f)).unwrap().modified().unwrap()).collect() };
    let (before, then) = (picture(&dir), times(&dir));
    pause(20);
    is_no(&say(&dir, &["swap", "a", "2", "3"]));
    is_no(&say(&dir, &["swap", "b", "1", "3"]));
    assert!(picture(&dir) == before && times(&dir) == then, "a `no` has written something");
    is_ok(&say(&dir, &["swap", "a", "1", "3"]), 2);
    assert!(!dir.join("minikv.new").exists());
    // The same bytes as after two times `put`.
    let other = room.at("other");
    say(&other, &["put", "a", "1"]).is(0, "ok 1\n");
    say(&other, &["put", "a", "3"]).is(0, "ok 2\n");
    assert!(fs::read(dir.join("minikv.data")).unwrap() == fs::read(other.join("minikv.data")).unwrap(), "a `swap` leaves something else than a `put`");
}

// ---------------------------------------------------------------- S20, with the calls

fn put(key: &str, value: &str) -> Change {
    Change::Put(key.into(), value.into())
}

fn swap(store: &mut Store<Sim>, key: &str, old: &str, new: &str) -> Option<u64> {
    store.swap(key.as_bytes(), old.as_bytes(), new.as_bytes()).unwrap()
}

fn value(store: &Store<Sim>, key: &str) -> Option<String> {
    store.get(key.as_bytes()).unwrap().map(|v| String::from_utf8(v).unwrap())
}

// rule: S7 v2, S20 v1
#[test]
fn s7_the_limits_of_a_swap() {
    let sim = Sim::new(1);
    let mut store = Store::open(sim.clone()).unwrap();
    let (long, longest, key) = (vec![b'v'; 1_000_001], vec![b'v'; 1_000_000], vec![b'k'; 1024]);
    let refused = |store: &mut Store<Sim>, k: &[u8], old: &[u8], new: &[u8]| {
        let before = sim.files();
        let answer = store.swap(k, old, new);
        assert!(matches!(answer, Err(Error::Limit(_))), "{answer:?}");
        assert!(sim.files() == before, "something has changed");
    };
    // In an empty store, too, and also if the answer would be `no`.
    for (k, old, new) in [(&b""[..], &b"1"[..], &b"2"[..]), (b"a", &long, b"2"), (b"a", b"1", &long), (b"a", &long, &long), (&[b'k'; 1025], b"1", b"2")] {
        refused(&mut store, k, old, new);
    }
    assert_eq!(store.swap(&key, b"", b"1").unwrap(), None);
    assert!(sim.files().is_empty(), "nothing was stored, and there are files");
    assert_eq!(store.write(&[Change::Put(key.clone(), longest.clone())]).unwrap(), 1);
    refused(&mut store, &key, &longest, &long);
    refused(&mut store, &key, &long, b"1");
    // A call that was refused doesn't spoil the store.
    let mut near = longest.clone();
    near[999_999] = b'w';
    assert_eq!(store.swap(&key, &near, b"1").unwrap(), None);
    assert_eq!(store.swap(&key, &longest, &near).unwrap(), Some(2));
    assert_eq!(store.swap(&key, &longest, &near).unwrap(), None);
    assert_eq!(store.swap(&key, &near, b"").unwrap(), Some(3));
    assert_eq!(store.swap(&key, b"", &longest).unwrap(), Some(4));
    assert!(Store::open(sim.clone()).unwrap().get(&key).unwrap() == Some(longest));
}

// rule: S14 v1, S20 v1
#[test]
fn s14_the_moment_of_the_call() {
    let sim = Sim::new(2);
    let mut store = Store::open(sim.clone()).unwrap();
    let begin = [Timed::Plain(put("s", "old")), Timed::PutFor(b"s".to_vec(), b"anna".to_vec(), 2), Timed::PutFor(b"t".to_vec(), b"x".to_vec(), 5), Timed::PutFor(b"u".to_vec(), b"y".to_vec(), 2)];
    assert_eq!(store.write_timed(&begin).unwrap(), 4);
    sim.passes(1_999);
    // One millisecond is left, and that is enough.
    assert_eq!(swap(&mut store, "u", "y", "z"), Some(5));
    sim.passes(1);
    let before = sim.files();
    // It was `anna` when this store last looked at the clock.
    assert_eq!(swap(&mut store, "s", "anna", "bob"), None);
    // The `swap` looked, so everybody after it knows.
    assert_eq!(value(&store, "s"), None);
    assert_eq!(store.keys(), [b"t".to_vec(), b"u".to_vec()]);
    assert_eq!(swap(&mut store, "s", "old", "bob"), None);
    // Also one that finds another value looks at the clock.
    sim.passes(3_000);
    assert_eq!(value(&store, "t").as_deref(), Some("x"));
    assert_eq!(swap(&mut store, "u", "y", "1"), None);
    assert_eq!(value(&store, "t"), None);
    assert!(sim.files() == before && store.number() == 5);
    // What was swapped stays for good.
    sim.passes(10_000_000_000);
    assert_eq!(swap(&mut store, "u", "z", "z"), Some(6));
    assert_eq!(value(&Store::open(sim).unwrap(), "u").as_deref(), Some("z"));
}

/// What a story of calls should have left: the values, when they end, and the number.
#[derive(Clone, Default)]
struct Plain {
    pairs: BTreeMap<String, (String, Option<u64>)>,
    number: u64,
}

// rule: S20 v1, S3 v1, S4 v2, S14 v1
#[test]
fn s20_calls_against_a_plain_map() {
    all_seeds(0..150, |seed| {
        let (sim, mut dice, mut plain) = (Sim::new(seed), Dice(seed + 77), Plain::default());
        let mut store = Store::open(sim.clone()).unwrap();
        for step in 0..120 {
            let (key, a, b) = (format!("k{}", dice.below(3)), format!("v{}", dice.below(3)), format!("v{}", dice.below(3)));
            let now = sim.now();
            match dice.below(12) {
                0 => {
                    plain.number = store.write(&[put(&key, &a)]).unwrap();
                    plain.pairs.insert(key, (a, None));
                }
                1 => {
                    let seconds = 1 + dice.next() % 4;
                    plain.number = store.write_timed(&[Timed::PutFor(key.clone().into(), a.clone().into(), seconds)]).unwrap();
                    plain.pairs.insert(key, (a, Some(now + 1000 * seconds)));
                }
                2 => {
                    plain.number = store.write(&[Change::Del(key.clone().into())]).unwrap();
                    plain.pairs.remove(&key);
                }
                3 => sim.passes(dice.next() % 2_500),
                4 => assert_eq!(store.compact().unwrap(), plain.number),
                5 => store = Store::open(sim.clone()).unwrap(),
                _ => {
                    let fits = plain.pairs.get(&key).is_some_and(|(v, _)| *v == a);
                    let before = sim.files();
                    let answer = swap(&mut store, &key, &a, &b);
                    assert_eq!(answer, fits.then_some(plain.number + 1), "step {step}: swap {key} {a} {b}");
                    if fits {
                        plain.pairs.insert(key, (b, None));
                        plain.number += 1;
                    } else {
                        assert!(sim.files() == before, "step {step}: nothing should have changed");
                    }
                }
            }
            let now = sim.now();
            plain.pairs.retain(|_, (_, end)| end.is_none_or(|end| now < end));
            assert_eq!(store.number(), plain.number);
            let mut fresh = Store::open(sim.clone()).unwrap();
            fresh.refresh().unwrap();
            let seen: Vec<_> = fresh.keys().iter().map(|k| (String::from_utf8(k.clone()).unwrap(), value(&fresh, std::str::from_utf8(k).unwrap()).unwrap())).collect();
            let wanted: Vec<_> = plain.pairs.iter().map(|(k, (v, _))| (k.clone(), v.clone())).collect();
            assert_eq!(seen, wanted, "step {step}");
        }
    });
}

/// A store with some past, in which `seat` is `free`, and the number of its last write.
fn with_a_free_seat(seed: u64) -> (Sim, u64) {
    let sim = Sim::new(seed);
    let mut store = Store::open(sim.clone()).unwrap();
    let mut number = 0;
    match seed % 5 {
        // Right in the first write.
        0 => {}
        1 => number = store.write_batch(&[Timed::Plain(put("a", "1")), Timed::Plain(put("b", "2"))]).unwrap(),
        // So much that the next write has to tidy.
        2 => {
            let long = "x".repeat(300_000);
            for i in 0..6 {
                number = store.write(&[put("long", &format!("{i}{long}"))]).unwrap();
            }
        }
        3 => {
            store.write(&[put("seat", "older"), put("a", "1")]).unwrap();
            store.compact().unwrap();
            number = store.write(&[Change::Del(b"a".to_vec())]).unwrap();
        }
        _ => number = store.write_timed(&[Timed::PutFor(b"a".to_vec(), b"1".to_vec(), 9)]).unwrap(),
    }
    assert_eq!(store.write(&[put("seat", "free")]).unwrap(), number + 1);
    // Sometimes a write was cut short right before.
    if seed % 7 == 3 {
        sim.plan(seed % 11, Trouble::Kill);
        let _ = store.write(&[put("late", "1")]);
        sim.stop(false);
        number = Store::open(sim.clone()).unwrap().number() - 1;
    }
    (sim, number + 1)
}

/// The `swap` in a store that is opened anew, as the command does it.
fn try_swap(sim: &Sim, old: &str, new: &str) -> Result<Option<u64>, Error> {
    Store::open(sim.clone())?.swap(b"seat", old.as_bytes(), new.as_bytes())
}

// rule: S2 v1, S1 v2, S12 v2, S20 v1
#[test]
fn s2_any_trouble_at_any_moment() {
    let points = AtomicU64::new(0);
    all_seeds(0..70, |seed| {
        for trouble in [Trouble::Kill, Trouble::Power, Trouble::Refuse] {
            for at in 0.. {
                let (sim, before) = with_a_free_seat(seed);
                // A long name now and then, so that the record isn't always small.
                let new = if seed % 3 == 0 { "anna".repeat(3_000) } else { "anna".into() };
                sim.plan(at, trouble);
                let answer = try_swap(&sim, "free", &new);
                let went_well = sim.0.borrow().plan.is_some();
                sim.stop(trouble == Trouble::Power);
                points.fetch_add(1, Ordering::SeqCst);
                let what = format!("seed {seed}, {trouble:?} at call {at}");
                let mut store = Store::open(sim.clone()).unwrap_or_else(|e| panic!("{what}: {e}"));
                let seat = value(&store, "seat").unwrap_or_else(|| panic!("{what}: there is no seat"));
                let is_new = seat == new;
                assert!(is_new || seat == "free", "{what}: the seat is {}", short(seat.as_bytes()));
                match answer {
                    Ok(Some(n)) => assert!(is_new && n == before + 1, "{what}: ok {n}, and it is gone"),
                    Ok(None) => panic!("{what}: `no`, and the seat was free"),
                    Err(Error::Io(_)) => {}
                    Err(e) => panic!("{what}: {e}"),
                }
                assert_eq!(store.number(), before + u64::from(is_new), "{what}");
                // Whoever asks again gets the answer that fits.
                let again = swap(&mut store, "seat", "free", &new);
                assert_eq!(again, (!is_new).then_some(before + 1), "{what}: the second try");
                assert_eq!(store.write(&[put("next", "1")]).unwrap(), before + 2, "{what}");
                let store = Store::open(sim).unwrap();
                assert_eq!((value(&store, "seat").as_ref(), value(&store, "next").as_deref()), (Some(&new), Some("1")), "{what}");
                if went_well {
                    break;
                }
            }
        }
    });
    assert!(points.into_inner() > 1_000);
}

// rule: S1 v2, S20 v1
#[test]
fn s1_what_a_no_rests_on_stays() {
    let seen = AtomicU64::new(0);
    all_seeds(100..160, |seed| {
        for at in 0.. {
            let (sim, _) = with_a_free_seat(seed);
            sim.plan(at, Trouble::Kill);
            let _ = try_swap(&sim, "free", "anna");
            let went_well = sim.0.borrow().plan.is_some();
            sim.stop(false);
            // Somebody hears that the seat isn't free any more. Then the power goes.
            let answer = try_swap(&sim, "free", "bob").unwrap();
            let wanted = if answer.is_some() { "bob" } else { "anna" };
            sim.stop(true);
            seen.fetch_add(u64::from(answer.is_none() && !went_well), Ordering::SeqCst);
            assert_eq!(value(&Store::open(sim).unwrap(), "seat").as_deref(), Some(wanted), "seed {seed}, killed at call {at}");
            if went_well {
                break;
            }
        }
    });
    assert!(seen.into_inner() > 0);
}

// rule: S12 v2, S20 v1
#[test]
fn s12_no_swap_after_an_error() {
    let mut errors = 0;
    for at in 0..40 {
        let (sim, before) = with_a_free_seat(1);
        let mut store = Store::open(sim.clone()).unwrap();
        sim.plan(at, Trouble::Refuse);
        match store.swap(b"seat", b"free", b"anna") {
            Ok(n) => assert_eq!(n, Some(before + 1)),
            Err(Error::Io(_)) => {
                errors += 1;
                sim.stop(false);
                for (old, new) in [("free", "bob"), ("anna", "bob"), ("nobody", "bob")] {
                    assert!(matches!(store.swap(b"seat", old.as_bytes(), new.as_bytes()), Err(Error::Io(_))), "after an error it goes on");
                }
                assert!(store.write(&[put("a", "1")]).is_err() && store.compact().is_err() && store.refresh().is_err());
                let _ = (store.number(), store.keys());
            }
            Err(e) => panic!("{e}"),
        }
        // And after an error of another call there is no `swap` either.
        let (sim, _) = with_a_free_seat(1);
        let mut store = Store::open(sim.clone()).unwrap();
        sim.plan(at, Trouble::Refuse);
        let failed = store.write(&[put("a", "1")]).is_err();
        sim.stop(false);
        assert_eq!(store.swap(b"seat", b"free", b"bob").is_err(), failed);
    }
    assert!(errors > 2);
}

// rule: S18 v1, S20 v1
#[test]
fn s18_the_files_stay_small() {
    let sim = Sim::new(3);
    let mut store = Store::open(sim.clone()).unwrap();
    let old = |i: u64| format!("{i:0>20000}");
    store.write(&[put("big", &"b".repeat(400_000)), put("n", &old(0))]).unwrap();
    // Right after a `compact` there are at most so many bytes.
    let small = 10_000 + 3 + 400_000 + 32 + 1 + 20_000 + 32;
    for i in 0..1_000 {
        assert_eq!(swap(&mut store, "n", &old(i), &old(i + 1)), Some(i + 3));
        let used: usize = sim.files().values().map(Vec::len).sum();
        assert!(used <= 2_000_000 + 2 * small, "{used} bytes after {i} times `swap`");
        if i % 100 == 0 {
            store = Store::open(sim.clone()).unwrap();
        }
    }
    let store = Store::open(sim).unwrap();
    assert_eq!((value(&store, "n"), value(&store, "big").map(|v| v.len())), (Some(old(1_000)), Some(400_000)));
}

// rule: S11 v1, S20 v1
#[test]
fn s11_a_swap_tells_damage() {
    let sim = Sim::new(4);
    let mut store = Store::open(sim.clone()).unwrap();
    store.write(&[put("seat", "taken"), put("other", "1")]).unwrap();
    store.write(&[put("seat", "free")]).unwrap();
    store.write(&[put("other", "2")]).unwrap();
    let good = sim.files();
    let (len, told) = (good["minikv.data"].len(), AtomicU64::new(0));
    let check = |files: &BTreeMap<String, Vec<u8>>, what: &str| {
        for (old, wanted) in [("free", Some(5)), ("taken", None), ("nobody", None)] {
            let sim = Sim::with(files);
            match try_swap(&sim, old, "anna") {
                Ok(n) => {
                    assert_eq!(n, wanted, "{what}: a wrong answer to a `swap` from {old}");
                    assert!(n.is_some() || sim.files() == *files, "{what}: a `no` has changed something");
                    if n.is_some() {
                        assert_eq!(value(&Store::open(sim).unwrap(), "seat").as_deref(), Some("anna"));
                    }
                }
                Err(Error::Damaged(_)) => {
                    told.fetch_add(1, Ordering::SeqCst);
                    assert!(sim.files() == *files, "{what}: a damaged file was changed");
                }
                Err(e) => panic!("{what}: {e}"),
            }
        }
    };
    check(&good, "nothing");
    all_seeds(0..len as u64, |at| {
        for change in [0x01, 0x80, 0xff] {
            let mut files = good.clone();
            files.get_mut("minikv.data").unwrap()[at as usize] ^= change;
            check(&files, &format!("byte {at} changed by {change}"));
        }
    });
    for at in (0..len).step_by(7) {
        let mut files = good.clone();
        files.get_mut("minikv.data").unwrap().truncate(at);
        check(&files, &format!("cut to {at}"));
    }
    let mut files = good.clone();
    files.remove("minikv.data");
    check(&files, "removed");
    assert!(told.into_inner() > 1_000);
}

// rule: S11 v1, S20 v1
#[test]
fn s11_the_command_tells_damage() {
    let room = Room::new();
    let dir = room.at("shop");
    say(&dir, &["put", "seat", "free"]).is(0, "ok 1\n");
    say(&dir, &["put", "other", "1"]).is(0, "ok 2\n");
    let file = dir.join("minikv.data");
    let mut bytes = fs::read(&file).unwrap();
    bytes[8_200] ^= 1;
    fs::write(&file, bytes).unwrap();
    let before = picture(&dir);
    for old in ["free", "nobody"] {
        say(&dir, &["swap", "seat", old, "anna"]).refuses(3);
        say(&dir, &["swap", "none", old, "anna"]).refuses(3);
    }
    fs::remove_file(&file).unwrap();
    say(&dir, &["swap", "seat", "free", "anna"]).refuses(3);
    assert_eq!(picture(&dir).len() + 1, before.len());
}

// ---------------------------------------------------------------- N13, with the real program

/// All lines at once on one connection, until none of the answers is `retry`. `begin` has to make up for an earlier try.
#[track_caller]
fn all_lines(group: &Group, lines: &[String]) -> Vec<String> {
    let start = Instant::now();
    loop {
        assert!(start.elapsed() < LONG, "always retry. {}", group.stderr());
        // It may be another one's turn in the middle.
        if let Ok(answers) = group.leader().1.ask_many(lines) {
            if !answers.iter().any(|a| a == "retry") {
                return answers;
            }
        }
    }
}

/// `ok` stands for a write with any number, but the numbers go up. `error` stands for any error.
#[track_caller]
fn are(answers: &[String], wanted: &[&str]) {
    assert_eq!(answers.len(), wanted.len());
    let mut last = 0;
    for (i, (answer, wanted)) in answers.iter().zip(wanted).enumerate() {
        match *wanted {
            "ok" => {
                let number = ok(answer);
                assert!(number > last, "answer {i}: ok {number} after ok {last}");
                last = number;
            }
            "error" => assert!(answer.starts_with("error"), "answer {i} is {}", short(answer.as_bytes())),
            _ => assert_eq!(answer, wanted, "answer {i}"),
        }
    }
}

// rule: N13 v2, N4 v3
#[test]
fn n13_all_at_once_on_one_connection() {
    for n in [3, 1] {
        let group = Group::running(n);
        let lines = ["put seat free", "swap seat free anna b", "get seat", "swap seat free bob", "swap nobody x y", "put e ", "swap e  x ttl 5", "get e", "swap e x", "swap  a b", "get seat"];
        let answers = all_lines(&group, &lines.map(String::from));
        are(&answers, &["ok", "ok", "value anna b", "no", "no", "ok", "ok", "value x ttl 5", "error", "error", "value anna b"]);
    }
}

/// Each line goes by what the lines before it did, though nothing of it is on any disk when they come.
// rule: N13 v2, N2 v1
#[test]
fn n13_each_line_knows_the_ones_before_it() {
    let group = Group::running(3);
    for _ in 0..5 {
        let lines = ["put a 1", "swap a 1 2", "swap a 1 3", "swap a 2 3", "swap a 3 3", "swap a 3 4", "get a", "del a", "swap a 4 5", "swap a  5", "get a", "put a ", "swap a 4 5", "swap a  6", "swap a  7", "get a", "swap b 1 2", "del b"];
        let answers = all_lines(&group, &lines.map(String::from));
        are(&answers, &["ok", "ok", "no", "ok", "ok", "ok", "value 4", "ok", "no", "no", "none", "ok", "no", "ok", "no", "value 6", "no", "ok"]);
    }
    // Two hundred steps in one go, and between any two of them one that comes too late.
    let mut lines = vec!["put n 0".to_string()];
    for i in 0..200 {
        lines.push(format!("swap n {i} {}", i + 1));
        lines.push(format!("swap n {i} x"));
    }
    lines.push("get n".into());
    let answers = all_lines(&group, &lines);
    let wanted: Vec<&str> = ["ok"].into_iter().chain((0..200).flat_map(|_| ["ok", "no"])).chain(["value 200"]).collect();
    are(&answers, &wanted);
}

/// Asks the node that answers, until it isn't `retry`.
#[track_caller]
fn surely(group: &Group, client: &mut Client, line: &[u8]) -> Vec<u8> {
    let start = Instant::now();
    loop {
        let answer = client.ask_bytes(line).unwrap();
        if answer != b"retry" {
            return answer;
        }
        assert!(start.elapsed() < LONG, "always retry. {}", group.stderr());
        *client = group.leader().1;
    }
}

// rule: N4 v3, N13 v2
#[test]
fn n4_all_forms_of_the_line() {
    let group = Group::running(1);
    let mut client = group.leader().1;
    let mut ask = |line: &[u8]| surely(&group, &mut client, line);
    // Every byte but the line feed, and the space in K and OLD.
    let any: Vec<u8> = (0..=255).filter(|b| *b != b'\n' && *b != b' ').collect();
    let spaces: Vec<u8> = (0..=255).filter(|b| *b != b'\n').collect();
    assert!(ask(&[b"put ", &any[..], b" ", &any].concat()).starts_with(b"ok "));
    assert_eq!(ask(&[b"swap ", &any[..], b" ", &any[1..], b" x"].concat()), b"no");
    assert!(ask(&[b"swap ", &any[..], b" ", &any, b" ", &spaces].concat()).starts_with(b"ok "));
    assert_eq!(ask(&[b"get ", &any[..]].concat()), [b"value ", &spaces[..]].concat());
    // From one to the next. What only looks like a time, or like nothing, belongs to NEW.
    assert!(ask(b"put a 1").starts_with(b"ok "));
    let steps = [("1", "ttl"), ("ttl", "5"), ("5", "2\r"), ("2\r", ""), ("", ""), ("", "no"), ("no", "retry"), ("retry", "3 "), ];
    for (old, new) in steps {
        let line = format!("swap a {old} {new}");
        assert!(ask(line.as_bytes()).starts_with(b"ok "), "{line:?}");
        assert_eq!(ask(b"get a"), format!("value {new}").as_bytes(), "{line:?}");
    }
    for new in ["2 ttl 60", "2 ttl 0", " 2", "  ", "2 ttl 5s", "x  y "] {
        assert!(ask(b"put a 1").starts_with(b"ok "));
        assert_eq!(ask(b"swap a 1\r 9"), b"no");
        assert!(ask(format!("swap a 1 {new}").as_bytes()).starts_with(b"ok "), "{new:?}");
        assert_eq!(ask(b"get a"), format!("value {new}").as_bytes());
        // Its beginning isn't the value.
        assert_eq!(ask(b"swap a 2 9"), b"no");
        assert_eq!(ask(b"swap a  9"), b"no");
    }
    // The longest ones: about 2,000,000 bytes in a line.
    let (k, v) = (vec![b'k'; 1024], vec![b'v'; 1_000_000]);
    let mut w = v.clone();
    w[999_999] = b'w';
    let swap = |k: &[u8], old: &[u8], new: &[u8]| [b"swap ", k, b" ", old, b" ", new].concat();
    assert!(ask(&[b"put ", &k[..], b" ", &v].concat()).starts_with(b"ok "));
    assert_eq!(ask(&swap(&k, &w, &v)), b"no");
    let answer = ask(&swap(&k, &v, &w));
    assert!(answer.starts_with(b"ok "), "the longest line got {}", short(&answer));
    assert!(ask(&[b"get ", &k[..]].concat()) == [b"value ", &w[..]].concat());
    // Wrong ones, and nothing of them is stored.
    assert!(ask(b"put a 1").starts_with(b"ok "));
    let too_long = [&k[..], b"k"].concat();
    let longer = [&v[..], b"v"].concat();
    let wrong: Vec<Vec<u8>> = vec![
        b"swap".to_vec(), b"swap ".to_vec(), b"swap a".to_vec(), b"swap a ".to_vec(), b"swap a 1".to_vec(), b"swap  1 2".to_vec(), b"swap  ".to_vec(), b"swap   ".to_vec(),
        b"SWAP a 1 2".to_vec(), b" swap a 1 2".to_vec(), b"swapa 1 2".to_vec(), b"swap\ta 1 2".to_vec(), b"swaps a 1 2".to_vec(),
        swap(&too_long, b"1", b"2"), swap(b"a", &longer, b"2"), swap(b"a", b"1", &longer), swap(&k, &w, &longer), swap(&k, &longer, &v), swap(b"a", &longer, &longer),
        swap(b"a", b"1", &vec![b'x'; 3_000_000]),
    ];
    for line in &wrong {
        let answer = ask(line);
        assert!(answer.starts_with(b"error"), "{:?} got {:?}", short(line), short(&answer));
    }
    assert_eq!(ask(b"get a"), b"value 1");
    assert!(ask(b"swap a 1 2").starts_with(b"ok "));
}

/// Ten clients want the seat. Each asks one node after the other until it hears `ok` or `no`. Meanwhile `trouble` comes.
#[track_caller]
fn race(group: &mut Group, round: usize, trouble: impl FnOnce(&mut Group)) {
    group.write("put seat free");
    let addrs = group.addrs.clone();
    let (gate, first) = (Arc::new(Barrier::new(11)), group.leader().0);
    let clients: Vec<_> = (0..10)
        .map(|c| {
            let (addrs, gate) = (addrs.clone(), gate.clone());
            thread::spawn(move || {
                // Most of them know who answers at the moment.
                let mut at = if c < 7 { first } else { c % addrs.len() };
                let mut client = Client::new(&addrs[at]).ok();
                gate.wait();
                let start = Instant::now();
                let mut unsure = false;
                while start.elapsed() < Duration::from_secs(40) {
                    match client.as_mut().map(|c1| c1.ask(&format!("swap seat free client{round}.{c}"))) {
                        Some(Ok(answer)) if answer != "retry" => return (answer, unsure),
                        Some(_) => unsure = true,
                        None => {}
                    }
                    at = (at + 1) % addrs.len();
                    pause(10);
                    client = Client::new(&addrs[at]).ok();
                }
                ("nothing".into(), unsure)
            })
        })
        .collect();
    gate.wait();
    trouble(group);
    let answers: Vec<(String, bool)> = clients.into_iter().map(|c| c.join().unwrap()).collect();
    let winners: Vec<usize> = (0..10).filter(|c| answers[*c].0.starts_with("ok ")).collect();
    assert!(winners.len() <= 1, "round {round}: {winners:?} heard ok");
    assert!(answers.iter().all(|(a, _)| a == "no" || a.starts_with("ok ")), "round {round}: {answers:?}. {}", group.stderr());
    let seat = group.ask("get seat");
    let name = |c: usize| format!("value client{round}.{c}");
    match winners[..] {
        [winner] => assert_eq!(seat, name(winner), "round {round}: another one has the seat"),
        // Then it is one that heard `retry` or lost its connection before.
        _ => assert!((0..10).any(|c| seat == name(c) && answers[c].1), "round {round}: nobody heard ok, and get gives {seat}. {answers:?}"),
    }
    assert_eq!(group.ask("swap seat free x"), "no");
    assert_eq!(group.ask("get seat"), seat);
}

// rule: N13 v2, N2 v1
#[test]
fn n13_ten_clients_want_the_same_seat() {
    let mut group = Group::running(3);
    for round in 0..15 {
        race(&mut group, round, |_| {});
    }
}

// rule: N13 v2, N5 v2
#[test]
fn n13_the_one_that_answers_is_killed() {
    all_seeds(0..3, |part| {
        let mut group = Group::running(3);
        for round in 0..5 {
            let id = group.leader().0;
            race(&mut group, round, |group| {
                thread::sleep(Duration::from_micros(300 * (part * 5 + round as u64)));
                group.kill(id);
            });
            // What was won stays, whoever comes back.
            let seat = group.ask("get seat");
            group.start(id);
            pause(1_500);
            if round == 2 {
                group.nodes.iter().flatten().for_each(|n| n.signal("-9"));
                group.nodes.iter_mut().for_each(|n| *n = None);
                group.start_all();
            }
            assert_eq!(group.ask("get seat"), seat);
        }
    });
}

// rule: N13 v2, N2 v1
#[test]
fn n13_a_node_that_was_asleep_says_nothing_old() {
    let group = Group::running(3);
    for round in 0..4 {
        group.write(&format!("put a old{round}"));
        let (id, mut client) = group.leader();
        let asleep = group.nodes[id].as_ref().unwrap();
        asleep.signal("-STOP");
        let (other, answer) = group.ask_within(&format!("swap a old{round} new{round}"), SOON);
        ok(&answer);
        assert_ne!(other, id);
        // These lie there when it wakes up, before it can hear anything from the others.
        client.send(format!("swap a new{round} x\nswap a old{round} y\n")).unwrap();
        pause(50);
        asleep.signal("-CONT");
        let answers: Vec<String> = (0..2).map(|_| String::from_utf8(client.hear().unwrap()).unwrap()).collect();
        // By what it knew, the first one would be `no` and the second one `ok`.
        assert!(answers[0] == "retry" || answers[0].starts_with("ok "), "from the newest value, and the answer is {}", answers[0]);
        assert!(answers[1] == "retry" || answers[1] == "no", "from an old value, and the answer is {}", answers[1]);
        let now = group.ask("get a");
        assert!(now == format!("value new{round}") || now == "value x", "{now}");
        assert!(!answers[0].starts_with("ok ") || now == "value x");
    }
}

// rule: N3 v2, N13 v2, N5 v2
#[test]
fn n3_with_too_few_nodes_there_is_only_retry() {
    let mut group = Group::running(3);
    group.write("put a 1");
    let (id, mut client) = group.leader();
    group.others(id).into_iter().for_each(|other| group.kill(other));
    for line in ["swap a 1 2", "swap a 2 3", "swap b 1 2", "swap a 9 9"] {
        let start = Instant::now();
        assert_eq!(client.ask(line).unwrap(), "retry", "{line}");
        assert!(start.elapsed() < AT_ONCE, "`{line}` took {:?}", start.elapsed());
    }
    assert!(client.ask("swap a 1").unwrap().starts_with("error"));
    group.start(group.others(id)[0]);
    let seen = group.ask("get a");
    assert!(["value 1", "value 2", "value 3"].contains(&&seen[..]), "{seen}");
    group.start(group.others(id)[1]);
    pause(3_000);
    assert_eq!(group.ask("get a"), seen, "it was settled, and has changed all the same");
    ok(&group.ask(&format!("swap a {} z", &seen[6..])));
}

// rule: N9 v2, N13 v2
#[test]
fn n9_no_swap_in_the_folder_of_a_node() {
    let mut group = Group::running(3);
    group.write("put a 1");
    ok(&group.ask("swap a 1 3"));
    pause(6_000);
    let dir = group.dir(1);
    for runs in [true, false] {
        // A node that runs may write something by itself, so it gets some tries.
        for tries in 1.. {
            let before = picture(&dir);
            for args in [["swap", "a", "1", "2"], ["swap", "a", "3", "2"], ["swap", "a", "3", "3"], ["swap", "none", "1", "2"], ["swap", "none", "", ""]] {
                say(&dir, &args).refuses(3);
            }
            say(&dir, &["swap", "", "1", "2"]).refuses(2);
            say(&dir, &["swap", "a", "3"]).refuses(2);
            if picture(&dir) == before {
                break;
            }
            assert!(runs && tries < 5, "the files have changed");
        }
        if runs {
            group.kill(1);
        }
    }
    // What a `swap` stored is there like after a `put`.
    let said = say(&dir, &["get", "a"]);
    said.is(0, "3\n");
    assert_eq!(said.err, "");
    group.start(1);
    assert_eq!(group.ask("get a"), "value 3");
}

/// One client sends short lines as fast as it can, and each needs a look at a long value. The others don't wait for it.
// rule: N8 v1, N13 v2
#[test]
fn n8_many_looks_at_a_long_value() {
    let mut group = Group::running(3);
    let big = "b".repeat(1_000_000);
    group.write(&format!("put big {big}"));
    assert_eq!(group.ask("swap big b x"), "no");
    let (id, _) = group.leader();
    let addrs = group.addrs.clone();
    let stop = Arc::new(AtomicU64::new(0));
    let greedy: Vec<_> = (0..4)
        .map(|c| {
            let (stop, mut client) = (stop.clone(), Client::new(&addrs[id]).unwrap());
            thread::spawn(move || {
                client.stream.set_write_timeout(Some(Duration::from_millis(500))).unwrap();
                // As long as the value, or short, and half of them read no answers.
                let lines = if c == 3 { format!("swap big {}c x\n", "b".repeat(999_999)) } else { "swap big b x\n".repeat(20_000) };
                let mut reads = client.stream.try_clone().unwrap();
                if c % 2 == 0 {
                    thread::spawn(move || io::copy(&mut reads, &mut io::sink()));
                }
                while stop.load(Ordering::SeqCst) == 0 {
                    let _ = client.send(&lines);
                }
            })
        })
        .collect();
    pause(500);
    let others: Vec<_> = (0..8)
        .map(|c| {
            let addrs = addrs.clone();
            thread::spawn(move || {
                let (mut at, mut client, start) = (id, Client::new(&addrs[id]).unwrap(), Instant::now());
                let (mut answered, mut last) = (0, Instant::now());
                while start.elapsed() < Duration::from_secs(12) {
                    let asked = Instant::now();
                    let line = [format!("put c{c} 1"), format!("swap c{c} 1 2"), format!("get c{c}")][answered % 3].clone();
                    let answer = client.ask(&line).map_err(|e| format!("client {c}: no answer to {line}: {e}"))?;
                    if asked.elapsed() > AT_ONCE {
                        return Err(format!("client {c} waited {:?} for {line}", asked.elapsed()));
                    }
                    if answer == "retry" {
                        at = (at + 1) % addrs.len();
                        client = Client::new(&addrs[at]).map_err(|e| e.to_string())?;
                        pause(30);
                    } else {
                        (answered, last) = (answered + 1, Instant::now());
                    }
                    if last.elapsed() > SOON {
                        return Err(format!("client {c} hears only retry"));
                    }
                }
                Ok(answered)
            })
        })
        .collect();
    let answers: Vec<Result<usize, String>> = others.into_iter().map(|c| c.join().unwrap()).collect();
    stop.store(1, Ordering::SeqCst);
    let ends: Vec<_> = group.nodes.iter_mut().flatten().map(|n| n.runs()).collect();
    assert_eq!(ends, [true; 3], "{}", group.stderr());
    drop(group);
    greedy.into_iter().for_each(|c| c.join().unwrap());
    for answer in answers {
        assert!(answer.as_ref().is_ok_and(|n| *n > 0), "{answer:?}");
    }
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
        let gap = at.min(body.seen.len());
        if body.seen.len() < end {
            body.seen.resize(end, 0);
            body.state.resize(end, State::Fresh);
        }
        body.seen[at..end].copy_from_slice(bytes);
        body.state[at..end].fill(State::Fresh);
        body.fresh = if body.fresh.is_empty() { gap..end } else { body.fresh.start.min(gap)..body.fresh.end.max(end) };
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
            clock: 1_000_000_000_000,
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
    fn passes(&self, millis: u64) {
        self.0.borrow_mut().clock += millis;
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
        if trouble.is_some() {
            // Any part of it may be written.
            let part = d.dice.below(bytes.len() + 1);
            d.put(name, at as usize, &bytes[..part]);
            return Err(fails("can't write"));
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
        match d.call() {
            None => d.sync(name, true),
            Some(Trouble::Refuse) => d.sync(name, false),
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

// ---------------------------------------------------------------- some computers, a network and clocks that don't exist

/// What a client was told.
#[derive(Clone, Debug, PartialEq)]
enum Told {
    Ok(u64),
    Value(String),
    None,
    No,
    Retry,
    /// The node ended before, or the client gave up. The write may be carried out at any time or never.
    Nothing,
}

#[derive(Clone, Debug)]
enum Ask {
    Put(String),
    Del,
    Get,
    /// From this value to that one.
    Swap(String, String),
}

/// One line of a client, with the moments between which it had its place in the order.
#[derive(Clone, Debug)]
struct Line {
    key: usize,
    ask: Ask,
    sent: u64,
    done: u64,
    told: Told,
    to: usize,
}

struct Computer {
    node: Option<Node<Sim>>,
    disk: Sim,
    /// When `work` is called next.
    work_at: u64,
    /// Its clock begins somewhere, and runs a little too fast or too slow. In thousandths.
    begins: u64,
    speed: u64,
    asleep_until: u64,
    /// When it is started again, if it doesn't run.
    start_at: u64,
    /// Its last trouble, if somebody planned one.
    trouble: Option<Trouble>,
    boots: u64,
    /// Since when it runs without a break.
    awake_since: u64,
}

struct World {
    now: u64,
    dice: Dice,
    seed: u64,
    computers: Vec<Computer>,
    /// What is on its way: when it comes, a number so that nothing gets lost here, to whom, from whom, and the bytes.
    under_way: BTreeMap<(u64, u64), (usize, usize, Vec<u8>)>,
    next: u64,
    cut: Vec<Vec<bool>>,
    /// Of a hundred messages, how many get lost, come twice, or come very late.
    lost: usize,
    twice: usize,
    late: usize,
    delay: usize,
    /// Which line waits at which node.
    waits: HashMap<u64, usize>,
    told: HashMap<u64, Told>,
    history: Vec<Line>,
    values: u64,
    /// Who doesn't come back by itself after trouble.
    stays_away: Option<usize>,
    /// For each key the value that somebody saw or stored last, as far as the clients know.
    known: BTreeMap<usize, String>,
    /// Who answered last with something else than `retry`.
    leader: usize,
}

const FOREVER: u64 = u64::MAX;

impl World {
    fn new(n: usize, seed: u64, exact: bool) -> World {
        let mut dice = Dice(seed.wrapping_mul(0x5851_F42D_4C95_7F2D) + 11);
        let computers = (0..n)
            .map(|id| Computer {
                node: None,
                disk: Sim::new(seed * 10 + id as u64),
                work_at: 0,
                begins: dice.next() % 1_000_000_000,
                speed: if exact { 1_000 } else { 700 + dice.below(700) as u64 },
                asleep_until: 0,
                start_at: 0,
                trouble: None,
                boots: 0,
                awake_since: 0,
            })
            .collect();
        World {
            now: 0,
            dice,
            seed,
            computers,
            under_way: BTreeMap::new(),
            next: 0,
            cut: vec![vec![false; n]; n],
            lost: 0,
            twice: 0,
            late: 0,
            delay: 5,
            waits: HashMap::new(),
            told: HashMap::new(),
            history: vec![],
            values: 0,
            stays_away: None,
            known: BTreeMap::new(),
            leader: 0,
        }
    }
    fn n(&self) -> usize {
        self.computers.len()
    }
    fn runs(&self, id: usize) -> bool {
        self.computers[id].node.is_some()
    }
    fn is_up(&self, id: usize) -> bool {
        self.runs(id) && self.computers[id].asleep_until <= self.now
    }
    /// The program ends, for whatever reason. Who waits for an answer gets none.
    fn end(&mut self, id: usize, power: bool, back_in: u64) {
        let now = self.now;
        let c = &mut self.computers[id];
        c.node = None;
        c.disk.stop(power);
        c.trouble = None;
        c.asleep_until = 0;
        c.start_at = now.saturating_add(back_in);
        for (line, _) in self.waits.iter().filter(|(_, at)| **at == id) {
            self.told.insert(*line, Told::Nothing);
        }
        self.waits.retain(|_, at| *at != id);
    }
    fn start(&mut self, id: usize) {
        let (n, now, seed) = (self.n(), self.now, self.dice.next());
        let c = &mut self.computers[id];
        c.boots += 1;
        match Node::open(c.disk.clone(), id, n, seed) {
            Ok(node) => {
                c.node = Some(node);
                c.work_at = now + 1;
                c.awake_since = now.max(c.asleep_until);
            }
            Err(e) => self.ended_with(id, &e),
        }
    }
    /// Only trouble that was planned is a reason to end.
    fn ended_with(&mut self, id: usize, e: &Error) {
        let trouble = self.computers[id].trouble;
        let unplanned = trouble.is_none() || self.computers[id].disk.0.borrow().plan.is_some();
        assert!(!unplanned, "seed {}, at {}: node {id} ended by itself: {e}", self.seed, self.now);
        let back = if self.stays_away == Some(id) { FOREVER } else { 1 + self.dice.below(3_000) as u64 };
        self.end(id, trouble == Some(Trouble::Power), back);
    }
    fn plan(&mut self, id: usize, after: usize, trouble: Trouble) {
        self.computers[id].disk.plan(after as u64, trouble);
        self.computers[id].trouble = Some(trouble);
    }
    /// One line of a client, right to the node.
    fn hand(&mut self, id: usize, line: &str) -> u64 {
        self.next += 1;
        let number = self.next;
        if let Some(node) = &mut self.computers[id].node {
            node.line(number, line.as_bytes());
            self.waits.insert(number, id);
            let soon = self.now + 1 + self.dice.below(3) as u64;
            let c = &mut self.computers[id];
            c.work_at = c.work_at.min(soon);
        } else {
            self.told.insert(number, Told::Nothing);
        }
        number
    }
    fn send(&mut self, from: usize, to: usize, bytes: Vec<u8>) {
        assert!(to < self.n() && to != from, "a message from {from} to {to}");
        let hundred = |dice: &mut Dice, of: usize| dice.below(100) < of;
        if self.cut[from][to] || hundred(&mut self.dice, self.lost) {
            return;
        }
        for _ in 0..1 + usize::from(hundred(&mut self.dice, self.twice)) {
            let late = if hundred(&mut self.dice, self.late) { self.dice.below(6_000) } else { 0 };
            let at = self.now + 1 + (self.dice.below(self.delay) + late) as u64;
            self.next += 1;
            self.under_way.insert((at, self.next), (to, from, bytes.clone()));
        }
    }
    /// One millisecond.
    fn step(&mut self) {
        self.now += 1;
        while let Some(first) = self.under_way.first_entry() {
            if first.key().0 > self.now {
                break;
            }
            let ((_, number), (to, from, bytes)) = first.remove_entry();
            let soon = self.now + self.dice.below(3) as u64;
            let c = &mut self.computers[to];
            if c.asleep_until > self.now {
                self.under_way.insert((c.asleep_until, number), (to, from, bytes));
            } else if let (Some(node), false) = (&mut c.node, self.cut[from][to]) {
                node.message(from, &bytes);
                c.work_at = c.work_at.min(soon);
            }
        }
        for id in 0..self.n() {
            if !self.runs(id) {
                if self.computers[id].start_at <= self.now {
                    self.start(id);
                }
                continue;
            }
            if self.is_up(id) && self.computers[id].work_at <= self.now {
                self.work(id);
            }
        }
    }
    fn work(&mut self, id: usize) {
        let next = self.now + 1 + self.dice.below(50) as u64;
        let c = &mut self.computers[id];
        c.work_at = next;
        let clock = c.begins + self.now * c.speed / 1_000;
        match c.node.as_mut().unwrap().work(clock) {
            Err(e) => self.ended_with(id, &e),
            Ok(outs) => {
                for out in outs {
                    match out {
                        Out::Send(to, bytes) => self.send(id, to, bytes),
                        Out::Answer(line, text) => {
                            assert_eq!(self.waits.remove(&line), Some(id), "seed {}: an answer that nobody waits for", self.seed);
                            let told = told(&text);
                            if told != Told::Retry {
                                self.leader = id;
                            }
                            self.told.insert(line, told);
                        }
                    }
                }
            }
        }
    }
    fn run(&mut self, millis: u64) {
        (0..millis).for_each(|_| self.step());
    }
    /// The network works again, and everybody who isn't gone for good runs.
    fn calm(&mut self) {
        self.cut.iter_mut().for_each(|c| c.fill(false));
        (self.lost, self.twice, self.late, self.delay) = (0, 0, 0, 5);
        for id in 0..self.n() {
            let now = self.now;
            let c = &mut self.computers[id];
            c.asleep_until = c.asleep_until.min(now);
            c.trouble = None;
            c.disk.0.borrow_mut().plan = None;
            if c.start_at != FOREVER {
                c.start_at = c.start_at.min(now + 1);
            }
        }
    }
    /// Asks this node, and waits for the answer. Everything goes into the history.
    fn ask(&mut self, id: usize, key: usize, ask: Ask) -> Told {
        let sent = self.now;
        let line = self.hand(id, &text(key, &ask));
        let told = loop {
            if let Some(told) = self.told.remove(&line) {
                break told;
            }
            self.step();
            // A client gives up by itself at a computer that says nothing.
            if self.now > sent + 9_000 {
                break Told::Nothing;
            }
        };
        let line = Line { key, ask, sent, done: self.now, told: told.clone(), to: id };
        self.learn(&line);
        self.history.push(line);
        self.step();
        told
    }
    /// Asks all in turn until one answers. Which one, what, and after how many milliseconds. Nothing if it takes too long.
    fn ask_all(&mut self, key: usize, ask: &Ask, within: u64) -> Option<(usize, Told, u64)> {
        let start = self.now;
        while self.now <= start + within {
            for id in 0..self.n() {
                if !self.is_up(id) {
                    continue;
                }
                // Each time it is asked it is another write.
                let ask = if let Ask::Put(_) = ask { self.new_put() } else { ask.clone() };
                let told = self.ask(id, key, ask);
                if !matches!(told, Told::Retry | Told::Nothing) {
                    return Some((id, told, self.now - start));
                }
            }
            self.run(20);
        }
        None
    }
    #[track_caller]
    fn must(&mut self, key: usize, ask: &Ask) -> (usize, Told) {
        let (id, told, _) = self.ask_all(key, ask, 30_000).unwrap_or_else(|| panic!("seed {}: nobody answers for 30 seconds", self.seed));
        (id, told)
    }
    fn new_put(&mut self) -> Ask {
        self.values += 1;
        Ask::Put(format!("v{}", self.values))
    }
    /// A swap from the value that somebody saw last, or now and then from any other one.
    fn new_swap(&mut self, key: usize) -> Ask {
        self.values += 1;
        let old = match self.known.get(&key) {
            Some(known) if !self.dice.one_in(6) => known.clone(),
            _ => format!("v{}", 1 + self.dice.below(self.values as usize)),
        };
        let new = if self.dice.one_in(12) { old.clone() } else { format!("v{}", self.values) };
        Ask::Swap(old, new)
    }
    fn learn(&mut self, line: &Line) {
        let value = match (&line.ask, &line.told) {
            (_, Told::Value(v)) | (Ask::Put(v) | Ask::Swap(_, v), Told::Ok(_)) => v,
            _ => return,
        };
        self.known.insert(line.key, value.clone());
    }
}

fn text(key: usize, ask: &Ask) -> String {
    match ask {
        Ask::Put(value) => format!("put k{key} {value}"),
        Ask::Del => format!("del k{key}"),
        Ask::Get => format!("get k{key}"),
        Ask::Swap(old, new) => format!("swap k{key} {old} {new}"),
    }
}

fn told(text: &[u8]) -> Told {
    let text = std::str::from_utf8(text).unwrap();
    match text.split_once(' ') {
        Some(("ok", n)) => Told::Ok(n.parse().unwrap()),
        Some(("value", v)) => Told::Value(v.into()),
        None if text == "none" => Told::None,
        None if text == "no" => Told::No,
        None if text == "retry" => Told::Retry,
        _ => panic!("no such answer: {text}"),
    }
}

// ---------------------------------------------------------------- whether all answers fit one order

/// Stands for every value that nobody has seen or asked for.
const OTHER: &str = "?";

/// What could be true at one moment: the value of the key, the number of its last write with `ok`, and the lines that
/// have had their place, or lost it for good, although they aren't over.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Maybe {
    value: Option<String>,
    number: u64,
    placed: BTreeSet<usize>,
    /// The last one that had its place, if nobody is sure of it and nobody has noticed it yet.
    unseen: Option<usize>,
}

/// If `settled`, a write with `retry` has its place before the next answer to a line that was sent after the `retry`, and
/// before the place of a `get` that was sent after it.
fn one_order(history: &[Line], settled: bool) -> Result<(), String> {
    let mut numbers: Vec<(u64, u64, u64)> = history.iter().filter_map(|l| if let Told::Ok(n) = l.told { Some((n, l.sent, l.done)) } else { None }).collect();
    numbers.sort();
    let mut latest = 0;
    for pair in numbers.windows(2) {
        if pair[0].0 == pair[1].0 {
            return Err(format!("two writes got ok {}", pair[0].0));
        }
        latest = latest.max(pair[0].1);
        if pair[1].2 < latest {
            return Err(format!("ok {} was over before a write with a lower number was sent", pair[1].0));
        }
    }
    let answered: Vec<&Line> = history.iter().filter(|l| !matches!(l.told, Told::Retry | Told::Nothing)).collect();
    let end = |line: &Line| match line.told {
        Told::Nothing => FOREVER,
        Told::Retry if settled => answered.iter().filter(|a| a.sent > line.done).map(|a| a.done).min().unwrap_or(FOREVER),
        Told::Retry => FOREVER,
        _ => line.done,
    };
    let keys: BTreeSet<usize> = history.iter().map(|l| l.key).collect();
    for key in keys {
        let read: HashSet<&str> = history.iter().filter(|l| l.key == key).filter_map(|l| if let Told::Value(v) = &l.told { Some(&v[..]) } else { None }).collect();
        let here = || history.iter().filter(|l| l.key == key);
        let asked: HashSet<&str> = here().filter_map(|l| if let Ask::Swap(old, _) = &l.ask { Some(&old[..]) } else { None }).collect();
        // What was there for sure: somebody has seen it, stored it with an `ok` and asked for it later, or got an `ok` for a swap from it.
        let mut there = read;
        for line in here().filter(|l| matches!(l.told, Told::Ok(_))) {
            if let Ask::Swap(old, _) = &line.ask {
                there.insert(old);
            }
            if let Ask::Swap(_, new) | Ask::Put(new) = &line.ask {
                there.extend(asked.get(&new[..]));
            }
        }
        // All other values are alike. One of them can still be the reason for a `no`.
        let name = |v: &String| if there.contains(&v[..]) { v.clone() } else { OTHER.to_string() };
        let alike = |l: &Line| {
            let ask = match &l.ask {
                Ask::Put(v) => Ask::Put(name(v)),
                Ask::Swap(old, new) => Ask::Swap(name(old), name(new)),
                other => other.clone(),
            };
            Line { ask, ..l.clone() }
        };
        // A question without an answer says nothing.
        let counts = |l: &&Line| l.key == key && !(matches!(l.told, Told::Retry | Told::Nothing) && matches!(l.ask, Ask::Get));
        let lines: Vec<(Line, u64)> = history.iter().filter(counts).map(|l| (alike(l), end(l))).collect();
        one_order_of_a_key(&lines, settled).map_err(|what| format!("key {key}: {what}"))?;
    }
    Ok(())
}

fn one_order_of_a_key(lines: &[(Line, u64)], settled: bool) -> Result<(), String> {
    let sure = |i: usize| !matches!(lines[i].0.told, Told::Retry | Told::Nothing);
    // Beginnings before ends at the same moment, because then nobody knows which was first.
    let mut moments: Vec<(u64, bool, usize)> = vec![];
    for (i, (line, end)) in lines.iter().enumerate() {
        moments.push((line.sent, false, i));
        if *end != FOREVER {
            moments.push((*end, true, i));
        }
    }
    moments.sort();
    // Who can store each of the values.
    let mut makers: HashMap<&String, Vec<usize>> = HashMap::new();
    for (i, (line, _)) in lines.iter().enumerate() {
        if let Ask::Swap(old, _) = &line.ask {
            makers.entry(old).or_default();
        }
        if let Ask::Put(new) | Ask::Swap(_, new) = &line.ask {
            makers.entry(new).or_default().push(i);
        }
    }
    let mut over_now = vec![false; lines.len()];
    let mut open: BTreeSet<usize> = BTreeSet::new();
    let mut maybes: HashSet<Maybe> = HashSet::from([Maybe { value: None, number: 0, placed: BTreeSet::new(), unseen: None }]);
    for (at, over, i) in moments {
        if !over {
            open.insert(i);
            continue;
        }
        // Everything that can have happened up to here.
        let mut todo: Vec<Maybe> = maybes.iter().cloned().collect();
        while let Some(now) = todo.pop() {
            if now.placed.contains(&i) {
                continue;
            }
            // Of the unsure ones that do the same, the one that can't wait as long as the others is enough here.
            let same = |x: usize, y: usize| match (&lines[x].0.ask, &lines[y].0.ask) {
                (Ask::Del, Ask::Del) => true,
                (Ask::Put(a), Ask::Put(b)) => a == b,
                (Ask::Swap(a, b), Ask::Swap(c, d)) => a == c && b == d,
                _ => false,
            };
            let changes_nothing = |x: usize| match &lines[x].0.ask {
                Ask::Del => now.value.is_none(),
                Ask::Put(v) => now.value.as_ref() == Some(v),
                Ask::Swap(old, new) => now.value.as_ref() != Some(old) || old == new,
                Ask::Get => true,
            };
            let last_chance = |x: &usize| if lines[*x].0.told == Told::Retry { (lines[*x].1, lines[*x].0.done, *x) } else { (FOREVER, FOREVER, *x) };
            for next in open.iter().filter(|x| !now.placed.contains(x)) {
                // An unsure one matters only if the next one notices it. Otherwise it may as well come later, or never.
                let notices = match &lines[*next].0.ask { Ask::Get => true, Ask::Swap(old, _) => sure(*next) || now.value.as_ref() == Some(old), _ => false };
                if now.unseen.is_some() && !notices {
                    continue;
                }
                if !sure(*next) {
                    let first = open.iter().filter(|x| !sure(**x) && same(**x, *next) && !now.placed.contains(x)).min_by_key(|x| last_chance(x));
                    if changes_nothing(*next) || Some(next) != first {
                        continue;
                    }
                }
                if let Some(value) = after(&now, &lines[*next].0) {
                    let mut then = Maybe { value: value.0, number: value.1, placed: now.placed.clone(), unseen: (!sure(*next)).then_some(*next) };
                    then.placed.insert(*next);
                    // What a `get` shows after a `retry` doesn't change any more: whatever didn't happen before it never does.
                    if settled && matches!(lines[*next].0.told, Told::Value(_) | Told::None) {
                        then.placed.extend(open.iter().filter(|x| lines[**x].0.told == Told::Retry && lines[**x].0.done < lines[*next].0.sent));
                    }
                    if maybes.insert(then.clone()) {
                        todo.push(then);
                    }
                }
            }
        }
        // It is over: it had its place, or it never happened if that is allowed.
        let fits = |m: &Maybe| (m.placed.contains(&i) || !sure(i)) && m.unseen.is_none_or(|x| x == i);
        over_now[i] = true;
        // An unsure swap from a value that never comes back can't do anything any more, so it doesn't matter whether it did before.
        let never_again = |m: &Maybe, x: usize| match &lines[x].0.ask {
            Ask::Swap(old, _) if !sure(x) && old != OTHER => {
                m.value.as_ref() != Some(old) && makers[old].iter().all(|maker| over_now[*maker] || m.placed.contains(maker))
            }
            _ => false,
        };
        maybes = maybes
            .into_iter()
            .filter(fits)
            .map(|m| {
                let mut placed: BTreeSet<usize> = m.placed.iter().copied().filter(|x| !never_again(&m, *x)).collect();
                placed.remove(&i);
                Maybe { placed, unseen: None, ..m }
            })
            .collect();
        open.remove(&i);
        if maybes.is_empty() {
            let near: Vec<String> = lines.iter().filter(|(l, end)| end.saturating_add(3_000) > at && l.sent < at + 100).map(|(l, _)| format!("{l:?}")).collect();
            return Err(format!("no order fits at {at}, for {:?}. Around it:\n{}", lines[i].0, near[near.len().saturating_sub(40)..].join("\n")));
        }
        maybes = without_the_worse(maybes, &sure);
    }
    Ok(())
}

/// Of two that differ only in that one has used up more of the unsure writes, the other one is enough.
fn without_the_worse(maybes: HashSet<Maybe>, sure: &impl Fn(usize) -> bool) -> HashSet<Maybe> {
    type Same = (Option<String>, u64, Vec<usize>);
    let mut groups: HashMap<Same, Vec<BTreeSet<usize>>> = HashMap::new();
    for m in maybes {
        let (must, may): (Vec<usize>, Vec<usize>) = m.placed.into_iter().partition(|i| sure(*i));
        let best = groups.entry((m.value, m.number, must)).or_default();
        let may: BTreeSet<usize> = may.into_iter().collect();
        if !best.iter().any(|b| b.is_subset(&may)) {
            best.retain(|b| !may.is_subset(b));
            best.push(may);
        }
    }
    let all = groups.into_iter().flat_map(|((value, number, must), mays)| {
        mays.into_iter().map(move |may| Maybe { value: value.clone(), number, placed: may.into_iter().chain(must.clone()).collect(), unseen: None })
    });
    all.collect()
}

/// The value and the number after this line, or nothing if its answer doesn't fit here.
fn after(now: &Maybe, line: &Line) -> Option<(Option<String>, u64)> {
    let number = match line.told {
        Told::Ok(n) if n <= now.number => return None,
        Told::Ok(n) => n,
        _ => now.number,
    };
    match (&line.ask, &line.told) {
        (Ask::Get, Told::Value(v)) => (now.value.as_ref() == Some(v)).then(|| (now.value.clone(), number)),
        (Ask::Get, Told::None) => now.value.is_none().then_some((None, number)),
        (Ask::Get, _) => None,
        (Ask::Swap(old, _), Told::No) => (old == OTHER || now.value.as_ref() != Some(old)).then(|| (now.value.clone(), number)),
        // An unsure one that found another value has done nothing, as if it never came.
        (Ask::Swap(old, new), _) => (now.value.as_ref() == Some(old)).then(|| (Some(new.clone()), number)),
        (Ask::Put(v), _) => Some((Some(v.clone()), number)),
        (Ask::Del, _) => Some((None, number)),
    }
}

/// The check itself finds what it has to find.
fn the_check_works() {
    let line = |ask, sent, done, told| Line { key: 0, ask, sent, done, told, to: 0 };
    let put = |v: &str| Ask::Put(v.into());
    let swap = |a: &str, b: &str| Ask::Swap(a.into(), b.into());
    let value = |v: &str| Told::Value(v.into());
    let fits = |lines: &[Line]| one_order(lines, true).is_ok();
    let free = line(put("free"), 1, 2, Told::Ok(1));
    // Only one from the same value.
    assert!(fits(&[free.clone(), line(swap("free", "a"), 3, 9, Told::Ok(2)), line(swap("free", "b"), 3, 9, Told::No), line(Ask::Get, 10, 11, value("a"))]));
    assert!(!fits(&[free.clone(), line(swap("free", "a"), 3, 9, Told::Ok(2)), line(swap("free", "b"), 3, 9, Told::Ok(3))]));
    assert!(fits(&[free.clone(), line(swap("free", "free"), 3, 9, Told::Ok(2)), line(swap("free", "b"), 3, 9, Told::Ok(3))]));
    // The value was OLD all the time, or it wasn't at any moment.
    assert!(!fits(&[free.clone(), line(swap("free", "a"), 3, 4, Told::No)]));
    assert!(!fits(&[free.clone(), line(put("x"), 3, 4, Told::Ok(2)), line(swap("free", "a"), 5, 6, Told::Ok(3))]));
    assert!(!fits(&[free.clone(), line(put("x"), 9, 10, Told::Ok(2)), line(swap("free", "a"), 5, 6, Told::No)]));
    assert!(!fits(&[line(swap("free", "a"), 5, 6, Told::Ok(1))]) && fits(&[line(swap("free", "a"), 5, 6, Told::No)]));
    // A write of which nobody is sure can be the reason, also if nobody has ever seen its value.
    let maybe = line(put("x"), 3, 5, Told::Retry);
    assert!(fits(&[free.clone(), maybe.clone(), line(swap("free", "a"), 6, 7, Told::No)]));
    assert!(!fits(&[free.clone(), maybe.clone(), line(swap("free", "a"), 6, 7, Told::No), line(Ask::Get, 8, 9, value("free"))]));
    // The first one may have won, though it heard `retry`. Then its second try finds its own name.
    let first = line(swap("free", "a"), 3, 5, Told::Retry);
    assert!(fits(&[free.clone(), first.clone(), line(swap("free", "a"), 6, 7, Told::No), line(Ask::Get, 8, 9, value("a"))]));
    assert!(!fits(&[free.clone(), first.clone(), line(swap("free", "b"), 6, 7, Told::Ok(3)), line(Ask::Get, 8, 9, value("a"))]));
    // Something old, and a retry that wasn't settled.
    assert!(!fits(&[free.clone(), first.clone(), line(Ask::Get, 6, 7, value("a")), line(Ask::Get, 8, 9, value("free"))]));
    let late = [free, first, line(Ask::Get, 6, 7, value("free")), line(Ask::Get, 8, 9, value("a"))];
    assert!(!fits(&late) && one_order(&late, false).is_ok());
}

// ---------------------------------------------------------------- stories

#[derive(Clone, Copy)]
struct Story {
    nodes: usize,
    clients: usize,
    keys: usize,
    /// How long the storm lasts, in milliseconds.
    storm: u64,
    exact: bool,
    /// The longest time between two troubles.
    rest: usize,
    /// Messages take long, and the only trouble is that nodes end and are there again at once.
    slow: bool,
}

struct Speaker {
    /// The line that it waits for, and where that stands in the history.
    waits: Option<(u64, usize)>,
    next_at: u64,
    at: usize,
    /// When it no longer waits for an answer.
    until: u64,
}

struct Outcome {
    history: Vec<Line>,
    /// How long the longest line took at a node that ran all the time.
    slowest: u64,
    /// How long it took after the storm until somebody answered. Nothing if it was more than 30 seconds.
    calm_after: Option<u64>,
}

/// Clients ask, and all kinds of trouble come.
fn story(seed: u64, what: Story) -> Outcome {
    let mut w = World::new(what.nodes, seed, what.exact);
    w.run(6_000);
    let mut outcome = Outcome { history: vec![], slowest: 0, calm_after: None };
    rage(&mut w, what, &mut outcome);
    // Not everybody comes back at once, but more than half do.
    w.calm();
    for _ in 0..w.dice.below(what.nodes.div_ceil(2)) {
        let id = w.dice.below(what.nodes);
        w.end(id, false, FOREVER);
    }
    let start = w.now;
    // Nobody has stored this, so the answer is `no`, and it has to be as sure as any other one.
    outcome.calm_after = w.ask_all(0, &Ask::Swap("never".into(), "nor this".into()), 30_000).map(|_| w.now - start);
    for key in 0..what.keys {
        w.ask_all(key, &Ask::Get, 30_000);
    }
    outcome.history = w.history;
    outcome
}

fn rage(w: &mut World, what: Story, outcome: &mut Outcome) {
    let start = w.now;
    let mut speakers: Vec<Speaker> = (0..what.clients).map(|c| Speaker { waits: None, next_at: start + c as u64, at: 0, until: 0 }).collect();
    let mut trouble_at = start + w.dice.below(1_500) as u64;
    if what.slow {
        w.delay = 100 + w.dice.below(700);
    }
    while w.now < start + what.storm {
        w.step();
        if trouble_at <= w.now {
            if what.slow {
                let (id, power, back) = (w.dice.below(what.nodes), w.dice.one_in(2), 1 + w.dice.below(20) as u64);
                w.end(id, power, back);
            } else {
                trouble(w);
            }
            trouble_at = w.now + 1 + w.dice.below(what.rest) as u64;
        }
        for s in &mut speakers {
            if let Some((line, index)) = s.waits {
                let sent = w.history[index].sent;
                let told = w.told.remove(&line).or_else(|| (w.now > s.until).then_some(Told::Nothing));
                let Some(told) = told else { continue };
                let node = w.history[index].to;
                if told != Told::Nothing && w.runs(node) && w.computers[node].awake_since <= sent {
                    outcome.slowest = outcome.slowest.max(w.now - sent);
                }
                // Some go on where they got an answer, and some try another one.
                if matches!(told, Told::Retry | Told::Nothing) || w.dice.one_in(6) {
                    s.at = w.dice.below(what.nodes);
                }
                (w.history[index].done, w.history[index].told) = (w.now, told);
                let line = w.history[index].clone();
                w.learn(&line);
                (s.waits, s.next_at) = (None, w.now + 1 + w.dice.below(120) as u64);
            } else if s.next_at <= w.now {
                if !w.runs(s.at) {
                    s.at = w.dice.below(what.nodes);
                    s.next_at = w.now + 20;
                    continue;
                }
                let key = w.dice.below(what.keys);
                let ask = match w.dice.below(10) {
                    0 | 1 => w.new_put(),
                    2 => Ask::Del,
                    3..=6 => w.new_swap(key),
                    _ => Ask::Get,
                };
                let line = w.hand(s.at, &text(key, &ask));
                w.history.push(Line { key, ask, sent: w.now, done: FOREVER, told: Told::Nothing, to: s.at });
                s.waits = Some((line, w.history.len() - 1));
                s.until = w.now + if w.dice.one_in(4) { 200 + w.dice.below(1_500) as u64 } else { 9_000 };
            }
        }
    }
}

fn trouble(w: &mut World) {
    let n = w.n();
    // Most often it is the one that answers at the moment.
    let id = if w.dice.one_in(2) { w.leader } else { w.dice.below(n) };
    let back = 1 + if w.dice.one_in(2) { w.dice.below(100) } else { w.dice.below(4_000) } as u64;
    match w.dice.below(13) {
        0 | 1 if w.runs(id) => w.end(id, false, back),
        2 if w.runs(id) => w.end(id, true, back),
        3 => {
            for id in 0..n {
                let back = 1 + w.dice.below(1_500) as u64;
                w.end(id, true, back);
            }
        }
        4 | 5 if w.runs(id) => {
            let trouble = [Trouble::Kill, Trouble::Power, Trouble::Power, Trouble::Refuse][w.dice.below(4)];
            let after = w.dice.below(25);
            w.plan(id, after, trouble);
        }
        6 if w.runs(id) => {
            let now = w.now;
            let c = &mut w.computers[id];
            c.asleep_until = now + 4 * back + 200;
            c.awake_since = c.asleep_until;
        }
        7 => {
            // All others say nothing for so long that the lines at this one get their `retry`.
            for other in (0..n).filter(|x| *x != id) {
                let c = &mut w.computers[other];
                c.asleep_until = w.now + 3_000 + 2 * back;
                c.awake_since = c.asleep_until;
            }
        }
        8 | 9 => {
            // One alone, or two sides.
            let alone = w.dice.one_in(2);
            let side: Vec<bool> = (0..n).map(|x| if alone { x == id } else { w.dice.one_in(2) }).collect();
            for a in 0..n {
                for b in 0..n {
                    w.cut[a][b] = side[a] != side[b];
                }
            }
        }
        10 => (w.lost, w.twice, w.late, w.delay) = (w.dice.below(40), w.dice.below(40), w.dice.below(20), 1 + w.dice.below(200)),
        _ => {
            w.cut.iter_mut().for_each(|c| c.fill(false));
            (w.lost, w.twice, w.late, w.delay) = (0, 5, 5, 20);
        }
    }
}

/// Some at the same time, because a computer has more than one core.
fn all_seeds(seeds: std::ops::Range<u64>, one: impl Fn(u64) + Sync) {
    let next = AtomicU64::new(seeds.start);
    let bad: Mutex<Vec<String>> = Mutex::default();
    thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| loop {
                let seed = next.fetch_add(1, Ordering::SeqCst);
                if seed >= seeds.end || !bad.lock().unwrap().is_empty() {
                    return;
                }
                if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| one(seed))) {
                    let why = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()));
                    bad.lock().unwrap().push(format!("seed {seed}: {}", why.unwrap_or_default()));
                }
            });
        }
    });
    let bad = bad.into_inner().unwrap();
    assert!(bad.is_empty(), "{}", bad[0]);
}

const THREE: Story = Story { nodes: 3, clients: 5, keys: 2, storm: 25_000, exact: false, rest: 2_500, slow: false };
const FIVE: Story = Story { nodes: 5, clients: 5, keys: 2, storm: 20_000, exact: false, rest: 2_500, slow: false };

fn seeds(few: u64) -> u64 {
    few * std::env::var("HIDDEN_TIMES").ok().and_then(|n| n.parse().ok()).unwrap_or(1)
}

/// Tells many stories and looks whether all answers of each fit one order.
fn all_in_order(from: u64, few: u64, settled: bool, what: impl Fn(u64) -> Story + Sync) {
    let (good, all) = (AtomicU64::new(0), seeds(few));
    all_seeds(from..from + all, |seed| {
        let history = story(seed, what(seed)).history;
        let answered = history.iter().filter(|l| !matches!(l.told, Told::Retry | Told::Nothing)).count();
        good.fetch_add(u64::from(answered > 5), Ordering::SeqCst);
        one_order(&history, settled).unwrap_or_else(|what| panic!("{what}"));
    });
    assert!(good.into_inner() * 2 > all, "most stories got hardly any answer");
}

// rule: N2 v1
// rule: N13 v2, N2 v1
#[test]
fn n13_three_nodes_and_all_kinds_of_trouble() {
    the_check_works();
    all_in_order(0, 250, false, |_| THREE);
}

// rule: N13 v2, N2 v1
#[test]
fn n13_five_nodes_and_all_kinds_of_trouble() {
    all_in_order(1_000, 100, false, |seed| if seed % 2 == 0 { FIVE } else { Story { keys: 1, ..FIVE } });
}

// rule: N13 v2, N2 v1
#[test]
fn n13_slow_messages_and_many_restarts() {
    all_in_order(1_500, 100, false, |seed| Story { rest: 800, slow: true, ..if seed % 4 == 0 { FIVE } else { THREE } });
}

// rule: N3 v2, N13 v2
#[test]
fn n3_a_swap_is_settled_by_the_next_answer() {
    all_in_order(2_000, 200, true, |seed| if seed % 4 == 0 { FIVE } else { Story { keys: 1 + seed as usize % 3, ..THREE } });
}

// rule: N3 v2, N5 v2, N13 v2
#[test]
fn n3_no_swap_takes_longer() {
    all_seeds(3_000..3_000 + seeds(100), |seed| {
        let outcome = story(seed, Story { exact: true, storm: 15_000, ..THREE });
        assert!(outcome.slowest > 0 && outcome.slowest <= 5_100, "a line took {} milliseconds", outcome.slowest);
        assert!(outcome.calm_after.is_some_and(|millis| millis <= 10_100), "nobody answered in time: {:?}", outcome.calm_after);
    });
}

/// Ten want the seat, and the one that answers is killed, cut off or put to sleep at any moment.
// rule: N13 v2
#[test]
fn n13_only_one_wins_whatever_happens() {
    let nobody = AtomicU64::new(0);
    all_seeds(4_000..4_000 + seeds(400), |seed| {
        let n = if seed % 3 == 0 { 5 } else { 3 };
        let mut w = World::new(n, seed, true);
        w.run(3_000);
        w.must(0, &Ask::Put(String::new()));
        let (_, Told::Value(free)) = w.must(0, &Ask::Get) else { panic!("seed {seed}: nothing is there") };
        w.delay = 1 + w.dice.below(40);
        // Which line each waits for, and when it was sent.
        let begin = w.now;
        let mut waits: Vec<Option<(u64, u64)>> = vec![None; 10];
        let mut heard: Vec<Option<Told>> = vec![None; 10];
        let mut at: Vec<usize> = (0..10).map(|c| if c < 6 { w.leader } else { c % n }).collect();
        let trouble_at = begin + w.dice.below(150) as u64;
        while heard.iter().any(Option::is_none) {
            assert!(w.now < begin + 60_000, "seed {seed}: somebody never hears ok or no");
            if w.now == trouble_at {
                let id = w.leader;
                match seed % 4 {
                    0 | 1 => w.end(id, seed % 8 < 2, 3_000),
                    2 => {
                        for other in (0..n).filter(|x| *x != id) {
                            (w.cut[id][other], w.cut[other][id]) = (true, true);
                        }
                    }
                    _ => w.computers[id].asleep_until = w.now + 4_000,
                }
            }
            if w.now == trouble_at + 6_000 {
                w.calm();
            }
            for c in 0..10 {
                let ask = Ask::Swap(free.clone(), format!("client{c}"));
                match waits[c] {
                    _ if heard[c].is_some() => {}
                    None if w.runs(at[c]) => waits[c] = Some((w.hand(at[c], &text(0, &ask)), w.now)),
                    None => at[c] = (at[c] + 1) % n,
                    Some((line, sent)) => {
                        let told = w.told.remove(&line).or((w.now > sent + 9_000).then_some(Told::Nothing));
                        let Some(told) = told else { continue };
                        waits[c] = None;
                        if matches!(told, Told::Retry | Told::Nothing) { at[c] = (at[c] + 1) % n } else { heard[c] = Some(told) }
                    }
                }
            }
            w.step();
        }
        let winners: Vec<usize> = (0..10).filter(|c| matches!(heard[*c], Some(Told::Ok(_)))).collect();
        assert!(winners.len() <= 1, "seed {seed}: {winners:?} heard ok");
        w.calm();
        let (_, seat) = w.must(0, &Ask::Get);
        match winners[..] {
            [winner] => assert_eq!(seat, Told::Value(format!("client{winner}")), "seed {seed}"),
            _ => {
                nobody.fetch_add(1, Ordering::SeqCst);
                assert!((0..10).any(|c| seat == Told::Value(format!("client{c}"))), "seed {seed}: {seat:?}");
            }
        }
    });
    assert!(nobody.into_inner() > 0, "it never happened that the winner heard only `no`, so this test has seen little");
}

/// The one that answered is cut off with a write that nobody else has, and goes on being asked.
// rule: N13 v2, N2 v1
#[test]
fn n13_nothing_from_old_knowledge() {
    all_seeds(5_000..5_000 + seeds(200), |seed| {
        let n = if seed % 3 == 0 { 5 } else { 3 };
        let mut w = World::new(n, seed, true);
        w.run(3_000);
        w.must(0, &Ask::Put(String::new()));
        let (id, told) = w.must(0, &Ask::Get);
        let Told::Value(first) = told else { panic!("seed {seed}: {told:?}") };
        for other in (0..n).filter(|x| *x != id) {
            (w.cut[id][other], w.cut[other][id]) = (true, true);
        }
        // It may still take this for itself, and then has it as the newest value.
        let alone = w.hand(id, "put k0 alone");
        let rest = w.dice.below(40) as u64;
        w.run(rest);
        let lines = [("alone", "x"), (&first[..], "y"), ("never", "z")].map(|(old, new)| (w.hand(id, &format!("swap k0 {old} {new}")), old));
        w.run(6_000);
        assert_eq!(w.told.remove(&alone), Some(Told::Retry), "seed {seed}");
        for (line, old) in lines {
            let told = w.told.remove(&line);
            assert_eq!(told, Some(Told::Retry), "seed {seed}: cut off, and asked for a swap from {old}");
        }
        w.calm();
        w.run(3_000);
        // Whether they happened or not is settled now, and the order of the lines holds.
        let (_, told) = w.must(0, &Ask::Get);
        let possible = [Told::Value(first), Told::Value("alone".into()), Told::Value("x".into())];
        assert!(possible.contains(&told), "seed {seed}: {told:?}");
    });
}
