//! Long simulations: `dst store <first seed> <how many>`.

use std::process::exit;
use testkit::{story, story_of_large_values, Told};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let numbers: Vec<u64> = args.iter().skip(1).filter_map(|a| a.parse().ok()).collect();
    let (Some("store"), [first, count]) = (args.first().map(String::as_str), &numbers[..]) else {
        eprintln!("usage: dst store <first seed> <how many>");
        exit(2);
    };
    let mut all = Told::default();
    // The large ones take some hundred times as long, so there are fewer of them.
    let large = (*first..first + count / 200).map(|seed| (seed, story_of_large_values(seed)));
    for (seed, told) in (*first..first + count).map(|seed| (seed, story(seed))).chain(large) {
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
