//! Any chain of calls against the slow and simple version.
#![no_main]

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use minikv::store::{Change, Store};
use reference::Reference;
use testkit::SimDisk;

#[derive(Arbitrary, Debug)]
enum Step {
    Put(Vec<u8>, Vec<u8>),
    Del(Vec<u8>),
    Compact,
    Reopen,
    Refresh,
}

// rule: S3 v1, S4 v1, S7 v1
fuzz_target!(|steps: Vec<Step>| {
    let disk = SimDisk::default();
    let mut store = Store::open(disk.clone()).unwrap();
    let mut reference = Reference::default();
    let fits = |key: &[u8]| (1..=1024).contains(&key.len());
    for step in steps {
        match step {
            Step::Put(k, v) => {
                let right = (fits(&k) && v.len() <= 1_000_000).then(|| reference.put(&k, &v));
                assert_eq!(store.write(&[Change::Put(k, v)]).ok(), right);
            }
            Step::Del(k) => {
                let right = fits(&k).then(|| reference.del(&k));
                assert_eq!(store.write(&[Change::Del(k)]).ok(), right);
            }
            Step::Compact => assert_eq!(store.compact().unwrap(), reference.number),
            Step::Reopen => store = Store::open(disk.clone()).unwrap(),
            Step::Refresh => store.refresh().unwrap(),
        }
    }
    let found: Vec<_> = store.keys().into_iter().map(|k| (store.get(&k).unwrap().unwrap(), k)).map(|(v, k)| (k, v)).collect();
    assert_eq!(found, reference.sorted());
});
