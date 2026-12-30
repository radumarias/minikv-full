//! The commands that a person types.

use crate::folder::{is_there, lock, make, make_names_safe, Folder};
use crate::lines::{limit, parse, seconds, Line, Lines};
use crate::network::{hold, is_of_node, of_node, run as run_node, NODE};
use crate::nodes::{Known, MAX_NODES};
use crate::store::{check_key, check_value, check_write, Change, Error, Store, Write, DATA};
use crate::target::{check as check_target, Target};
use std::ffi::OsStr;
use std::fmt;
use std::io::{self, BufWriter, Read, Write as Output};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

const USAGE: &str = "type it like this: minikv <dir> put K V [ttl SECONDS] | swap K OLD NEW | del K | get K | scan [after KEY] [limit N] | count [PREFIX] | compact | repair | backup FOLDER | load | batch | node ID ADDR,ADDR,...
K has 1 to 1024 bytes, V, OLD and NEW have 0 to 1,000,000 bytes, SECONDS is a whole number from 1 to 1000000000, N one from 1 on, and `load` reads lines like `put K V`, `put K V ttl SECONDS`, `del K` and `compact`. `batch` reads the same but `compact`, and carries out all of them or none. `repair` brings a damaged store back to the last write before the damage. `backup` makes FOLDER, a copy of the store. `count` prints how many keys there are, or how many begin with PREFIX. `node` runs one node of a group: \
each ADDR is host:port, there are at most 7, and ID is the place of this node in the list, counted from 0";

/// A batch with more lines or more bytes is refused, so that a mistake in a script can't fill the memory.
const MOST_LINES: usize = 100_000;
const MOST_BYTES: usize = 100_000_000;

/// Why the program stops.
#[derive(Debug)]
pub(crate) enum Stop {
    Typed(String),
    Store(Error),
    Answer(io::Error),
}

impl Stop {
    pub(crate) fn code(&self) -> u8 {
        match self {
            Stop::Typed(_) | Stop::Store(Error::Limit(_)) => 2,
            Stop::Store(_) | Stop::Answer(_) => 3,
        }
    }
}

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Stop::Typed(what) => f.write_str(what),
            Stop::Store(e) => write!(f, "{e}"),
            Stop::Answer(e) => write!(f, "the answer can't be written: {e}"),
        }
    }
}

impl From<Error> for Stop {
    fn from(e: Error) -> Self {
        Stop::Store(e)
    }
}

fn trouble(e: io::Error) -> Stop {
    Stop::Store(Error::Io(e))
}

/// Store the new value under this key if it has the old one.
#[derive(Debug)]
struct Swap {
    key: Vec<u8>,
    old: Vec<u8>,
    new: Vec<u8>,
}

/// Which lines of a `scan` somebody wants.
#[derive(Debug)]
struct Part {
    /// Only keys behind this one.
    after: Option<Vec<u8>>,
    most: usize,
}

/// What changes nothing.
#[derive(Debug)]
enum Question {
    Get(Vec<u8>),
    Scan(Part),
    /// What the keys have to begin with.
    Count(Vec<u8>),
}

#[derive(Debug)]
enum Command {
    Write(Write),
    Swap(Swap),
    Look(Question),
    Compact,
    Repair,
    Backup(PathBuf),
    Load,
    Batch,
    /// The ID and the list, or what is wrong with them.
    Node(Result<(usize, Vec<String>), &'static str>),
}

// rule: S7 v2, S13 v2
fn understand(args: &[Vec<u8>]) -> Result<(PathBuf, Command), Stop> {
    let words: Vec<&[u8]> = args.iter().map(Vec::as_slice).collect();
    let what = match &words[..] {
        [b"", ..] => "the name of the folder is empty",
        [dir, words @ ..] => match command(words) {
            Some(command) => return check_command(&command).map(|()| (PathBuf::from(OsStr::from_bytes(dir)), command)),
            None => "that is no command",
        },
        [] => "the folder and the command are missing",
    };
    Err(Stop::Typed(format!("{what}\n{USAGE}")))
}

fn command(words: &[&[u8]]) -> Option<Command> {
    Some(match words {
        [b"put" | b"del", ..] => Command::Write(simple_write(words)?),
        [b"swap", key, old, new] => Command::Swap(Swap { key: key.to_vec(), old: old.to_vec(), new: new.to_vec() }),
        [b"get" | b"scan" | b"count", ..] => Command::Look(question(words)?),
        [b"backup", to] => Command::Backup(PathBuf::from(OsStr::from_bytes(to))),
        [b"node", id, list] => Command::Node(which_node(id, list)),
        [word] => return one_word(word),
        _ => return None,
    })
}

fn one_word(word: &[u8]) -> Option<Command> {
    Some(match word {
        b"compact" => Command::Compact,
        b"repair" => Command::Repair,
        b"load" => Command::Load,
        b"batch" => Command::Batch,
        _ => return None,
    })
}

fn question(words: &[&[u8]]) -> Option<Question> {
    Some(match words {
        [b"get", key] => Question::Get(key.to_vec()),
        [b"scan", words @ ..] => Question::Scan(which_part(words)?),
        [b"count"] => Question::Count(vec![]),
        [b"count", prefix] => Question::Count(prefix.to_vec()),
        _ => return None,
    })
}

// rule: S27 v1
fn which_part(words: &[&[u8]]) -> Option<Part> {
    let (after, words) = match words {
        [b"after", key, words @ ..] => (Some(key.to_vec()), words),
        _ => (None, words),
    };
    let most = match words {
        [] => usize::MAX,
        [b"limit", digits] => limit(digits)?,
        _ => return None,
    };
    Some(Part { after, most })
}

fn simple_write(words: &[&[u8]]) -> Option<Write> {
    match words {
        [b"put", key, value] => Some(Write::Plain(Change::Put(key.to_vec(), value.to_vec()))),
        [b"put", key, value, b"ttl", digits] => Some(Write::PutFor(key.to_vec(), value.to_vec(), seconds(digits))),
        [b"del", key] => Some(Write::Plain(Change::Del(key.to_vec()))),
        _ => None,
    }
}

// rule: S7 v2
fn check_command(command: &Command) -> Result<(), Stop> {
    match command {
        Command::Write(what) => Ok(check_write(what)?),
        Command::Swap(Swap { key, old, new }) => Ok(check_key(key).and_then(|()| check_value(old)).and_then(|()| check_value(new))?),
        Command::Look(Question::Get(key) | Question::Scan(Part { after: Some(key), .. })) => Ok(check_key(key)?),
        Command::Backup(to) if to.as_os_str().is_empty() => Err(Stop::Typed(format!("the name of the folder for the copy is empty\n{USAGE}"))),
        Command::Node(Err(what)) => Err(Stop::Typed(format!("{what}\n{USAGE}"))),
        _ => Ok(()),
    }
}

// rule: N10 v1
fn which_node(id: &[u8], list: &[u8]) -> Result<(usize, Vec<String>), &'static str> {
    let list: Vec<&str> = std::str::from_utf8(list).map_err(|_| "the list of addresses isn't text")?.split(',').collect();
    if list.len() > MAX_NODES {
        return Err("a group has at most 7 nodes");
    }
    if !list.iter().all(|address| is_address(address)) {
        return Err("an address is host:port, with a port from 1 to 65535");
    }
    if (1..list.len()).any(|n| list[..n].contains(&list[n])) {
        return Err("the same address is in the list twice");
    }
    let digits = std::str::from_utf8(id).ok().filter(|id| id.bytes().all(|b| b.is_ascii_digit()));
    let id = digits.and_then(|id| id.parse().ok()).filter(|id| *id < list.len());
    let id = id.ok_or("ID is the place of this node in the list, counted from 0, in digits")?;
    Ok((id, list.into_iter().map(String::from).collect()))
}

// rule: N10 v1
fn is_address(text: &str) -> bool {
    let Some((host, port)) = text.rsplit_once(':') else { return false };
    let host = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')).unwrap_or(if host.contains(':') { "" } else { host });
    let is_port = port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok_and(|p| p > 0);
    is_port && !host.is_empty() && !host.contains(|c: char| c.is_whitespace() || c.is_control())
}

/// Carries out what was typed and returns the exit code.
pub(crate) fn run(args: &[Vec<u8>], input: impl Read, out: impl Output) -> Result<u8, Stop> {
    let (dir, command) = understand(args)?;
    let mut out = BufWriter::with_capacity(1 << 16, out);
    let code = carry_out_command(&dir, command, input, &mut out)?;
    out.flush().map_err(Stop::Answer)?;
    Ok(code)
}

fn carry_out_command(dir: &Path, command: Command, input: impl Read, out: &mut impl Output) -> Result<u8, Stop> {
    match command {
        Command::Look(question) => reply(dir, question, out),
        Command::Load => load(dir, input, out),
        Command::Write(what) => write(dir, out, |store| store.write_timed(&[what])),
        Command::Swap(what) => swap(dir, &what, out),
        Command::Compact => write(dir, out, Store::compact),
        Command::Repair => repair(dir, out),
        Command::Backup(to) => backup(dir, &to, out),
        Command::Batch => batch(dir, input, out),
        Command::Node(node) => {
            // What is wrong was told already.
            node.map_or(Ok(2), |(id, list)| run_node(dir, id, list).map(|()| 0).map_err(Stop::Store))
        }
    }
}

fn reply(dir: &Path, question: Question, out: &mut impl Output) -> Result<u8, Stop> {
    match question {
        Question::Get(key) => get(dir, &key, out),
        Question::Scan(part) => scan(dir, &part, out),
        Question::Count(prefix) => count(dir, &prefix, out),
    }
}

/// What `get`, `scan` and `count` look at.
enum Seen {
    Store(Box<Store<Folder>>),
    Node(Box<Known<Folder>>),
}

impl Seen {
    fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>, Error> {
        match self {
            Seen::Store(store) => store.get(key),
            Seen::Node(node) => node.get(key).map_err(of_node),
        }
    }

    fn keys(&self) -> Vec<Vec<u8>> {
        match self {
            Seen::Store(store) => store.keys(),
            Seen::Node(node) => node.keys(),
        }
    }

    // rule: S23 v1, N9 v5
    fn backup(&self, to: Folder) -> Result<u64, Error> {
        match self {
            Seen::Store(store) => store.backup(to),
            Seen::Node(node) => node.backup(to).map_err(of_node),
        }
    }

    /// The file with everything in it, or nothing if the folder holds no store.
    fn data(&self) -> Option<&'static str> {
        match self {
            Seen::Store(store) => store.is_there().then_some(DATA),
            Seen::Node(_) => Some(NODE),
        }
    }
}

/// What a node that was stopped knows. The folder is locked.
// rule: N9 v5
fn look_at_node(dir: &Path) -> Result<Seen, Stop> {
    // Only as long as it reads. Afterwards everything that it still needs is in a file that is open.
    let _held = match hold(dir, false) {
        // It was killed before it had done anything.
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        other => Some(other.map_err(trouble)?),
    };
    let known = Known::open(Folder::of_node(dir, false)).map_err(of_node)?;
    if known.has_newer().map_err(of_node)? {
        let what = "this node has newer writes of which it doesn't know whether they count, and they are left out";
        // If nobody can read it, the answer is right all the same.
        let _ = writeln!(io::stderr(), "minikv: {what}");
    }
    Ok(Seen::Node(Box::new(known)))
}

/// A folder that belongs to a node is no store for anybody else. The folder is locked.
// rule: N9 v5
fn to_write(dir: &Path) -> Result<Folder, Stop> {
    if is_of_node(dir) {
        let what = format!("the folder {} belongs to a node, and only the node writes there", dir.display());
        return Err(trouble(io::Error::other(what)));
    }
    Ok(Folder::new(dir, true))
}

fn open_to_write(dir: &Path) -> Result<Store<Folder>, Stop> {
    Ok(Store::open(to_write(dir)?)?)
}

/// The store as it is now, or nothing if there is no such folder. Nobody has to wait for what comes after this.
// rule: S1 v3, S8 v1, S9 v1
fn look(dir: &Path) -> Result<Option<Seen>, Stop> {
    if !is_there(dir).map_err(trouble)? {
        return Ok(None);
    }
    // Whatever is shown from here on has to stay, and that takes the names of the folders too.
    let of_node = is_of_node(dir);
    if of_node || dir.join(DATA).exists() {
        make_names_safe(dir).map_err(trouble)?;
    }
    let _lock = lock(dir).map_err(trouble)?;
    // Again, because a node may have begun just now.
    if of_node || is_of_node(dir) {
        return look_at_node(dir).map(Some);
    }
    Ok(Some(Seen::Store(Box::new(Store::open(Folder::new(dir, false))?))))
}

// rule: S4 v2
fn get(dir: &Path, key: &[u8], out: &mut impl Output) -> Result<u8, Stop> {
    let Some(store) = look(dir)? else { return Ok(1) };
    let Some(value) = store.get(key)? else { return Ok(1) };
    out.write_all(&value).and_then(|()| out.write_all(b"\n")).map_err(Stop::Answer)?;
    Ok(0)
}

// rule: S26 v1, S8 v1
fn count(dir: &Path, prefix: &[u8], out: &mut impl Output) -> Result<u8, Stop> {
    let keys = look(dir)?.map(|store| store.keys()).unwrap_or_default();
    let count = keys.iter().filter(|key| key.starts_with(prefix)).count();
    writeln!(out, "{count}").map_err(Stop::Answer)?;
    Ok(0)
}

// rule: S4 v2, S27 v1
fn scan(dir: &Path, part: &Part, out: &mut impl Output) -> Result<u8, Stop> {
    let Some(store) = look(dir)? else { return Ok(0) };
    let keys = store.keys();
    // They are sorted.
    let first = part.after.as_ref().map_or(0, |after| keys.partition_point(|key| key <= after));
    for key in keys[first..].iter().take(part.most) {
        let value = store.get(key)?.unwrap_or_default();
        for bytes in [&key[..], b"\t", &value, b"\n"] {
            out.write_all(bytes).map_err(Stop::Answer)?;
        }
    }
    Ok(0)
}

// rule: S1 v3, S9 v1
fn write(dir: &Path, out: &mut impl Output, step: impl FnOnce(&mut Store<Folder>) -> Result<u64, Error>) -> Result<u8, Stop> {
    make(dir).map_err(trouble)?;
    let number = {
        let _lock = lock(dir).map_err(trouble)?;
        step(&mut open_to_write(dir)?)?
    };
    answer(out, &[number]).map_err(Stop::Answer)?;
    Ok(0)
}

/// Holds the store only as long as it looks at it. What it copies stays in the file that it has open, whatever others write.
// rule: S23 v1, S24 v1, S9 v1
fn backup(dir: &Path, to: &Path, out: &mut impl Output) -> Result<u8, Stop> {
    let store = look(dir)?;
    let Some((store, data)) = store.as_ref().and_then(|store| Some((store, dir.join(store.data()?)))) else {
        return Err(trouble(io::Error::new(io::ErrorKind::NotFound, format!("there is no store in {}", dir.display()))));
    };
    check_target(dir, to).map_err(trouble)?;
    let target = Target::begin(to).map_err(trouble)?;
    let copied = store.backup(Folder::new(&target.path, true)).and_then(|number| Ok(target.finish(&data).map(|()| number)?));
    let number = copied.inspect_err(|_| target.give_up())?;
    answer(out, &[number]).map_err(Stop::Answer)?;
    Ok(0)
}

/// Makes no folder: without one there is nothing to repair.
// rule: S21 v1, S22 v1, S9 v1
fn repair(dir: &Path, out: &mut impl Output) -> Result<u8, Stop> {
    if !is_there(dir).map_err(trouble)? {
        return Err(trouble(io::Error::new(io::ErrorKind::NotFound, format!("there is no folder {}", dir.display()))));
    }
    make_names_safe(dir).map_err(trouble)?;
    let (number, lost) = {
        let _lock = lock(dir).map_err(trouble)?;
        let (store, lost) = Store::repair(to_write(dir)?)?;
        (store.number(), lost)
    };
    if let Some(lost) = lost {
        // Before the answer, so that nobody has the one without the other. If nobody can read it, it is repaired all the same.
        let _ = writeln!(io::stderr(), "minikv: {lost}");
    }
    answer(out, &[number]).map_err(Stop::Answer)?;
    Ok(0)
}

/// Nobody else gets between the look and the write, because the folder is locked. Without a folder there is no old value, and none is
/// made.
// rule: S20 v1, S9 v1, S8 v1
fn swap(dir: &Path, Swap { key, old, new }: &Swap, out: &mut impl Output) -> Result<u8, Stop> {
    let number = if is_there(dir).map_err(trouble)? {
        // Also for a `no`, because it shows that another value is there, and that has to stay. Without a file there is none.
        if dir.join(DATA).exists() {
            make_names_safe(dir).map_err(trouble)?;
        }
        let _lock = lock(dir).map_err(trouble)?;
        open_to_write(dir)?.swap(key, old, new)?
    } else {
        None
    };
    match number {
        Some(number) => answer(out, &[number]).map(|()| 0),
        None => writeln!(out, "no").map(|()| 1),
    }
    .map_err(Stop::Answer)
}

/// Carries out the lines as they come. It holds the folder only while it writes, never while it waits or prints.
// rule: S5 v2, S9 v1
fn load(dir: &Path, input: impl Read, out: &mut impl Output) -> Result<u8, Stop> {
    make(dir).map_err(trouble)?;
    let mut store = {
        let _lock = lock(dir).map_err(trouble)?;
        open_to_write(dir)?
    };
    let mut lines = Lines::new(input, usize::MAX);
    let mut done = 0;
    while let Some(texts) = lines.next().map_err(trouble)? {
        let (right, wrong) = up_to_the_first_wrong(&texts);
        let mut numbers = vec![];
        let carried_out = carry_out(dir, &mut store, right, &mut numbers);
        // What was done is answered, also if something after it failed.
        answer(out, &numbers).map_err(Stop::Answer)?;
        carried_out?;
        done += numbers.len();
        if let Some(what) = wrong {
            return Err(Stop::Typed(format!("line {} is wrong: {what}. It and all after it were not carried out", done + 1)));
        }
    }
    Ok(0)
}

// rule: S16 v1, S17 v1
fn batch(dir: &Path, input: impl Read, out: &mut impl Output) -> Result<u8, Stop> {
    let writes = read_batch(input)?;
    write(dir, out, |store| store.write_batch(&writes))
}

/// All lines of a batch, once stdin has ended. Nobody has to wait for that.
// rule: S17 v1
fn read_batch(input: impl Read) -> Result<Vec<Write>, Stop> {
    let mut lines = Lines::new(input, MOST_BYTES);
    let mut writes = vec![];
    let wrong = |number, what| Stop::Typed(format!("line {number} is wrong: {what}. Nothing was carried out"));
    while let Some(texts) = lines.next().map_err(trouble)? {
        for text in &texts {
            let number = writes.len() + 1;
            writes.push(line_of_batch(text, number).map_err(|what| wrong(number, what))?);
        }
        if lines.are_too_many() {
            return Err(wrong(writes.len(), "a batch has at most 100,000,000 bytes"));
        }
    }
    Ok(writes)
}

// rule: S17 v1
fn line_of_batch(text: &[u8], number: usize) -> Result<Write, &'static str> {
    match parse(text)? {
        _ if number > MOST_LINES => Err("a batch has at most 100,000 lines"),
        Line::Write(write) => Ok(write),
        Line::Compact => Err("`compact` can't be part of a batch"),
    }
}

fn answer(out: &mut impl Output, numbers: &[u64]) -> io::Result<()> {
    numbers.iter().try_for_each(|number| writeln!(out, "ok {number}"))?;
    out.flush()
}

fn up_to_the_first_wrong(texts: &[Vec<u8>]) -> (Vec<Line>, Option<&'static str>) {
    let mut right = vec![];
    for text in texts {
        match parse(text) {
            Ok(line) => right.push(line),
            Err(what) => return (right, Some(what)),
        }
    }
    (right, None)
}

/// Writes that stand together become safe together, so that many lines don't take many times as long as one.
// rule: S5 v2, S9 v1, S10 v1
fn carry_out(dir: &Path, store: &mut Store<Folder>, lines: Vec<Line>, numbers: &mut Vec<u64>) -> Result<(), Stop> {
    if lines.is_empty() {
        return Ok(());
    }
    let _lock = lock(dir).map_err(trouble)?;
    store.refresh()?;
    let mut writes = vec![];
    for line in lines {
        match line {
            Line::Write(write) => writes.push(write),
            Line::Compact => {
                add(store, &mut writes, numbers)?;
                numbers.push(store.compact()?);
            }
        }
    }
    add(store, &mut writes, numbers)
}

fn add(store: &mut Store<Folder>, writes: &mut Vec<Write>, numbers: &mut Vec<u64>) -> Result<(), Stop> {
    let last = store.write_timed(writes)?;
    numbers.extend(last - writes.len() as u64 + 1..=last);
    writes.clear();
    Ok(())
}
