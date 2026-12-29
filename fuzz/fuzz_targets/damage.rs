//! A file that is anything at all, or a right one with some bytes changed. The store says the right thing or refuses.
#![no_main]

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use minikv::store::{Change, Error, Store};
use testkit::SimDisk;

#[derive(Arbitrary, Debug)]
struct Input {
    /// In place of the whole file.
    anything: Option<Vec<u8>>,
    writes: u8,
    compact: bool,
    changed: Vec<(u16, u8)>,
    cut: Option<u16>,
}

// rule: S11 v1
fuzz_target!(|input: Input| {
    let disk = SimDisk::default();
    let mut store = Store::open(disk.clone()).unwrap();
    for n in 0..=input.writes % 6 {
        store.write(&[Change::Put(vec![b'a' + n % 3], vec![n; usize::from(n) * 7]), Change::Del(vec![b'b'])]).unwrap();
    }
    if input.compact {
        store.compact().unwrap();
    }
    let right: Vec<_> = store.keys().into_iter().map(|k| store.get(&k).unwrap()).collect();
    let mut bytes = input.anything.unwrap_or_else(|| disk.bytes("minikv.data").unwrap());
    for (at, to) in input.changed {
        let at = usize::from(at);
        if at < bytes.len() {
            bytes[at] = to;
        }
    }
    bytes.truncate(input.cut.map_or(usize::MAX, usize::from));
    disk.damage("minikv.data", Some(bytes));
    match Store::open(disk) {
        Ok(found) => {
            let values: Vec<_> = found.keys().into_iter().map(|k| found.get(&k).unwrap()).collect();
            assert_eq!((found.number(), found.keys(), values), (store.number(), store.keys(), right));
        }
        Err(e) => assert!(matches!(e, Error::Damaged(_))),
    }
});
