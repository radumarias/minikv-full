//! The commands that a person types.

use crate::folder::{is_there, lock, make, make_names_safe, Folder};
use crate::lines::{parse, Line, Lines};
use crate::store::{check, check_key, Change, Error, Store, DATA};
use std::ffi::OsStr;
use std::fmt;
use std::io::{self, BufWriter, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

const USAGE: &str = "type it like this: minikv <dir> put K V | del K | get K | scan | compact | load
K has 1 to 1024 bytes, V has 0 to 1,000,000 bytes, and `load` reads lines like `put K V`, `del K` and `compact`";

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

#[derive(Debug)]
enum Command {
    Write(Change),
    Get(Vec<u8>),
    Scan,
    Compact,
    Load,
}

// rule: S7 v1, S13 v1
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
        [b"put", key, value] => Command::Write(Change::Put(key.to_vec(), value.to_vec())),
        [b"del", key] => Command::Write(Change::Del(key.to_vec())),
        [b"get", key] => Command::Get(key.to_vec()),
        [b"scan"] => Command::Scan,
        [b"compact"] => Command::Compact,
        [b"load"] => Command::Load,
        _ => return None,
    })
}

// rule: S7 v1
fn check_command(command: &Command) -> Result<(), Stop> {
    match command {
        Command::Write(change) => Ok(check(change)?),
        Command::Get(key) => Ok(check_key(key)?),
        _ => Ok(()),
    }
}

/// Carries out what was typed and returns the exit code.
pub(crate) fn run(args: &[Vec<u8>], input: impl Read, out: impl Write) -> Result<u8, Stop> {
    let (dir, command) = understand(args)?;
    let mut out = BufWriter::with_capacity(1 << 16, out);
    let code = match command {
        Command::Get(key) => get(&dir, &key, &mut out),
        Command::Scan => scan(&dir, &mut out),
        Command::Load => load(&dir, input, &mut out),
        Command::Write(change) => write(&dir, &mut out, |store| store.write(&[change])),
        Command::Compact => write(&dir, &mut out, Store::compact),
    }?;
    out.flush().map_err(Stop::Answer)?;
    Ok(code)
}

/// The store as it is now, or nothing if there is no such folder. Nobody has to wait for what comes after this.
// rule: S1 v1, S8 v1, S9 v1
fn look(dir: &Path) -> Result<Option<Store<Folder>>, Stop> {
    if !is_there(dir).map_err(trouble)? {
        return Ok(None);
    }
    // Whatever is shown from here on has to stay, and that takes the names of the folders too.
    if dir.join(DATA).exists() {
        make_names_safe(dir).map_err(trouble)?;
    }
    let _lock = lock(dir).map_err(trouble)?;
    Ok(Some(Store::open(Folder::new(dir, false))?))
}

// rule: S4 v1
fn get(dir: &Path, key: &[u8], out: &mut impl Write) -> Result<u8, Stop> {
    let Some(store) = look(dir)? else { return Ok(1) };
    let Some(value) = store.get(key)? else { return Ok(1) };
    out.write_all(&value).and_then(|()| out.write_all(b"\n")).map_err(Stop::Answer)?;
    Ok(0)
}

// rule: S4 v1
fn scan(dir: &Path, out: &mut impl Write) -> Result<u8, Stop> {
    let Some(store) = look(dir)? else { return Ok(0) };
    for key in store.keys() {
        let value = store.get(&key)?.unwrap_or_default();
        for part in [&key[..], b"\t", &value, b"\n"] {
            out.write_all(part).map_err(Stop::Answer)?;
        }
    }
    Ok(0)
}

// rule: S1 v1, S9 v1
fn write(dir: &Path, out: &mut impl Write, step: impl FnOnce(&mut Store<Folder>) -> Result<u64, Error>) -> Result<u8, Stop> {
    make(dir).map_err(trouble)?;
    let number = {
        let _lock = lock(dir).map_err(trouble)?;
        step(&mut Store::open(Folder::new(dir, true))?)?
    };
    answer(out, &[number]).map_err(Stop::Answer)?;
    Ok(0)
}

/// Carries out the lines as they come. It holds the folder only while it writes, never while it waits or prints.
// rule: S5 v1, S9 v1
fn load(dir: &Path, input: impl Read, out: &mut impl Write) -> Result<u8, Stop> {
    make(dir).map_err(trouble)?;
    let mut store = {
        let _lock = lock(dir).map_err(trouble)?;
        Store::open(Folder::new(dir, true))?
    };
    let mut lines = Lines::new(input);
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

fn answer(out: &mut impl Write, numbers: &[u64]) -> io::Result<()> {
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
// rule: S5 v1, S9 v1, S10 v1
fn carry_out(dir: &Path, store: &mut Store<Folder>, lines: Vec<Line>, numbers: &mut Vec<u64>) -> Result<(), Stop> {
    if lines.is_empty() {
        return Ok(());
    }
    let _lock = lock(dir).map_err(trouble)?;
    store.refresh()?;
    let mut changes = vec![];
    for line in lines {
        match line {
            Line::Write(change) => changes.push(change),
            Line::Compact => {
                add(store, &mut changes, numbers)?;
                numbers.push(store.compact()?);
            }
        }
    }
    add(store, &mut changes, numbers)
}

fn add(store: &mut Store<Folder>, changes: &mut Vec<Change>, numbers: &mut Vec<u64>) -> Result<(), Stop> {
    let last = store.write(changes)?;
    numbers.extend(last - changes.len() as u64 + 1..=last);
    changes.clear();
    Ok(())
}
