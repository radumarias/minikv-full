//! Whatever happens to the bytes on the disk, the answer is right or there is none.

use minikv::store::{Change, Error, Store, Write};
use proptest::prelude::*;
use testkit::{Fault, SimDisk};

type Shown = (u64, Vec<(Vec<u8>, Vec<u8>)>);

fn put(key: &str, value: &str) -> Change {
    Change::Put(key.into(), value.into())
}

fn shown(disk: &SimDisk) -> Result<Shown, Error> {
    let store = Store::open(disk.clone())?;
    let pairs = store.keys().into_iter().map(|k| Ok((k.clone(), store.get(&k)?.unwrap()))).collect::<Result<_, Error>>()?;
    Ok((store.number(), pairs))
}

/// A store after some writes, one that was just made small, one whose last write was killed at its last call, one
/// with keys that end, of which one has ended, and one whose last batch was killed at its last call.
fn stores() -> Vec<SimDisk> {
    let write = |disk: &SimDisk| {
        let mut store = Store::open(disk.clone()).unwrap();
        store.write(&[put("milk", "2")]).unwrap();
        store.write(&[put("bread", "3"), put("milk", "4")]).unwrap();
        store.write(&[Change::Del(b"bread".to_vec())]).unwrap();
        store
    };
    let plain = SimDisk::default();
    write(&plain);
    let small = SimDisk::default();
    write(&small).compact().unwrap();
    let killed = SimDisk::default();
    let mut store = write(&killed);
    let before = killed.calls();
    store.write(&[put("a", "1")]).unwrap();
    let calls = killed.calls() - before;
    // The page is half written then, because a call that fails writes a part.
    killed.fail_at(killed.calls() + calls - 1, Fault::Killed);
    store.write(&[put("a", "2"), put("b", "3")]).unwrap_err();
    killed.repair();
    let timed = SimDisk::default();
    let put_for = |key: &str, seconds| Write::PutFor(key.into(), b"5".to_vec(), seconds);
    write(&timed).write_timed(&[put_for("a", 1000), put_for("milk", 1), put_for("b", 2000)]).unwrap();
    timed.wait(1000);
    let batch = SimDisk::default();
    let mut store = write(&batch);
    store.write_batch(&[put_for("a", 1000), put_for("b", 1000), put_for("c", 1000)]).unwrap();
    batch.fail_at(batch.calls() + calls, Fault::Killed);
    store.write_batch(&[put_for("d", 1000), Write::Plain(put("a", "2")), Write::Plain(put("b", "3"))]).unwrap_err();
    batch.repair();
    vec![plain, small, killed, timed, batch]
}

/// The store says the same as before, or that it is damaged, and then it touches nothing.
fn right_or_told(disk: &SimDisk, right: &Shown, what: &str) -> bool {
    let before = disk.everything();
    let told = match shown(disk) {
        Ok(now) => {
            assert_eq!(&now, right, "{what}");
            false
        }
        Err(Error::Damaged(text)) => {
            assert!(text.contains("minikv.data"), "{text}");
            true
        }
        Err(e) => panic!("{what}: {e}"),
    };
    assert_eq!(disk.everything(), before, "{what}: changed a file");
    told
}

// rule: S11 v2
#[test]
fn every_byte_that_changes() {
    for (which, disk) in stores().iter().enumerate() {
        let right = shown(disk).unwrap();
        let whole = disk.bytes("minikv.data").unwrap();
        let mut told = 0;
        for at in 0..whole.len() {
            for bits in [1, 0xff] {
                let mut bytes = whole.clone();
                bytes[at] ^= bits;
                disk.damage("minikv.data", Some(bytes));
                told += usize::from(right_or_told(disk, &right, &format!("store {which}, byte {at}")));
            }
        }
        assert!(told >= whole.len(), "store {which}: told only {told} of {} times", 2 * whole.len());
    }
}

// rule: S11 v2
#[test]
fn every_length_that_is_too_short_and_a_lost_file() {
    for (which, disk) in stores().iter().enumerate() {
        let right = shown(disk).unwrap();
        let whole = disk.bytes("minikv.data").unwrap();
        for len in 0..whole.len() {
            disk.damage("minikv.data", Some(whole[..len].to_vec()));
            assert!(right_or_told(disk, &right, "cut"), "store {which} didn't tell that it was cut to {len}");
        }
        disk.damage("minikv.data", None);
        assert!(right_or_told(disk, &right, "removed"));
        let refused = Store::open(disk.clone()).err().unwrap().to_string();
        assert!(refused.contains("minikv.data"), "{refused}");
        disk.damage("minikv.txt", None);
        assert_eq!(shown(disk).unwrap(), (0, vec![]), "without any file the store is empty");
    }
}

// rule: S11 v2
#[test]
fn the_small_files_can_not_mislead() {
    let disk = &stores()[0];
    let right = shown(disk).unwrap();
    for bytes in [None, Some(vec![]), Some(b"something else".to_vec())] {
        disk.damage("minikv.txt", bytes);
        assert_eq!(shown(disk).unwrap(), right);
    }
    disk.damage("minikv.new", Some(vec![1; 9000]));
    assert_eq!(shown(disk).unwrap(), right);
    disk.damage("minikv.txt", None);
    let mut store = Store::open(disk.clone()).unwrap();
    store.write(&[put("x", "y")]).unwrap();
    assert!(disk.bytes("minikv.txt").is_some(), "the next write makes it again");
    store.compact().unwrap();
    assert!(disk.bytes("minikv.new").is_none(), "the next compact replaces it");
}

// rule: S11 v2
#[test]
fn damage_that_comes_after_the_first_look() {
    let disk = &stores()[0];
    let store = Store::open(disk.clone()).unwrap();
    let whole = disk.bytes("minikv.data").unwrap();
    for at in 8192..whole.len() {
        let mut bytes = whole.clone();
        bytes[at] ^= 4;
        for bytes in [bytes, whole[..at].to_vec()] {
            disk.damage("minikv.data", Some(bytes));
            match store.get(b"milk") {
                Ok(value) => assert_eq!(value.unwrap(), b"4"),
                Err(e) => assert!(matches!(e, Error::Damaged(_)), "{e}"),
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, failure_persistence: None, ..ProptestConfig::default() })]

    // rule: S11 v2
    #[test]
    fn several_blows_at_once(which in 0usize..5, blows in prop::collection::vec((any::<prop::sample::Index>(), any::<prop::sample::Index>(), 1usize..5000, 0u8..5), 1..4)) {
        let disk = &stores()[which];
        let right = shown(disk).unwrap();
        let mut bytes = disk.bytes("minikv.data").unwrap();
        for (at, other, len, how) in &blows {
            if bytes.is_empty() { break; }
            let (at, from) = (at.index(bytes.len()), other.index(bytes.len()));
            let to = (at + len).min(bytes.len());
            match how {
                0 => bytes[at..to].fill(0),
                1 => bytes[at..to].fill(0xff),
                2 => bytes.truncate(at),
                3 => { let end = (from + (to - at)).min(bytes.len()); let target = at.min(bytes.len() - (end - from)); bytes.copy_within(from..end, target) }
                _ => { bytes.drain(at..to); }
            }
        }
        disk.damage("minikv.data", Some(bytes));
        right_or_told(disk, &right, &format!("{blows:?}"));
    }
}
