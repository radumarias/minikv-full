//! Runs a node: brings it what comes over the network and what the clock says, and sends what it gives back.
//!
//! One thread holds the node and its files, and never waits for a connection. Every other node has a thread here that sends it
//! what there is, and drops it if that isn't possible. `connections.rs` has the threads for what comes in.

use crate::connections::{Answers, Doors};
use crate::folder::{lock, make, Folder};
use crate::nodes::{Node, Out};
use crate::store::{Error, DATA, NOTE};
use std::collections::HashMap;
use std::fs::{File, TryLockError};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{channel, sync_channel, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What the file with everything in it is called in the folder of a node.
pub(crate) const NODE: &str = "minikv.node";
/// The first word of a connection between nodes. The version of what they say, the ID and the list come after it.
pub(crate) const HELLO: &str = "minikv-node 1 ";
/// The node wants to work that often, also if nothing comes in.
const TICK: Duration = Duration::from_millis(50);
/// About as many bytes are taken in before the node works on them.
const PIECE: usize = 8 << 20;
/// So many messages wait for a node that is slow. More are dropped, and the node sends them again if they still matter.
const QUEUE: usize = 64;
/// If another node says nothing for so long, the connection to it may be dead, and there is a new one.
const SILENCE: u64 = 3000;
/// The same message for people comes again only after that time.
const REPEAT: Duration = Duration::from_secs(60);

/// Something for the thread with the node.
pub(crate) enum Event {
    /// The line of a client, and where the answer goes.
    Line(Vec<u8>, Answers),
    Message(usize, Vec<u8>),
}

/// What all threads of this node share.
pub(crate) struct Shared {
    pub id: usize,
    pub list: Vec<String>,
    start: Instant,
    /// When each node was heard, in milliseconds since the start.
    heard: Vec<AtomicU64>,
    said: Mutex<HashMap<String, Instant>>,
    /// The address on which this node listens can only be reached from this computer.
    is_hidden: bool,
}

impl Shared {
    pub(crate) fn now(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    pub(crate) fn hears(&self, from: usize) {
        self.heard[from].store(self.now(), Relaxed);
    }

    /// Tells people something on stderr, but not again and again.
    // rule: N12 v1
    pub(crate) fn say(&self, what: String) {
        let mut said = self.said.lock().unwrap_or_else(|e| e.into_inner());
        if said.get(&what).is_none_or(|at| at.elapsed() > REPEAT) {
            // If nobody can read it, the node goes on all the same.
            let _ = writeln!(io::stderr(), "minikv: {what}");
            said.insert(what, Instant::now());
        }
    }

    pub(crate) fn hello(&self, id: usize) -> String {
        format!("{HELLO}{id} {}", self.list.join(","))
    }

    fn name(&self, n: usize) -> String {
        format!("node {n} ({})", self.list[n])
    }
}

/// The same error, with the name that the file has in the folder of a node.
pub(crate) fn of_node(e: Error) -> Error {
    match e {
        Error::Damaged(what) => Error::Damaged(what.replace(DATA, NODE)),
        other => other,
    }
}

fn refused(what: String) -> Error {
    Error::Io(io::Error::other(what))
}

/// Whether the folder belongs to a node.
// rule: N9 v4
pub(crate) fn is_of_node(dir: &Path) -> bool {
    dir.join(NODE).symlink_metadata().is_ok()
}

/// A node waits so long for one that was killed and is not quite gone, and for people who look at its files.
const GOING: Duration = Duration::from_secs(2);
const LOOKING: Duration = Duration::from_secs(30);

/// Holds the files of a node as long as it runs, or as long as somebody reads them. The file with the sentence for people is
/// never replaced, so it can say who is there.
// rule: N9 v4, N10 v1
pub(crate) fn hold(dir: &Path, alone: bool) -> io::Result<File> {
    let note = File::open(dir.join(NOTE))?;
    let start = Instant::now();
    loop {
        match if alone { note.try_lock() } else { note.try_lock_shared() } {
            Ok(()) => return Ok(note),
            Err(TryLockError::Error(e)) => return Err(e),
            Err(TryLockError::WouldBlock) => {}
        }
        let (longest, who) = who_holds(&note, alone);
        if start.elapsed() >= longest {
            return Err(io::Error::other(format!("{who} the folder {}", dir.display())));
        }
        note.unlock()?;
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// How long to wait for whoever holds the files, and who it is.
fn who_holds(note: &File, alone: bool) -> (Duration, &'static str) {
    if note.try_lock_shared().is_ok() {
        return (LOOKING, "somebody reads the files in");
    }
    (if alone { GOING } else { Duration::ZERO }, "a node runs on")
}

/// Runs the node with this ID until somebody stops the program or there is trouble.
// rule: N1 v2, N11 v1, N12 v1
pub(crate) fn run(dir: &Path, id: usize, list: Vec<String>) -> Result<(), Error> {
    let listen = || TcpListener::bind(&list[id]).map_err(|e| refused(format!("can't listen on {}: {e}", list[id])));
    // If that isn't possible, nothing is made. But nobody should connect and wait while a node reads its files.
    drop(listen()?);
    let (mut node, _held) = own(dir, id, &list)?;
    let door = listen()?;
    let shared = Arc::new(Shared {
        id,
        start: Instant::now(),
        heard: list.iter().map(|_| AtomicU64::new(0)).collect(),
        said: Mutex::default(),
        is_hidden: door.local_addr()?.ip().is_loopback(),
        list,
    });
    let (events, incoming) = channel();
    let mut others = HashMap::new();
    for to in (0..shared.list.len()).filter(|n| *n != id) {
        let (sender, messages) = sync_channel(QUEUE);
        let shared = shared.clone();
        std::thread::Builder::new().spawn(move || talk_to(&shared, to, &messages))?;
        others.insert(to, sender);
    }
    let doors = Arc::new(Doors::new(shared.clone(), events));
    std::thread::Builder::new().spawn(move || doors.let_in(&door))?;
    serve(&mut node, &shared, &incoming, &others)
}

/// Takes the folder for this node, or finds out that it belongs to somebody else.
// rule: N9 v4, N10 v1
fn own(dir: &Path, id: usize, list: &[String]) -> Result<(Node<Folder>, File), Error> {
    make(dir)?;
    let _lock = lock(dir)?;
    let has_store = [DATA, NOTE].iter().any(|name| dir.join(name).symlink_metadata().is_ok());
    if !is_of_node(dir) && has_store {
        return Err(refused(format!("the folder {} holds an ordinary store, or what is left of a node", dir.display())));
    }
    let seed = RandomState::new().hash_one(Instant::now());
    let open = || Node::with_list(Folder::of_node(dir, true), id, list.len(), list.join(",").as_bytes(), seed);
    // Nobody else can come in before the note is there and held, because of the lock.
    if !dir.join(NOTE).exists() {
        open().and_then(|mut node| node.settle()).map_err(of_node)?;
    }
    let held = hold(dir, true)?;
    Ok((open().map_err(of_node)?, held))
}

/// The thread with the node.
// rule: N4 v3, N8 v1
fn serve(node: &mut Node<Folder>, shared: &Shared, incoming: &Receiver<Event>, others: &HashMap<usize, SyncSender<Vec<u8>>>) -> Result<(), Error> {
    let mut waiting: HashMap<u64, Answers> = HashMap::new();
    let mut lines = 0;
    loop {
        let mut next = incoming.recv_timeout(TICK).ok();
        let mut bytes = 0;
        while let Some(event) = next {
            match event {
                Event::Line(line, answers) => {
                    lines += 1;
                    bytes += line.len();
                    node.line(lines, &line);
                    waiting.insert(lines, answers);
                }
                Event::Message(from, message) => {
                    bytes += message.len();
                    node.message(from, &message);
                }
            }
            next = if bytes < PIECE { incoming.try_recv().ok() } else { None };
        }
        for out in node.work(shared.now()).map_err(of_node)? {
            match out {
                // If the other one is slow or away, the message is lost.
                Out::Send(to, message) => drop(others[&to].try_send(message)),
                Out::Answer(number, text) => {
                    if let Some(answers) = waiting.remove(&number) {
                        answers.send(text);
                    }
                }
            }
        }
        tell_people(node, shared);
    }
}

// rule: N7 v1, N12 v1
fn tell_people(node: &Node<Folder>, shared: &Shared) {
    for n in node.strangers() {
        shared.say(format!("{} has another history than this node, so they don't work together", shared.name(n)));
    }
    let waits: Vec<String> = node.waits_for().into_iter().map(|n| shared.name(n)).collect();
    if !waits.is_empty() {
        shared.say(format!(
            "the folder of this node was lost. It answers `retry` until all others have told it what they know, and waits for {}",
            waits.join(", ")
        ));
    }
}

/// Sends another node what there is for it, over one connection after the other.
// rule: N5 v2, N6 v1
fn talk_to(shared: &Shared, to: usize, messages: &Receiver<Vec<u8>>) {
    loop {
        if let Ok(stream) = reach(shared, to) {
            // What waited until now is old.
            while messages.try_recv().is_ok() {}
            let _ = pass_on(shared, to, messages, stream);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Connects to another node, and says who this one is.
// rule: N12 v1
fn reach(shared: &Shared, to: usize) -> io::Result<TcpStream> {
    let found: Vec<SocketAddr> = match shared.list[to].to_socket_addrs() {
        Ok(all) => all.collect(),
        Err(e) => {
            shared.say(format!("the address of {} can't be found: {e}", shared.name(to)));
            return Err(e);
        }
    };
    if shared.is_hidden && found.iter().any(|a| is_elsewhere(a.ip())) {
        let own = &shared.list[shared.id];
        shared.say(format!("the other nodes can't reach this one: its address {own} is found as one that only this computer can reach"));
    }
    let mut last = io::Error::from(io::ErrorKind::NotFound);
    for address in found {
        match TcpStream::connect_timeout(&address, Duration::from_secs(1)) {
            Ok(stream) => return greet(shared, to, stream),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Whether this address isn't one of this computer.
fn is_elsewhere(ip: IpAddr) -> bool {
    !ip.is_loopback() && UdpSocket::bind((ip, 0)).is_err()
}

fn greet(shared: &Shared, to: usize, mut stream: TcpStream) -> io::Result<TcpStream> {
    stream.set_nodelay(true)?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.write_all(format!("{}\n", shared.hello(shared.id)).as_bytes())?;
    let mut answer = String::new();
    BufReader::new(&stream).take(1000).read_line(&mut answer)?;
    if answer == "ok\n" {
        return Ok(stream);
    }
    if answer.starts_with("error ") {
        shared.say(format!("{} was started with another list, so they don't work together", shared.name(to)));
        std::thread::sleep(Duration::from_secs(1));
    }
    Err(io::ErrorKind::ConnectionRefused.into())
}

fn pass_on(shared: &Shared, to: usize, messages: &Receiver<Vec<u8>>, mut stream: TcpStream) -> io::Result<()> {
    let start = shared.now();
    // A computer that was switched off doesn't say so.
    while shared.now() < start.max(shared.heard[to].load(Relaxed)) + SILENCE {
        match messages.recv_timeout(Duration::from_millis(500)) {
            Ok(message) => {
                let mut bytes = (message.len() as u32).to_le_bytes().to_vec();
                bytes.extend(message);
                stream.write_all(&bytes)?;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    Ok(())
}
