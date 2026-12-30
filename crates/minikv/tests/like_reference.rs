//! The program and the store against the slow and simple version of them.

mod program;
use minikv::store::{Change, Store, Write};
use program::*;
use proptest::prelude::*;
use reference::Reference;
use testkit::SimDisk;

fn key() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        8 => prop::collection::vec(prop::sample::select(vec![0u8, b'a', b'b', 0x7f, 0x80, 0xff]), 1..3),
        1 => prop::collection::vec(1u8..=255, 1..40),
    ]
}

fn value() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![4 => prop::collection::vec(any::<u8>(), 0..20), 1 => prop::collection::vec(any::<u8>(), 0..9000)]
}

/// Lines for `load`, most of them right.
fn line() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        60 => (key(), value()).prop_map(|(k, v)| [b"put ".to_vec(), k, b" ".to_vec(), v].concat()),
        // So long that none ends while the test runs.
        15 => (key(), value(), prop::sample::select(vec!["1000", "01000000000", "0", "1000000001", "5s"])).prop_map(|(k, v, s)| [b"put ".to_vec(), k, b" ".to_vec(), v, b" ttl ".to_vec(), s.into()].concat()),
        20 => key().prop_map(|k| [b"del ".to_vec(), k].concat()),
        3 => Just(b"compact".to_vec()),
        1 => prop::collection::vec(prop::sample::select(b"put del \r\t".to_vec()), 0..12),
    ]
}

#[derive(Clone, Debug)]
enum Step {
    Write(Vec<(Vec<u8>, Option<Vec<u8>>)>),
    PutFor(Vec<u8>, Vec<u8>, u64),
    Batch(Vec<(Vec<u8>, Vec<u8>, u64)>),
    /// The key, the new value, and the old one if it isn't the one that is there.
    Swap(Vec<u8>, Vec<u8>, Option<Vec<u8>>),
    Wait(u64),
    Compact,
    Reopen,
    Refresh,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        6 => prop::collection::vec((key(), prop::option::weighted(0.7, value())), 1..5).prop_map(Step::Write),
        3 => (key(), value(), 1u64..5).prop_map(|(k, v, s)| Step::PutFor(k, v, s)),
        3 => prop::collection::vec((key(), value(), 1u64..5), 0..4).prop_map(Step::Batch),
        4 => (key(), value(), prop::option::weighted(0.3, value())).prop_map(|(k, new, old)| Step::Swap(k, new, old)),
        2 => (0u64..3000).prop_map(Step::Wait),
        1 => Just(Step::Compact),
        1 => Just(Step::Reopen),
        1 => Just(Step::Refresh),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 60, failure_persistence: None, ..ProptestConfig::default() })]

    // rule: S3 v2, S4 v2, S5 v2, S6 v1, S13 v2, S16 v1, S17 v1, S26 v1, S27 v1
    #[test]
    fn loads_gets_and_scans(texts in prop::collection::vec((prop::collection::vec(line(), 0..30), any::<bool>()), 1..4), as_batch in prop::collection::vec(prop::collection::vec(line(), 0..5), 0..5), looked_up in key(), limit in 1usize..6) {
        let dir = tempfile::tempdir().unwrap();
        let mut reference = Reference::default();
        for (lines, last_is_whole) in texts {
            let mut text = lines.join(&b'\n');
            if last_is_whole { text.push(b'\n'); }
            prop_assert_eq!(load(dir.path(), &text), reference.load(&text));
            prop_assert_eq!(raw(dir.path(), &[b"scan"]), reference.scan());
            prop_assert_eq!(raw(dir.path(), &[b"scan", b"limit", limit.to_string().as_bytes()]), reference.part(None, limit));
            if !looked_up.contains(&0) {
                prop_assert_eq!(raw(dir.path(), &[b"get", &looked_up]), reference.get(&looked_up));
                prop_assert_eq!(raw(dir.path(), &[b"count", &looked_up]), reference.count(&looked_up));
                prop_assert_eq!(raw(dir.path(), &[b"scan", b"after", &looked_up, b"limit", limit.to_string().as_bytes()]), reference.part(Some(&looked_up), limit));
            }
        }
        for lines in as_batch {
            let text = lines.join(&b'\n');
            prop_assert_eq!(batch(dir.path(), &text), reference.batch(&text));
            prop_assert_eq!(raw(dir.path(), &[b"scan"]), reference.scan());
            prop_assert_eq!(raw(dir.path(), &[b"scan", b"limit", limit.to_string().as_bytes()]), reference.part(None, limit));
            if !looked_up.contains(&0) {
                prop_assert_eq!(raw(dir.path(), &[b"get", &looked_up]), reference.get(&looked_up));
                prop_assert_eq!(raw(dir.path(), &[b"count", &looked_up]), reference.count(&looked_up));
                prop_assert_eq!(raw(dir.path(), &[b"scan", b"after", &looked_up, b"limit", limit.to_string().as_bytes()]), reference.part(Some(&looked_up), limit));
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, failure_persistence: None, ..ProptestConfig::default() })]

    // rule: S3 v2, S4 v2, S6 v1, S14 v1, S16 v1, S20 v1
    #[test]
    fn calls(steps in prop::collection::vec(step(), 1..25)) {
        let disk = SimDisk::default();
        let mut store = Store::open(disk.clone()).unwrap();
        let mut reference = Reference::default();
        for step in steps {
            match step {
                Step::Write(writes) => {
                    for (k, v) in &writes {
                        match v { Some(v) => reference.put(k, v), None => reference.del(k) };
                    }
                    let changes: Vec<Change> = writes.into_iter().map(|(k, v)| match v { Some(v) => Change::Put(k, v), None => Change::Del(k) }).collect();
                    prop_assert_eq!(store.write(&changes).unwrap(), reference.number);
                }
                Step::PutFor(k, v, seconds) => {
                    let number = reference.put_for(&k, &v, seconds);
                    prop_assert_eq!(store.write_timed(&[Write::PutFor(k, v, seconds)]).unwrap(), number);
                }
                Step::Batch(puts) => {
                    puts.iter().for_each(|(k, v, s)| { reference.put_for(k, v, *s); });
                    let writes: Vec<Write> = puts.into_iter().map(|(k, v, s)| Write::PutFor(k, v, s)).collect();
                    prop_assert_eq!(store.write_batch(&writes).unwrap(), reference.number);
                }
                Step::Swap(k, new, old) => {
                    let old = old.or_else(|| reference.value(&k)).unwrap_or_default();
                    prop_assert_eq!(store.swap(&k, &old, &new).unwrap(), reference.swap(&k, &old, &new));
                }
                Step::Wait(time) => {
                    disk.wait(time);
                    reference.now += time;
                    store.refresh().unwrap();
                }
                Step::Compact => {
                    prop_assert_eq!(store.compact().unwrap(), reference.number);
                    let room: usize = disk.everything().values().map(Vec::len).sum();
                    let limit = 10_000 + reference.sorted().iter().map(|(k, v)| k.len() + v.len() + 32).sum::<usize>();
                    prop_assert!(room <= limit);
                }
                Step::Reopen => store = Store::open(disk.clone()).unwrap(),
                Step::Refresh => store.refresh().unwrap(),
            }
            let found: Vec<_> = store.keys().into_iter().map(|k| { let v = store.get(&k).unwrap().unwrap(); (k, v) }).collect();
            prop_assert_eq!(found, reference.sorted());
            prop_assert_eq!(store.number(), reference.number);
        }
    }
}
