//! Runs real nodes on this computer and asks them over the network.

use crate::program::EXE;
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::time::{Duration, Instant};
use tempfile::TempDir;

pub struct Group {
    home: TempDir,
    pub list: Vec<String>,
    running: Vec<Option<Child>>,
}

/// The system gives connections that go out a port from 32768 on, unless somebody has changed that. So a node could find its port
/// taken by a client of another test, if it were one of those.
const PORTS: std::ops::Range<u32> = 10_000..32_000;

/// Addresses on which nobody listens now, and that nobody else gets by chance before a node listens there.
pub fn free_addresses(count: usize) -> Vec<String> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    // Another program with tests that runs at the same time begins somewhere else.
    let begin = std::process::id().wrapping_mul(7919);
    let next = || PORTS.start + begin.wrapping_add(NEXT.fetch_add(1, SeqCst)) % PORTS.len() as u32;
    let mut address = || format!("127.0.0.1:{}", next());
    let is_free = |address: &String| TcpListener::bind(address).is_ok();
    std::iter::repeat_with(&mut address).take(PORTS.len()).filter(is_free).take(count).collect()
}

/// `minikv <dir> node <args>`, with stderr in a file.
pub fn node_command(dir: &Path, args: &[&str], stderr: &Path) -> Command {
    let mut c = Command::new(EXE);
    let file = File::options().create(true).append(true).open(stderr).unwrap();
    c.arg(dir).arg("node").args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(file);
    c
}

/// Waits for the end of a program that has to end by itself, and returns the exit code and what it printed on stdout.
pub fn ends(mut child: Child) -> (i32, String) {
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > Duration::from_secs(20) {
            child.kill().unwrap();
            panic!("it goes on");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let out = child.wait_with_output().unwrap();
    (out.status.code().expect("it was killed"), String::from_utf8(out.stdout).unwrap())
}

impl Group {
    /// None of them runs yet.
    pub fn new(count: usize) -> Group {
        Group { home: tempfile::tempdir().unwrap(), list: free_addresses(count), running: (0..count).map(|_| None).collect() }
    }

    pub fn started(count: usize) -> Group {
        let mut group = Group::new(count);
        (0..count).for_each(|n| group.start(n));
        group
    }

    pub fn dir(&self, n: usize) -> PathBuf {
        self.home.path().join(format!("node{n}"))
    }

    pub fn stderr(&self, n: usize) -> String {
        std::fs::read_to_string(self.home.path().join(format!("stderr{n}"))).unwrap_or_default()
    }

    /// Runs it with this ID and list, whatever they are.
    pub fn run(&self, n: usize, id: &str, list: &str) -> Child {
        node_command(&self.dir(n), &[id, list], &self.home.path().join(format!("stderr{n}"))).spawn().unwrap()
    }

    pub fn start(&mut self, n: usize) {
        self.running[n] = Some(self.run(n, &n.to_string(), &self.list.join(",")));
    }

    pub fn start_with(&mut self, n: usize, list: &str) {
        self.running[n] = Some(self.run(n, &n.to_string(), list));
    }

    pub fn kill(&mut self, n: usize) {
        let mut child = self.running[n].take().expect("it runs");
        child.kill().unwrap();
        child.wait().unwrap();
    }

    /// Takes the program out, to see how it ends.
    pub fn take(&mut self, n: usize) -> Child {
        self.running[n].take().expect("it runs")
    }

    pub fn is_running(&mut self, n: usize) -> bool {
        self.running[n].as_mut().is_some_and(|c| c.try_wait().unwrap().is_none())
    }

    pub fn signal(&self, n: usize, what: &str) {
        let id = self.running[n].as_ref().unwrap().id().to_string();
        assert!(Command::new("kill").args([what, &id]).status().unwrap().success());
    }

    /// How much memory a node takes, in kilobytes.
    pub fn memory(&self, n: usize) -> u64 {
        let id = self.running[n].as_ref().unwrap().id();
        let all = std::fs::read_to_string(format!("/proc/{id}/status")).unwrap();
        let line = all.lines().find_map(|l| l.strip_prefix("VmRSS:")).unwrap();
        line.trim().trim_end_matches(" kB").parse().unwrap()
    }

    /// One answer from one node, or nothing if it isn't there.
    pub fn ask(&self, n: usize, line: &str) -> Option<String> {
        Client::new(&self.list[n]).ok()?.ask(line)
    }

    /// Asks these nodes in turn, until one gives another answer than `retry` or the time is over. Says which one it was.
    pub fn ask_some(&self, nodes: &[usize], line: &str, time: Duration) -> Option<(usize, String)> {
        let start = Instant::now();
        while start.elapsed() < time {
            for n in nodes {
                match self.ask(*n, line) {
                    Some(answer) if answer != "retry" => return Some((*n, answer)),
                    _ => std::thread::sleep(Duration::from_millis(10)),
                }
            }
        }
        None
    }

    /// The same with all of them and the time that the contract gives.
    pub fn ask_all(&self, line: &str) -> (usize, String) {
        let all: Vec<usize> = (0..self.list.len()).collect();
        self.ask_some(&all, line, Duration::from_secs(10)).unwrap_or_else(|| panic!("nobody answers `{line}` within 10 seconds"))
    }

    /// The node that answers now.
    pub fn leader(&self) -> usize {
        self.ask_all("get nothing").0
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        for child in self.running.iter_mut().flatten() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// A connection to a node.
pub struct Client {
    pub out: TcpStream,
    answers: BufReader<TcpStream>,
}

impl Client {
    pub fn new(address: &str) -> std::io::Result<Client> {
        let out = TcpStream::connect(address)?;
        out.set_read_timeout(Some(Duration::from_secs(8)))?;
        Ok(Client { answers: BufReader::new(out.try_clone()?), out })
    }

    pub fn send(&mut self, text: &[u8]) -> bool {
        self.out.write_all(text).is_ok()
    }

    /// The next answer without its line break, or nothing if none comes any more.
    pub fn answer(&mut self) -> Option<String> {
        self.bytes().map(|line| String::from_utf8(line).unwrap())
    }

    pub fn bytes(&mut self) -> Option<Vec<u8>> {
        let mut line = vec![];
        self.answers.read_until(b'\n', &mut line).ok()?;
        (line.pop()? == b'\n').then_some(line)
    }

    pub fn ask(&mut self, line: &str) -> Option<String> {
        self.send(format!("{line}\n").as_bytes()).then(|| self.answer()).flatten()
    }
}

pub fn number(answer: &str) -> u64 {
    answer.strip_prefix("ok ").unwrap_or_else(|| panic!("{answer:?} is no ok")).parse().unwrap()
}
