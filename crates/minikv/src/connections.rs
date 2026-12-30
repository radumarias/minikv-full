//! What comes in: the lines of clients, and the messages of other nodes. Each client has two threads, one that reads its lines and
//! one that writes the answers in the order of the lines. So a client that is slow holds up nobody else.

use crate::lines::{begin_of_seconds, LONGEST, LONGEST_SWAP};
use crate::network::{Event, Shared, HELLO};
use crate::store::MAX_VALUE;
use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// A node has at most so many clients.
const SEATS: usize = 500;
/// Nobody loses the seat who was quiet for less than that.
const QUIET: Duration = Duration::from_secs(10);
/// Lines and answers of one client that wait here may take about so many bytes together.
const ROOM: usize = 1_100_000;
/// Nobody knows how long the value for a `get` will be, so it takes that much until the answer is there.
const VALUE: usize = MAX_VALUE;
/// If all seats are taken, a new connection has to say something in that time, so that it is clear whether it is a node.
const SILENT: Duration = Duration::from_secs(1);
/// Nodes send no longer messages.
const MESSAGE: usize = 16 << 20;
const STACK: usize = 256 << 10;
/// The largest number of SECONDS, 1000000000, has so many.
const MOST_DIGITS: usize = 10;

fn get<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The connection of a client.
struct Client {
    stream: TcpStream,
    state: Mutex<State>,
    changed: Condvar,
}

struct State {
    /// The bytes of all lines and answers that wait, more or less.
    used: usize,
    closed: bool,
    /// When it said something last, or got an answer. Milliseconds would be too rough: many clients do that in the same one.
    active: Instant,
}

impl State {
    fn new() -> Self {
        State { used: 0, closed: false, active: Instant::now() }
    }

    /// Since when it is quiet, if that is long enough for it to lose the seat.
    // rule: N8 v1
    fn quiet_since(&self, now: Instant) -> Option<Instant> {
        (self.used == 0 && now.saturating_duration_since(self.active) >= QUIET).then_some(self.active)
    }
}

impl Client {
    /// Waits until there is room for a line. False if the connection is closed.
    // rule: N8 v1
    fn enter(&self, bytes: usize) -> bool {
        let mut state = get(&self.state);
        while !state.closed && state.used > 0 && state.used + bytes > ROOM {
            state = self.changed.wait(state).unwrap_or_else(|e| e.into_inner());
        }
        state.used += bytes;
        !state.closed
    }

    /// Instead of a line its answer waits now.
    // rule: N8 v1
    fn is_answered(&self, line: usize, answer: usize) {
        let mut state = get(&self.state);
        state.used = state.used - line + answer;
        self.changed.notify_all();
    }

    fn leave(&self, bytes: usize) {
        let mut state = get(&self.state);
        state.used -= bytes;
        state.active = Instant::now();
        self.changed.notify_all();
    }

    fn is_active(&self) {
        get(&self.state).active = Instant::now();
    }

    fn close(&self) {
        get(&self.state).closed = true;
        self.changed.notify_all();
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

/// Where the answer to one line goes.
pub(crate) struct Answers {
    client: Arc<Client>,
    to: Sender<Answer>,
    place: u64,
    /// How much room the line takes.
    bytes: usize,
}

enum Answer {
    /// The answer to the line with this place.
    To(u64, Vec<u8>),
    /// There were so many lines, and no more will come.
    Last(u64),
}

impl Answers {
    pub(crate) fn send(self, text: Vec<u8>) {
        self.client.is_answered(self.bytes, room_for(&text));
        // If the client is gone, nobody wants it.
        let _ = self.to.send(Answer::To(self.place, text));
    }
}

/// How much room something takes that waits.
fn room_for(bytes: &[u8]) -> usize {
    bytes.len() + 100
}

/// A line without its line feed.
#[derive(Debug, PartialEq)]
enum Line {
    Whole(Vec<u8>),
    TooLong,
}

/// Finds the SECONDS at the end of a line that is still coming, once the line is longer than one without them can be.
#[derive(Default)]
struct Time {
    /// Where the digits of the SECONDS begin.
    digits: Option<usize>,
}

impl Time {
    /// Puts the next part behind the line. False if the line is too long now to be right, whatever comes. Any number of zeros may
    /// stand in front of the SECONDS. They say nothing, so all but the last one are left out as soon as the line is long.
    // rule: N4 v3, N13 v2, S7 v2, N8 v1
    fn add(&mut self, line: &mut Vec<u8>, part: &[u8]) -> bool {
        line.extend(part);
        if line.starts_with(b"swap ") {
            return line.len() <= LONGEST_SWAP;
        }
        if self.digits.is_none() && line.len() <= LONGEST {
            return true;
        }
        self.digits = self.digits.or_else(|| begin_of_seconds(line));
        let Some(begin) = self.digits else { return false };
        let zeros = line[begin..].iter().take_while(|b| **b == b'0').count();
        line.drain(begin..(begin + zeros).min(line.len() - 1));
        line.len() - begin <= MOST_DIGITS && line[begin..].iter().all(u8::is_ascii_digit)
    }
}

/// The next line, or nothing if there is no whole one any more. What is too long to be right isn't kept.
// rule: N4 v3, N8 v1
fn next_line(input: &mut impl BufRead, mut on_bytes: impl FnMut()) -> io::Result<Option<Line>> {
    let mut line = vec![];
    let mut time = Time::default();
    let mut too_long = false;
    loop {
        let bytes = match input.fill_buf() {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            other => other?,
        };
        if bytes.is_empty() {
            return Ok(None);
        }
        on_bytes();
        let end = bytes.iter().position(|b| *b == b'\n');
        let part = &bytes[..end.unwrap_or(bytes.len())];
        too_long = too_long || !time.add(&mut line, part);
        if too_long {
            line = vec![];
        }
        let used = part.len() + usize::from(end.is_some());
        input.consume(used);
        if end.is_some() {
            return Ok(Some(if too_long { Line::TooLong } else { Line::Whole(line) }));
        }
    }
}

/// Lets everybody in for whom there is room.
pub(crate) struct Doors {
    shared: Arc<Shared>,
    events: Sender<Event>,
    clients: Mutex<Vec<Arc<Client>>>,
    /// The connection over which each node sends. A new one takes the place of an old one.
    nodes: Mutex<BTreeMap<usize, Arc<Client>>>,
}

impl Doors {
    pub(crate) fn new(shared: Arc<Shared>, events: Sender<Event>) -> Self {
        Doors { shared, events, clients: Mutex::default(), nodes: Mutex::default() }
    }

    // rule: N8 v1
    pub(crate) fn let_in(self: Arc<Self>, door: &TcpListener) {
        loop {
            let Ok((stream, _)) = door.accept() else {
                // There may be too many open files. That passes.
                std::thread::sleep(Duration::from_millis(50));
                continue;
            };
            let client = Arc::new(Client { stream, state: Mutex::new(State::new()), changed: Condvar::new() });
            let doors = self.clone();
            // Without a thread for it, the connection is closed.
            let _ = std::thread::Builder::new().stack_size(STACK).spawn(move || {
                let _ = doors.welcome(&client);
                client.close();
                doors.stand_up(&client);
            });
        }
    }

    /// The first line says whether it is a node or a client.
    // rule: N8 v1, N12 v1
    fn welcome(&self, client: &Arc<Client>) -> io::Result<()> {
        client.stream.set_nodelay(true)?;
        let mut input = BufReader::with_capacity(1 << 16, &client.stream);
        if !self.sit_down(client, false) && !self.squeeze_in(client, &mut input)? {
            return Ok(());
        }
        let first = next_line(&mut input, || client.is_active())?;
        if let Some(from) = self.who_is_it(first.as_ref()) {
            client.stream.set_read_timeout(None)?;
            self.stand_up(client);
            return self.listen_to_node(from, client, &mut input);
        }
        let sits = get(&self.clients).iter().any(|c| Arc::ptr_eq(c, client));
        if sits { self.listen_to_client(first, client, &mut input) } else { Ok(()) }
    }

    /// When all seats are taken. Another node comes in all the same, and nobody has to go for it. False if there is no room.
    // rule: N8 v1
    fn squeeze_in(&self, client: &Arc<Client>, input: &mut impl BufRead) -> io::Result<bool> {
        client.stream.set_read_timeout(Some(SILENT))?;
        // Somebody who says nothing yet is a client.
        let bytes = input.fill_buf().unwrap_or_default();
        if !bytes.is_empty() && bytes.iter().zip(HELLO.as_bytes()).all(|(a, b)| a == b) {
            return Ok(true);
        }
        client.stream.set_read_timeout(None)?;
        Ok(self.sit_down(client, true))
    }

    /// The ID of the node that says this, if it has the same list and isn't this one.
    // rule: N12 v1
    fn who_is_it(&self, first: Option<&Line>) -> Option<usize> {
        let Some(Line::Whole(line)) = first else { return None };
        if !line.starts_with(HELLO.as_bytes()) {
            return None;
        }
        let mut others = (0..self.shared.list.len()).filter(|n| *n != self.shared.id);
        let from = others.find(|n| *line == self.shared.hello(*n).into_bytes());
        if from.is_none() {
            self.shared.say("a node with another list tried to connect to this one, so they don't work together".into());
        }
        from
    }

    /// If all seats are taken and `may_push` says so, the client that was quiet for the longest time has to go. False if there is no
    /// seat all the same.
    // rule: N8 v1
    fn sit_down(&self, client: &Arc<Client>, may_push: bool) -> bool {
        let mut clients = get(&self.clients);
        if clients.len() >= SEATS {
            if !may_push {
                return false;
            }
            let now = Instant::now();
            let quiet = (0..clients.len()).filter_map(|n| get(&clients[n].state).quiet_since(now).map(|at| (at, n))).min();
            let Some((_, n)) = quiet else { return false };
            clients.swap_remove(n).close();
        }
        clients.push(client.clone());
        true
    }

    fn stand_up(&self, client: &Arc<Client>) {
        get(&self.clients).retain(|c| !Arc::ptr_eq(c, client));
    }

    fn listen_to_node(&self, from: usize, node: &Arc<Client>, input: &mut impl BufRead) -> io::Result<()> {
        if let Some(old) = get(&self.nodes).insert(from, node.clone()) {
            old.close();
        }
        (&node.stream).write_all(b"ok\n")?;
        loop {
            let mut len = [0; 4];
            input.read_exact(&mut len)?;
            let len = u32::from_le_bytes(len) as usize;
            if len > MESSAGE {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let mut bytes = Vec::new();
            input.take(len as u64).read_to_end(&mut bytes)?;
            self.shared.hears(from);
            if self.events.send(Event::Message(from, bytes)).is_err() {
                return Ok(());
            }
        }
    }

    // rule: N4 v3, N8 v1
    fn listen_to_client(&self, first: Option<Line>, client: &Arc<Client>, input: &mut impl BufRead) -> io::Result<()> {
        let (to, answers) = channel();
        let writer = {
            let client = client.clone();
            std::thread::Builder::new().stack_size(STACK).spawn(move || {
                let _ = write_answers(&client, &answers);
                client.close();
            })?
        };
        let (mut next, mut place) = (first, 0);
        while let Some(line) = next {
            let bytes = match &line {
                Line::Whole(line) if line.starts_with(b"get ") => VALUE,
                Line::Whole(line) => room_for(line),
                Line::TooLong => room_for(b""),
            };
            if !client.enter(bytes) {
                break;
            }
            let answers = Answers { client: client.clone(), to: to.clone(), place, bytes };
            place += 1;
            match line {
                Line::Whole(line) => drop(self.events.send(Event::Line(line, answers))),
                Line::TooLong => answers.send(b"error the line is too long".to_vec()),
            }
            // If the connection breaks, what came before is still carried out.
            next = next_line(input, || client.is_active()).unwrap_or(None);
        }
        let _ = to.send(Answer::Last(place));
        drop(to);
        let _ = writer.join();
        Ok(())
    }
}

/// Writes the answers in the order of the lines, until the last one.
// rule: N4 v3
fn write_answers(client: &Client, answers: &Receiver<Answer>) -> io::Result<()> {
    let mut out = BufWriter::with_capacity(1 << 16, &client.stream);
    let (mut next, mut last) = (0, u64::MAX);
    let mut early = BTreeMap::new();
    while next < last {
        let answer = match answers.try_recv() {
            Ok(answer) => answer,
            Err(_) => {
                out.flush()?;
                match answers.recv() {
                    Ok(answer) => answer,
                    Err(_) => break,
                }
            }
        };
        match answer {
            Answer::To(place, text) => drop(early.insert(place, text)),
            Answer::Last(lines) => last = lines,
        }
        while let Some(text) = early.remove(&next) {
            out.write_all(&text)?;
            out.write_all(b"\n")?;
            next += 1;
            client.leave(room_for(&text));
        }
    }
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lines::parse;
    use testkit::Random;

    // rule: N8 v1
    #[test]
    fn who_is_quiet_long_enough() {
        let start = Instant::now();
        let state = |used, active| State { used, closed: false, active };
        assert_eq!(state(0, start).quiet_since(start + QUIET), Some(start));
        assert_eq!(state(1, start).quiet_since(start + QUIET), None, "it waits for an answer");
        let later = start + Duration::from_nanos(1);
        assert_eq!(state(0, later).quiet_since(start + QUIET), None);
        assert!(state(0, start).quiet_since(later + QUIET) < state(0, later).quiet_since(later + QUIET), "one is quiet for longer");
    }

    // rule: N4 v3, N8 v1
    #[test]
    fn lines_that_are_too_long_are_not_kept() {
        let long = vec![b'x'; LONGEST];
        let swap = [&b"swap "[..], &vec![b'x'; 1024 + 1 + 1_000_000 + 1 + 1_000_000]].concat();
        let text = [b"a\n\n", &long[..], b"\n", &long, b"x\n", &swap, b"\n", &swap, b"x\nb\nrest"].concat();
        let mut input = BufReader::with_capacity(1000, &text[..]);
        let mut next = || next_line(&mut input, || {}).unwrap();
        assert_eq!(next(), Some(Line::Whole(b"a".to_vec())));
        assert_eq!(next(), Some(Line::Whole(vec![])));
        assert_eq!(next(), Some(Line::Whole(long.clone())));
        assert_eq!(next(), Some(Line::TooLong));
        assert_eq!(next(), Some(Line::Whole(swap.clone())), "a swap has two values");
        assert_eq!(next(), Some(Line::TooLong));
        assert_eq!(next(), Some(Line::Whole(b"b".to_vec())));
        assert_eq!(next(), None, "a last line without a line feed isn't whole");
    }

    /// Whatever the pieces are in which a line comes, it is taken for the same as the whole line at once.
    // rule: N4 v3, S7 v2, N8 v1
    #[test]
    fn long_lines_with_a_time() {
        let line = |value: usize, end: &str| format!("put {} {}{end}", "k".repeat(1024), "v".repeat(value));
        let zeros = "0".repeat(LONGEST);
        let ends = [
            "", " ttl", " ttl ", " ttl 60", " ttl 1000000000", " ttl 1000000001", " ttl 0", " ttl 60s", " ttl 6 0", " ttl 00000000000000060",
            " ttl 60 ttl 60", " ttl x", "60",
        ];
        let mut lines: Vec<String> = [999_980, 999_995, 1_000_000, 1_000_001].iter().flat_map(|n| ends.map(|end| line(*n, end))).collect();
        for end in ["", "60", "1000000001", "99999999999999999999999", "s", "060", " ttl 60", " ", "6 0"] {
            lines.push(format!("put a 1 ttl {zeros}{end}"));
            lines.push(format!("put a 1 ttl 7{zeros}{end}"));
            lines.push(line(1_000_000, &format!(" ttl {zeros}{end}")));
            lines.push(format!("put a 1 ttl {}{end}", "0".repeat(LONGEST - 13)));
        }
        lines.extend(["del a ttl", "put a ttl", "put ttl", "put a 1 ttl", "xput a 1 ttl"].map(|begin| format!("{begin} {zeros}60")));
        lines.extend([999_996, 999_997].map(|n| format!("put a ttl {}", "0".repeat(n))));
        let mut right = 0;
        for piece in [1 << 16, 999, 1 << 21] {
            for line in &lines {
                let text = format!("{line}\nb\n");
                let mut input = BufReader::with_capacity(piece, text.as_bytes());
                let what = next_line(&mut input, || {}).unwrap().unwrap();
                let end = &line[line.len().saturating_sub(20)..];
                let taken = match &what {
                    Line::TooLong => None,
                    Line::Whole(line) => {
                        assert!(line.len() <= LONGEST + 10 + piece, "{} bytes were kept", line.len());
                        parse(line).ok()
                    }
                };
                assert!(taken == parse(line.as_bytes()).ok(), "{} bytes that end with {end:?}, in pieces of {piece}", line.len());
                right += usize::from(taken.is_some());
                assert_eq!(next_line(&mut input, || {}).unwrap(), Some(Line::Whole(b"b".to_vec())));
            }
        }
        assert!(right > 60, "only {right} lines were right");
    }

    /// Something for a line that has so many bytes.
    fn random_part(random: &mut Random, len: usize) -> Vec<u8> {
        let room = [LONGEST, 1_000_000, 1_000_000 + len, LONGEST + 40_000, LONGEST_SWAP][random.below(5) as usize];
        let many = (room + 12).saturating_sub(len + random.below(24) as usize);
        match random.below(12) {
            0 | 1 => vec![b'0'; many],
            2 => vec![b'v'; many],
            3 => vec![b'0'; random.below(20) as usize],
            n => [" ttl ", " ttl ", " ttl ", " ", "ttl", "5", "1000000000", "v"][n as usize - 4].as_bytes().to_vec(),
        }
    }

    /// A line at random, most often about as long as lines may be. It has the words and the signs on which it depends what it means.
    fn random_line(random: &mut Random) -> Vec<u8> {
        let begins = ["swap ", "del ", "get ", "putt ", ""];
        let mut line = begins.get(random.below(14) as usize).unwrap_or(&"put ").as_bytes().to_vec();
        line.extend(match random.below(6) {
            0 => vec![b'k'; 1023 + random.below(3) as usize],
            1 => b"ttl".to_vec(),
            2 => b"0".to_vec(),
            3 => vec![],
            _ => b"a".to_vec(),
        });
        line.extend(if random.one_in(5) { &b""[..] } else { b" " });
        let value = line.len();
        for _ in 0..random.below(9) {
            line.extend(random_part(random, line.len()));
        }
        // Few lines are right by chance, and hardly any with very many zeros.
        if random.one_in(4) {
            line.truncate(value + 999_999 + random.below(3) as usize);
            let zeros = [0, 3, 30_000, LONGEST][random.below(4) as usize];
            line.extend([b" ttl ", &vec![b'0'; zeros][..], [&b"60"[..], b"1000000000", b"1000000001"][random.below(3) as usize]].concat());
        }
        line
    }

    /// The same for lines that nobody thought of.
    // rule: N4 v3, N13 v2, S7 v2, N8 v1
    #[test]
    fn random_lines_mean_the_same_as_in_a_load() {
        let count = std::env::var("LINES").map_or(3000, |n| n.parse().unwrap());
        let (mut right, mut shorter, mut wrong) = (0, 0, 0);
        for seed in 0..count {
            let mut random = Random::new(seed);
            let line = random_line(&mut random);
            let piece = [1 << 16, 100 + random.below(3000) as usize, 1 << 22][random.below(3) as usize];
            let text = [&line[..], b"\nb\n"].concat();
            let mut input = BufReader::with_capacity(piece, &text[..]);
            let what = next_line(&mut input, || {}).unwrap().unwrap();
            assert_eq!(next_line(&mut input, || {}).unwrap(), Some(Line::Whole(b"b".to_vec())), "seed {seed}");
            let about = || format!("seed {seed}, {} bytes, `{}`", line.len(), String::from_utf8_lossy(&line[..line.len().min(30)]));
            let meant = parse(&line).ok();
            match what {
                Line::TooLong => {
                    let most = if line.starts_with(b"swap ") { LONGEST_SWAP } else { LONGEST };
                    assert!(meant.is_none() && line.len() > most, "it isn't too long: {}", about());
                    wrong += 1;
                }
                Line::Whole(kept) => {
                    assert!(parse(&kept).ok() == meant, "it is taken for something else: {}", about());
                    assert!(kept == line || line.starts_with(b"put ") && line.len() > LONGEST, "it isn't as it was: {}", about());
                    assert!(kept.len() <= LONGEST_SWAP.max(LONGEST + piece), "{} bytes were kept: {}", kept.len(), about());
                    shorter += usize::from(kept != line && meant.is_some());
                    right += usize::from(meant.is_some());
                }
            }
        }
        println!("{right} right lines, {shorter} of them with fewer zeros, and {wrong} that are too long");
        assert!(right * 10 > count as usize && shorter * 100 > count as usize && wrong * 10 > count as usize);
    }

    // rule: N8 v1, S7 v2
    #[test]
    fn zeros_without_an_end_are_not_kept() {
        let mut kept = 0;
        let mut time = Time::default();
        let mut line = b"put a 1 ttl ".to_vec();
        for _ in 0..5000 {
            assert!(time.add(&mut line, &[b'0'; 1 << 16]));
            kept = kept.max(line.len());
        }
        assert!(kept <= LONGEST + (1 << 16), "{kept} bytes");
        assert!(time.add(&mut line, b"60"));
        assert_eq!(line, b"put a 1 ttl 60");
        assert!(!time.add(&mut line, b"s"));
    }
}
