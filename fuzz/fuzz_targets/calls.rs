//! Any chain of calls against the slow and simple version.
#![no_main]

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use minikv::store::{Change, Store, Write};
use reference::Reference;
use testkit::SimDisk;

#[derive(Arbitrary, Debug)]
enum Step {
    Put(Vec<u8>, Vec<u8>),
    PutFor(Vec<u8>, Vec<u8>, u32),
    Batch(Vec<(Vec<u8>, Vec<u8>)>),
    /// The key, the new value, and the old one if it isn't the one that is there.
    Swap(Vec<u8>, Vec<u8>, Option<Vec<u8>>),
    Wait(u16),
    Del(Vec<u8>),
    Compact,
    Reopen,
    Refresh,
}

// rule: S3 v2, S4 v2, S7 v2, S14 v1, S16 v1, S20 v1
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
            Step::PutFor(k, v, seconds) => {
                let seconds = u64::from(seconds) % 1_000_000_010;
                let right = (fits(&k) && (1..=1_000_000_000).contains(&seconds)).then(|| reference.put_for(&k, &v, seconds));
                assert_eq!(store.write_timed(&[Write::PutFor(k, v, seconds)]).ok(), right);
            }
            Step::Batch(puts) => {
                let right = puts.iter().all(|(k, _)| fits(k)).then(|| puts.iter().fold(reference.number, |_, (k, v)| reference.put(k, v)));
                let writes: Vec<Write> = puts.into_iter().map(|(k, v)| Write::Plain(Change::Put(k, v))).collect();
                assert_eq!(store.write_batch(&writes).ok(), right);
            }
            Step::Swap(k, new, old) => {
                let old = old.or_else(|| reference.value(&k)).unwrap_or_default();
                let right = fits(&k).then(|| reference.swap(&k, &old, &new));
                assert_eq!(store.swap(&k, &old, &new).ok(), right);
            }
            Step::Wait(time) => {
                disk.wait(u64::from(time));
                reference.now += u64::from(time);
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
    store.refresh().unwrap();
    let found: Vec<_> = store.keys().into_iter().map(|k| (store.get(&k).unwrap().unwrap(), k)).map(|(v, k)| (k, v)).collect();
    assert_eq!(found, reference.sorted());
});
