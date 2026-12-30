//! HUMAN PART, AI-SIMULATED. The hidden acceptance tests of issue 5, the same store on several computers.
//!
//! Written from human/contracts/nodes.md and human/changes/0005-nodes.md alone, before there was any code for them.
//! The name of each test starts with its rule. Only the standard library is used.
#![cfg(not(loom))]

use minikv::nodes::{Node, Out, MAX_NODES};
use minikv::store::{Disk, Error};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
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
        let name = format!("minikv-hidden5-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst));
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
    fn kill_all(&mut self) {
        (0..self.addrs.len()).filter(|id| self.nodes[*id].is_some()).collect::<Vec<_>>().into_iter().for_each(|id| self.kill(id));
    }
    fn lose_folder(&self, id: usize) {
        assert!(self.nodes[id].is_none());
        fs::remove_dir_all(self.dir(id)).unwrap();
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
    /// Writes many keys fast, each until it got its `ok`.
    #[track_caller]
    fn write_many(&self, keys: &[String], value: impl Fn(&str) -> String) {
        let start = Instant::now();
        let mut left: Vec<&String> = keys.iter().collect();
        while !left.is_empty() {
            assert!(start.elapsed() < LONG, "{} of {} keys got no ok. {}", left.len(), keys.len(), self.stderr());
            let (_, mut client) = self.leader();
            let lines: Vec<String> = left.iter().map(|k| format!("put {k} {}", value(k))).collect();
            let Ok(answers) = client.ask_many(&lines) else { continue };
            left = left.into_iter().zip(answers).filter(|(_, a)| !a.starts_with("ok ")).map(|(k, _)| k).collect();
        }
    }
    /// All keys can be read, each with its value.
    #[track_caller]
    fn has_many(&self, keys: &[String], value: impl Fn(&str) -> String, within: Duration) {
        let start = Instant::now();
        let lines: Vec<String> = keys.iter().map(|k| format!("get {k}")).collect();
        loop {
            let (_, mut client) = self.leader();
            if let Ok(answers) = client.ask_many(&lines) {
                for (k, a) in keys.iter().zip(&answers) {
                    assert!(*a == "retry" || *a == format!("value {}", value(k)), "get {k}: {}", short(a.as_bytes()));
                }
                if answers.iter().all(|a| a != "retry") {
                    break;
                }
            }
            assert!(start.elapsed() < within, "the keys can't be read within {within:?}. {}", self.stderr());
        }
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

fn names(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("key{i}")).collect()
}

/// A value of 100 bytes that belongs to this key.
fn long(key: &str) -> String {
    format!("{key:-<100}")
}

// ---------------------------------------------------------------- N1 to N7, with the real program

// rule: N1 v1
#[test]
fn n1_the_example_of_the_user() {
    let mut group = Group::running(3);
    let (id, answer) = group.ask_within("put milk 2", SOON);
    let first = ok(&answer);
    group.kill(id);
    assert_eq!(group.ask("get milk"), "value 2");
    group.kill_all();
    group.start_all();
    assert_eq!(group.ask("get milk"), "value 2");
    assert!(group.write("put milk 3") > first);
    assert_eq!(group.ask("get milk"), "value 3");
}

// rule: N1 v1
#[test]
fn n1_all_killed_again_and_again() {
    let mut group = Group::running(3);
    let mut number = 0;
    for round in 0..4 {
        let mut last = 0;
        for i in 0..20 {
            let next = group.write(&format!("put a{} {round}.{i}", i % 3));
            assert!(next > number, "ok {next} came after ok {number}");
            number = next;
            last = i;
        }
        // Right after the last `ok`, all at once.
        group.nodes.iter().flatten().for_each(|n| n.signal("-9"));
        group.nodes.iter_mut().for_each(|n| *n = None);
        // Two of them are enough, and which ones doesn't matter.
        let away = round % 3;
        group.others(away).into_iter().for_each(|id| group.start(id));
        assert_eq!(group.ask(&format!("get a{}", last % 3)), format!("value {round}.{last}"));
        group.start(away);
    }
}

// rule: N2 v1
#[test]
fn n2_a_node_that_was_asleep_tells_nothing_old() {
    let group = Group::running(3);
    for round in 0..4 {
        group.write(&format!("put a old{round}"));
        let (id, mut client) = group.leader();
        let asleep = group.nodes[id].as_ref().unwrap();
        asleep.signal("-STOP");
        let (other, answer) = group.ask_within(&format!("put a new{round}"), SOON);
        ok(&answer);
        assert_ne!(other, id);
        // This line lies there when it wakes up, before it can hear anything from the others.
        client.send("get a\nget a\n").unwrap();
        pause(50);
        asleep.signal("-CONT");
        for _ in 0..2 {
            let answer = String::from_utf8(client.hear().unwrap()).unwrap();
            assert!(answer == "retry" || answer == format!("value new{round}"), "it answered {answer} after new{round} got its ok");
        }
        assert_eq!(group.ask("get a"), format!("value new{round}"));
    }
}

// rule: N3 v1
#[test]
fn n3_retry_comes_within_5_seconds() {
    let mut group = Group::running(3);
    group.write("put a 1");
    let (id, mut client) = group.leader();
    group.others(id).into_iter().for_each(|other| group.kill(other));
    // On the connection that is open already, and on a new one.
    for line in ["put a 2", "get a", "del a"] {
        let start = Instant::now();
        assert_eq!(client.ask(line).unwrap(), "retry", "{line}");
        assert!(start.elapsed() < AT_ONCE, "`{line}` took {:?}", start.elapsed());
    }
    let start = Instant::now();
    let answers = Client::new(&group.addrs[id]).unwrap().ask_many(&["get a".into(), "put b 1".into()]).unwrap();
    assert_eq!(answers, ["retry", "retry"]);
    assert!(start.elapsed() < 2 * AT_ONCE);
    // Whether `put a 2` and `del a` happened is settled as soon as there is an answer.
    group.start(group.others(id)[0]);
    let (seen, b) = (group.ask("get a"), group.ask("get b"));
    assert!(["value 1", "value 2", "none"].contains(&&seen[..]) && ["value 1", "none"].contains(&&b[..]), "{seen}, {b}");
    group.start(group.others(id)[1]);
    pause(3_000);
    assert_eq!((group.ask("get a"), group.ask("get b")), (seen, b));
}

// rule: N4 v2
#[test]
fn n4_one_answer_for_each_line() {
    let group = Group::running(3);
    let lines = ["put a 1", "get a", "put a two words", "get a", "del a", "get a", "putt a 1", "", "put a 1 ttl 60", "compact", "get a"].map(String::from);
    let start = Instant::now();
    let answers = loop {
        assert!(start.elapsed() < LONG);
        let answers = group.leader().1.ask_many(&lines).unwrap();
        // It may be another one's turn in the middle.
        if !answers.iter().any(|a| a == "retry") {
            break answers;
        }
    };
    let (first, second, third) = (ok(&answers[0]), ok(&answers[2]), ok(&answers[4]));
    assert!(first < second && second < third, "{answers:?}");
    assert_eq!((&answers[1][..], &answers[3][..], &answers[5][..], &answers[10][..]), ("value 1", "value two words", "none", "none"));
    answers[6..10].iter().for_each(|a| assert!(a.starts_with("error"), "{answers:?}"));
    assert_eq!(answers.len(), 11);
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

// rule: N4 v2
#[test]
fn n4_all_bytes_and_all_limits() {
    let group = Group::running(1);
    let mut client = group.leader().1;
    let mut ask = |line: &[u8]| surely(&group, &mut client, line);
    // Every byte but the line feed, and the space in a key.
    let value: Vec<u8> = (0..=255).filter(|b| *b != b'\n').collect();
    let key: Vec<u8> = (0..=255).filter(|b| *b != b'\n' && *b != b' ').collect();
    assert!(ask(&[b"put ", &key[..], b" ", &value].concat()).starts_with(b"ok "));
    assert_eq!(ask(&[b"get ", &key[..]].concat()), [b"value ", &value[..]].concat());
    // The carriage return belongs to it.
    assert!(ask(b"put cr 1\r").starts_with(b"ok "));
    assert_eq!(ask(b"get cr"), b"value 1\r");
    assert_eq!(ask(b"get cr\r"), b"none");
    // Values that only look like something else.
    for (line, value) in [("put a ", ""), ("put a  ", " "), ("put a ttl 5", "ttl 5"), ("put a 1 ttl 5s", "1 ttl 5s"), ("put a 1 ttl ", "1 ttl "), ("put a retry", "retry"), ("put a none", "none")] {
        assert!(ask(line.as_bytes()).starts_with(b"ok "), "{line}");
        assert_eq!(ask(b"get a"), format!("value {value}").as_bytes(), "{line}");
    }
    // The longest ones.
    let (k, v) = (vec![b'k'; 1024], vec![b'v'; 1_000_000]);
    assert!(ask(&[b"put ", &k[..], b" ", &v].concat()).starts_with(b"ok "));
    assert!(ask(&[b"get ", &k[..]].concat()) == [b"value ", &v[..]].concat(), "a long value came back in another way");
    // Wrong ones, and nothing of them is stored.
    let too_long = [&k[..], b"k"].concat();
    let wrong: Vec<Vec<u8>> = vec![
        b"put a".to_vec(), b"put  1".to_vec(), b"put".to_vec(), b"put ".to_vec(), b"del a b".to_vec(), b"del ".to_vec(), b"del".to_vec(), b"get a b".to_vec(),
        b"get ".to_vec(), b"get".to_vec(), b"GET a".to_vec(), b" get a".to_vec(), b"scan".to_vec(), b"load".to_vec(), b"batch".to_vec(), b"compact a".to_vec(),
        b"put a 1 ttl 0".to_vec(), b"put a 1 ttl 1".to_vec(), b"put a  ttl 5".to_vec(), b"put a 1 ttl 99999999999999999999".to_vec(), b"value 1".to_vec(), b"\r".to_vec(), vec![0xff; 3],
        [b"get ", &too_long[..]].concat(), [b"del ", &too_long[..]].concat(), [b"put ", &too_long[..], b" 1"].concat(), [b"put a ", &v[..], b"v"].concat(),
        vec![b'x'; 5_000_000], [b"put a ", &vec![b' '; 3_000_000][..]].concat(),
    ];
    for line in &wrong {
        let answer = ask(line);
        assert!(answer.starts_with(b"error"), "{:?} got {:?}", short(line), short(&answer));
    }
    assert_eq!(ask(b"get a"), b"value none");
    assert_eq!(ask(b"get ttl"), b"none");
}

// rule: N4 v2
#[test]
fn n4_the_last_line_and_pieces_of_lines() {
    let group = Group::running(1);
    let mut client = group.leader().1;
    // A line that comes in pieces is one line.
    for piece in ["pu", "t mi", "lk 2", "\nge", "t milk\n", "del nothing\nput half 20"] {
        client.send(piece).unwrap();
        pause(60);
    }
    // The client stops sending and still wants its answers.
    client.stream.shutdown(Shutdown::Write).unwrap();
    let mut all = Vec::new();
    client.answers.read_to_end(&mut all).unwrap();
    let all = String::from_utf8(all).unwrap();
    let lines: Vec<&str> = all.split('\n').collect();
    assert!(lines.len() == 4 && lines[1] == "value 2" && ok(lines[2]) > ok(lines[0]) && lines[3].is_empty(), "{lines:?}");
    // What had no line feed isn't carried out.
    pause(300);
    assert_eq!(group.ask("get half"), "none");
    // Many at once, and no answer is read before all are sent.
    let lines: Vec<String> = (0..3_000).map(|i| if i % 2 == 0 { format!("put n {i}") } else { "get n".into() }).collect();
    let answers = group.leader().1.ask_many(&lines).unwrap();
    for (i, answer) in answers.iter().enumerate() {
        if i % 2 == 0 { ok(answer); } else { assert_eq!(*answer, format!("value {}", i - 1)) }
    }
}

// rule: N5 v2
#[test]
fn n5_one_was_never_started() {
    for away in 0..3 {
        let mut group = Group::new(3);
        group.others(away).into_iter().for_each(|id| group.start(id));
        let number = group.write("put a 1");
        // Then it comes, for the first time.
        group.start(away);
        assert!(group.write("put a 2") > number);
        // The one that answers breaks, so the new one is needed.
        pause(3_000);
        let id = group.leader().0;
        group.kill(id);
        assert_eq!(group.ask("get a"), "value 2");
        group.write("put a 3");
    }
}

// rule: N5 v2
#[test]
fn n5_two_of_three_and_one_of_three() {
    let mut group = Group::running(3);
    group.write("put a 0");
    for round in 1..=3 {
        // The one that answers is killed.
        let id = group.leader().0;
        group.kill(id);
        group.write(&format!("put a {round}"));
        // Then another one: nobody is left who could say anything.
        let next = group.others(id)[round % 2];
        group.kill(next);
        let last = 3 - id - next;
        let mut client = Client::new(&group.addrs[last]).unwrap();
        for line in ["put a 9", "del b", "get a"] {
            let start = Instant::now();
            assert_eq!(client.ask(line).unwrap(), "retry", "{line}");
            assert!(start.elapsed() < AT_ONCE, "`{line}` took {:?}", start.elapsed());
        }
        group.start(id);
        let answer = group.ask("get a");
        assert!(answer == format!("value {round}") || answer == "value 9", "{answer}");
        group.start(next);
        group.write(&format!("put a {round}"));
    }
}

// rule: N5 v2
#[test]
fn n5_other_sizes() {
    assert_eq!(MAX_NODES, 7);
    // Alone.
    let mut one = Group::running(1);
    let number = one.write("put a 1");
    one.kill(0);
    one.start(0);
    assert_eq!(one.ask("get a"), "value 1");
    assert!(one.write("del a") > number);
    // Half of them isn't more than half.
    let mut two = Group::running(2);
    two.write("put a 1");
    let id = two.leader().0;
    two.kill(id);
    assert_eq!(Client::new(&two.addrs[1 - id]).unwrap().ask("get a").unwrap(), "retry");
    pause(3_000);
    assert_eq!(Client::new(&two.addrs[1 - id]).unwrap().ask("get a").unwrap(), "retry");
    two.start(id);
    assert_eq!(two.ask("get a"), "value 1");
    // Four of seven.
    let mut seven = Group::new(7);
    [0, 2, 3, 6].into_iter().for_each(|id| seven.start(id));
    seven.write("put a 1");
    [1, 4, 5].into_iter().for_each(|id| seven.start(id));
    pause(3_000);
    for _ in 0..3 {
        let id = seven.leader().0;
        seven.kill(id);
        assert_eq!(seven.ask("get a"), "value 1");
    }
    seven.write("put a 2");
}

// rule: N6 v1
#[test]
fn n6_who_comes_back_catches_up() {
    let mut group = Group::running(3);
    let keys = names(1_000);
    for round in 0..3 {
        let value = |k: &str| long(&format!("{k}.{round}"));
        group.kill(round);
        group.write_many(&keys, value);
        group.start(round);
        pause(5_000);
        // One of the other two, once the one that answers and once the other one.
        let id = group.leader().0;
        let gone = if round == 1 || id == round { (0..3).find(|x| *x != id && *x != round).unwrap() } else { id };
        group.kill(gone);
        group.has_many(&keys, value, SOON);
        group.start(gone);
        pause(1_000);
    }
}

// rule: N7 v1
#[test]
fn n7_a_folder_that_was_lost() {
    let mut group = Group::running(3);
    let keys = names(1_000);
    group.write_many(&keys, long);
    for round in 0..3 {
        let (leader, _) = group.leader();
        let lost = if round == 1 { leader } else { (leader + 1) % 3 };
        group.kill(lost);
        group.lose_folder(lost);
        group.start(lost);
        pause(5_000);
        // The one that answers, so that the two others have to do it.
        let id = group.leader().0;
        let gone = if id == lost { (lost + 1) % 3 } else { id };
        group.kill(gone);
        group.has_many(&keys, long, SOON);
        group.write(&format!("put new {round}"));
        group.start(gone);
        assert_eq!(group.ask("get new"), format!("value {round}"));
        pause(5_000);
    }
}

// rule: N7 v1
#[test]
fn n7_two_nodes_and_one_folder() {
    let mut group = Group::running(2);
    group.write("put milk 2");
    for lost in [0, 1] {
        group.kill(lost);
        group.lose_folder(lost);
        group.start(lost);
        assert_eq!(group.ask_within("get milk", Duration::from_secs(20)).1, "value 2");
        pause(3_000);
    }
    group.kill_all();
    assert_eq!(say(&group.dir(0), &["get", "milk"]).out, b"2\n");
    assert_eq!(say(&group.dir(1), &["get", "milk"]).out, b"2\n");
}

/// The third one was away when `milk` got its `ok`, then the folder of the second is lost and the first one goes away.
fn only_the_first_knows(waits: impl FnOnce(&Group)) {
    let mut group = Group::running(3);
    group.write("put bread 1");
    pause(2_000);
    group.kill(2);
    group.write("put milk 2");
    group.kill(1);
    group.lose_folder(1);
    group.kill(0);
    group.start(1);
    group.start(2);
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(13) {
        for id in [1, 2] {
            // While it doesn't listen yet, there is no answer at all.
            for key in ["milk", "bread"] {
                if let Ok(answer) = Client::new(&group.addrs[id]).and_then(|mut c| c.ask(&format!("get {key}"))) {
                    assert_eq!(answer, "retry", "node {id} about {key}");
                }
            }
        }
        pause(50);
    }
    waits(&group);
    group.start(0);
    assert_eq!(group.ask("get milk"), "value 2");
    assert_eq!(group.ask("get bread"), "value 1");
    pause(5_000);
    group.kill(0);
    assert_eq!(group.ask("get milk"), "value 2");
}

// rule: N7 v1
#[test]
fn n7_nobody_says_that_it_is_not_there() {
    only_the_first_knows(|_| {});
}

// rule: N12 v1
#[test]
fn n12_it_says_for_whom_it_waits() {
    only_the_first_knows(|group| {
        let node = group.nodes[1].as_ref().unwrap();
        node.is_quiet();
        let err = node.stderr();
        let zero = err.split(|c: char| !c.is_ascii_alphanumeric()).any(|word| word == "0");
        assert!(err.contains(&group.addrs[0]) || zero, "it doesn't say that it waits for node 0: {err:?}");
    });
}

/// Another history: the first two ran, the folder of the second is lost, and the second and third begin anew without the first.
fn another_history(rest: u64) {
    let mut group = Group::new(3);
    group.start(0);
    group.start(1);
    group.write("put milk 2");
    pause(rest);
    group.kill_all();
    group.lose_folder(1);
    group.start(1);
    group.start(2);
    group.write("put bread 3");
    let before = picture(&group.dir(0));
    let said = end_of(command(&group.dir(0), &["node", "0", &group.list]).spawn().unwrap(), Duration::from_secs(30));
    said.refuses(3);
    assert!(picture(&group.dir(0)) == before, "the files of the first one have changed");
    // The two others go on, and what the first one knows can be read.
    assert_eq!(group.ask("get bread"), "value 3");
    if rest > 0 {
        say(&group.dir(0), &["get", "milk"]).is(0, "2\n");
    }
    group.kill_all();
}

// rule: N7 v1
#[test]
fn n7_another_history() {
    another_history(5_500);
}

// rule: N7 v1
#[test]
fn n7_another_history_right_after_the_ok() {
    for _ in 0..3 {
        another_history(0);
    }
}

// ---------------------------------------------------------------- N8 to N12

// rule: N8 v1
#[test]
fn n8_nobody_is_harmed() {
    let group = Group::running(3);
    let big = "b".repeat(1_000_000);
    group.write(&format!("put big {big}"));
    let (id, _) = group.leader();
    let addr = &group.addrs[id];
    let mut kept = vec![];
    // One that wants a lot and reads nothing.
    for _ in 0..2 {
        let mut client = Client::new(addr).unwrap();
        client.stream.set_write_timeout(Some(Duration::from_millis(300))).unwrap();
        let _ = client.send("get big\n".repeat(500));
        kept.push(client);
    }
    // One that never ends its line.
    let mut client = Client::new(addr).unwrap();
    let endless = thread::spawn(move || {
        client.stream.set_write_timeout(Some(Duration::from_secs(20))).unwrap();
        let piece = vec![b'x'; 1_000_000];
        for _ in 0..100 {
            if client.send(&piece).is_err() {
                break;
            }
        }
        client
    });
    // Any bytes.
    let mut dice = Dice(5);
    for i in 0..20 {
        let mut client = Client::new(addr).unwrap();
        let begin: &[u8] = [&b""[..], b"minikv-node ", b"minikv-node 1 1 x\n", b"minikv-node\n", b"put a "][i % 5];
        let bytes: Vec<u8> = (0..20_000).map(|_| dice.next() as u8).collect();
        let _ = client.send([begin, &bytes].concat());
        kept.push(client);
    }
    // Some that go away in the middle of a line, or before their answers.
    for i in 0..30 {
        let mut client = Client::new(addr).unwrap();
        let _ = client.send(if i % 2 == 0 { "put half 1" } else { "get big\nget big\nget big\nput b" });
        drop(client);
    }
    let clients: Vec<_> = (0..50)
        .map(|c| {
            let addrs = group.addrs.clone();
            thread::spawn(move || {
                let (mut at, mut client) = (id, Client::new(&addrs[id]).unwrap());
                let mut retries = 0;
                for i in 0..30 {
                    for (line, wanted) in [(format!("put c{c} {i}"), "ok ".to_string()), (format!("get c{c}"), format!("value {i}"))] {
                        loop {
                            let start = Instant::now();
                            let answer = client.ask(&line).unwrap_or_else(|e| panic!("client {c} got no answer to {line}: {e}"));
                            assert!(start.elapsed() < AT_ONCE, "client {c} waited {:?} for {line}", start.elapsed());
                            if answer != "retry" {
                                assert!(answer.starts_with(&wanted), "{line}: {answer}");
                                break;
                            }
                            retries += 1;
                            assert!(retries < 400, "client {c} hears nothing but retry");
                            at = (at + 1) % addrs.len();
                            client = Client::new(&addrs[at]).unwrap();
                            pause(30);
                        }
                    }
                }
            })
        })
        .collect();
    let bad: Vec<String> = clients.into_iter().filter_map(|c| c.join().err()).map(|e| e.downcast_ref::<String>().cloned().unwrap_or_default()).collect();
    assert!(bad.is_empty(), "{} of 50 clients: {}. {}", bad.len(), bad[0], group.stderr());
    drop(endless.join().unwrap());
    assert_eq!(group.ask("get half"), "none");
    assert!(group.ask("get big").len() == 1_000_006);
    drop(kept);
    let mut group = group;
    for id in 0..3 {
        assert!(group.nodes[id].as_mut().unwrap().runs(), "node {id} has ended: {}", group.stderr());
        assert!(group.nodes[id].as_ref().unwrap().out.lock().unwrap().is_empty());
    }
}

/// The connection is still there.
fn lives(client: &mut Client) -> bool {
    client.ask("get x").is_ok()
}

// rule: N8 v1
#[test]
fn n8_five_hundred_connections() {
    let mut group = Group::running(3);
    let (id, first) = group.leader();
    drop(first);
    pause(300);
    let addr = group.addrs[id].clone();
    // Not all in the same moment, because a computer lets only so many wait at the door.
    let mut clients: Vec<Client> = (0..500).map(|_| { pause(2); Client::new(&addr).unwrap() }).collect();
    for (i, client) in clients.iter_mut().enumerate() {
        assert!(lives(client), "connection {i} of 500 got no answer");
        // So that it is clear which one was quiet for the longest time.
        if i < 5 {
            pause(300);
        }
    }
    // All of them said something a moment ago, so the new one has to go.
    let mut more = Client::new(&addr).unwrap();
    assert!(!lives(&mut more), "501 connections at once");
    assert!(lives(&mut clients[0]) && lives(&mut clients[499]), "one that wasn't quiet for 10 seconds was closed");
    // The other nodes get in all the same.
    let other = (id + 1) % 3;
    group.kill(other);
    group.start(other);
    group.kill((id + 2) % 3);
    let start = Instant::now();
    // Now each of the two needs the other one, whichever of them answers.
    while clients[1].ask("get x").expect("one that wasn't quiet for 10 seconds was closed") == "retry"
        && Client::new(&group.addrs[other]).and_then(|mut c| c.ask("get x")).unwrap_or("retry".into()) == "retry"
    {
        assert!(start.elapsed() < SOON, "the other nodes don't get in. {}", group.stderr());
        pause(100);
    }
    // Now all are quiet but the first ones. Number 3 was quiet for the longest time.
    pause(10_800);
    assert!([0, 1, 2].into_iter().all(|i| lives(&mut clients[i])));
    let mut more = Client::new(&addr).unwrap();
    assert!(lives(&mut more), "nobody new gets in, although others have been quiet for more than 10 seconds");
    let left: Vec<usize> = clients.iter_mut().enumerate().filter_map(|(i, c)| lives(c).then_some(i)).collect();
    assert_eq!(left.len(), 499, "only one had to go");
    assert!(!left.contains(&3), "the one that was quiet for the longest time is still there");
}

// rule: N9 v1
#[test]
fn n9_nobody_else_writes_there() {
    let mut group = Group::running(3);
    group.write("put milk 2");
    group.write("put bread 3");
    group.write("del bread");
    pause(6_000);
    let dir = group.dir(1);
    let files: Vec<_> = picture(&dir).into_keys().map(|p| p.file_name().unwrap().to_str().unwrap().to_string()).collect();
    assert!(files.contains(&"minikv.txt".into()) && files.contains(&"minikv.node".into()) && files.iter().all(|f| ["minikv.txt", "minikv.node", "minikv.node.new"].contains(&&f[..])), "{files:?}");
    for runs in [true, false] {
        // A node that runs may write something by itself, so it gets some tries.
        for tries in 1.. {
            let before = picture(&dir);
            for args in [&["put", "a", "1"][..], &["del", "a"], &["compact"], &["put", "a", "1", "ttl", "5"]] {
                say(&dir, args).refuses(3);
            }
            for what in ["load", "batch"] {
                feed(&dir, what, b"put a 1\n").refuses(3);
                feed(&dir, what, b"").refuses(3);
            }
            if picture(&dir) == before {
                break;
            }
            assert!(runs && tries < 5, "the files have changed");
        }
        if runs {
            say(&dir, &["get", "milk"]).refuses(3);
            say(&dir, &["scan"]).refuses(3);
            group.kill(1);
        }
    }
    let before = picture(&dir);
    for id in [1, 0, 2] {
        if id != 1 {
            group.kill(id);
        }
        let dir = group.dir(id);
        let said = say(&dir, &["get", "milk"]);
        said.is(0, "2\n");
        assert_eq!(said.err, "");
        let said = say(&dir, &["scan"]);
        said.is(0, "milk\t2\n");
        assert_eq!(said.err, "");
        let said = say(&dir, &["get", "bread"]);
        said.is(1, "");
        assert_eq!(said.err, "");
        say(&dir, &["get", ""]).refuses(2);
    }
    assert!(picture(&dir) == before, "looking has changed the files");
    // And it goes on afterwards.
    group.start_all();
    assert_eq!(group.ask("get milk"), "value 2");
    assert_eq!(group.ask("get a"), "none");
}

// rule: N9 v1
#[test]
fn n9_an_ordinary_store_stays_one() {
    let room = Room::new();
    let addr = &addresses(1)[0];
    let shop = room.at("shop");
    say(&shop, &["put", "milk", "2"]).is(0, "ok 1\n");
    let before = picture(&shop);
    say(&shop, &["node", "0", addr]).refuses(3);
    assert!(picture(&shop) == before);
    say(&shop, &["put", "milk", "3"]).is(0, "ok 2\n");
    // The data is gone, and only the note is there.
    fs::remove_file(shop.join("minikv.data")).unwrap();
    let before = picture(&shop);
    say(&shop, &["node", "0", addr]).refuses(3);
    assert!(picture(&shop) == before);
}

// rule: N9 v1
#[test]
fn n9_writes_that_may_not_count() {
    let mut group = Group::running(3);
    group.write("put milk 2");
    pause(5_500);
    let (id, mut client) = group.leader();
    // The other two hear nothing any more, and then they are gone.
    let others = group.others(id);
    others.iter().for_each(|o| group.nodes[*o].as_ref().unwrap().signal("-STOP"));
    client.send("put late 1\n").unwrap();
    pause(100);
    others.iter().for_each(|o| group.nodes[*o] = None);
    assert_eq!(client.hear().unwrap(), b"retry");
    pause(300);
    group.kill(id);
    let dir = group.dir(id);
    let before = picture(&dir);
    let late = say(&dir, &["get", "late"]);
    late.refuses(1);
    let scan = say(&dir, &["scan"]);
    scan.is(0, "milk\t2\n");
    assert!(!scan.err.trim().is_empty(), "nothing says that there are newer writes");
    assert!(picture(&dir) == before);
    // With the others it is settled whether it counts.
    group.start_all();
    let seen = group.ask("get late");
    assert!(seen == "value 1" || seen == "none", "{seen}");
    pause(5_500);
    group.kill_all();
    for id in 0..3 {
        let said = say(&group.dir(id), &["get", "late"]);
        said.is(if seen == "none" { 1 } else { 0 }, if seen == "none" { "" } else { "1\n" });
        assert_eq!(said.err, "");
    }
}

// rule: N10 v1
#[test]
fn n10_typed_wrong() {
    let room = Room::new();
    let a = addresses(8);
    let (three, eight) = (a[..3].join(","), a.join(","));
    let twice = format!("{},{},{}", a[0], a[1], a[0]);
    let cases: Vec<Vec<&str>> = vec![
        vec!["node", "3", &three], vec!["node", "x", &three], vec!["node", "-1", &three], vec!["node", "+0", &three], vec!["node", "", &three], vec!["node", "0x0", &three], vec!["node", " 0", &three],
        vec!["node", "99999999999999999999999", &three], vec!["node", "0", &eight], vec!["node", "0", &twice], vec!["node", "1", &twice], vec!["node"], vec!["node", "0"], vec!["node", "0", &three, "more"], vec!["node", "0", ""],
        vec!["node", "0", "127.0.0.1"], vec!["node", "0", "127.0.0.1:"], vec!["node", "0", "127.0.0.1:0"], vec!["node", "0", "127.0.0.1:65536"], vec!["node", "0", "127.0.0.1:x"], vec!["node", "0", "127.0.0.1:7000,"],
        vec!["node", "0", "127.0.0.1:7000,localhost"], vec!["node", "0", "127.0.0.1:7000,,127.0.0.1:7001"], vec!["node", "0", "127.0.0.1:-7000"],
    ];
    for args in cases {
        let dir = room.at("shop");
        let said = end_of(command(&dir, &args).spawn().unwrap(), Duration::from_secs(10));
        assert!(said.code == 2 && said.out.is_empty() && !said.err.trim().is_empty(), "{args:?}: {said:?}");
        assert!(!dir.exists(), "{args:?} has made the folder");
    }
    // Typed right, it runs and makes the folder.
    let mut right = Running::new(&room.at("shop"), 0, &a[0]);
    pause(1_500);
    assert!(right.runs() && room.at("shop").join("minikv.node").exists(), "{}", right.stderr());
}

// rule: N10 v1
#[test]
fn n10_another_id_or_list() {
    let mut group = Group::running(3);
    group.write("put milk 2");
    pause(500);
    group.kill_all();
    let (dir, a) = (group.dir(0), group.addrs.clone());
    let before = picture(&dir);
    let other = &addresses(1)[0];
    let lists = [
        (1, group.list.clone()),
        (2, group.list.clone()),
        (0, format!("{},{},{}", a[0], a[2], a[1])),
        (1, format!("{},{},{}", a[1], a[0], a[2])),
        (0, format!("{},{},{other}", a[0], a[1])),
        (0, format!("{other},{},{}", a[1], a[2])),
        (0, format!("{},{}", a[0], a[1])),
        (0, format!("{},{other}", group.list)),
        (0, a[0].clone()),
    ];
    for (id, list) in &lists {
        let said = end_of(command(&dir, &["node", &id.to_string(), list]).spawn().unwrap(), Duration::from_secs(20));
        assert!(said.code == 3 && said.out.is_empty() && !said.err.trim().is_empty(), "node {id} {list}: {said:?}");
        assert!(picture(&dir) == before, "node {id} {list} has changed the files");
    }
    // Its address is taken by somebody else.
    let taken = TcpListener::bind(&a[0]).unwrap();
    end_of(command(&dir, &["node", "0", &group.list]).spawn().unwrap(), Duration::from_secs(20)).refuses(3);
    assert!(picture(&dir) == before);
    drop(taken);
    group.start_all();
    assert_eq!(group.ask("get milk"), "value 2");
    // It runs there already.
    end_of(command(&dir, &["node", "0", &group.list]).spawn().unwrap(), Duration::from_secs(20)).refuses(3);
    group.kill(1);
    assert_eq!(group.ask("get milk"), "value 2");
    group.kill(0);
}

// rule: N11 v1
#[test]
fn n11_a_changed_byte() {
    let mut group = Group::running(3);
    let keys = names(60);
    group.write_many(&keys, long);
    pause(5_500);
    group.kill(1);
    let (dir, file) = (group.dir(1), group.dir(1).join("minikv.node"));
    let good = fs::read(&file).unwrap();
    let told = |what: &str| {
        let before = picture(&dir);
        let said = end_of(command(&dir, &["node", "1", &group.list]).spawn().unwrap(), Duration::from_secs(20));
        assert!(said.code == 3 && said.out.is_empty() && said.err.contains("minikv.node"), "{what}: {said:?}");
        assert!(picture(&dir) == before, "{what}: the files have changed");
        for args in [&["get", "key5"][..], &["scan"]] {
            let said = say(&dir, args);
            assert!(said.code == 3 && said.out.is_empty() && !said.err.is_empty(), "{what}, {args:?}: {said:?}");
        }
    };
    for i in 0..20 {
        let at = 8_192 + (good.len() - 8_193) * i / 19;
        let mut bytes = good.clone();
        bytes[at] ^= 1 << (i % 8);
        fs::write(&file, &bytes).unwrap();
        told(&format!("byte {at} of {}", good.len()));
    }
    // One of the two pages at the beginning can sometimes be made up for with certainty, as in every store. Then all is as before.
    for at in [0, 8, 2_000, 4_095, 4_096, 4_104, 6_000, 8_191] {
        let mut bytes = good.clone();
        bytes[at] ^= 4;
        fs::write(&file, &bytes).unwrap();
        let said = say(&dir, &["get", "key5"]);
        if said.code == 3 {
            told(&format!("byte {at} of {}", good.len()));
        } else {
            said.is(0, long("key5") + "\n");
        }
    }
    for len in [0, 100, 8_192, good.len() / 2, good.len() - 1] {
        fs::write(&file, &good[..len]).unwrap();
        told(&format!("cut to {len} of {}", good.len()));
    }
    fs::remove_file(&file).unwrap();
    let said = end_of(command(&dir, &["node", "1", &group.list]).spawn().unwrap(), Duration::from_secs(20));
    said.refuses(3);
    // The other two go on, and the right file does too.
    group.has_many(&keys, long, SOON);
    fs::write(&file, &good).unwrap();
    group.start(1);
    pause(2_000);
    let id = group.leader().0;
    group.kill(if id == 1 { 0 } else { id });
    group.has_many(&keys, long, SOON);
}

// rule: N12 v1
#[test]
fn n12_a_list_that_differs() {
    let mut group = Group::new(3);
    group.start(0);
    group.start(1);
    let a = &group.addrs;
    group.nodes[2] = Some(Running::new(&group.dir(2), 2, &format!("{},{},{}", a[1], a[0], a[2])));
    group.write("put a 1");
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(12) {
        assert_eq!(Client::new(&group.addrs[2]).and_then(|mut c| c.ask("get a")).unwrap_or("retry".into()), "retry");
        pause(200);
    }
    assert_eq!(group.ask("get a"), "value 1");
    assert!(!group.stderr().replace("stderr of node", "").chars().all(|c| c.is_ascii_digit() || c.is_whitespace() || c == ':'), "nobody says that a list differs");
    // It doesn't count for the others.
    group.kill(0);
    pause(2_000);
    assert_eq!(Client::new(&group.addrs[1]).unwrap().ask("get a").unwrap(), "retry");
    group.kill_all();
}

// rule: N12 v1
#[test]
fn n12_an_address_that_nobody_else_can_reach() {
    let room = Room::new();
    let port = 7000 + u64::from(std::process::id()) % 500;
    let far = Running::new(&room.at("far"), 0, &format!("127.0.0.1:{port},192.0.2.1:{port},192.0.2.2:{port}"));
    let near = Running::new(&room.at("near"), 0, &format!("127.0.0.1:{},127.0.0.1:{},127.0.0.1:{}", port + 1000, port + 2000, port + 3000));
    let start = Instant::now();
    while far.stderr().is_empty() {
        assert!(start.elapsed() < Duration::from_secs(15), "it doesn't say that the others can't reach it");
        pause(50);
    }
    pause(12_000);
    for (mut node, port) in [(far, port), (near, port + 1000)] {
        assert_eq!(Client::new(&format!("127.0.0.1:{port}")).unwrap().ask("get a").unwrap(), "retry");
        assert!(node.runs());
        node.is_quiet();
        if port > 7_500 {
            assert_eq!(node.stderr(), "");
        }
    }
}

// rule: N12 v1
#[test]
fn n12_quiet_when_all_goes_well() {
    let group = Group::running(3);
    group.write("put a 1");
    pause(3_000);
    assert_eq!(group.ask("get a"), "value 1");
    for node in group.nodes.iter().flatten() {
        node.is_quiet();
        assert_eq!(node.stderr(), "");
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
    Retry,
    /// The node ended before, or the client gave up. The write may be carried out at any time or never.
    Nothing,
}

#[derive(Clone, Debug)]
enum Ask {
    Put(String),
    Del,
    Get,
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
    fn lose_folder(&mut self, id: usize, back_in: u64) {
        self.end(id, false, back_in);
        self.computers[id].disk = Sim::new(self.dice.next() % 1_000_000);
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
        self.history.push(Line { key, ask, sent, done: self.now, told: told.clone(), to: id });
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
}

fn text(key: usize, ask: &Ask) -> String {
    match ask {
        Ask::Put(value) => format!("put k{key} {value}"),
        Ask::Del => format!("del k{key}"),
        Ask::Get => format!("get k{key}"),
    }
}

fn told(text: &[u8]) -> Told {
    let text = std::str::from_utf8(text).unwrap();
    match text.split_once(' ') {
        Some(("ok", n)) => Told::Ok(n.parse().unwrap()),
        Some(("value", v)) => Told::Value(v.into()),
        None if text == "none" => Told::None,
        None if text == "retry" => Told::Retry,
        _ => panic!("no such answer: {text}"),
    }
}

// ---------------------------------------------------------------- whether all answers fit one order

/// What could be true at one moment: the value of the key, the number of its last write with `ok`, and the lines that
/// have had their place, or lost it for good, although they aren't over.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Maybe {
    value: Option<String>,
    number: u64,
    placed: BTreeSet<usize>,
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
        // A question without an answer says nothing, and neither does an unsure write that nobody has ever seen.
        let counts = |l: &&Line| {
            let sure = !matches!(l.told, Told::Retry | Told::Nothing);
            l.key == key && (sure || match &l.ask { Ask::Get => false, Ask::Del => true, Ask::Put(v) => read.contains(&v[..]) })
        };
        let lines: Vec<(Line, u64)> = history.iter().filter(counts).map(|l| (l.clone(), end(l))).collect();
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
    let mut open: BTreeSet<usize> = BTreeSet::new();
    let mut maybes: HashSet<Maybe> = HashSet::from([Maybe { value: None, number: 0, placed: BTreeSet::new() }]);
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
            // Of the unsure ones that take the key away, the one that can't wait as long as the others is enough here.
            let unsure_del = |x: &usize| !sure(*x) && matches!(lines[*x].0.ask, Ask::Del);
            let last_chance = |x: &usize| if lines[*x].0.told == Told::Retry { (lines[*x].1, lines[*x].0.done, *x) } else { (FOREVER, FOREVER, *x) };
            let first = open.iter().filter(|x| unsure_del(x) && !now.placed.contains(x)).min_by_key(|x| last_chance(x));
            for next in open.iter().filter(|x| !now.placed.contains(x)) {
                if unsure_del(next) && (now.value.is_none() || Some(next) != first) {
                    continue;
                }
                if let Some(value) = after(&now, &lines[*next].0) {
                    let mut then = Maybe { value: value.0, number: value.1, placed: now.placed.clone() };
                    then.placed.insert(*next);
                    // What a `get` shows after a `retry` doesn't change any more: whatever didn't happen before it never does.
                    if settled && matches!(lines[*next].0.ask, Ask::Get) {
                        then.placed.extend(open.iter().filter(|x| lines[**x].0.told == Told::Retry && lines[**x].0.done < lines[*next].0.sent));
                    }
                    if maybes.insert(then.clone()) {
                        todo.push(then);
                    }
                }
            }
        }
        // It is over: it had its place, or it never happened if that is allowed.
        maybes = maybes.into_iter().filter(|m| m.placed.contains(&i) || !sure(i)).map(|mut m| { m.placed.remove(&i); m }).collect();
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
        mays.into_iter().map(move |may| Maybe { value: value.clone(), number, placed: may.into_iter().chain(must.clone()).collect() })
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
        (Ask::Put(v), _) => Some((Some(v.clone()), number)),
        (Ask::Del, _) => Some((None, number)),
    }
}

/// The check itself finds what it has to find.
fn the_check_works() {
    let line = |ask, sent, done, told| Line { key: 0, ask, sent, done, told, to: 0 };
    let put = |v: &str| Ask::Put(v.into());
    let value = |v: &str| Told::Value(v.into());
    let good = vec![line(put("a"), 1, 5, Told::Ok(1)), line(Ask::Get, 2, 3, Told::None), line(Ask::Get, 3, 6, value("a")), line(put("b"), 7, 9, Told::Retry), line(Ask::Get, 10, 12, value("b")), line(Ask::Get, 13, 14, value("b"))];
    one_order(&good, true).unwrap();
    // Something old, something that comes back, something that is gone, and a retry that wasn't settled.
    for (i, wrong) in [(1, value("a")), (2, value("b")), (5, value("a")), (5, Told::None)] {
        let mut bad = good.clone();
        bad[i].told = wrong;
        if i == 1 {
            bad[0].sent = 4;
        }
        assert!(one_order(&bad, true).is_err(), "{i}");
    }
    let mut unsettled = good.clone();
    unsettled[4].told = value("a");
    assert!(one_order(&unsettled, true).is_err() && one_order(&unsettled, false).is_ok());
    let numbers = vec![line(put("a"), 1, 2, Told::Ok(5)), line(put("b"), 3, 4, Told::Ok(4))];
    assert!(one_order(&numbers, false).is_err());
}

// ---------------------------------------------------------------- stories

#[derive(Clone, Copy)]
struct Story {
    nodes: usize,
    clients: usize,
    keys: usize,
    /// How long the storm lasts, in milliseconds.
    storm: u64,
    /// After each storm but the last one, somebody loses their folder.
    storms: usize,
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
    /// How long it took after each storm until somebody answered. Nothing if it was more than 30 seconds.
    calm_after: Vec<Option<u64>>,
}

/// Clients ask, and all kinds of trouble come.
fn story(seed: u64, what: Story) -> Outcome {
    let mut w = World::new(what.nodes, seed, what.exact);
    // All nodes meet each other at first, so that nobody who loses a folder later can count as new.
    w.run(6_000);
    let mut outcome = Outcome { history: vec![], slowest: 0, calm_after: vec![] };
    for storm in 0..what.storms {
        let loses_folder = (storm > 0).then(|| w.now + w.dice.next() % (what.storm / 2));
        rage(&mut w, what, loses_folder, &mut outcome);
        // Not everybody comes back at once, but more than half do.
        w.calm();
        let last = storm + 1 == what.storms;
        if last && loses_folder.is_none() {
            let away = w.dice.below(what.nodes.div_ceil(2));
            for _ in 0..away {
                let id = w.dice.below(what.nodes);
                w.end(id, false, FOREVER);
            }
        }
        let start = w.now;
        let calm = w.ask_all(0, &Ask::Get, 30_000).map(|_| w.now - start);
        outcome.calm_after.push(calm);
        for key in 0..what.keys {
            w.ask_all(key, &Ask::Get, 30_000);
        }
        if !last {
            w.run(20_000);
        }
    }
    outcome.history = w.history;
    outcome
}

fn rage(w: &mut World, what: Story, loses_folder: Option<u64>, outcome: &mut Outcome) {
    let start = w.now;
    let mut speakers: Vec<Speaker> = (0..what.clients).map(|c| Speaker { waits: None, next_at: start + c as u64, at: 0, until: 0 }).collect();
    let mut trouble_at = start + w.dice.below(1_500) as u64;
    let mut lose_at = loses_folder;
    if what.slow {
        w.delay = 100 + w.dice.below(700);
    }
    while w.now < start + what.storm {
        w.step();
        if lose_at.is_some_and(|at| at <= w.now) {
            lose_at = None;
            let (id, back) = (w.dice.below(what.nodes), 1 + w.dice.below(2_000) as u64);
            w.lose_folder(id, back);
        }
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
                (s.waits, s.next_at) = (None, w.now + 1 + w.dice.below(120) as u64);
            } else if s.next_at <= w.now {
                if !w.runs(s.at) {
                    s.at = w.dice.below(what.nodes);
                    s.next_at = w.now + 20;
                    continue;
                }
                let key = w.dice.below(what.keys);
                let ask = match w.dice.below(10) {
                    0..=3 => w.new_put(),
                    4 => Ask::Del,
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

const THREE: Story = Story { nodes: 3, clients: 5, keys: 2, storm: 25_000, storms: 1, exact: false, rest: 2_500, slow: false };
const FIVE: Story = Story { nodes: 5, clients: 5, keys: 2, storm: 20_000, storms: 1, exact: false, rest: 2_500, slow: false };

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
#[test]
fn n2_three_nodes_and_all_kinds_of_trouble() {
    the_check_works();
    all_in_order(0, 400, false, |_| THREE);
}

// rule: N2 v1
#[test]
fn n2_five_nodes_and_all_kinds_of_trouble() {
    all_in_order(1_000, 150, false, |_| FIVE);
}

// rule: N2 v1
#[test]
fn n2_slow_messages_and_many_restarts() {
    all_in_order(1_500, 150, false, |seed| Story { rest: 800, slow: true, ..if seed % 4 == 0 { FIVE } else { THREE } });
}

// rule: N3 v1
#[test]
fn n3_retry_is_settled_by_the_next_answer() {
    all_in_order(2_000, 250, true, |seed| if seed % 4 == 0 { FIVE } else { Story { keys: 1 + seed as usize % 3, ..THREE } });
}

// rule: N3 v1
#[test]
fn n3_no_line_takes_longer() {
    all_seeds(3_000..3_000 + seeds(100), |seed| {
        let slowest = story(seed, Story { exact: true, ..THREE }).slowest;
        assert!(slowest > 0 && slowest <= 5_100, "a line took {slowest} milliseconds");
    });
}

// rule: N5 v2
#[test]
fn n5_an_answer_soon_after_every_storm() {
    all_seeds(4_000..4_000 + seeds(150), |seed| {
        let what = if seed % 3 == 0 { FIVE } else { THREE };
        for calm in story(seed, Story { exact: true, storm: 12_000, ..what }).calm_after {
            assert!(calm.is_some_and(|millis| millis <= 10_100), "nobody answered in time: {calm:?}");
        }
    });
}

// rule: N5 v2
#[test]
fn n5_some_do_not_reach_each_other() {
    all_seeds(5_000..5_000 + seeds(60), |seed| {
        let n = if seed % 2 == 0 { 3 } else { 5 };
        let mut w = World::new(n, seed, true);
        w.run(3_000);
        for _ in 0..3 {
            // More than half reach each other. What the others reach is left to chance, and it stays like that.
            let mut order: Vec<usize> = (0..n).collect();
            for i in (1..n).rev() {
                let j = w.dice.below(i + 1);
                order.swap(i, j);
            }
            let (some, rest) = order.split_at(n / 2 + 1);
            for &a in rest {
                for b in (0..n).filter(|b| *b != a) {
                    let cut = w.dice.one_in(2);
                    (w.cut[a][b], w.cut[b][a]) = (cut, cut);
                }
            }
            for &a in some {
                for &b in some {
                    w.cut[a][b] = false;
                }
            }
            for _ in 0..4 {
                let put = w.new_put();
                let answer = w.ask_all(0, &put, 10_100);
                assert!(answer.is_some(), "nobody answers, although {some:?} reach each other");
                w.run(2_500);
            }
        }
        one_order(&w.history, true).unwrap_or_else(|what| panic!("{what}"));
    });
}

// rule: N1 v1
#[test]
fn n1_no_power_right_after_the_ok() {
    all_seeds(6_000..6_000 + seeds(150), |seed| {
        let n = [3, 3, 5, 4, 2][seed as usize % 5];
        let mut w = World::new(n, seed, true);
        w.run(2_500);
        for _ in 0..4 {
            let put = w.new_put();
            let (_, told) = w.must(0, &put);
            assert!(matches!(told, Told::Ok(_)));
            // All at once, right after the answer. Fewer than half of them never come back in this round.
            let away = w.dice.below(n.div_ceil(2));
            let first = w.dice.below(n);
            for i in 0..n {
                let back = if i < away { FOREVER } else { 1 + w.dice.below(500) as u64 };
                w.end((first + i) % n, true, back);
            }
            w.must(0, &Ask::Get);
            w.calm();
            for c in &mut w.computers {
                c.start_at = 0;
            }
            w.run(1_000);
        }
        one_order(&w.history, true).unwrap_or_else(|what| panic!("{what}"));
    });
}

// rule: N7 v1
#[test]
fn n7_folders_that_are_lost_in_all_kinds_of_trouble() {
    all_seeds(7_000..7_000 + seeds(120), |seed| {
        let what = if seed % 3 == 0 { FIVE } else { THREE };
        let outcome = story(seed, Story { storms: 4, storm: 10_000, exact: true, ..what });
        one_order(&outcome.history, true).unwrap_or_else(|what| panic!("{what}"));
        // All are there again, so it goes on.
        assert!(outcome.calm_after.iter().all(Option::is_some), "nobody answered for 30 seconds after a lost folder: {:?}", outcome.calm_after);
    });
}

// rule: N7 v1
#[test]
fn n7_an_empty_folder_waits_for_who_could_know() {
    all_seeds(8_000..8_000 + seeds(100), |seed| {
        let n = if seed % 3 == 0 { 5 } else { 3 };
        let mut w = World::new(n, seed, true);
        w.run(6_000);
        // Just more than half are there, and one of them loses its folder. Who else knew the write goes away.
        let mut order: Vec<usize> = (0..n).collect();
        order.rotate_left(w.dice.below(n));
        let (there, away) = order.split_at(n / 2 + 1);
        away.iter().for_each(|id| w.end(*id, false, FOREVER));
        let put = w.new_put();
        w.must(0, &put);
        let rest = w.dice.below(1_500) as u64;
        w.run(rest);
        w.lose_folder(there[0], FOREVER);
        for id in &there[1..] {
            w.end(*id, seed % 2 == 0, FOREVER);
        }
        w.computers[there[0]].start_at = 0;
        away.iter().for_each(|id| w.computers[*id].start_at = 0);
        assert!(w.ask_all(0, &Ask::Get, 20_000).is_none(), "somebody answers, although only those who are away know what is right");
        there[1..].iter().for_each(|id| w.computers[*id].start_at = 0);
        w.must(0, &Ask::Get);
        one_order(&w.history, true).unwrap_or_else(|what| panic!("{what}"));
    });
}

/// What the disk of a computer holds.
fn files(sim: &Sim) -> BTreeMap<String, Vec<u8>> {
    let d = sim.0.borrow();
    d.names.iter().map(|(name, id)| (name.clone(), d.bodies[id].seen.clone())).collect()
}

// rule: N7 v1
#[test]
fn n7_the_very_first_write_and_another_history() {
    all_seeds(8_500..8_500 + seeds(600), first_write);
}

fn first_write(seed: u64) {
    let mut w = World::new(3, seed, true);
    w.computers[2].start_at = FOREVER;
    // Two of three begin, and a client asks both all the time. The first `ok` comes as early as it can.
    let mut asked: Vec<Option<u64>> = vec![None; 2];
    let mut done = false;
    while !done {
        assert!(w.now < 15_000, "seed {seed}: no ok for 15 seconds");
        w.step();
        for id in 0..2 {
            match asked[id].map(|line| w.told.remove(&line)) {
                Some(None) => {}
                Some(Some(Told::Ok(_))) => done = true,
                _ if w.dice.one_in(2) => asked[id] = w.runs(id).then(|| w.hand(id, "put milk 2")),
                _ => asked[id] = None,
            }
        }
    }
    // Both end at once. One loses its folder, and it begins anew with the third one, that nobody has ever met.
    let (stays, loses) = if seed % 2 == 0 { (0, 1) } else { (1, 0) };
    w.end(stays, false, FOREVER);
    w.under_way.clear();
    w.lose_folder(loses, 1);
    w.computers[2].start_at = 0;
    let put = w.new_put();
    w.must(0, &put);
    let before = files(&w.computers[stays].disk);
    // The first one comes back. What got its `ok` may not vanish without a word.
    w.stays_away = Some(stays);
    w.computers[stays].trouble = Some(Trouble::Kill);
    w.computers[stays].start_at = 0;
    w.run(15_000);
    assert!(!w.runs(stays), "seed {seed}: it goes on with the others, and its write that got an ok is gone");
    assert!(files(&w.computers[stays].disk) == before, "seed {seed}: its files have changed");
    w.must(0, &Ask::Get);
}

// rule: N5 v2
#[test]
fn n5_one_with_another_history_ends_nobody_else() {
    all_seeds(8_800..8_800 + seeds(60), |seed| {
        let mut w = World::new(5, seed, true);
        let group = |w: &mut World, ids: &[usize]| {
            w.under_way.clear();
            ids.iter().for_each(|id| w.computers[*id].start_at = 0);
        };
        (0..5).for_each(|id| w.computers[id].start_at = FOREVER);
        // Three of five begin, and end. One of them loses its folder and begins anew with the two that nobody has met.
        group(&mut w, &[0, 1, 2]);
        let put = w.new_put();
        w.must(0, &put);
        w.run(6_000);
        (0..5).for_each(|id| w.end(id, false, FOREVER));
        w.lose_folder(1, FOREVER);
        group(&mut w, &[1, 3, 4]);
        let put = w.new_put();
        w.must(1, &put);
        w.run(6_000);
        (0..5).for_each(|id| w.end(id, true, FOREVER));
        // Now one of the first group is there, and two of the second. The last one comes a little later than they.
        w.stays_away = Some(0);
        w.computers[0].trouble = Some(Trouble::Kill);
        group(&mut w, &[0, 1, 3]);
        let rest = 2_000 + w.dice.below(15_000) as u64;
        w.run(rest);
        assert!(w.runs(1) && w.runs(3), "seed {seed}: two that have the same history ended because of one that has another");
        w.computers[4].start_at = 0;
        let answer = w.ask_all(1, &Ask::Get, 10_100);
        assert!(answer.is_some(), "seed {seed}: nobody answers, although three of five have the same history and are there");
    });
}

// rule: N7 v1
#[test]
fn n7_more_than_half_of_the_folders() {
    all_seeds(9_000..9_000 + seeds(20), |seed| {
        let n = if seed % 3 == 0 { 5 } else { 3 };
        let mut w = World::new(n, seed, true);
        w.run(6_000);
        let put = w.new_put();
        w.must(0, &put);
        w.run(3_000);
        let first = w.dice.below(n);
        (0..n / 2 + 1).for_each(|i| w.lose_folder((first + i) % n, 100));
        assert!(w.ask_all(0, &Ask::Get, 40_000).is_none(), "somebody answers, although more than half of the folders are lost");
    });
}

// rule: N8 v1
#[test]
fn n8_bytes_by_chance_between_the_nodes() {
    all_seeds(10_000..10_000 + seeds(20), |seed| {
        let mut w = World::new(3, seed, true);
        w.run(3_000);
        for _ in 0..200 {
            let (to, len) = (w.dice.below(3), [0, 1, 8, 40, 100, 1_000][w.dice.below(6)]);
            let bytes: Vec<u8> = (0..len).map(|_| w.dice.next() as u8).collect();
            let from = (to + 1 + w.dice.below(2)) % 3;
            if let Some(node) = &mut w.computers[to].node {
                node.message(from, &bytes);
            }
            let put = w.new_put();
            w.must(0, &put);
            w.must(0, &Ask::Get);
        }
        one_order(&w.history, true).unwrap_or_else(|what| panic!("{what}"));
    });
}

// rule: N11 v1
#[test]
fn n11_a_disk_that_is_full_or_refuses() {
    all_seeds(11_000..11_000 + seeds(40), |seed| {
        let mut w = World::new(3, seed, true);
        w.run(3_000);
        let put = w.new_put();
        let (leader, _) = w.must(0, &put);
        let id = (leader + w.dice.below(3)) % 3;
        if seed % 2 == 0 {
            let mut disk = w.computers[id].disk.0.borrow_mut();
            disk.room = disk.used() + (seed as usize % 7) * 500;
        } else {
            let after = w.dice.below(30);
            w.computers[id].disk.plan(after as u64, Trouble::Refuse);
        }
        // Any trouble is planned from here on, and it doesn't come back.
        w.computers[id].trouble = Some(Trouble::Refuse);
        w.stays_away = Some(id);
        for _ in 0..200 {
            if !w.runs(id) {
                break;
            }
            let put = w.new_put();
            w.must(0, &put);
            w.run(20);
        }
        // A refusal can be about something that a node can do without, but room it needs.
        assert!(seed % 2 == 1 || !w.runs(id), "the node goes on with a disk that is full");
        for _ in 0..5 {
            let put = w.new_put();
            w.must(0, &put);
            w.must(0, &Ask::Get);
        }
        // Once the disk works again, so does the node, and without the one that knew it all the time.
        w.computers[id].disk.0.borrow_mut().room = usize::MAX;
        w.computers[id].trouble = None;
        w.stays_away = None;
        w.computers[id].start_at = 0;
        w.run(4_000);
        w.end((id + 1) % 3, false, FOREVER);
        w.must(0, &Ask::Get);
        one_order(&w.history, true).unwrap_or_else(|what| panic!("{what}"));
    });
}
