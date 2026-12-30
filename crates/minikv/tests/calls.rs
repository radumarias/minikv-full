//! The calls of the store, on a disk in memory that works.

use minikv::store::{Change, Error, Store, MAX_KEY, MAX_VALUE};
use testkit::{Fault, SimDisk};

fn put(key: &str, value: &str) -> Change {
    Change::Put(key.into(), value.into())
}

fn del(key: &str) -> Change {
    Change::Del(key.into())
}

fn get(store: &Store<SimDisk>, key: &str) -> Option<String> {
    store.get(key.as_bytes()).unwrap().map(|v| String::from_utf8(v).unwrap())
}

// rule: S3 v1
#[test]
fn every_write_gets_the_next_number() {
    let disk = SimDisk::default();
    let mut store = Store::open(disk.clone()).unwrap();
    assert_eq!(store.number(), 0);
    assert_eq!(store.write(&[put("milk", "2"), del("bread")]).unwrap(), 2);
    assert_eq!(store.write(&[put("milk", "2")]).unwrap(), 3);
    assert_eq!(store.compact().unwrap(), 3);
    let mut store = Store::open(disk).unwrap();
    assert_eq!(store.number(), 3);
    assert_eq!(store.write(&[del("nothing")]).unwrap(), 4);
}

// rule: S4 v2
#[test]
fn the_last_write_of_a_key_counts() {
    let disk = SimDisk::default();
    let mut store = Store::open(disk.clone()).unwrap();
    store.write(&[put("b", "1"), put("a", "2"), put("b", "3"), put("c", ""), put("d", "4"), del("d")]).unwrap();
    for store in [store, Store::open(disk).unwrap()] {
        assert_eq!(store.keys(), [b"a", b"b", b"c"]);
        assert_eq!(get(&store, "b").unwrap(), "3");
        assert_eq!(get(&store, "c").unwrap(), "");
        assert_eq!(get(&store, "d"), None);
        assert_eq!(get(&store, "e"), None);
    }
}

// rule: S6 v1, S3 v1
#[test]
fn compact_keeps_everything_and_takes_little_room() {
    let disk = SimDisk::default();
    let mut store = Store::open(disk.clone()).unwrap();
    for round in 0..50 {
        store.write(&[put("a", &format!("{round}").repeat(100)), put("b", "x"), del("c")]).unwrap();
    }
    let a = get(&store, "a").unwrap();
    assert_eq!(store.compact().unwrap(), 150);
    let room: usize = disk.everything().values().map(Vec::len).sum();
    assert!(room <= 10_000 + (1 + a.len() + 32) + (1 + 1 + 32), "{room}");
    assert_eq!(store.write(&[put("d", "after")]).unwrap(), 151);
    for store in [store, Store::open(disk).unwrap()] {
        assert_eq!(get(&store, "a").unwrap(), a);
        assert_eq!(get(&store, "d").unwrap(), "after");
        assert_eq!(store.keys(), [b"a", b"b", b"d"]);
    }
}

// rule: S7 v2
#[test]
fn too_long_and_empty_change_nothing() {
    let disk = SimDisk::default();
    let mut store = Store::open(disk.clone()).unwrap();
    let long = vec![b'k'; MAX_KEY + 1];
    let wrong = [
        Change::Put(vec![], vec![]),
        Change::Put(long.clone(), vec![]),
        Change::Put(b"k".to_vec(), vec![0; MAX_VALUE + 1]),
        Change::Del(vec![]),
        Change::Del(long.clone()),
    ];
    for change in wrong {
        assert!(matches!(store.write(&[put("a", "1"), change]), Err(Error::Limit(_))));
    }
    assert!(matches!(store.get(&long), Err(Error::Limit(_))));
    assert!(matches!(store.get(b""), Err(Error::Limit(_))));
    assert!(disk.everything().is_empty());
    let longest = Change::Put(long[1..].to_vec(), vec![7; MAX_VALUE]);
    assert_eq!(store.write(&[longest]).unwrap(), 1);
    let store = Store::open(disk).unwrap();
    assert_eq!(store.get(&long[1..]).unwrap().unwrap(), vec![7; MAX_VALUE]);
}

// rule: S8 v1
#[test]
fn opening_makes_no_file() {
    let disk = SimDisk::default();
    let store = Store::open(disk.clone()).unwrap();
    assert_eq!((store.number(), store.keys().len(), store.get(b"k").unwrap()), (0, 0, None));
    assert!(disk.everything().is_empty());
}

// rule: S9 v1
#[test]
fn refresh_catches_up_with_others() {
    let disk = SimDisk::default();
    let mut one = Store::open(disk.clone()).unwrap();
    let mut two = Store::open(disk).unwrap();
    for round in 1..5 {
        one.refresh().unwrap();
        assert_eq!(one.write(&[put("one", &round.to_string())]).unwrap(), round * 3 - 2);
        one.compact().unwrap();
        two.refresh().unwrap();
        assert_eq!(get(&two, "one"), Some(round.to_string()));
        assert_eq!(two.write(&[put("two", &round.to_string()), del("x")]).unwrap(), round * 3);
        one.refresh().unwrap();
        one.refresh().unwrap();
        assert_eq!(get(&one, "two"), Some(round.to_string()));
    }
}

// rule: S12 v2
#[test]
fn after_an_error_only_looking_goes_on() {
    let disk = SimDisk::default();
    let mut store = Store::open(disk.clone()).unwrap();
    store.write(&[put("a", "1")]).unwrap();
    disk.fail_at(disk.calls() + 1, Fault::Once);
    assert!(matches!(store.write(&[put("a", "2")]), Err(Error::Io(_))));
    disk.repair();
    assert!(matches!(store.write(&[put("a", "3")]), Err(Error::Io(_))));
    assert!(matches!(store.compact(), Err(Error::Io(_))));
    assert!(matches!(store.refresh(), Err(Error::Io(_))));
    assert_eq!((store.number(), store.keys().len(), get(&store, "a").unwrap()), (1, 1, "1".into()));
    let mut store = Store::open(disk).unwrap();
    assert_eq!(store.write(&[put("a", "4")]).unwrap(), store.number());
    assert_eq!(get(&store, "a").unwrap(), "4");
}
