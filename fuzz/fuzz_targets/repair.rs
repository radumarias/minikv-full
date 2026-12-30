//! A store that is damaged in any way, and then repaired, with trouble at any call. It goes back to a moment that there
//! was, with the right number, or says that it can't.
#![no_main]

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use minikv::store::{Change, Write};
use testkit::{Fault, Lived};

#[derive(Arbitrary, Debug)]
struct Input {
    /// For each call: whether it is a batch, whether a compact follows, and a key and a length for each write.
    calls: Vec<(bool, bool, Vec<(u8, u8)>)>,
    old: bool,
    changed: Vec<(u16, u8)>,
    zeros: Option<(u16, u16)>,
    cut: Option<u16>,
    trouble: Option<(u8, u8, Option<u64>)>,
}

// rule: S21 v1, S22 v1
fuzz_target!(|input: Input| {
    let mut lived = Lived::default();
    for (batch, compact, writes) in input.calls.into_iter().filter(|(_, _, writes)| !writes.is_empty()).take(8) {
        let one = |(n, len): (u8, u8)| match n % 5 {
            0 => Change::Del(vec![n / 5 % 3]),
            _ => Change::Put(vec![n / 5 % 3], vec![len; usize::from(len)]),
        };
        lived.write(&writes.into_iter().take(6).map(|w| Write::Plain(one(w))).collect::<Vec<_>>(), batch);
        if compact {
            lived.compact();
        }
    }
    if input.old && lived.disk.size() > 0 {
        lived.make_old();
    }
    if lived.disk.size() == 0 {
        return;
    }
    let mut bytes = lived.bytes();
    for (at, to) in input.changed {
        if let Some(byte) = bytes.get_mut(usize::from(at)) {
            *byte = to;
        }
    }
    if let Some((at, len)) = input.zeros {
        bytes.iter_mut().skip(at.into()).take(len.into()).for_each(|byte| *byte = 0);
    }
    bytes.truncate(input.cut.map_or(usize::MAX, usize::from));
    let fault = |n: u8| [Fault::Once, Fault::Broken, Fault::Killed][usize::from(n % 3)];
    let hit = input.trouble.map(|(call, how, power)| (u64::from(call % 12) + 1, fault(how), power));
    if let Err(what) = lived.check(bytes, hit) {
        panic!("the repair {what}");
    }
});
