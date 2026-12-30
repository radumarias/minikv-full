//! Nodes without network and clock, by their calls: single ones, and whole groups in long random stories.

use minikv::nodes::{Node, Out, MAX_NODES};
use minikv::store::Error;
use proptest::prelude::*;
use reference::Reference;
use testkit::{group_story, two_histories, Random, SimDisk};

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
    let word = prop_oneof![Just("a".to_string()), Just("b".into()), Just("".into()), Just("ttl 5".into()), Just("b ttl 2".into()), "[a-c ]{0,4}"];
    let what = prop_oneof![4 => Just("put"), 2 => Just("get"), 2 => Just("del"), 1 => Just("compact"), 1 => Just("")];
    let few = prop::sample::select(vec!["a", "b", ""]);
    let few_keys = few.clone();
    prop_oneof![
        // So few values that many a swap works.
        6 => (few.clone(), few, word.clone()).prop_map(|(k, old, new)| format!("swap {k} {old} {new}").into_bytes()),
        1 => (word.clone(), word.clone()).prop_map(|(k, rest)| format!("swap {k} {rest}").into_bytes()),
        5 => (few_keys, word.clone(), prop::sample::select(vec!["1", "2", "0", "03", "1000000000", "1000000001", "2s"])).prop_map(|(k, v, s)| format!("put {k} {v} ttl {s}").into_bytes()),
        8 => (what, word.clone(), word).prop_map(|(w, k, v)| if w == "put" { format!("{w} {k} {v}") } else { format!("{w} {k}") }.into_bytes()),
        1 => proptest::collection::vec(any::<u8>().prop_filter("a line has no line break", |b| *b != b'\n'), 0..12),
    ]
}

/// The same for a `swap`, where nothing is a time.
fn right_answer_to_swap(reference: &mut Reference, rest: &[u8]) -> Option<Vec<u8>> {
    let words: Vec<&[u8]> = rest.splitn(3, |b| *b == b' ').collect();
    let &[key, old, new] = &words[..] else { return None };
    let does = || reference.swap(key, old, new).map_or(b"no".to_vec(), |_| b"ok ".to_vec());
    (!key.is_empty()).then(does)
}

/// What the slow and simple version says to a line: for a `get` like a `del`.
fn right_answer(reference: &mut Reference, line: &[u8]) -> Option<Vec<u8>> {
    if let Some(rest) = line.strip_prefix(b"swap ") {
        return right_answer_to_swap(reference, rest);
    }
    let key = line.strip_prefix(b"get ");
    let as_load = [key.map_or(line.to_vec(), |k| [b"del ", k].concat()), b"\n".to_vec()].concat();
    if line == b"compact" || reference.clone().load(&as_load).1 != 0 {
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

    // rule: N4 v3, N3 v2, N13 v2, N14 v1
    #[test]
    fn a_node_alone_answers_like_the_reference(lines in proptest::collection::vec(line(), 1..40), waits in proptest::collection::vec(0..2500u64, 8)) {
        let disk = SimDisk::default();
        let mut reference = Reference::default();
        let mut last = 0;
        let mut node = Alone::new(&disk);
        // Some at once, then some time goes by, and each second time it is another life.
        for (n, (lines, wait)) in lines.chunks(5).zip(waits).enumerate() {
            if n % 2 == 1 {
                node = Alone::new(&disk);
            }
            disk.wait(wait);
            reference.now += wait;
            let answers = node.ask(&lines.iter().map(Vec::as_slice).collect::<Vec<_>>());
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
    three_on(&[(); 3].map(|()| SimDisk::default()))
}

fn three_on(disks: &[SimDisk]) -> (Vec<Node<SimDisk>>, u64, usize) {
    let mut nodes: Vec<_> = (0..3).map(|n| Node::open(disks[n].clone(), n, 3, n as u64).unwrap()).collect();
    let mut now = 0;
    talk(&mut nodes, &mut now, 5000, &mut vec![]);
    (0..3).for_each(|n| nodes[n].line(1, b"put a old"));
    let answers = talk(&mut nodes, &mut now, 1000, &mut vec![]);
    let leader = answers.iter().find(|(_, _, text)| text.starts_with(b"ok ")).unwrap().0;
    (nodes, now, leader)
}

/// The one that answers is cut off, and the others choose another one. For a while both believe that it is them.
// rule: N2 v1, N3 v2, N5 v2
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

/// The same with swaps. Neither `ok` nor `no` may come from one that only believes that it leads.
// rule: N13 v2, N2 v1, N3 v2
#[test]
fn an_old_leader_swaps_nothing() {
    let (mut nodes, mut now, old) = three();
    let (start, mut numbers, mut late) = (now, 100, 0);
    while now < start + 5000 {
        now += 5;
        numbers += 2;
        nodes[old].line(numbers, b"swap a other mine");
        nodes[old].line(numbers + 1, b"swap a old mine");
        for n in 0..3 {
            if n != old {
                nodes[n].line(numbers, format!("swap a old new{n}").as_bytes());
            }
            for out in nodes[n].work(now).unwrap() {
                match out {
                    Out::Send(to, bytes) if n != old && to != old => nodes[to].message(n, &bytes),
                    Out::Answer(number, text) if n == old => assert!(text == b"retry", "{number}: {:?} without the others", String::from_utf8(text)),
                    Out::Answer(_, text) => late += u64::from(text == b"no"),
                    _ => {}
                }
            }
        }
    }
    assert!(late > 0, "the others work soon");
    let others: Vec<usize> = (0..3).filter(|n| *n != old).collect();
    let values = ask_these(&mut nodes, &mut now, &others, b"get a");
    assert!(values == format!("value new{}", others[0]).as_bytes() || values == format!("value new{}", others[1]).as_bytes());
}

/// Asks these nodes again and again while only they talk with each other. The first answer that isn't `retry`.
fn ask_these(nodes: &mut [Node<SimDisk>], now: &mut u64, who: &[usize], line: &[u8]) -> Vec<u8> {
    who_answers(nodes, now, who, line).1
}

fn who_answers(nodes: &mut [Node<SimDisk>], now: &mut u64, who: &[usize], line: &[u8]) -> (usize, Vec<u8>) {
    let start = *now;
    while *now < start + 10_000 {
        *now += 5;
        who.iter().for_each(|n| nodes[*n].line(1_000_000 + *now, line));
        for n in who {
            for out in nodes[*n].work(*now).unwrap() {
                match out {
                    Out::Send(to, bytes) if who.contains(&to) => nodes[to].message(*n, &bytes),
                    Out::Answer(number, text) if number > 1_000_000 + start && text != b"retry" => return (*n, text),
                    _ => {}
                }
            }
        }
    }
    panic!("nobody answers");
}

/// A swap got to the others, and then the one that led is gone. Nobody knows yet that it counts, but the next one that leads must not
/// let another swap win from the same value.
// rule: N13 v2, N1 v2, N2 v1
#[test]
fn a_swap_that_nobody_knows_to_count() {
    for heard_by in [1, 2] {
        let (mut nodes, mut now, old) = three();
        let others: Vec<usize> = (0..3).filter(|n| *n != old).collect();
        now += 5;
        nodes[old].line(7, b"swap a old first");
        for out in nodes[old].work(now).unwrap() {
            match out {
                Out::Send(to, bytes) if others[..heard_by].contains(&to) => nodes[to].message(old, &bytes),
                Out::Answer(_, text) => panic!("{text:?} before anybody else has it"),
                _ => {}
            }
        }
        for n in &others {
            nodes[*n].work(now).unwrap();
        }
        // The one that has it is the only one that can lead now, and it is asked from its first moment on.
        assert_eq!(ask_these(&mut nodes, &mut now, &others, b"swap a old second"), b"no");
        assert_eq!(ask_these(&mut nodes, &mut now, &others, b"get a"), b"value first");
    }
}

/// A node leads, and has writes in its log that don't count in the end. Later it leads again, and must not go by them.
// rule: N13 v2, N2 v1
#[test]
fn who_leads_again_forgets_what_did_not_count() {
    let (mut nodes, mut now, first) = three();
    let others: Vec<usize> = (0..3).filter(|n| *n != first).collect();
    for number in 1..20 {
        nodes[first].line(number, format!("swap a {} {number}", if number == 1 { "old".into() } else { (number - 1).to_string() }).as_bytes());
    }
    now += 5;
    assert!(!nodes[first].work(now).unwrap().iter().any(|out| matches!(out, Out::Answer(..))), "nobody else has them");
    for _ in 0..20 {
        assert!(ask_these(&mut nodes, &mut now, &others, b"put b 7").starts_with(b"ok "));
    }
    // The other two are there in turn, until the first one leads.
    let leads = (0..100).any(|round| {
        talk(&mut nodes, &mut now, 1000, &mut vec![]);
        who_answers(&mut nodes, &mut now, &[first, others[round % 2]], b"get a") == (first, b"value old".to_vec())
    });
    assert!(leads);
    let pair = [first, others[0]];
    assert_eq!(ask_these(&mut nodes, &mut now, &pair, b"swap a 7 wrong"), b"no");
    assert_eq!(who_answers(&mut nodes, &mut now, &pair, b"get a"), (first, b"value old".to_vec()));
    assert!(who_answers(&mut nodes, &mut now, &pair, b"swap a old new").1.starts_with(b"ok "));
}

/// The clock of the one that answers is ahead, and it says `none`. After that nobody may show the value again, though all other
/// clocks say that there is time left.
// rule: N14 v1, N2 v1
#[test]
fn what_ended_for_one_ended_for_all() {
    for asks_by_swap in [false, true] {
        let disks = [(); 3].map(|()| SimDisk::default());
        let set_all = |to: u64| disks.iter().for_each(|disk| disk.set_clock(to));
        let (mut nodes, mut now, old) = three_on(&disks);
        let others: Vec<usize> = (0..3).filter(|n| *n != old).collect();
        set_all(100_000);
        assert!(ask_these(&mut nodes, &mut now, &[0, 1, 2], b"put k before").starts_with(b"ok "));
        assert!(ask_these(&mut nodes, &mut now, &[0, 1, 2], b"put k v ttl 10").starts_with(b"ok "));
        disks[old].set_clock(109_999);
        assert_eq!(who_answers(&mut nodes, &mut now, &[0, 1, 2], b"get k"), (old, b"value v".to_vec()));
        disks[old].set_clock(110_000);
        let (line, right): (&[u8], &[u8]) = if asks_by_swap { (b"swap k v w", b"no") } else { (b"get k", b"none") };
        assert_eq!(who_answers(&mut nodes, &mut now, &[0, 1, 2], line), (old, right.to_vec()));
        // Its own clock is set back.
        set_all(100_000);
        assert_eq!(who_answers(&mut nodes, &mut now, &[0, 1, 2], b"get k"), (old, b"none".to_vec()));
        // It is cut off, and others answer.
        assert_eq!(ask_these(&mut nodes, &mut now, &others, b"get k"), b"none");
        assert_eq!(ask_these(&mut nodes, &mut now, &others, b"swap k v w"), b"no");
        assert_eq!(ask_these(&mut nodes, &mut now, &others, b"swap k before w"), b"no");
        // All of them start again.
        drop(nodes);
        let (mut nodes, mut now, _) = three_on(&disks);
        assert_eq!(ask_these(&mut nodes, &mut now, &[0, 1, 2], b"get k"), b"none");
        assert!(ask_these(&mut nodes, &mut now, &[0, 1, 2], b"put k v ttl 10").starts_with(b"ok "));
        assert_eq!(ask_these(&mut nodes, &mut now, &others, b"get k"), b"value v", "a new write begins anew");
    }
}

/// One that is cut off, and whose clock is ahead, can't say alone that something has ended.
// rule: N14 v1, N3 v2
#[test]
fn nobody_ends_a_key_alone() {
    let disks = [(); 3].map(|()| SimDisk::default());
    let (mut nodes, mut now, old) = three_on(&disks);
    let others: Vec<usize> = (0..3).filter(|n| *n != old).collect();
    assert!(ask_these(&mut nodes, &mut now, &[0, 1, 2], b"put k v ttl 10").starts_with(b"ok "));
    disks[old].wait(11_000);
    for step in 0..1000 {
        now += 5;
        nodes[old].line(2 * step, b"get k");
        nodes[old].line(2 * step + 1, b"swap k v w");
        for out in nodes[old].work(now).unwrap() {
            assert!(!matches!(&out, Out::Answer(_, text) if text != b"retry"), "{out:?} without the others");
        }
    }
    assert_eq!(ask_these(&mut nodes, &mut now, &others, b"get k"), b"value v");
    assert!(ask_these(&mut nodes, &mut now, &others, b"swap k v w").starts_with(b"ok "));
    // What the first one wrote down meanwhile doesn't count, and nothing of the time is left.
    disks.iter().for_each(|disk| disk.wait(20_000));
    talk(&mut nodes, &mut now, 3000, &mut vec![]);
    assert_eq!(ask_these(&mut nodes, &mut now, &[0, 1, 2], b"get k"), b"value w");
}

/// Lines in one go, with a time that begins when each is taken. None of them is safe yet when the next one looks.
// rule: N14 v1, N13 v2, N4 v3
#[test]
fn times_of_lines_that_come_together() {
    let disk = SimDisk::default();
    let mut node = Alone::new(&disk);
    let lines: [&[u8]; 8] = [
        b"put a old", b"put a 1 ttl 2", b"get a", b"put b 1 ttl 1", b"put b 2", b"put c 1 ttl 1", b"swap c 1 2", b"put d 1 ttl 1",
    ];
    let said = node.ask(&lines);
    assert_eq!(said[2], b"value 1");
    assert!([0, 1, 3, 4, 5, 6, 7].iter().all(|n| said[*n].starts_with(b"ok ")), "{said:?}");
    disk.wait(1999);
    assert_eq!(node.ask(&[b"get a", b"get b", b"get c", b"get d", b"swap d 1 2"]), [&b"value 1"[..], b"value 2", b"value 2", b"none", b"no"]);
    disk.wait(1);
    let said = node.ask(&[b"swap a 1 2", b"get a", b"swap a old 2", b"put a 3 ttl 1", b"get a", b"swap a 3 4"]);
    assert_eq!(said[..3], [b"no".to_vec(), b"none".to_vec(), b"no".to_vec()]);
    assert_eq!(said[4], b"value 3");
    assert!(said[5].starts_with(b"ok "));
    disk.wait(5000);
    drop(node);
    assert_eq!(Alone::new(&disk).ask(&[b"get a", b"get b", b"get c", b"get d"]), [&b"value 4"[..], b"value 2", b"value 2", b"none"]);
}

/// Lines that come at the same moment are carried out one after the other, though nothing of them is safe yet.
// rule: N13 v2, N4 v3
#[test]
fn swaps_that_come_together() {
    let disk = SimDisk::default();
    let mut node = Alone::new(&disk);
    let lines: [&[u8]; 9] = [
        b"put a 1", b"swap a 1 2", b"swap a 1 3", b"swap a 2 4", b"get a", b"del a", b"swap a 4 5", b"put a 4", b"swap a 4 5",
    ];
    let said: Vec<String> = node.ask(&lines).into_iter().map(|a| String::from_utf8(a).unwrap()).collect();
    let short: Vec<&str> = said.iter().map(|a| if a.starts_with("ok ") { "ok" } else { a }).collect();
    assert_eq!(short, ["ok", "ok", "no", "ok", "value 4", "ok", "no", "ok", "ok"]);
    assert_eq!(node.ask(&[b"swap a 5 6", b"swap a 5 7", b"get a"])[1..], [b"no".to_vec(), b"value 6".to_vec()]);
    // So long that the disk holds it in two parts.
    let long = "v".repeat(1_000_000);
    let lines = [format!("put l {long}"), format!("swap l {long}v 1"), format!("swap l {long} {long}"), "swap l v 2".into(), format!("swap l {long} 3")];
    let said = node.ask(&lines.each_ref().map(|l| l.as_bytes()));
    assert!(said[1].starts_with(b"error ") && said[3] == b"no", "{said:?}");
    assert!([0, 2, 4].iter().all(|n| said[*n].starts_with(b"ok ")), "{said:?}");
    // Another life finds it on the disk.
    drop(node);
    assert_eq!(Alone::new(&disk).ask(&[b"swap a 5 7", b"get a"]), [b"no".to_vec(), b"value 6".to_vec()]);
}

/// Some nodes of a group, each with its folder. Who ends isn't there any more.
struct Few {
    disks: Vec<SimDisk>,
    nodes: Vec<Option<Node<SimDisk>>>,
    /// It runs, and nobody can reach it.
    away: Option<usize>,
    now: u64,
    /// For other random numbers in each start.
    starts: u64,
}

impl Few {
    fn new(count: usize) -> Few {
        Few { disks: (0..count).map(|_| SimDisk::default()).collect(), nodes: (0..count).map(|_| None).collect(), away: None, now: 0, starts: 0 }
    }

    fn start(&mut self, who: &[usize]) {
        for n in who {
            self.starts += 1;
            self.nodes[*n] = Some(Node::open(self.disks[*n].clone(), *n, self.disks.len(), self.starts).unwrap());
        }
    }

    fn stop(&mut self, who: &[usize]) {
        who.iter().for_each(|n| self.nodes[*n] = None);
    }

    fn there(&self) -> Vec<usize> {
        (0..self.nodes.len()).filter(|n| self.nodes[*n].is_some()).collect()
    }

    /// Lets them talk for this time, with many a `put`, and returns who gave an `ok`.
    fn talk(&mut self, time: u64) -> Vec<usize> {
        let mut oks = vec![];
        for step in 0..time / 5 {
            self.now += 5;
            for n in self.there() {
                let node = self.nodes[n].as_mut().unwrap();
                if step % 5 == 0 {
                    node.line(step, b"put a 1");
                }
                let Ok(all) = node.work(self.now) else {
                    self.nodes[n] = None;
                    continue;
                };
                for out in all {
                    match out {
                        Out::Send(to, _) if self.away.is_some_and(|away| away == n || away == to) => {}
                        Out::Send(to, bytes) => self.nodes[to].iter_mut().for_each(|node| node.message(n, &bytes)),
                        Out::Answer(_, text) => oks.extend(text.starts_with(b"ok ").then_some(n)),
                    }
                }
            }
        }
        oks
    }

    /// The first ones of the group have a history, one of them loses its folder, and it begins again with those that didn't know it.
    fn begin_twice(&mut self) {
        let most = self.disks.len() / 2 + 1;
        let first: Vec<usize> = (0..most).collect();
        let second: Vec<usize> = [1].into_iter().chain(most..self.disks.len()).collect();
        self.start(&first);
        assert!(!self.talk(5000).is_empty());
        // Node 0 only believes that the others are gone.
        self.stop(&first[1..]);
        self.away = Some(0);
        self.disks[1] = SimDisk::default();
        self.start(&second);
        assert!(!self.talk(6000).is_empty());
    }
}

/// Node 0 has an older history. The others wait for each other after a loss of power, and it is there.
// rule: N5 v2, N7 v1, N12 v1
#[test]
fn one_with_an_older_history_ends_nobody_else() {
    // Node 0 can be one that starts again, too, or one that was only cut off and has worked.
    for (count, starts_again) in [(3, true), (5, true), (5, false)] {
        let mut few = Few::new(count);
        few.begin_twice();
        let last = count - 1;
        let here: Vec<usize> = (0..last).filter(|n| *n != 2).collect();
        few.stop(&[1, 3, 4][..count / 2]);
        few.stop(&[last]);
        few.away = None;
        if starts_again {
            few.start(&[0]);
        }
        let before = few.disks[0].everything();
        few.start(&here[1..]);
        assert!(few.talk(8000).is_empty(), "too few have the same history");
        assert_eq!(few.there(), here);
        few.start(&[last]);
        let oks = few.talk(5000);
        assert!(!oks.is_empty() && !oks.contains(&0));
        assert_eq!(few.there(), [&here[1..], &[last]].concat());
        assert!(few.disks[0].everything() == before);
    }
}

/// Node 0 comes back, and of the others there is only one that has worked with a third one before.
// rule: N7 v1
#[test]
fn who_comes_back_to_one_that_has_worked_ends() {
    let mut few = Few::new(3);
    few.begin_twice();
    few.stop(&[0, 2]);
    few.away = None;
    let before = few.disks[0].everything();
    few.start(&[0]);
    assert!(few.talk(5000).is_empty());
    assert_eq!(few.there(), [1]);
    assert!(few.disks[0].everything() == before);
}

/// Node 0 has a history and meets one that belongs to the group, but has nothing yet. The others may still have another history, so it
/// waits before it writes that down.
// rule: N7 v1
#[test]
fn who_comes_back_leaves_its_files_alone_at_first() {
    let mut few = Few::new(3);
    few.start(&[0, 1]);
    assert!(!few.talk(5000).is_empty());
    few.stop(&[0, 1]);
    few.disks[1] = SimDisk::default();
    few.start(&[1, 2]);
    // They wait 2.5 seconds for node 0, and nobody leads soon after that.
    assert!(few.talk(2700).is_empty());
    few.stop(&[1, 2]);
    let before = few.disks[0].everything();
    few.start(&[0, 2]);
    few.talk(200);
    assert!(few.disks[0].everything() == before);
    assert!(!few.talk(10_000).is_empty(), "the two are enough");
}

/// The group is stopped at each moment while it begins for the second time, and only one of the two comes back, together with the
/// one that has the older history. Either the two work, or they need the third one: because node 1 has lost its folder and waits
/// for it, or because only it can say which of two histories counts.
// rule: N5 v2, N7 v1
#[test]
fn a_second_beginning_that_was_cut_short() {
    let (mut works, mut ends) = (0, 0);
    for (time, back) in (2700..3700).step_by(20).flat_map(|time| [(time, 1), (time, 2)]) {
        let mut few = Few::new(3);
        few.start(&[0, 1]);
        assert!(!few.talk(5000).is_empty());
        few.stop(&[0, 1]);
        few.disks[1] = SimDisk::default();
        few.start(&[1, 2]);
        few.talk(time);
        few.stop(&[1, 2]);
        let before = few.disks[0].everything();
        few.start(&[0, back]);
        if !few.talk(10_000).is_empty() {
            works += 1;
            continue;
        }
        assert_eq!(few.there(), [0, back], "after {time} ms");
        few.start(&[3 - back]);
        assert!(!few.talk(10_000).is_empty(), "after {time} ms with node {back}");
        if few.there() == [1, 2] {
            ends += 1;
            assert!(few.disks[0].everything() == before, "after {time} ms with node {back} the files have changed");
        }
    }
    assert!(works > 0 && ends > 0, "{works} and {ends}");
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

// rule: N13 v2, N11 v1
#[test]
fn a_swap_from_a_damaged_value() {
    for line in ["swap b 2 3", "swap b 9 3"] {
        let disk = SimDisk::default();
        let mut node = Alone::new(&disk);
        node.ask(&[b"put a 1", b"put b 2"]);
        let mut bytes = disk.bytes("minikv.data").unwrap();
        let place = bytes.windows(2).rposition(|w| w == b"b2").unwrap() + 1;
        bytes[place] = b'9';
        disk.damage("minikv.data", Some(bytes));
        node.0.line(1, line.as_bytes());
        assert!(matches!(node.0.work(node.1 + 1), Err(Error::Damaged(_))), "{line}");
    }
}

/// Tells the stories of these seeds, four at the same time.
fn tell<T: Send>(seeds: std::ops::Range<u64>, story: fn(u64) -> Result<T, String>) -> Vec<T> {
    std::thread::scope(|scope| {
        let some = |part: usize| {
            let seeds = seeds.clone().skip(part).step_by(4);
            scope.spawn(move || {
                seeds.map(|seed| story(seed).unwrap_or_else(|what| panic!("seed {seed}: {what}"))).collect::<Vec<_>>()
            })
        };
        let threads: Vec<_> = (0..4).map(some).collect();
        threads.into_iter().flat_map(|thread| thread.join().unwrap()).collect()
    })
}

// rule: N1 v2, N2 v1, N3 v2, N5 v2, N6 v1, N7 v1, N11 v1, N13 v2, N14 v1
#[test]
fn stories_of_groups() {
    let told = tell(0..160, group_story);
    let sum = |of: fn(&testkit::GroupTold) -> u64| told.iter().map(of).sum::<u64>();
    let (won, late, timed, ended) = (sum(|t| t.won), sum(|t| t.late), sum(|t| t.timed), sum(|t| t.ended));
    assert!(won > 1000 && late > 1000, "{won} swaps worked, and {late} heard no");
    assert!(timed > 1000 && ended > 100, "{timed} writes had a time, and {ended} answers came after one was over");
}

// rule: N5 v2, N7 v1, N12 v1
#[test]
fn stories_of_two_histories() {
    // The seed 137 is one where a write was gone without a word at first.
    let told = tell(120..180, two_histories);
    assert!(told.iter().any(|t| t.ends > 0) && told.iter().any(|t| t.gone > 0), "nothing happened");
}
