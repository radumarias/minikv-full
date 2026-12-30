//! Runs the real program for the tests that see it from outside.
#![allow(dead_code)]

use std::ffi::OsStr;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};

pub const EXE: &str = env!("CARGO_BIN_EXE_minikv");

pub fn command(dir: &Path, args: &[&[u8]]) -> Command {
    let mut c = Command::new(EXE);
    c.arg(dir).args(args.iter().map(|a| OsStr::from_bytes(a)));
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    c
}

/// What a command printed, and its exit code. With 0 or 1 stderr has to be empty, and otherwise there has to be a message.
pub fn answer(out: Output) -> (Vec<u8>, i32) {
    let code = out.status.code().expect("the program was killed");
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(code < 2, said.is_empty(), "exit code {code} and on stderr: {said}");
    (out.stdout, code)
}

pub fn raw(dir: &Path, args: &[&[u8]]) -> (Vec<u8>, i32) {
    answer(command(dir, args).output().unwrap())
}

/// The same for text: `say(dir, "put milk 2")`, split at the spaces.
pub fn say(dir: &Path, text: &str) -> (String, i32) {
    let args: Vec<&[u8]> = text.split(' ').map(str::as_bytes).collect();
    let (out, code) = raw(dir, &args);
    (String::from_utf8(out).unwrap(), code)
}

pub fn start_load(dir: &Path) -> Child {
    start(dir, "load")
}

/// Starts a command that reads stdin.
pub fn start(dir: &Path, what: &str) -> Child {
    command(dir, &[what.as_bytes()]).stdin(Stdio::piped()).spawn().unwrap()
}

pub fn load(dir: &Path, text: &[u8]) -> (Vec<u8>, i32) {
    answer(feed(start_load(dir), text))
}

pub fn batch(dir: &Path, text: &[u8]) -> (Vec<u8>, i32) {
    answer(feed(start(dir, "batch"), text))
}

/// Gives this text to a program that was started, and waits for its end.
pub fn feed(mut child: Child, text: &[u8]) -> Output {
    let mut stdin = child.stdin.take().unwrap();
    let text = text.to_vec();
    // The program may stop early, and then nobody reads the rest.
    let writer = std::thread::spawn(move || drop(stdin.write_all(&text)));
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap();
    out
}

/// Every file in the folder with its bytes.
pub fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let Ok(entries) = std::fs::read_dir(dir) else { return vec![] };
    let mut all: Vec<_> = entries
        .map(|e| e.unwrap())
        .map(|e| (e.file_name().into_string().unwrap(), std::fs::read(e.path()).unwrap()))
        .collect();
    all.sort();
    all
}

pub fn oks(numbers: impl Iterator<Item = u64>) -> Vec<u8> {
    numbers.map(|n| format!("ok {n}\n")).collect::<String>().into_bytes()
}
