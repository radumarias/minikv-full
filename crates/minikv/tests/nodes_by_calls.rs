//! Nodes without network and clock, by their calls: single ones, and whole groups in long random stories.

use minikv::nodes::{Node, Out, MAX_NODES};
use minikv::store::Error;
use proptest::prelude::*;
use reference::Reference;
use testkit::{group_story, Random, SimDisk};

/// The only node of a group, with the time in milliseconds.
struct Alone(Node<SimDisk>, u64);

impl Alone {
    fn new(disk: &SimDisk) -> Alone {
        let mut alone = Alone(Node::open(disk.clone(), 0, 1, 1).unwrap(), 0);
        while alone.ask(&[b"get a"])[0] == b"retry" {
            assert!(alone.1 < 10_000, "it never answers");
        }
        alone
    }

    fn ask(&mut self, lines: &[&[u8]]) -> Vec<Vec<u8>> {
        for (n, line) in lines.iter().enumerate() {
            self.0.line(n as u64, line);
        }
        let mut answers = vec![None; lines.len()];
        while answers.iter().any(Option::is_none) {
            self.1 += 50;
            assert!(self.1 < 100_000, "a line without an answer");
            for out in self.0.work(self.1).unwrap() {
                match out {
                    Out::Answer(n, answer) => assert!(answers[n as usize].replace(answer).is_none(), "two answers"),
                    Out::Send(..) => panic!("there is nobody else"),
                }
            }
        }
        answers.into_iter().flatten().collect()
    }
}

fn line() -> impl Strategy<Value = Vec<u8>> {
    let word = prop_oneof![Just("a".to_string()), Just("b".into()), Just("".into()), Just("ttl 5".into()), "[a-c ]{0,4}"];
    let what = prop_oneof![4 => Just("put"), 2 => Just("get"), 2 => Just("del"), 1 => Just("compact"), 1 => Just("")];
    prop_oneof![
        8 => (what, word.clone(), word).prop_map(|(w, k, v)| if w == "put" { format!("{w} {k} {v}") } else { format!("{w} {k}") }.into_bytes()),
        1 => proptest::collection::vec(any::<u8>().prop_filter("a line has no line break", |b| *b != b'\n'), 0..12),
    ]
}

/// What the slow and simple version says to a line: for a `get` like a `del`, and nothing with a time.
fn right_answer(reference: &mut Reference, line: &[u8]) -> Option<Vec<u8>> {
    let key = line.strip_prefix(b"get ");
    let as_load = [key.map_or(line.to_vec(), |k| [b"del ", k].concat()), b"\n".to_vec()].concat();
    let mut after = reference.clone();
    let (_, code) = after.load(&as_load);
    let with_time = after.sorted();
    after.now = u64::MAX;
    if code != 0 || line == b"compact" || after.sorted() != with_time {
        return None;
    }
    if let Some(key) = key {
        return Some(reference.value(key).map_or(b"none".to_vec(), |v| [b"value ", &v[..]].concat()));
    }
    reference.load(&as_load);
    Some(b"ok ".to_vec())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    // rule: N4 v1, N3 v1
    #[test]
    fn a_node_alone_answers_like_the_reference(lines in proptest::collection::vec(line(), 1..30)) {
        let disk = SimDisk::default();
        let mut reference = Reference::default();
        let mut last = 0;
        // In two lives, and in each all at once.
        for lines in lines.chunks(15) {
            let answers = Alone::new(&disk).ask(&lines.iter().map(Vec::as_slice).collect::<Vec<_>>());
            for (line, answer) in lines.iter().zip(answers) {
                let text = String::from_utf8_lossy(line);
                match right_answer(&mut reference, line) {
                    None => prop_assert!(answer.starts_with(b"error "), "{text:?} gave {answer:?}"),
                    Some(right) if right == b"ok " => {
                        let number = String::from_utf8(answer).unwrap().strip_prefix("ok ").unwrap().parse::<u64>().unwrap();
                        prop_assert!(number > last);
                        last = number;
                    }
                    Some(right) => prop_assert_eq!(answer, right, "{:?}", text),
                }
            }
        }
    }
}

/// Lets nodes talk without any trouble for this time, and keeps what they said.
fn talk(nodes: &mut [Node<SimDisk>], now: &mut u64, time: u64, said: &mut Vec<Vec<u8>>) -> Vec<(usize, u64, Vec<u8>)> {
    let mut answers = vec![];
    for _ in 0..time / 5 {
        *now += 5;
        for n in 0..nodes.len() {
            for out in nodes[n].work(*now).unwrap() {
                match out {
                    Out::Send(to, bytes) => {
                        nodes[to].message(n, &bytes);
                        said.push(bytes);
                    }
                    Out::Answer(number, text) => answers.push((n, number, text)),
                }
            }
        }
    }
    answers
}

/// Three nodes that have worked for a while, and the one that answers.
fn three() -> (Vec<Node<SimDisk>>, u64, usize) {
    let mut nodes: Vec<_> = (0..3).map(|n| Node::open(SimDisk::default(), n, 3, n as u64).unwrap()).collect();
    let mut now = 0;
    talk(&mut nodes, &mut now, 5000, &mut vec![]);
    (0..3).for_each(|n| nodes[n].line(1, b"put a old"));
    let answers = talk(&mut nodes, &mut now, 1000, &mut vec![]);
    let leader = answers.iter().find(|(_, _, text)| text.starts_with(b"ok ")).unwrap().0;
    (nodes, now, leader)
}

/// The one that answers is cut off, and the others choose another one. For a while both believe that it is them.
// rule: N2 v1, N3 v1, N5 v2
#[test]
fn an_old_leader_tells_nothing_old() {
    let (mut nodes, mut now, old) = three();
    let mut last = None;
    let mut numbers = 100;
    let start = now;
    while now < start + 5000 {
        now += 5;
        numbers += 1;
        nodes[old].line(numbers, b"get a");
        (0..3).filter(|n| *n != old).for_each(|n| nodes[n].line(numbers, b"put a new"));
        for n in 0..3 {
            for out in nodes[n].work(now).unwrap() {
                match out {
                    Out::Send(to, bytes) if n != old && to != old => nodes[to].message(n, &bytes),
                    Out::Answer(_, text) if n != old && text.starts_with(b"ok ") => last = last.or(Some(now)),
                    Out::Answer(number, text) if n == old && text != b"retry" => {
                        assert!(number < 110, "{:?} without the others, and they have worked since {last:?}", String::from_utf8(text));
                    }
                    _ => {}
                }
            }
        }
    }
    assert!(last.unwrap() < start + 3000, "the others work soon");
}

// rule: N12 v1, N8 v1
#[test]
fn bytes_that_no_node_could_have_sent() {
    let disks: Vec<SimDisk> = (0..3).map(|_| SimDisk::default()).collect();
    let mut nodes: Vec<_> = (0..3).map(|n| Node::open(disks[n].clone(), n, 3, n as u64).unwrap()).collect();
    let (mut now, mut random) = (0, Random::new(5));
    let mut real = vec![];
    talk(&mut nodes, &mut now, 5000, &mut real);
    for round in 0..300 {
        (0..3).for_each(|n| nodes[n].line(round, format!("put a {round}").as_bytes()));
        let mut bytes = real[random.below(real.len() as u64) as usize].clone();
        match random.below(4) {
            0 => bytes.truncate(random.below(bytes.len() as u64) as usize),
            1 => bytes = random.bytes(40),
            2 => bytes.clear(),
            _ => {
                let place = random.below(bytes.len() as u64) as usize;
                bytes[place] ^= 1 << random.below(8);
            }
        }
        let from = random.below(3) as usize;
        for (to, node) in nodes.iter_mut().enumerate().filter(|(to, _)| *to != from) {
            node.message(from, &bytes);
            node.message(99, &bytes);
            node.message(to, &bytes);
        }
        talk(&mut nodes, &mut now, 10, &mut real);
    }
    (0..3).for_each(|n| nodes[n].line(1000, b"put b 1"));
    let answers = talk(&mut nodes, &mut now, 1000, &mut real);
    assert_eq!(answers.iter().filter(|(_, number, text)| *number == 1000 && text.starts_with(b"ok ")).count(), 1, "{answers:?}");
}

// rule: N10 v1
#[test]
fn a_folder_of_somebody_else() {
    let disk = SimDisk::default();
    Alone::new(&disk).ask(&[b"put a 1"]);
    let before = disk.everything();
    for (id, count) in [(0, 2), (1, 2), (0, MAX_NODES)] {
        assert!(Node::open(disk.clone(), id, count, 1).is_err(), "{id} of {count}");
    }
    assert!(disk.everything() == before);
    assert_eq!(Alone::new(&disk).ask(&[b"get a"]), [b"value 1"]);
}

// rule: N11 v1
#[test]
fn damage_is_never_answered_from() {
    let disk = SimDisk::default();
    Alone::new(&disk).ask(&[b"put a 1", b"put b 2", b"put a 3"]);
    let good = disk.bytes("minikv.data").unwrap();
    for place in (0..good.len()).filter(|p| *p < 40 || *p > 8150) {
        let copy = SimDisk::default();
        for (name, bytes) in disk.everything() {
            copy.damage(&name, Some(bytes));
        }
        let mut bad = good.clone();
        bad[place] ^= 4;
        copy.damage("minikv.data", Some(bad));
        match Node::open(copy.clone(), 0, 1, 1) {
            Err(e) => assert!(matches!(e, Error::Damaged(_))),
            Ok(_) => assert_eq!(Alone::new(&copy).ask(&[b"get a", b"get b"]), [b"value 3", b"value 2"], "byte {place}"),
        }
    }
    // The file changes while the node runs.
    let mut node = Alone::new(&disk);
    let mut bad = good.clone();
    let place = bad.windows(2).rposition(|w| w == b"b2").unwrap() + 1;
    bad[place] = b'9';
    disk.damage("minikv.data", Some(bad));
    node.0.line(1, b"get b");
    for _ in 0..200 {
        node.1 += 50;
        match node.0.work(node.1) {
            Err(e) => return assert!(matches!(e, Error::Damaged(_))),
            Ok(out) => assert!(out.is_empty(), "{out:?}"),
        }
    }
    panic!("nobody noticed the damage");
}

// rule: N1 v1, N2 v1, N3 v1, N5 v2, N6 v1, N7 v1, N11 v1
#[test]
fn stories_of_groups() {
    let told: Vec<_> = std::thread::scope(|scope| {
        let some = |part: u64| scope.spawn(move || (0..40).map(|n| (4 * n + part, group_story(4 * n + part))).collect::<Vec<_>>());
        (0..4).map(some).collect::<Vec<_>>().into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    for (seed, told) in told {
        told.unwrap_or_else(|what| panic!("seed {seed}: {what}"));
    }
}
