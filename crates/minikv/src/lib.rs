//! A small store for keys and values on the disk. The contract is `human/contracts/store.md`, and
//! `docs/ARCHITECTURE.md` shows how the parts fit together.

mod checksum;
mod commands;
mod connections;
mod copying;
mod folder;
mod index;
mod layout;
mod lines;
mod network;
mod reading;
mod repairing;
mod target;
pub mod nodes;
pub mod store;

use std::io::Write;
use std::os::unix::ffi::OsStringExt;

/// The program: takes what was typed, and returns the exit code. Messages go to stderr and nowhere else.
// rule: S13 v2
pub fn main() -> std::process::ExitCode {
    let args: Vec<Vec<u8>> = std::env::args_os().skip(1).map(OsStringExt::into_vec).collect();
    let code = commands::run(&args, std::io::stdin().lock(), std::io::stdout().lock()).unwrap_or_else(|stop| {
        // If stderr is closed too, there is nobody left to tell.
        let _ = writeln!(std::io::stderr(), "minikv: {stop}");
        stop.code()
    });
    code.into()
}
