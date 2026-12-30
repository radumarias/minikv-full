//! HUMAN PART, AI-SIMULATED. The hidden acceptance tests of issue 7: keys that end, on nodes too.
//!
//! Written from human/contracts/ and human/changes/0007-ends-on-nodes.md alone, before there was any code for them.
//! The name of each test starts with its rule. Only the standard library is used. The helpers come from the tests of issues 5 and 6.
#![cfg(not(loom))]

use minikv::nodes::{Node, Out};
use minikv::store::{Disk, Error};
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
use std::sync::{Arc, Mutex};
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
        let name = format!("minikv-hidden7-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst));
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

// ---------------------------------------------------------------- N14, with the real program

/// All lines at once on one connection, until none of the answers is `retry`.
#[track_caller]
fn all_lines(group: &Group, lines: &[&str]) -> Vec<String> {
    let start = Instant::now();
    let lines: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    loop {
        assert!(start.elapsed() < LONG, "always retry. {}", group.stderr());
        // It may be another one's turn in the middle.
        if let Ok(answers) = group.leader().1.ask_many(&lines) {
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

/// Every node says this to the line, or `retry`, and at least one doesn't say `retry`.
#[track_caller]
fn everybody_says(group: &Group, line: &str, wanted: &str) {
    let mut heard = 0;
    for (id, addr) in group.addrs.iter().enumerate().filter(|(id, _)| group.nodes[*id].is_some()) {
        let answer = Client::new(addr).unwrap().ask(line).unwrap();
        assert!(answer == wanted || answer == "retry", "node {id} says {answer} to {line}, and not {wanted}");
        heard += usize::from(answer == wanted);
    }
    assert!(heard > 0 || group.ask(line) == wanted, "{line}");
}

fn wait_until(start: Instant, millis: u64) {
    thread::sleep(Duration::from_millis(millis).saturating_sub(start.elapsed()));
}

// rule: N14 v1, N13 v2
#[test]
fn n14_the_example_of_the_user() {
    let group = Group::running(3);
    group.leader();
    let start = Instant::now();
    group.write("put lock anna ttl 3");
    group.write("put key anna ttl 2");
    group.write("put same anna ttl 3");
    assert_eq!(group.ask("get lock"), "value anna");
    assert_eq!(group.ask("get key"), "value anna");
    let (won, same) = (group.ask("swap lock anna bert"), group.ask("swap same anna anna"));
    assert!(start.elapsed() < Duration::from_millis(1_900), "this computer is too slow for this test");
    ok(&won);
    ok(&same);
    assert_eq!(group.ask("swap lock anna carl"), "no");
    wait_until(start, 4_000);
    everybody_says(&group, "swap key anna bert", "no");
    everybody_says(&group, "get key", "none");
    everybody_says(&group, "swap key  bert", "no");
    wait_until(start, 6_000);
    everybody_says(&group, "get lock", "value bert");
    // A `swap` to the same value takes the time away, too.
    everybody_says(&group, "get same", "value anna");
    // After its time the key is free for anybody.
    group.write("put key carl");
    everybody_says(&group, "get key", "value carl");
}

// rule: N14 v1, N1 v2, N5 v2
#[test]
fn n14_the_one_that_answered_is_killed() {
    let mut group = Group::running(3);
    let start = Instant::now();
    let (id, answer) = group.ask_within("put a 1 ttl 20", SOON);
    let taken = Instant::now();
    ok(&answer);
    group.kill(id);
    let (_, answer) = group.ask_within("get a", SOON);
    assert_eq!(answer, "value 1");
    // It doesn't begin anew with another one that answers, nor when the first one is back.
    group.start(id);
    wait_until(start, 18_500);
    if start.elapsed() < Duration::from_millis(19_000) {
        let answer = group.ask("get a");
        assert!(answer == "value 1" || start.elapsed() > Duration::from_millis(19_900), "too early: {answer}");
    }
    wait_until(taken, 22_000);
    everybody_says(&group, "get a", "none");
    everybody_says(&group, "swap a 1 2", "no");
}

// rule: N14 v1, N1 v2
#[test]
fn n14_the_time_goes_on_while_nobody_runs() {
    let mut group = Group::running(3);
    let start = Instant::now();
    group.write("put older 1");
    group.write("put older 2 ttl 4");
    group.write("put b 1 ttl 4");
    group.write("put c 1 ttl 60");
    group.write("put d 1");
    let taken = Instant::now();
    pause(300);
    group.nodes.iter().flatten().for_each(|n| n.signal("-9"));
    group.nodes.iter_mut().for_each(|n| *n = None);
    wait_until(taken, 6_000);
    group.start_all();
    for (line, wanted) in [("swap b 1 2", "no"), ("get b", "none"), ("get older", "none"), ("get c", "value 1"), ("get d", "value 1")] {
        assert_eq!(group.ask(line), wanted, "{line}");
    }
    assert!(start.elapsed() < Duration::from_secs(55), "this computer is too slow for this test");
    // Once more, now that somebody has said that they are gone.
    group.nodes.iter().flatten().for_each(|n| n.signal("-9"));
    group.nodes.iter_mut().for_each(|n| *n = None);
    group.start_all();
    assert_eq!(group.ask("get b"), "none");
    assert_eq!(group.ask("get older"), "none");
    assert_eq!(group.ask("get d"), "value 1");
}

// rule: N4 v3, N14 v1
#[test]
fn n4_lines_with_a_time() {
    for n in [3, 1] {
        let group = Group::running(n);
        let lines = ["put a 1 ttl 60", "get a", "put a 2 ttl 5s", "get a", "put a ttl 5", "get a", "put b 1 ttl 0", "put b 1 ttl 1000000001", "put b 1 ttl 0060", "put b  ttl 60", "get b"];
        are(&all_lines(&group, &lines), &["ok", "value 1", "ok", "value 2 ttl 5s", "ok", "value ttl 5", "error", "error", "ok", "ok", "value "]);
        // What is wrong changes nothing, and what only looks like a time is a part of the value.
        let lines = [
            "put c 1", "put c 2 ttl 0", "put c 2 ttl 00", "put c 2 ttl 99999999999999999999", "put  2 ttl 5", "get c",
            "put c 3 ttl", "get c", "put c 3 ttl ", "get c", "put c 3 ttl -5", "get c", "put c 3  ttl 60", "get c", "put c 4 ttl 60 ttl 60", "get c",
            "put c 5 ttl 1000000000", "get c", "put c 6 ttl 00000000000000000000000000000000000000000000000060", "get c",
            "get c ttl 60", "del c ttl 60", "get c", "swap c 6 7 ttl 60", "get c",
        ];
        let wanted = [
            "ok", "error", "error", "error", "error", "value 1",
            "ok", "value 3 ttl", "ok", "value 3 ttl ", "ok", "value 3 ttl -5", "ok", "value 3 ", "ok", "value 4 ttl 60",
            "ok", "value 5", "ok", "value 6",
            "error", "error", "value 6", "ok", "value 7 ttl 60",
        ];
        are(&all_lines(&group, &lines), &wanted);
    }
}

// rule: N4 v3, N14 v1
#[test]
fn n4_the_longest_line_with_a_time() {
    let group = Group::running(1);
    let mut client = group.leader().1;
    let (k, v) = ("k".repeat(1024), "v".repeat(1_000_000));
    ok(&client.ask(&format!("put {k} {v} ttl 1000000000")).unwrap());
    assert!(client.ask(&format!("get {k}")).unwrap() == format!("value {v}"));
    ok(&client.ask(&format!("swap {k} {v} 1")).unwrap());
    ok(&client.ask(&format!("put {k} {v} ttl 1")).unwrap());
    for wrong in [format!("put {k}k 1 ttl 60"), format!("put a {v}v ttl 60"), format!("put {k} {v}v ttl 60")] {
        assert!(client.ask(&wrong).unwrap().starts_with("error"), "{}", short(wrong.as_bytes()));
    }
    // All bytes come back also with a time.
    let odd: Vec<u8> = (0..=255).filter(|b| *b != b'\n').collect();
    assert!(client.ask_bytes([b"put odd ", &odd[..], b" ttl 60"].concat()).unwrap().starts_with(b"ok "));
    assert_eq!(client.ask_bytes("get odd").unwrap(), [b"value ", &odd[..]].concat());
    pause(1_500);
    assert_eq!(client.ask(&format!("get {k}")).unwrap(), "none");
}

/// Zeros in front of the SECONDS change nothing, however many there are. But in a value they are bytes like all others.
// rule: N4 v3, N14 v1, N8 v1
#[test]
fn n4_very_many_zeros() {
    let group = Group::running(1);
    let mut client = group.leader().1;
    let zeros = "0".repeat(1_100_000);
    let long = "v".repeat(1_000_000);
    ok(&client.ask("put ttl 1").unwrap());
    for (line, value) in [(format!("put a 1 ttl {zeros}60"), "1"), (format!("put a  ttl {zeros}1000000000"), ""), (format!("put a ttl ttl {zeros}9"), "ttl"), (format!("put a {long} ttl {zeros}60"), &long[..])] {
        ok(&client.ask(&line).unwrap());
        assert!(client.ask("get a").unwrap() == format!("value {value}"), "after {}", short(line.as_bytes()));
    }
    ok(&client.ask("put a 1").unwrap());
    // In these the zeros belong to the value, which is too long then, or the SECONDS are wrong.
    for wrong in ["put a ttl Z5", "put a ttl Z", "put ttl Z5", "put ttl Z", "put a 2 ttlZ5", "put a 2 ttl Z", "put a 2 ttl Z1000000001", "put a 2 ttl Z5s", "put a 2 ttl Z ttl 5", "put  ttl Z5", "del a ttl Z5", "get a ttl Z5"] {
        let answer = client.ask(&wrong.replace('Z', &zeros)).unwrap();
        assert!(answer.starts_with("error"), "`{wrong}` got {}", short(answer.as_bytes()));
        assert_eq!((client.ask("get a").unwrap(), client.ask("get ttl").unwrap()), ("value 1".into(), "value 1".into()), "after `{wrong}`");
    }
    // As long as they fit, they are a value.
    let few = "0".repeat(999_990);
    ok(&client.ask(&format!("put a ttl {few}5")).unwrap());
    assert!(client.ask("get a").unwrap() == format!("value ttl {few}5"));
}

// rule: N14 v1
#[test]
fn n14_only_the_last_write_says_when() {
    let group = Group::running(3);
    let lines = [
        "put a 1 ttl 1", "put a 2", "put b old", "put b new ttl 1", "put c 1 ttl 1", "put c 1 ttl 60", "put d 1 ttl 60", "put d 1 ttl 1",
        "put e 1 ttl 1", "del e", "put f 1 ttl 1", "del f", "put f 2", "put g 1 ttl 1", "swap g 1 1", "put h 1 ttl 1", "swap h 1 2", "put h 3 ttl 1", "put i 1",
    ];
    let start = Instant::now();
    let answers = all_lines(&group, &lines);
    assert!(answers.iter().all(|a| a.starts_with("ok ")), "{answers:?}");
    wait_until(start, 1_000);
    pause(2_000);
    // All at once, and some lines go by what the ones before them did.
    let lines = [
        "get a", "get b", "swap b old x", "swap b new x", "get c", "swap d 1 2", "get d", "get e", "get f", "get g", "get h", "get i",
        "put b x", "get b", "swap b x y", "get b", "put d 5 ttl 60", "get d", "swap d 5 6", "get d",
    ];
    let wanted = [
        "value 2", "none", "no", "no", "value 1", "no", "none", "none", "value 2", "value 1", "none", "value 1",
        "ok", "value x", "ok", "value y", "ok", "value 5", "ok", "value 6",
    ];
    are(&all_lines(&group, &lines), &wanted);
}

/// Many keys end at the same moment, and somebody asks for all of them at once.
// rule: N14 v1, N8 v1, N3 v2
#[test]
fn n14_many_keys_end() {
    let group = Group::running(3);
    let lines = |what: &str, behind: &str| -> Vec<String> { (0..3_000).map(|i| format!("{what} key{i}{behind}")).collect() };
    let all = |lines: &[String]| all_lines(&group, &lines.iter().map(|l| &l[..]).collect::<Vec<_>>());
    assert!(all(&lines("put", " old")).iter().all(|a| a.starts_with("ok ")));
    assert!(all(&lines("put", " new ttl 1")).iter().all(|a| a.starts_with("ok ")));
    pause(1_500);
    let (gets, swaps) = (lines("get", ""), lines("swap", " new x"));
    let mixed: Vec<String> = gets.iter().zip(&swaps).flat_map(|(a, b)| [a.clone(), b.clone()]).collect();
    let start = Instant::now();
    let answers = all(&mixed);
    assert!(start.elapsed() < Duration::from_secs(30), "it took {:?}", start.elapsed());
    for (two, i) in answers.chunks(2).zip(0..) {
        assert_eq!(two, ["none", "no"], "key{i}");
    }
}

// rule: N14 v1, N3 v2
#[test]
fn n14_with_too_few_nodes_nobody_says_that_it_ended() {
    let mut group = Group::running(3);
    let start = Instant::now();
    group.write("put a 1 ttl 2");
    group.write("put b 1");
    let (id, mut client) = group.leader();
    group.others(id).into_iter().for_each(|other| group.kill(other));
    wait_until(start, 2_500);
    for line in ["get a", "swap a 1 2", "put a 3 ttl 5", "get b"] {
        let asked = Instant::now();
        assert_eq!(client.ask(line).unwrap(), "retry", "{line}");
        assert!(asked.elapsed() < AT_ONCE, "`{line}` took {:?}", asked.elapsed());
    }
    assert!(client.ask("put a 3 ttl 0").unwrap().starts_with("error"));
    pause(5_500);
    group.start_all();
    assert_eq!(group.ask("get a"), "none");
    assert_eq!(group.ask("get b"), "value 1");
}

// rule: N14 v1, N9 v3
#[test]
fn n9_the_folder_of_a_node_that_was_stopped() {
    let mut group = Group::running(1);
    group.write("put a old");
    group.write("put a 1 ttl 2");
    group.write("put b 2");
    group.write("put z old");
    group.write("put z 1 ttl 2");
    let start = Instant::now();
    group.write("put c 3 ttl 14");
    pause(2_500);
    // Of `a` somebody has heard already that it is gone, and of `z` nobody.
    assert_eq!(group.ask("get a"), "none");
    pause(5_500);
    group.kill(0);
    let dir = group.dir(0);
    let before = picture(&dir);
    let look = |args: &[&str], code: i32, out: &str| {
        let said = say(&dir, args);
        said.is(code, out);
        assert_eq!(said.err, "", "{args:?}");
    };
    look(&["get", "a"], 1, "");
    look(&["get", "z"], 1, "");
    look(&["get", "b"], 0, "2\n");
    if start.elapsed() < Duration::from_secs(12) {
        look(&["get", "c"], 0, "3\n");
        look(&["scan"], 0, "b\t2\nc\t3\n");
    }
    // The clock of this computer goes on, though no node runs.
    wait_until(start, 15_000);
    look(&["get", "c"], 1, "");
    look(&["scan"], 0, "b\t2\n");
    say(&dir, &["put", "a", "1", "ttl", "5"]).refuses(3);
    assert!(picture(&dir) == before, "looking has changed the files");
    group.start(0);
    assert_eq!(group.ask("get c"), "none");
    assert_eq!(group.ask("get b"), "value 2");
}

/// The folder of node 0 in a group of one, which the version before has left. In front of each piece its place in the file.
const BEFORE: &[(usize, &str)] = &[
    (0, "6d696e696b76203116000000000000007023000000000000c288b4b93fc25935"),
    (4073, "00000000000000000000000000000087868de1b0ae85a36d696e696b76203114000000000000003023000000000000da5c6c"),
    (4123, "48df53899301"),
    (8169, "0000000000000000000000000000003115469c978158fac843bfef08a1b9b04101000f0000006c3132372e39392e372e313a"),
    (8219, "3734313112934895eb9f087681010048000000730100000000000000000000000000000001"),
    (8272, "000000000000000000000000000000ffffffffffffffff"),
    (8296, "00000000000000000000000000000090f13784dad456ee810100480000007301000000000000000000000000000000010000"),
    (8346, "000000000001"),
    (8384, "0000000000000000000000000000000a9daf2e6f83e806410900130000007700000000000000010100000000000000000000"),
    (8434, "602237997dddf15f139b24a9baf9605441010008000000640100000000000000268b9ba78e981ddb81010048000000730100"),
    (8484, "000000000000000000000000000001000000000000000100000000000000000000000000000001"),
    (8539, "00000000000000000000000000000056d658dfc17f20eb410900100000007700000000000000020100000000000000010400"),
    (8589, "6d696c6b31471861c232af1ca5810100080000006402000000000000003b45c0f73ae691e241090011000000770000000000"),
    (8639, "0000030100000000000000010500627265616433deb17cdb6e0e6591810100080000006403000000000000008bb5ac647ff4"),
    (8689, "ea10410900100000007700000000000000040100000000000000010400676f6e65318e09e4b0076668898101000800000064"),
    (8739, "04000000000000009caae328a51792404109000f0000007700000000000000050100000000000000020400676f6e65806a02"),
    (8789, "fbee13225681010008000000640500000000000000bc6ba17a912dc25a410900100000007700000000000000060100000000"),
    (8839, "000000010500656d707479895a3dd0eea17b5b810100080000006406000000000000002339ccf43ac2d5da41090010000000"),
    (8889, "77000000000000000701000000000000000104006c6f6f6b7808d5e22ded4286878101000800000064070000000000000081"),
    (8939, "56774c8b6842984109001600000077000000000000000801000000000000000104006c6f6f6b312074746c2031da5c6c48df"),
    (8989, "5389938101000800000064080000000000000023f7a9f1ea0d17404109001000000077000000000000000901000000000000"),
    (9039, "000104006d696c6b32c288b4b93fc2593581010008000000640900000000000000"),
];
const BEFORE_ADDR: &str = "127.99.7.1:7411";
const BEFORE_LEN: usize = 9072;
const BEFORE_NOTE: &str = "This folder belongs to a node of the program minikv, which keeps its part of a group in the file minikv.node. Change nothing in it by hand, and never start a node with a copy of it.\n";

// rule: N14 v1, N9 v3
#[test]
fn n14_what_the_version_before_left() {
    let room = Room::new();
    let dir = room.at("n0");
    fs::create_dir(&dir).unwrap();
    let mut bytes = vec![0; BEFORE_LEN];
    for (at, hex) in BEFORE {
        for i in 0..hex.len() / 2 {
            bytes[at + i] = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap();
        }
    }
    fs::write(dir.join("minikv.node"), bytes).unwrap();
    fs::write(dir.join("minikv.txt"), BEFORE_NOTE).unwrap();
    let all = "bread\t3\nempty\t\nlook\t1 ttl 1\nmilk\t2\n";
    let said = say(&dir, &["scan"]);
    said.is(0, all);
    assert_eq!(said.err, "");
    // Its address is a part of what it left. So only one of these tests can run on this computer at a time.
    let start = Instant::now();
    let _alone = loop {
        match std::net::TcpListener::bind("127.99.7.1:7412") {
            Ok(alone) => break alone,
            Err(e) => assert!(start.elapsed() < LONG, "{e}"),
        }
        pause(100);
    };
    let mut node = Running::new(&dir, 0, BEFORE_ADDR);
    let start = Instant::now();
    let ask = |line: &str| loop {
        assert!(start.elapsed() < LONG, "no answer: {line}");
        match Client::new(BEFORE_ADDR).and_then(|mut c| c.ask(line)) {
            Ok(answer) if answer != "retry" => return answer,
            _ => pause(50),
        }
    };
    ask("get milk");
    // No key of it ends, also not the one that only looks as if it had a time.
    pause(1_500);
    for (line, wanted) in [("get bread", "value 3"), ("get empty", "value "), ("get look", "value 1 ttl 1"), ("get milk", "value 2"), ("get gone", "none"), ("swap milk 3 4", "no")] {
        assert_eq!(ask(line), wanted, "{line}");
    }
    // And it goes on with it, the numbers too.
    assert!(ok(&ask("put new 1 ttl 1")) > 6);
    ok(&ask("swap milk 2 5"));
    pause(1_500);
    assert_eq!(ask("get new"), "none");
    assert!(node.runs(), "{}", node.stderr());
    node.is_quiet();
    drop(node);
    say(&dir, &["scan"]);
    say(&dir, &["get", "bread"]).is(0, "3\n");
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
    /// For so many seconds.
    PutFor(String, u64),
    /// No line of anybody: the time of this value is over, for everybody.
    End(String),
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

/// What a clock that is right says when a story begins.
const NOON: u64 = 1_000_000_000_000;

struct Computer {
    /// How far its clock on the wall is ahead of the right time, in milliseconds. Keys end by this one.
    ahead: i64,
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
                ahead: 0,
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
    /// The clock on the wall of this computer goes on.
    fn tick(&mut self, id: usize) {
        let c = &self.computers[id];
        c.disk.0.borrow_mut().clock = (NOON + self.now).checked_add_signed(c.ahead).unwrap();
    }
    fn start(&mut self, id: usize) {
        self.tick(id);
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
        self.tick(id);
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
                let ask = match ask {
                    Ask::Put(_) => self.new_put(),
                    Ask::PutFor(_, seconds) => self.new_put_for(*seconds),
                    other => other.clone(),
                };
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
    fn new_put_for(&mut self, seconds: u64) -> Ask {
        self.values += 1;
        Ask::PutFor(format!("v{}", self.values), seconds)
    }
    /// A swap from the value that somebody saw last, or now and then from any other one.
    fn new_swap(&mut self, key: usize) -> Ask {
        self.values += 1;
        let old = match self.known.get(&key) {
            Some(known) if !self.dice.one_in(6) => known.clone(),
            _ => format!("v{}", 1 + self.dice.below(self.values as usize)),
        };
        Ask::Swap(old, format!("v{}", self.values))
    }
    fn learn(&mut self, line: &Line) {
        let value = match (&line.ask, &line.told) {
            (_, Told::Value(v)) | (Ask::Put(v) | Ask::PutFor(v, _) | Ask::Swap(_, v), Told::Ok(_)) => v,
            _ => return,
        };
        self.known.insert(line.key, value.clone());
    }
}

fn text(key: usize, ask: &Ask) -> String {
    match ask {
        Ask::Put(value) => format!("put k{key} {value}"),
        Ask::PutFor(value, seconds) => format!("put k{key} {value} ttl {seconds}"),
        Ask::End(_) => unreachable!("nobody asks for that"),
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
/// The same for the ones with a time, of which nobody is sure whether they were stored.
const ANOTHER: &str = "~";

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

/// Whether no question that was sent long enough after the time of this `put` was over still found its value.
fn nothing_too_late(put: &Line, history: &[Line], ahead: u64) -> Result<(), String> {
    let (Ask::PutFor(value, seconds), Told::Ok(_) | Told::Retry) = (&put.ask, &put.told) else { return Ok(()) };
    // It was taken before its answer came, by a clock that may be ahead of the one that counts at the end.
    let over = put.done + 1_000 * seconds + ahead;
    let found = |l: &&Line| match (&l.ask, &l.told) {
        (Ask::Get, Told::Value(v)) => v == value,
        (Ask::Swap(old, _), Told::Ok(_)) => old == value,
        _ => false,
    };
    match history.iter().filter(|l| l.key == put.key && l.sent > over).find(found) {
        Some(late) => Err(format!("the time was over at {over}, and still: {late:?} after {put:?}")),
        None => Ok(()),
    }
}

/// The same history, and with each value that has a time the end that it may have, at any moment from the earliest one on.
fn with_ends(mut history: Vec<Line>, ahead: u64) -> Vec<Line> {
    let end = |l: &Line| {
        let Ask::PutFor(value, seconds) = &l.ask else { return None };
        let earliest = (l.sent + 1_000 * seconds).saturating_sub(ahead).max(l.sent);
        Some(Line { key: l.key, ask: Ask::End(value.clone()), sent: earliest, done: FOREVER, told: Told::Nothing, to: l.to })
    };
    let ends: Vec<Line> = history.iter().filter_map(end).collect();
    history.extend(ends);
    history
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
        // A value with a time can end, so it isn't like the others.
        there.extend(here().filter_map(|l| if let (Ask::PutFor(v, _), Told::Ok(_)) = (&l.ask, &l.told) { Some(&v[..]) } else { None }));
        let can_end: HashSet<&str> = here().filter_map(|l| if let Ask::PutFor(v, _) = &l.ask { Some(&v[..]) } else { None }).collect();
        // All other values are alike, but for whether they can end. One of them can still be the reason for a `no`.
        let name = |v: &String| if there.contains(&v[..]) { v.clone() } else if can_end.contains(&v[..]) { ANOTHER.to_string() } else { OTHER.to_string() };
        let alike = |l: &Line| {
            let ask = match &l.ask {
                Ask::Put(v) => Ask::Put(name(v)),
                Ask::PutFor(v, seconds) => Ask::PutFor(name(v), *seconds),
                Ask::End(v) => Ask::End(name(v)),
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
        if let Ask::Swap(old, _) | Ask::End(old) = &line.ask {
            makers.entry(old).or_default();
        }
        if let Ask::Put(new) | Ask::PutFor(new, _) | Ask::Swap(_, new) = &line.ask {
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
        // Of the unsure ones that do the same, the one that can't wait as long as the others is enough here.
        let last_chance = |x: &usize| if lines[*x].0.told == Told::Retry { (lines[*x].1, lines[*x].0.done, *x) } else { (FOREVER, FOREVER, *x) };
        let mut unsure: HashMap<(u8, &str, &str), Vec<usize>> = HashMap::new();
        for x in open.iter().copied().filter(|x| !sure(*x)) {
            let does = match &lines[x].0.ask {
                Ask::Get => continue,
                Ask::Del => (0, "", ""),
                Ask::Put(v) => (1, &v[..], ""),
                Ask::PutFor(v, _) => (2, &v[..], ""),
                Ask::End(v) => (3, &v[..], ""),
                Ask::Swap(old, new) => (4, &old[..], &new[..]),
            };
            unsure.entry(does).or_default().push(x);
        }
        unsure.values_mut().for_each(|alike| alike.sort_by_key(last_chance));
        let unsure: Vec<Vec<usize>> = unsure.into_values().collect();
        let certain: Vec<usize> = open.iter().copied().filter(|x| sure(*x)).collect();
        while let Some(now) = todo.pop() {
            if now.placed.contains(&i) {
                continue;
            }
            let changes_nothing = |x: usize| match &lines[x].0.ask {
                Ask::Del => now.value.is_none(),
                Ask::Put(v) | Ask::PutFor(v, _) => now.value.as_ref() == Some(v),
                Ask::End(v) => now.value.as_ref() != Some(v),
                Ask::Swap(old, new) => now.value.as_ref() != Some(old) || old == new,
                Ask::Get => true,
            };
            let left = |x: &&usize| !now.placed.contains(x);
            for next in certain.iter().filter(left).chain(unsure.iter().filter_map(|alike| alike.iter().find(left))) {
                // An unsure one matters only if the next one notices it. Otherwise it may as well come later, or never.
                let notices = match &lines[*next].0.ask { Ask::Get => true, Ask::Swap(old, _) => sure(*next) || now.value.as_ref() == Some(old), Ask::End(v) => now.value.as_ref() == Some(v), _ => false };
                if now.unseen.is_some() && !notices {
                    continue;
                }
                if !sure(*next) && changes_nothing(*next) {
                    continue;
                }
                if let Some(value) = after(&now, &lines[*next].0) {
                    let mut then = Maybe { value: value.0, number: value.1, placed: now.placed.clone(), unseen: (!sure(*next)).then_some(*next) };
                    // There are as many ends of this kind as such writes, so nobody has to count them.
                    if !matches!(&lines[*next].0.ask, Ask::End(v) if v == ANOTHER) {
                        then.placed.insert(*next);
                    }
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
            Ask::Swap(old, _) | Ask::End(old) if !sure(x) && old != OTHER && old != ANOTHER => {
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
            let near: Vec<String> = lines.iter().filter(|(l, end)| end.saturating_add(3_000) > at && l.sent < at + 100 && !matches!(l.ask, Ask::End(_))).map(|(l, _)| format!("{l:?}")).collect();
            return Err(format!("no order fits at {at}, for {:?}. Around it:\n{}", lines[i].0, near[near.len().saturating_sub(40)..].join("\n")));
        }
        maybes = without_the_worse(maybes, &sure);
        open.retain(|x| !maybes.iter().all(|m| never_again(m, *x)));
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
        (Ask::Swap(old, _), Told::No) => (old == OTHER || old == ANOTHER || now.value.as_ref() != Some(old)).then(|| (now.value.clone(), number)),
        // An unsure one that found another value has done nothing, as if it never came.
        (Ask::Swap(old, new), _) => (now.value.as_ref() == Some(old)).then(|| (Some(new.clone()), number)),
        (Ask::Put(v) | Ask::PutFor(v, _), _) => Some((Some(v.clone()), number)),
        (Ask::End(v), _) => (now.value.as_ref() == Some(v)).then_some((None, number)),
        (Ask::Del, _) => Some((None, number)),
    }
}

/// The check itself finds what it has to find.
fn the_check_works() {
    let line = |ask, sent, done, told| Line { key: 0, ask, sent, done, told, to: 0 };
    let put_for = |v: &str, seconds| Ask::PutFor(v.into(), seconds);
    let swap = |a: &str, b: &str| Ask::Swap(a.into(), b.into());
    let value = |v: &str| Told::Value(v.into());
    let fits = |lines: &[Line]| one_order(&with_ends(lines.to_vec(), 2_000), true).is_ok();
    let lock = line(put_for("anna", 5), 0, 10, Told::Ok(1));
    // Up to 2 seconds before its time it may be gone, and not sooner.
    assert!(fits(&[lock.clone(), line(Ask::Get, 3_100, 3_200, Told::None)]));
    assert!(!fits(&[lock.clone(), line(Ask::Get, 2_800, 2_900, Told::None)]));
    assert!(fits(&[lock.clone(), line(swap("anna", "bert"), 3_100, 3_200, Told::No)]));
    assert!(!fits(&[lock.clone(), line(swap("anna", "bert"), 2_800, 2_900, Told::No)]));
    // Gone is gone, for a `get` and for a `swap`.
    for first in [line(Ask::Get, 3_100, 3_200, Told::None), line(swap("anna", "bert"), 3_100, 3_200, Told::No)] {
        assert!(!fits(&[lock.clone(), first.clone(), line(Ask::Get, 3_300, 3_400, value("anna"))]));
        assert!(!fits(&[lock.clone(), first, line(swap("anna", "carl"), 3_300, 3_400, Told::Ok(2))]));
    }
    assert!(fits(&[lock.clone(), line(Ask::Get, 3_100, 3_200, value("anna")), line(Ask::Get, 3_300, 3_400, Told::None)]));
    // An older value doesn't come back, and what came instead stays.
    let old = line(Ask::Put("old".into()), 0, 5, Told::Ok(1));
    let new = line(put_for("anna", 1), 6, 10, Told::Ok(2));
    assert!(!fits(&[old.clone(), new.clone(), line(Ask::Get, 5_000, 5_001, value("old"))]));
    let won = line(swap("anna", "bert"), 20, 30, Told::Ok(3));
    assert!(fits(&[old.clone(), new.clone(), won.clone(), line(Ask::Get, 5_000, 5_001, value("bert"))]));
    assert!(!fits(&[old, new, won, line(Ask::Get, 5_000, 5_001, Told::None)]));
    // One of which nobody is sure can have come and gone.
    let before = line(Ask::Put("old".into()), 0, 5, Told::Ok(1));
    let maybe = line(put_for("anna", 1), 6, 10, Told::Retry);
    assert!(fits(&[before.clone(), maybe.clone(), line(Ask::Get, 5_000, 5_001, Told::None)]));
    assert!(!fits(&[before.clone(), maybe, line(Ask::Get, 5_000, 5_001, value("old")), line(Ask::Get, 5_100, 5_101, Told::None)]));
    assert!(!fits(&[before, line(Ask::Get, 5_000, 5_001, Told::None)]));
    let late = |sent| nothing_too_late(&lock, &[line(Ask::Get, sent, sent + 1, value("anna"))], 2_000);
    assert!(late(7_010).is_ok() && late(7_011).is_err());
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
    /// The clocks on the walls differ by at most so many milliseconds.
    ahead: usize,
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
    for id in 0..what.nodes {
        // Often the largest difference that there may be.
        w.computers[id].ahead = [0, what.ahead, w.dice.below(what.ahead + 1)][w.dice.below(3)] as i64;
    }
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
    for line in &w.history {
        nothing_too_late(line, &w.history, what.ahead as u64).unwrap_or_else(|what| panic!("seed {seed}: {what}"));
    }
    outcome.history = with_ends(w.history, what.ahead as u64);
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
                    0 => w.new_put(),
                    1 if what.ahead == 0 => w.new_put(),
                    1 | 9 if what.ahead > 0 => {
                        let seconds = 1 + w.dice.next() % 5;
                        w.new_put_for(seconds)
                    }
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

const THREE: Story = Story { nodes: 3, clients: 5, keys: 2, storm: 25_000, exact: false, rest: 2_500, slow: false, ahead: 2_000 };
const FIVE: Story = Story { nodes: 5, clients: 5, keys: 2, storm: 20_000, exact: false, rest: 2_500, slow: false, ahead: 2_000 };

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
// rule: N14 v1, N2 v1
#[test]
fn n14_three_nodes_and_all_kinds_of_trouble() {
    the_check_works();
    all_in_order(0, 250, false, |_| THREE);
}

// rule: N14 v1, N2 v1
#[test]
fn n14_five_nodes_and_all_kinds_of_trouble() {
    all_in_order(1_000, 100, false, |seed| if seed % 2 == 0 { FIVE } else { Story { keys: 1, ..FIVE } });
}

// rule: N14 v1, N2 v1
#[test]
fn n14_slow_messages_and_many_restarts() {
    all_in_order(1_500, 100, false, |seed| Story { rest: 800, slow: true, ..if seed % 4 == 0 { FIVE } else { THREE } });
}

// rule: N3 v2, N14 v1
#[test]
fn n3_an_end_is_settled_by_the_next_answer() {
    all_in_order(2_000, 200, true, |seed| if seed % 4 == 0 { FIVE } else { Story { keys: 1 + seed as usize % 3, ..THREE } });
}

/// Clocks that are the same: then no key ends before its time at all.
// rule: N14 v1
#[test]
fn n14_clocks_that_are_the_same() {
    all_in_order(2_500, 100, false, |_| Story { ahead: 1, ..THREE });
}

// rule: N3 v2, N5 v2, N14 v1
#[test]
fn n3_no_line_takes_longer_with_ends() {
    all_seeds(3_000..3_000 + seeds(100), |seed| {
        let outcome = story(seed, Story { exact: true, storm: 15_000, ..THREE });
        assert!(outcome.slowest > 0 && outcome.slowest <= 5_100, "a line took {} milliseconds", outcome.slowest);
        assert!(outcome.calm_after.is_some_and(|millis| millis <= 10_100), "nobody answered in time: {:?}", outcome.calm_after);
    });
}

/// Once somebody has said that a key is gone, it is gone, whoever answers from then on and whatever the clocks say.
// rule: N14 v1, N2 v1
#[test]
fn n14_gone_is_gone() {
    let mattered = AtomicU64::new(0);
    all_seeds(4_000..4_000 + seeds(300), |seed| {
        let n = if seed % 3 == 0 { 5 } else { 3 };
        let mut w = World::new(n, seed, true);
        let first = w.dice.below(n);
        for i in 0..n {
            w.computers[(first + i) % n].ahead = [0, 5_000, 2_500, 0, 5_000][i];
        }
        w.run(3_000);
        w.must(0, &Ask::Put(String::new()));
        for _ in 0..3 {
            let sent = w.now;
            let seconds = 6 + w.dice.next() % 3;
            let (taker, _) = w.must(0, &Ask::PutFor(String::new(), seconds));
            let Ask::PutFor(value, _) = &w.history.last().unwrap().ask else { unreachable!() };
            let (value, over) = (value.clone(), sent as i64 + w.computers[taker].ahead + 1_000 * seconds as i64);
            let other = Ask::Swap(value.clone(), "x".into());
            let mut gone = false;
            // First it is there, then it isn't, and the ones that answer change all the time.
            for step in 0..30 {
                let ask = if w.dice.one_in(if gone { 3 } else { 12 }) { &other } else { &Ask::Get };
                let (id, told) = w.must(0, ask);
                match told {
                    Told::Value(v) => assert!(v == value && !gone, "seed {seed}, step {step}: node {id} still shows {v}"),
                    Told::None | Told::No => {
                        gone = true;
                        // By its own clock it would still be there.
                        let early = w.now as i64 + w.computers[id].ahead < over;
                        mattered.fetch_add(u64::from(early), Ordering::SeqCst);
                    }
                    // Somebody has it now, and for good.
                    Told::Ok(_) if !gone => {
                        assert_eq!(w.must(0, &Ask::Get).1, Told::Value("x".into()), "seed {seed}, step {step}");
                        break;
                    }
                    other => panic!("seed {seed}, step {step}: {other:?} after it was gone"),
                }
                match w.dice.below(6) {
                    0 => {
                        let (power, back) = (w.dice.one_in(2), 1 + w.dice.below(3_000) as u64);
                        w.end(id, power, back);
                    }
                    1 | 2 => {
                        for x in (0..n).filter(|x| *x != id) {
                            (w.cut[id][x], w.cut[x][id]) = (true, true);
                        }
                        // The others go on, and hear from it again some time later.
                        let told = w.must(0, &Ask::Get).1;
                        assert!(!gone || told == Told::None, "seed {seed}, step {step}: {told:?} after it was gone");
                        gone |= told == Told::None;
                        w.calm();
                    }
                    3 if seed % 2 == 0 => {
                        // All of them stop, and somebody sets a clock back meanwhile.
                        let power = w.dice.one_in(2);
                        (0..n).for_each(|x| w.end(x, power, 1));
                        if gone {
                            let x = w.dice.below(n);
                            w.computers[x].ahead -= 3_000_000;
                        }
                    }
                    _ => {
                        let millis = w.dice.next() % 700;
                        w.run(millis);
                    }
                }
            }
            // The clocks are right again for the next round.
            for i in 0..n {
                w.computers[(first + i) % n].ahead = [0, 5_000, 2_500, 0, 5_000][i];
            }
        }
    });
    assert!(mattered.into_inner() > 100, "it hardly ever mattered whose clock was behind, so this test has seen little");
}

/// One node alone, so that the moment is exact but for the few milliseconds until it works.
// rule: N14 v1
#[test]
fn n14_the_moment_and_the_clock() {
    all_seeds(5_000..5_050, |seed| {
        let mut w = World::new(1, seed, false);
        w.run(3_000);
        let must = |w: &mut World, ask: Ask| w.must(0, &ask).1;
        must(&mut w, Ask::Put(String::new()));
        let sent = w.now;
        assert!(matches!(must(&mut w, Ask::PutFor(String::new(), 2)), Told::Ok(_)));
        w.run(sent + 1_950 - w.now);
        assert!(matches!(must(&mut w, Ask::Get), Told::Value(_)), "seed {seed}: too early");
        w.run(sent + 2_100 - w.now);
        assert_eq!(must(&mut w, Ask::Get), Told::None, "seed {seed}: too late");
        // It doesn't come back if somebody sets the clock back.
        w.computers[0].ahead = -3_600_000;
        assert_eq!(must(&mut w, Ask::Get), Told::None, "seed {seed}");
        w.end(0, true, 1);
        assert_eq!(must(&mut w, Ask::Get), Told::None, "seed {seed}");
        // Set back before anybody has asked: the clock counts, so it is there longer.
        w.computers[0].ahead = 0;
        must(&mut w, Ask::PutFor(String::new(), 2));
        w.computers[0].ahead = -60_000;
        w.run(10_000);
        assert!(matches!(must(&mut w, Ask::Get), Told::Value(_)), "seed {seed}: another clock than the one on the wall counts");
        // And set forward, it ends sooner.
        w.computers[0].ahead = 0;
        assert_eq!(must(&mut w, Ask::Get), Told::None, "seed {seed}");
        must(&mut w, Ask::PutFor(String::new(), 100));
        w.computers[0].ahead = 101_000;
        assert_eq!(must(&mut w, Ask::Swap("never".into(), "x".into())), Told::No, "seed {seed}");
        assert_eq!(must(&mut w, Ask::Get), Told::None, "seed {seed}");
        w.computers[0].ahead = 0;
        assert_eq!(must(&mut w, Ask::Get), Told::None, "seed {seed}");
    });
}
