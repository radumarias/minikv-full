//! Long simulations: `dst store <first seed> <how many>` and `dst nodes <first seed> <how many>`.

use std::process::exit;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use testkit::{group_story, story, story_of_large_values, GroupTold, Told};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let numbers: Vec<u64> = args.iter().skip(1).filter_map(|a| a.parse().ok()).collect();
    match (args.first().map(String::as_str), &numbers[..]) {
        (Some("store"), [first, count]) => store(*first, *count),
        (Some("nodes"), [first, count]) => nodes(*first, *count),
        _ => {
            eprintln!("usage: dst store|nodes <first seed> <how many>");
            exit(2);
        }
    }
}

fn store(first: u64, count: u64) {
    let mut all = Told::default();
    // The large ones take some hundred times as long, so there are fewer of them.
    let large = (first..first + count / 200).map(|seed| (seed, story_of_large_values(seed)));
    for (seed, told) in (first..first + count).map(|seed| (seed, story(seed))).chain(large) {
        match told {
            Ok(told) => {
                all.writes += told.writes;
                all.kills += told.kills;
                all.errors += told.errors;
                all.power_losses += told.power_losses;
            }
            Err(what) => {
                eprintln!("seed {seed}: the store {what}");
                exit(1);
            }
        }
    }
    println!("{count} stories: {all:?}");
}

/// The same for groups of nodes, on all processors.
fn nodes(first: u64, count: u64) {
    let (next, wrong) = (AtomicU64::new(first), AtomicBool::new(false));
    let some = || {
        let mut all = GroupTold::default();
        while !wrong.load(SeqCst) {
            let seed = next.fetch_add(1, SeqCst);
            if seed >= first + count {
                break;
            }
            match group_story(seed) {
                Ok(told) => all.add(told),
                Err(what) => {
                    eprintln!("seed {seed}: {what}");
                    wrong.store(true, SeqCst);
                }
            }
        }
        all
    };
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut all = GroupTold::default();
    std::thread::scope(|scope| {
        let started: Vec<_> = (0..threads).map(|_| scope.spawn(some)).collect();
        started.into_iter().for_each(|thread| all.add(thread.join().expect("a story stopped")));
    });
    if wrong.into_inner() {
        exit(1);
    }
    println!("{count} stories: {all:?}");
}
