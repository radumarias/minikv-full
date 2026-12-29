//! Long simulations: `dst store <first seed> <how many>`.

use std::process::exit;
use testkit::{story, Told};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let numbers: Vec<u64> = args.iter().skip(1).filter_map(|a| a.parse().ok()).collect();
    let (Some("store"), [first, count]) = (args.first().map(String::as_str), &numbers[..]) else {
        eprintln!("usage: dst store <first seed> <how many>");
        exit(2);
    };
    let mut all = Told::default();
    for seed in *first..first + count {
        match story(seed) {
            Ok(told) => {
                all.writes += told.writes;
                all.kills += told.kills;
                all.errors += told.errors;
                all.power_losses += told.power_losses;
                all.doubts += told.doubts;
            }
            Err(what) => {
                eprintln!("seed {seed}: the store {what}");
                exit(1);
            }
        }
    }
    println!("{count} stories: {all:?}");
    if all.doubts * 1000 > all.errors {
        eprintln!("the store said \"damaged\" too often after an error of the disk");
        exit(1);
    }
}
