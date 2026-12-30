//! Any lines and any bytes for a node, with restarts, against the slow and simple version.
#![no_main]

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use minikv::nodes::{Node, Out};
use reference::Reference;
use testkit::SimDisk;

#[derive(Arbitrary, Debug)]
enum Step {
    Put(u8, Vec<u8>),
    PutFor(u8, Vec<u8>, u8),
    Swap(u8, Option<Vec<u8>>, Vec<u8>),
    Del(u8),
    Get(u8),
    Line(Vec<u8>),
    Message(u8, Vec<u8>),
    /// The clock goes on.
    Wait(u16),
    Restart,
}

/// Hands in the line and returns its answer.
fn ask(node: &mut Node<SimDisk>, now: &mut u64, line: &[u8]) -> Vec<u8> {
    node.line(*now, line);
    let number = *now;
    loop {
        *now += 50;
        assert!(*now < number + 10_000, "no answer");
        for out in node.work(*now).unwrap() {
            match out {
                Out::Answer(n, text) if n == number => return text,
                other => panic!("{other:?}"),
            }
        }
    }
}

// rule: N3 v2, N4 v3, N8 v1, N13 v2, N14 v1
fuzz_target!(|steps: Vec<Step>| {
    let disk = SimDisk::default();
    let start = || Node::open(disk.clone(), 0, 1, 1).unwrap();
    let (mut node, mut now, mut reference) = (start(), 0, Reference::default());
    let mut ask = |node: &mut Node<SimDisk>, line: &[u8]| loop {
        let answer = ask(node, &mut now, line);
        // Only a node that has just started isn't sure.
        if answer != b"retry" {
            return answer;
        }
    };
    let key = |k: u8| format!("k{}", k % 4);
    for step in steps {
        match step {
            Step::Put(k, value) if !value.contains(&b'\n') => {
                let line = [b"put ", key(k).as_bytes(), b" ", &value].concat();
                let answer = ask(&mut node, &line);
                let (_, code) = reference.load(&[&line[..], b"\n"].concat());
                assert!(answer.starts_with(if code == 0 { b"ok " } else { b"error " }));
            }
            Step::PutFor(k, value, seconds) if !value.contains(&b'\n') => {
                let line = [b"put ", key(k).as_bytes(), b" ", &value, format!(" ttl {seconds}").as_bytes()].concat();
                let answer = ask(&mut node, &line);
                assert!(answer.starts_with(if seconds > 0 { b"ok " } else { b"error " }));
                if seconds > 0 {
                    reference.put_for(key(k).as_bytes(), &value, u64::from(seconds));
                }
            }
            Step::Wait(time) => {
                disk.wait(u64::from(time));
                reference.now += u64::from(time);
            }
            Step::Swap(k, old, new) if !new.contains(&b'\n') => {
                let key = key(k).into_bytes();
                let old = old.or_else(|| reference.value(&key)).unwrap_or_default();
                if old.contains(&b' ') || old.contains(&b'\n') {
                    continue;
                }
                let answer = ask(&mut node, &[b"swap ", &key[..], b" ", &old, b" ", &new].concat());
                match reference.swap(&key, &old, &new) {
                    Some(_) => assert!(answer.starts_with(b"ok ")),
                    None => assert_eq!(answer, b"no"),
                }
            }
            Step::Del(k) => {
                reference.del(key(k).as_bytes());
                assert!(ask(&mut node, format!("del {}", key(k)).as_bytes()).starts_with(b"ok "));
            }
            Step::Get(k) => {
                let right = reference.value(key(k).as_bytes()).map_or(b"none".to_vec(), |v| [b"value ", &v[..]].concat());
                assert_eq!(ask(&mut node, format!("get {}", key(k)).as_bytes()), right);
            }
            Step::Line(line) if !line.contains(&b'\n') && !line.starts_with(b"put ") && !line.starts_with(b"del ") && !line.starts_with(b"swap ") => {
                let answer = ask(&mut node, &line);
                assert!(line.starts_with(b"get ") || answer.starts_with(b"error "));
            }
            Step::Message(from, bytes) => node.message(usize::from(from), &bytes),
            Step::Restart => node = start(),
            _ => {}
        }
    }
});
