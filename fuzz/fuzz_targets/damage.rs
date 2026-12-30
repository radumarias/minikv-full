//! A file that is anything at all, or a right one with some bytes changed. The store says the right thing or refuses.
#![no_main]

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use minikv::store::{Change, Error, Store, Write};
use testkit::SimDisk;

#[derive(Arbitrary, Debug)]
struct Input {
    /// In place of the whole file.
    anything: Option<Vec<u8>>,
    writes: u8,
    timed: bool,
    compact: bool,
    changed: Vec<(u16, u8)>,
    cut: Option<u16>,
}

// rule: S11 v2, S21 v1
fuzz_target!(|input: Input| {
    let disk = SimDisk::default();
    let mut store = Store::open(disk.clone()).unwrap();
    for n in 0..=input.writes % 6 {
        store.write(&[Change::Put(vec![b'a' + n % 3], vec![n; usize::from(n) * 7]), Change::Del(vec![b'b'])]).unwrap();
    }
    if input.timed {
        store.write_timed(&[Write::PutFor(b"a".to_vec(), b"for a while".to_vec(), 1), Write::PutFor(b"t".to_vec(), vec![7; 9], 2)]).unwrap();
        store.write_batch(&[Write::PutFor(b"t".to_vec(), vec![8; 5], 2), Write::Plain(Change::Del(b"c".to_vec()))]).unwrap();
        disk.wait(1000);
        store.refresh().unwrap();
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
    match Store::open(disk.clone()) {
        Ok(found) => {
            let values: Vec<_> = found.keys().into_iter().map(|k| found.get(&k).unwrap()).collect();
            assert_eq!((found.number(), found.keys(), values), (store.number(), store.keys(), right));
        }
        Err(e) => {
            assert!(matches!(e, Error::Damaged(_)));
            // Whatever the file is, a repair refuses or leaves one that works.
            if let Ok((mut repaired, lost)) = Store::repair(disk) {
                assert!(lost.is_some());
                let number = repaired.number();
                assert_eq!(repaired.write(&[Change::Del(b"x".to_vec())]).unwrap(), number + 1);
            }
        }
    }
});
