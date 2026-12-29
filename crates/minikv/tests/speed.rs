//! A hundred thousand keys. The limits are for the release build, and this one is slower.

mod program;
use program::*;
use std::time::{Duration, Instant};

// rule: S10 v1
#[test]
fn a_hundred_thousand_keys() {
    let dir = tempfile::tempdir().unwrap();
    let text: String = (0..100_000u64).map(|n| format!("put key-{:016} {n:0100}\n", n.wrapping_mul(7919) % 100_000)).collect();
    let start = Instant::now();
    assert_eq!(load(dir.path(), text.as_bytes()), (oks(1..100_001), 0));
    assert!(start.elapsed() < Duration::from_secs(300), "load took {:?}", start.elapsed());
    for line in ["get key-0000000000050000", "put new 1", "del new", "scan", "compact", "scan"] {
        let start = Instant::now();
        let (out, code) = say(dir.path(), line);
        assert!(start.elapsed() < Duration::from_secs(5), "{line} took {:?}", start.elapsed());
        assert_eq!(code, 0);
        assert!(line != "scan" || out.lines().count() == 100_000);
    }
}
