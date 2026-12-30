//! A short way through everything, for Miri, which is some hundred times slower than the program itself.

use minikv::store::{Change, Error, Store, Write};
use testkit::{Fault, SimDisk};

fn put(key: &str, value: &str) -> Change {
    Change::Put(key.into(), value.into())
}

// rule: S2 v1, S4 v2, S6 v1, S11 v2, S14 v1, S16 v1, S20 v1, S21 v1, S22 v1, S23 v1
#[test]
fn a_short_life() {
    let disk = SimDisk::default();
    let mut store = Store::open(disk.clone()).unwrap();
    store.write(&[put("a", "1"), put("b", "2"), Change::Del(b"a".to_vec())]).unwrap();
    // The records are written, and the page that names them isn't.
    disk.fail_at(disk.calls() + 3, Fault::Killed);
    assert!(matches!(store.write(&[put("c", "3")]), Err(Error::Io(_))));
    disk.repair();
    let mut store = Store::open(disk.clone()).unwrap();
    assert_eq!((store.number(), store.keys()), (4, vec![b"b".to_vec(), b"c".to_vec()]));
    store.write(&[put("d", "4")]).unwrap();
    store.write_batch(&[Write::PutFor(b"b".to_vec(), b"5".to_vec(), 1), Write::Plain(put("d", "4"))]).unwrap();
    disk.wait(1000);
    store.compact().unwrap();
    store.refresh().unwrap();
    assert_eq!(store.keys(), [b"c", b"d"]);
    assert_eq!((store.swap(b"d", b"4", b"5").unwrap(), store.swap(b"d", b"4", b"6").unwrap()), (Some(8), None));
    assert_eq!(store.get(b"d").unwrap().unwrap(), b"5");
    let mut bytes = disk.bytes("minikv.data").unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    disk.damage("minikv.data", Some(bytes));
    assert!(matches!(Store::open(disk.clone()), Err(Error::Damaged(_))));
    let (store, lost) = Store::repair(disk).unwrap();
    let copy = SimDisk::default();
    assert_eq!(store.backup(copy.clone()).unwrap(), 7);
    let copy = Store::open(copy).unwrap();
    assert_eq!((copy.number(), copy.get(b"c").unwrap().unwrap(), copy.keys()), (7, b"3".to_vec(), store.keys()));
    assert_eq!((store.number(), store.get(b"d").unwrap().unwrap()), (7, b"4".to_vec()));
    assert!(lost.is_some());
}
