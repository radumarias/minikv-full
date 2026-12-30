//! Real nodes on this computer, and clients that ask them over the network.

#[path = "program/group.rs"]
mod group;
mod program;
use group::*;
use program::*;
use std::io::{Read, Write};
use std::net::Shutdown;
use std::thread::sleep;
use std::time::{Duration, Instant};
use testkit::Random;

fn seconds(n: u64) -> Duration {
    Duration::from_secs(n)
}

/// Sends these lines in one piece to the node that answers, and returns all answers.
fn send_all(group: &Group, lines: &[String]) -> Vec<String> {
    let mut client = Client::new(&group.list[group.leader()]).unwrap();
    let text = lines.iter().map(|l| format!("{l}\n")).collect::<String>();
    let mut out = client.out.try_clone().unwrap();
    let writer = std::thread::spawn(move || out.write_all(text.as_bytes()));
    let answers = lines.iter().map(|_| client.answer().expect("an answer to each line")).collect();
    writer.join().unwrap().unwrap();
    answers
}

fn puts(range: std::ops::Range<usize>) -> Vec<String> {
    range.map(|n| format!("put key{n} value{n}")).collect()
}

fn all_are_there(group: &Group, count: usize) {
    let gets: Vec<String> = (0..count).map(|n| format!("get key{n}")).collect();
    let right: Vec<String> = (0..count).map(|n| format!("value value{n}")).collect();
    assert_eq!(send_all(group, &gets), right);
}

// rule: N1 v2, N2 v1, N5 v2
#[test]
fn the_example_of_the_user() {
    let mut group = Group::started(3);
    let (first, answer) = group.ask_all("put milk 2");
    let before = number(&answer);
    group.kill(first);
    let others: Vec<usize> = (0..3).filter(|n| *n != first).collect();
    assert_eq!(group.ask_some(&others, "get milk", seconds(10)).unwrap().1, "value 2");
    others.iter().for_each(|n| group.kill(*n));
    (0..3).for_each(|n| group.start(n));
    assert_eq!(group.ask_all("get milk").1, "value 2");
    assert!(number(&group.ask_all("put milk 3").1) > before);
    assert_eq!(group.ask_all("get milk").1, "value 3");
}

// rule: N4 v3
#[test]
fn many_lines_at_once() {
    let group = Group::started(3);
    let lines = "put a 1\nget a\nput a two words\nget a\ndel a\nget a\nputt a 1\n\nput a 1 ttl 0\ncompact\nget a";
    let answers = send_all(&group, &lines.split('\n').map(String::from).collect::<Vec<_>>());
    let numbers: Vec<u64> = [0, 2, 4].iter().map(|n| number(&answers[*n])).collect();
    assert!(numbers[0] < numbers[1] && numbers[1] < numbers[2]);
    assert_eq!([&answers[1], &answers[3], &answers[5], &answers[10]], ["value 1", "value two words", "none", "none"]);
    assert!(answers[6..10].iter().all(|a| a.starts_with("error ")), "{answers:?}");
    let many = send_all(&group, &puts(0..5000));
    assert!(many.windows(2).all(|two| number(&two[0]) < number(&two[1])));
    all_are_there(&group, 5000);
}

// rule: N13 v2, N4 v3
#[test]
fn swaps_in_lines() {
    let group = Group::started(3);
    let lines = [
        "put seat free", "swap seat free anna b", "get seat", "swap seat free bob", "swap nobody x y", "put e ", "swap e  x ttl 5", "get e",
        "swap e x", "swap  a b", "get seat",
    ];
    let answers = send_all(&group, &lines.map(String::from));
    let numbers = [0, 1, 5, 6].map(|n| number(&answers[n]));
    assert!(numbers.windows(2).all(|two| two[0] < two[1]));
    assert_eq!([2, 3, 4, 7, 10].map(|n| answers[n].as_str()), ["value anna b", "no", "no", "value x ttl 5", "value anna b"]);
    assert!(answers[8..10].iter().all(|a| a.starts_with("error ")), "{answers:?}");
}

// rule: N13 v2, N4 v3
#[test]
fn the_edges_of_a_swap() {
    let group = Group::started(1);
    group.leader();
    let mut client = Client::new(&group.list[0]).unwrap();
    let key = "k".repeat(1024);
    let (one, two) = ("1".repeat(1_000_000), "2".repeat(1_000_000));
    assert!(client.ask(&format!("put {key} {one}")).unwrap().starts_with("ok "));
    assert_eq!(client.ask(&format!("swap {key} {two} {one}")).unwrap(), "no");
    assert!(client.ask(&format!("swap {key} {one} {two}")).unwrap().starts_with("ok "));
    assert_eq!(client.ask(&format!("get {key}")).unwrap(), format!("value {two}"));
    assert!(client.ask(&format!("swap {key} {two} ")).unwrap().starts_with("ok "));
    assert_eq!(client.ask(&format!("get {key}")).unwrap(), "value ");
    let short = ["swap", "swap ", "swap a", "swap a ", "swap a 1", "swap  1 2", "Swap a 1 2", " swap a 1 2"].map(String::from);
    let long = [
        format!("swap {key}k 1 2"), format!("swap a {one}1 2"), format!("swap a 1 {two}2"), format!("swap {key} {one} {two}2"),
        format!("swap {}", "x".repeat(5_000_000)), format!("put a {one}1"), format!("put a {one} {one}"),
    ];
    for line in short.into_iter().chain(long) {
        let answer = client.ask(&line).unwrap();
        assert!(answer.starts_with("error "), "{} gave {answer}", &line[..line.len().min(30)]);
    }
    let mut bytes = |text: &[u8]| {
        client.send(text);
        client.bytes().unwrap()
    };
    assert!(bytes(b"put b \xff\r\n").starts_with(b"ok "));
    assert_eq!(bytes(b"swap b \xff 1\n"), b"no", "a carriage return belongs to the value");
    assert!(bytes(b"swap b \xff\r \x00\t \r\n").starts_with(b"ok "));
    assert_eq!(bytes(b"get b\n"), b"value \x00\t \r");
}

// rule: N14 v1, N4 v3
#[test]
fn times_in_lines() {
    let group = Group::started(3);
    let lines = [
        "put a 1 ttl 60", "get a", "put a 2 ttl 5s", "get a", "put a ttl 5", "get a", "put b 1 ttl 0", "put b 1 ttl 1000000001", "put b 1 ttl 0060",
        "put b  ttl 60", "get b",
    ];
    let answers = send_all(&group, &lines.map(String::from));
    assert_eq!([1, 3, 5, 10].map(|n| answers[n].as_str()), ["value 1", "value 2 ttl 5s", "value ttl 5", "value "]);
    assert!(answers[6..8].iter().all(|a| a.starts_with("error ")), "{answers:?}");
    let numbers = [0, 2, 4, 8, 9].map(|n| number(&answers[n]));
    assert!(numbers.windows(2).all(|two| two[0] < two[1]));
}

// rule: N14 v1, N13 v2
#[test]
fn keys_that_end() {
    let group = Group::started(3);
    let begin = Instant::now();
    let lines = [
        "put lock anna ttl 3", "get lock", "swap lock anna bert", "put key anna ttl 2", "put a 1 ttl 1", "put a 2", "put b old", "put b new ttl 1",
        "put c 1 ttl 1", "put c 1 ttl 60",
    ];
    let answers = send_all(&group, &lines.map(String::from));
    assert_eq!(answers[1], "value anna");
    assert!(answers.iter().enumerate().all(|(n, a)| n == 1 || a.starts_with("ok ")), "{answers:?}");
    if begin.elapsed() < Duration::from_millis(1500) {
        assert_eq!(group.ask_all("get key").1, "value anna");
    }
    sleep(seconds(4));
    for (line, right) in [("get key", "none"), ("swap key anna bert", "no"), ("get lock", "value bert"), ("get a", "value 2"), ("get b", "none"), ("get c", "value 1")] {
        assert_eq!(group.ask_all(line).1, right, "{line}");
    }
}

/// The time goes on, whoever answers and whoever is there.
// rule: N14 v1, N1 v2
#[test]
fn the_time_goes_on_without_the_one_that_began_it() {
    let mut group = Group::started(3);
    let mut other = Group::started(3);
    let begin = Instant::now();
    let (leader, answer) = group.ask_all("put a 1 ttl 13");
    number(&answer);
    group.kill(leader);
    number(&other.ask_all("put b 1 ttl 3").1);
    number(&other.ask_all("put c 1 ttl 3000").1);
    (0..3).for_each(|n| other.kill(n));
    assert_eq!(group.ask_all("get a").1, "value 1");
    sleep(seconds(5));
    (0..3).for_each(|n| other.start(n));
    assert_eq!(other.ask_all("get b").1, "none");
    assert_eq!(other.ask_all("get c").1, "value 1");
    sleep(seconds(14).saturating_sub(begin.elapsed()));
    assert_eq!(group.ask_all("get a").1, "none");
    group.start(leader);
    let last = (0..3).find(|n| *n != leader).unwrap();
    sleep(seconds(1));
    group.kill(last);
    assert_eq!(group.ask_all("get a").1, "none");
}

// rule: N14 v1, N9 v5
#[test]
fn a_stopped_node_and_keys_that_end() {
    let mut group = Group::started(1);
    group.leader();
    let answers = send_all(&group, &["put a 1 ttl 2", "put b 2", "put c old", "put c 3 ttl 2", "put d 4 ttl 1000", "put e 5 ttl 1"].map(String::from));
    assert!(answers.iter().all(|a| a.starts_with("ok ")));
    sleep(seconds(1));
    let dir = group.dir(0);
    group.kill(0);
    let before = files(&dir);
    // `say` sees to it that nothing stands on stderr.
    assert_eq!(say(&dir, "get b"), ("2\n".into(), 0));
    sleep(Duration::from_millis(1200));
    for key in ["a", "c", "e"] {
        assert_eq!(say(&dir, &format!("get {key}")), (String::new(), 1));
    }
    assert_eq!(say(&dir, "scan"), ("b\t2\nd\t4\n".into(), 0));
    assert!(files(&dir) == before);
    group.start(0);
    for (line, right) in [("get a", "none"), ("get c", "none"), ("get d", "value 4")] {
        assert_eq!(group.ask_all(line).1, right);
    }
    group.kill(0);
    assert_eq!(say(&dir, "scan"), ("b\t2\nd\t4\n".into(), 0));
}

/// The files of a node that the version before wrote. They are here as digits, 32 bytes on each line.
// rule: N14 v1, N6 v1
#[test]
fn a_node_of_the_version_before() {
    let digits: Vec<u8> = include_str!("old/minikv.node.hex").bytes().filter(u8::is_ascii_hexdigit).collect();
    let byte = |two: &[u8]| u8::from_str_radix(std::str::from_utf8(two).unwrap(), 16).unwrap();
    let mut group = Group::new(1);
    // It was started with this list, and so it has to be the same.
    group.list = vec!["127.0.0.1:9917".into()];
    let dir = group.dir(0);
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("minikv.node"), digits.chunks(2).map(byte).collect::<Vec<u8>>()).unwrap();
    std::fs::write(dir.join("minikv.txt"), include_bytes!("old/minikv.node.txt")).unwrap();
    assert_eq!(say(&dir, "scan"), ("a\t3 ttl 5s\nb\ttwo words\nc\t\n".into(), 0));
    group.start(0);
    assert_eq!(group.ask_all("get a").1, "value 3 ttl 5s");
    assert!(number(&group.ask_all("put d 1 ttl 1").1) > 7);
    sleep(Duration::from_millis(1100));
    for (line, right) in [("get b", "value two words"), ("get c", "value "), ("get d", "none"), ("get gone", "none")] {
        assert_eq!(group.ask_all(line).1, right, "{line}");
    }
}

/// Ten clients want the same seat, and the node that answers dies at some moment while they ask.
// rule: N13 v2, N1 v2, N2 v1
#[test]
fn only_one_wins_while_a_node_dies() {
    let mut group = Group::started(3);
    let mut heard = 0;
    for round in 0..6u64 {
        let leader = group.leader();
        number(&group.ask_all("put seat free").1);
        let names: Vec<String> = (0..10).map(|n| format!("client{round}-{n}")).collect();
        // Each begins at another node.
        let ask = |n: usize| group.ask_some(&[n % 3, (n + 1) % 3, (n + 2) % 3], &format!("swap seat free {}", names[n]), seconds(12));
        let ask = &ask;
        let said: Vec<String> = std::thread::scope(|scope| {
            let all: Vec<_> = (0..10).map(|n| scope.spawn(move || ask(n).expect("an answer").1)).collect();
            sleep(Duration::from_micros(round * 700));
            group.signal(leader, "-KILL");
            all.into_iter().map(|thread| thread.join().unwrap()).collect()
        });
        let winners: Vec<&String> = (0..10).filter(|n| said[*n].starts_with("ok ")).map(|n| &names[n]).collect();
        assert!(winners.len() < 2, "{said:?}");
        assert!(said.iter().all(|a| a == "no" || a.starts_with("ok ")), "{said:?}");
        let value = group.ask_all("get seat").1;
        let there = value.strip_prefix("value ").unwrap();
        assert!(names.iter().any(|name| name == there) && winners.iter().all(|name| *name == there), "{there}, but {winners:?} heard ok");
        heard += winners.len();
        group.kill(leader);
        group.start(leader);
    }
    assert!(heard > 0);
}

// rule: N4 v3
#[test]
fn the_edges_of_lines() {
    let group = Group::started(1);
    group.leader();
    let mut client = Client::new(&group.list[0]).unwrap();
    let mut random = Random::new(7);
    let odd: Vec<u8> = random.bytes(200_000).into_iter().filter(|b| *b != b'\n').collect();
    let long = vec![b'v'; 1_000_000];
    for value in [&b""[..], b" ", b"1\r", b"1 ttl 5s", b"ttl 5", b"\xff\x00\t", &odd, &long] {
        client.send(&[b"put odd ", value, b"\nget odd\n"].concat());
        assert!(client.answer().unwrap().starts_with("ok "));
        assert!(client.bytes().unwrap() == [b"value ", value].concat(), "{:?} came back differently", &value[..value.len().min(20)]);
    }
    let key = "k".repeat(1024);
    assert!(client.ask(&format!("put {key} 1")).unwrap().starts_with("ok "));
    assert_eq!(client.ask(&format!("get {key}")).unwrap(), "value 1");
    let wrong = [
        "put", "put a", "put  1", "get", "get ", "get a b", "del a b", "del ", "get a ", "PUT a 1", " get a", "scan", "ok 1", "retry",
        "put a 1 ttl 0", "put a 1 ttl 1000000001", "minikv-node", "minikv-node 1 0 x", "\r",
    ];
    let too_long = [format!("put a {}", "v".repeat(1_000_001)), format!("put {key}k 1"), format!("get {key}k"), "x".repeat(5_000_000)];
    for line in wrong.iter().map(|l| l.to_string()).chain(too_long) {
        let answer = client.ask(&line).unwrap();
        assert!(answer.starts_with("error "), "{} gave {answer}", &line[..line.len().min(30)]);
    }
    assert_eq!(client.ask("get a").unwrap(), "none", "a wrong line was carried out");
    // The last line has no line break, so nobody knows whether it was whole.
    client.send(b"put a 1\nput a 20");
    client.out.shutdown(Shutdown::Write).unwrap();
    assert!(client.answer().unwrap().starts_with("ok "));
    assert_eq!(client.bytes(), None);
    assert_eq!(group.ask(0, "get a").unwrap(), "value 1");
}

/// What a node takes is as long as what `load` takes, also with a time, and with any number of zeros in front of it.
// rule: N4 v3, N14 v1, S7 v2, N8 v1
#[test]
fn the_longest_lines_with_a_time() {
    let group = Group::started(1);
    let leader = group.leader();
    let mut client = Client::new(&group.list[leader]).unwrap();
    client.out.set_read_timeout(Some(seconds(60))).unwrap();
    let key = "k".repeat(1024);
    let line = |value: usize, end: &str| format!("put {key} {}{end}", "v".repeat(value));
    let zeros = "0".repeat(1_100_000);
    let many = format!(" ttl {zeros}60");
    for right in [line(1_000_000, " ttl 60"), line(999_999, " ttl 1000000000"), line(999_991, &many), line(1_000_000, &many)] {
        number(&client.ask(&right).unwrap());
        let value = right.split(' ').nth(2).unwrap();
        assert!(client.ask(&format!("get {key}")).unwrap() == format!("value {value}"), "{} bytes", value.len());
    }
    number(&client.ask(&format!("put a 1{many}")).unwrap());
    assert_eq!(client.ask("get a").unwrap(), "value 1");
    let over = [" ttl 60s", " ttl 1000000001", " ttl 0", " ttl ", " ttl 6 0", " ttl 60 ttl 60"].map(|end| line(1_000_000, end));
    let odd = ["", "1000000001", "60s", " 60", "6 0"].map(|end| format!("put a 2 ttl {zeros}{end}"));
    for wrong in over.into_iter().chain(odd).chain([line(1_000_001, " ttl 60"), format!("del a ttl {zeros}5"), format!("get a ttl {zeros}5")])
        .chain([format!("put a ttl {zeros}5"), format!("put ttl {zeros}5"), format!("put a 2 ttl{zeros}5"), format!("put {zeros} ttl {zeros}5")])
    {
        let answer = client.ask(&wrong).unwrap();
        assert!(answer.starts_with("error "), "a line that ends with {:?} gave {answer}", &wrong[wrong.len() - 12..]);
    }
    assert_eq!(client.ask("get a").unwrap(), "value 1", "a wrong line was carried out");
    assert_eq!(client.ask("get ttl").unwrap(), "none", "a wrong line was carried out");
    // Here `ttl` is the beginning of a value, however many zeros follow.
    number(&client.ask(&format!("put b ttl {}5", &zeros[..999_995])).unwrap());
    assert_eq!(client.ask("get b").unwrap().len(), 1_000_006);
    // Zeros without an end aren't kept.
    let before = group.memory(leader);
    client.send(b"put a 3 ttl ");
    (0..300).for_each(|_| assert!(client.send(zeros.as_bytes())));
    sleep(seconds(1));
    let memory = group.memory(leader);
    assert!(memory < before + 30_000, "{memory} kB, and {before} before");
    number(&client.ask("9").unwrap());
    assert_eq!(client.ask("get a").unwrap(), "value 3");
}

// rule: N3 v2, N5 v2
#[test]
fn with_too_few_nodes_there_is_only_retry() {
    let mut group = Group::new(3);
    group.start(0);
    group.start(2);
    assert!(number(&group.ask_all("put a 1").1) > 0, "a group starts without one that was never there");
    let leader = group.leader();
    group.kill(2 - leader);
    for line in ["put a 2", "del a", "get a", "get a"] {
        let start = Instant::now();
        assert_eq!(group.ask(leader, line).unwrap(), "retry");
        assert!(start.elapsed() < seconds(5), "{line} took {:?}", start.elapsed());
    }
    group.start(1);
    let (_, value) = group.ask_all("get a");
    assert!(["none", "value 1", "value 2"].contains(&value.as_str()), "{value}");
    // It doesn't change any more.
    group.start(2 - leader);
    assert_eq!(group.ask_all("get a").1, value);
}

// rule: N6 v1
#[test]
fn a_node_that_was_away_catches_up() {
    let mut group = Group::started(3);
    let away = (group.leader() + 1) % 3;
    group.kill(away);
    assert!(send_all(&group, &puts(0..1000)).iter().all(|a| a.starts_with("ok ")));
    group.start(away);
    sleep(seconds(5));
    group.kill(group.leader());
    all_are_there(&group, 1000);
}

/// All nodes start again at once with files that aren't small. The promise is for the release build, and this one is slower.
// rule: N5 v2, N6 v1
#[test]
fn a_restart_with_many_writes() {
    let mut group = Group::started(3);
    let lines: Vec<String> = (0..300_000).map(|n| format!("put key{n} {n:0100}")).collect();
    let answers = send_all(&group, &lines);
    // If another one began to lead in between, what it missed says `retry`.
    let stored = answers.iter().filter(|a| a.starts_with("ok ")).count();
    assert!(stored > 1000, "{stored}");
    let last = answers.iter().rposition(|a| a.starts_with("ok ")).unwrap();
    (0..3).for_each(|n| group.kill(n));
    (0..3).for_each(|n| group.start(n));
    assert_eq!(group.ask_all(&format!("get key{last}")).1, format!("value {last:0100}"));
}

/// A node that slept through a change of who answers must not say something old when it wakes up.
// rule: N2 v1, N5 v2
#[test]
fn a_node_that_was_asleep() {
    let group = Group::started(3);
    for round in 0..3 {
        let (sleeper, _) = group.ask_all(&format!("put a {round}"));
        let mut client = Client::new(&group.list[sleeper]).unwrap();
        group.signal(sleeper, "-STOP");
        let others: Vec<usize> = (0..3).filter(|n| *n != sleeper).collect();
        let (_, answer) = group.ask_some(&others, &format!("put a new{round}"), seconds(10)).unwrap();
        number(&answer);
        client.send(b"get a\n");
        group.signal(sleeper, "-CONT");
        let answer = client.answer().unwrap();
        assert!(answer == "retry" || answer == format!("value new{round}"), "{answer}");
    }
}

// rule: N7 v1
#[test]
fn a_folder_that_was_lost() {
    let mut group = Group::started(3);
    let lost = (group.leader() + 1) % 3;
    assert!(send_all(&group, &puts(0..1000)).iter().all(|a| a.starts_with("ok ")));
    group.kill(lost);
    std::fs::remove_dir_all(group.dir(lost)).unwrap();
    group.start(lost);
    sleep(seconds(5));
    group.kill(group.leader());
    all_are_there(&group, 1000);
    number(&group.ask_all("put new 1").1);
}

// rule: N7 v1, N12 v1
#[test]
fn a_lost_folder_waits_for_everybody() {
    let mut group = Group::started(3);
    let first = group.leader();
    let (second, third) = ((first + 1) % 3, (first + 2) % 3);
    number(&group.ask_all("put a 0").1);
    sleep(seconds(1));
    group.kill(third);
    number(&group.ask_all("put only 1").1);
    group.kill(second);
    std::fs::remove_dir_all(group.dir(second)).unwrap();
    group.kill(first);
    group.start(second);
    group.start(third);
    // Now the third one is behind, and the second one can't know it.
    assert_eq!(group.ask_some(&[second, third], "get only", seconds(12)), None);
    let said = group.stderr(second);
    assert!(said.contains(&format!("node {first}")), "{said}");
    assert!((1..5).contains(&said.lines().count()), "{said}");
    group.start(first);
    assert_eq!(group.ask_all("get only").1, "value 1");
}

// rule: N7 v1, N11 v1
#[test]
fn another_history() {
    let mut group = Group::new(3);
    group.start(0);
    group.start(1);
    number(&group.ask_all("put a 1").1);
    sleep(seconds(1));
    group.kill(0);
    group.kill(1);
    std::fs::remove_dir_all(group.dir(1)).unwrap();
    group.start(1);
    group.start(2);
    number(&group.ask_all("put b 2").1);
    let before = files(&group.dir(0));
    group.start(0);
    assert_eq!(ends(group.take(0)), (3, String::new()));
    assert!(group.stderr(0).contains("history"), "{}", group.stderr(0));
    assert!(files(&group.dir(0)) == before, "its files changed");
    assert_eq!(say(&group.dir(0), "get a"), ("1\n".into(), 0));
    assert_eq!(group.ask_all("get b").1, "value 2");
}

// rule: N8 v1
#[test]
fn clients_that_behave_badly() {
    let mut group = Group::started(3);
    let leader = group.leader();
    let address = group.list[leader].clone();
    assert!(group.ask(leader, &format!("put large {}", "v".repeat(1_000_000))).unwrap().starts_with("ok "));
    let start = |what: fn(Client)| {
        let client = Client::new(&address).unwrap();
        std::thread::spawn(move || what(client))
    };
    start(|mut c| {
        // Asks again and again, and never reads.
        while c.send(b"get large\n") {}
    });
    start(|mut c| {
        (0..100).for_each(|_| assert!(c.send(&[b'x'; 1_000_000])));
        sleep(seconds(60));
    });
    start(|mut c| {
        let mut random = Random::new(1);
        while c.send(&random.bytes(5000)) {
            let _ = c.out.set_nonblocking(true);
            let _ = c.out.read(&mut [0; 100_000]);
            let _ = c.out.set_nonblocking(false);
        }
    });
    for _ in 0..20 {
        start(|mut c| assert!(c.send(b"put broken ha")));
    }
    let begin = Instant::now();
    let good: Vec<_> = (0..50)
        .map(|who| {
            let address = address.clone();
            std::thread::spawn(move || {
                let mut client = Client::new(&address).unwrap();
                for n in 0..40 {
                    number(&client.ask(&format!("put good{who} {n}")).unwrap());
                    assert_eq!(client.ask(&format!("get good{who}")).unwrap(), format!("value {n}"));
                }
            })
        })
        .collect();
    good.into_iter().for_each(|thread| thread.join().unwrap());
    assert!(begin.elapsed() < seconds(60), "it took {:?}", begin.elapsed());
    assert!(group.is_running(leader));
    assert_eq!(group.ask_all("get broken").1, "none");
}

/// Each of these lines is short, and the value that it misses is long.
// rule: N8 v1, N13 v2
#[test]
fn many_a_swap_of_a_long_value() {
    let group = Group::started(1);
    let leader = group.leader();
    assert!(group.ask(leader, &format!("put large {}", "v".repeat(1_000_000))).unwrap().starts_with("ok "));
    number(&group.ask(leader, "put small 1").unwrap());
    let mut busy = Client::new(&group.list[leader]).unwrap();
    assert!(busy.send(&b"swap large x y\n".repeat(20_000)));
    let mut other = Client::new(&group.list[leader]).unwrap();
    let begin = Instant::now();
    for _ in 0..20 {
        assert_eq!(other.ask("get small").unwrap(), "value 1");
    }
    assert!(begin.elapsed() < seconds(2), "20 answers took {:?}", begin.elapsed());
    assert!((0..20_000).all(|_| busy.answer().unwrap() == "no"));
}

/// The 501st connection takes the place of the one that was quiet for the longest time. This one waits only for 10 seconds.
// rule: N8 v1
#[test]
fn very_many_connections() {
    let group = Group::started(1);
    group.leader();
    sleep(seconds(1));
    let mut all: Vec<Client> = (0..500).map(|_| Client::new(&group.list[0]).unwrap()).collect();
    for client in &mut all {
        assert_eq!(client.ask("get a").unwrap(), "none");
    }
    let mut one_more = Client::new(&group.list[0]).unwrap();
    assert_eq!(one_more.ask("get a"), None, "nobody was quiet for 10 seconds");
    sleep(seconds(11));
    assert_eq!(all[0].ask("get a").unwrap(), "none");
    let mut one_more = Client::new(&group.list[0]).unwrap();
    assert_eq!(one_more.ask("get a").unwrap(), "none");
    assert_eq!(all[1].ask("get a"), None, "the quietest one is closed");
    assert_eq!(all[0].ask("get a").unwrap(), "none");
    assert_eq!(all[2].ask("get a").unwrap(), "none");
}

/// All seats are taken, and nobody has to go when another node comes.
// rule: N8 v1
#[test]
fn a_node_takes_no_seat() {
    let mut group = Group::new(2);
    group.start(0);
    sleep(seconds(1));
    let mut all: Vec<Client> = (0..500).map(|_| Client::new(&group.list[0]).unwrap()).collect();
    assert!(all.iter_mut().all(|client| client.ask("get a").unwrap() == "retry"));
    sleep(seconds(11));
    group.start(1);
    sleep(seconds(5));
    // Nobody else connects, because that one would push somebody out.
    let answers: Vec<_> = all.iter_mut().map(|client| client.ask("get a").unwrap()).collect();
    assert!(answers.iter().all(|a| *a == answers[0]));
    // All seats are still taken at node 0, so only node 1 can be asked over a new connection.
    assert!(answers[0] == "none" || group.ask(1, "get a").unwrap() == "none", "the two don't work together");
}

// rule: N8 v1
#[test]
fn who_reads_nothing_takes_little_room() {
    let group = Group::started(1);
    let leader = group.leader();
    assert!(group.ask(leader, &format!("put large {}", "v".repeat(1_000_000))).unwrap().starts_with("ok "));
    let many: Vec<Client> = (0..50)
        .map(|_| {
            let mut client = Client::new(&group.list[leader]).unwrap();
            assert!(client.send(&b"get large\n".repeat(100)));
            client
        })
        .collect();
    sleep(seconds(3));
    let memory = group.memory(leader);
    assert!(memory < 130_000, "{memory} kB for {} clients", many.len());
}

// rule: N9 v5, N13 v2
#[test]
fn the_folder_belongs_to_the_node() {
    let mut group = Group::started(3);
    let (n, answer) = group.ask_all("put milk 2");
    number(&answer);
    number(&group.ask(n, "put bread 3").unwrap());
    let dir = group.dir(n);
    for stopped in [false, true] {
        if stopped {
            sleep(seconds(5));
            group.kill(n);
        } else {
            assert_eq!(say(&dir, "get milk"), (String::new(), 3));
            assert_eq!(say(&dir, "scan"), (String::new(), 3));
        }
        for command in ["put a 1", "put a 1 ttl 5", "del a", "compact", "repair", "swap milk 2 3", "swap milk 1 3", "swap a 1 2"] {
            let before = files(&dir);
            assert_eq!(say(&dir, command), (String::new(), 3), "{command}");
            assert!(!stopped || files(&dir) == before);
        }
        assert_eq!(load(&dir, b"put a 1\n"), (vec![], 3));
        assert_eq!(batch(&dir, b"put a 1\n"), (vec![], 3));
        assert_eq!(say(&dir.join("minikv.node"), "put a 1"), (String::new(), 3));
    }
    let before = files(&dir);
    assert_eq!(say(&dir, "get milk"), ("2\n".into(), 0));
    assert_eq!(say(&dir, "get nothing"), (String::new(), 1));
    assert_eq!(say(&dir, "scan"), ("bread\t3\nmilk\t2\n".into(), 0));
    assert!(files(&dir) == before);
    assert_eq!(files(&dir).iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["minikv.node", "minikv.txt"]);
}

// rule: N9 v5, N3 v2, S26 v1
#[test]
fn writes_of_which_nobody_is_sure() {
    let mut group = Group::started(3);
    let (n, _) = group.ask_all("put early 1");
    sleep(seconds(1));
    let mut client = Client::new(&group.list[n]).unwrap();
    (0..3).filter(|other| *other != n).for_each(|other| group.kill(other));
    assert_eq!(client.ask("put late 1").unwrap(), "retry");
    group.kill(n);
    for (args, right) in [(vec!["get", "late"], ("", 1)), (vec!["get", "early"], ("1\n", 0)), (vec!["scan"], ("early\t1\n", 0)), (vec!["count"], ("1\n", 0)), (vec!["count", "late"], ("0\n", 0))] {
        let args: Vec<&[u8]> = args.iter().map(|a| a.as_bytes()).collect();
        let out = command(&group.dir(n), &args).output().unwrap();
        assert_eq!((String::from_utf8(out.stdout).unwrap().as_str(), out.status.code().unwrap()), right);
        let said = String::from_utf8(out.stderr).unwrap();
        assert!(said.contains("newer"), "{said:?}");
    }
}

/// Somebody looks at the folder in peace, and the node starts all the same.
// rule: N9 v5, N10 v1
#[test]
fn a_long_look_holds_up_no_node() {
    let mut group = Group::started(1);
    let large = "v".repeat(500_000);
    for n in 0..4 {
        number(&group.ask_all(&format!("put k{n} {large}")).1);
    }
    group.kill(0);
    let look = command(&group.dir(0), &[b"scan"]).stdout(std::process::Stdio::piped()).spawn().unwrap();
    sleep(seconds(1));
    group.start(0);
    number(&group.ask_all("put k0 new").1);
    let out = look.wait_with_output().unwrap();
    assert!(out.status.success());
    let right: String = (0..4).map(|n| format!("k{n}\t{large}\n")).collect();
    assert!(out.stdout == right.as_bytes());
}

// rule: N9 v5
#[test]
fn an_ordinary_store_is_no_node() {
    let group = Group::new(1);
    let dir = group.dir(0);
    say(&dir, "put a 1");
    let before = files(&dir);
    assert_eq!(ends(group.run(0, "0", &group.list[0])), (3, String::new()));
    assert!(files(&dir) == before);
    std::fs::remove_file(dir.join("minikv.data")).unwrap();
    assert_eq!(ends(group.run(0, "0", &group.list[0])), (3, String::new()));
    assert_eq!(files(&dir).len(), 1);
}

// rule: N10 v1
#[test]
fn started_wrong() {
    let group = Group::new(3);
    let three = group.list.join(",");
    let eight = free_addresses(8).join(",");
    let twice = format!("{0},{0},{1}", group.list[0], group.list[1]);
    let wrong = [
        ("3", three.as_str()),
        ("x", &three),
        ("-1", &three),
        ("+1", &three),
        ("", &three),
        ("99999999999999999999999", &three),
        ("0", &eight),
        ("0", &twice),
        ("0", ""),
        ("0", "localhost"),
        ("0", "localhost:"),
        ("0", ":7000"),
        ("0", "localhost:0"),
        ("0", "localhost:65536"),
        ("0", "localhost:7x"),
        ("0", "localhost:+7"),
        ("0", "localhost:7000,"),
        ("0", "localhost:7000,,localhost:7001"),
        ("0", "local host:7000"),
    ];
    for (id, list) in wrong {
        assert_eq!(ends(group.run(0, id, list)), (2, String::new()), "{id} {list}");
        assert!(!group.dir(0).exists(), "{id} {list} made a folder");
    }
    assert_eq!(say(&group.dir(0), "node 0"), (String::new(), 2));
    assert_eq!(say(&group.dir(0), "node 0 localhost:7000 more"), (String::new(), 2));
    assert!(!group.stderr(0).is_empty());
}

// rule: N10 v1
#[test]
fn started_differently_than_before() {
    let mut group = Group::started(3);
    group.ask_all("put a 1");
    let taken = Group::new(1);
    assert_eq!(ends(taken.run(0, "0", &group.list[0])), (3, String::new()), "the address is taken");
    let other = free_addresses(1).remove(0);
    assert_eq!(ends(group.run(0, "0", &format!("{other},{},{}", group.list[1], group.list[2]))), (3, String::new()), "it runs already");
    (0..3).for_each(|n| group.kill(n));
    let before = files(&group.dir(0));
    let [a, b, c] = [&group.list[0], &group.list[1], &group.list[2]];
    let differently = [("1", format!("{a},{b},{c}")), ("0", format!("{a},{c},{b}")), ("0", format!("{a},{b},{other}")), ("0", format!("{a},{b}"))];
    for (id, list) in differently {
        assert_eq!(ends(group.run(0, id, &list)), (3, String::new()), "{id} {list}");
        assert!(files(&group.dir(0)) == before);
    }
    (0..3).for_each(|n| group.start(n));
    assert_eq!(group.ask_all("get a").1, "value 1");
}

// rule: N12 v1
#[test]
fn lists_that_differ() {
    let mut group = Group::new(3);
    let odd = [&group.list[1], &group.list[0], &group.list[2]].map(String::as_str).join(",");
    group.start(0);
    group.start(1);
    group.start_with(2, &odd);
    let begin = Instant::now();
    while group.ask(2, "get a").is_none() {
        assert!(begin.elapsed() < seconds(10), "it doesn't start");
    }
    while begin.elapsed() < seconds(10) {
        assert_eq!(group.ask(2, "get a").unwrap(), "retry");
        number(&group.ask_some(&[0, 1], "put a 1", seconds(10)).unwrap().1);
        sleep(Duration::from_millis(200));
    }
    let said: Vec<String> = (0..3).map(|n| group.stderr(n)).collect();
    assert!(said.iter().any(|s| s.contains("list")), "{said:?}");
    assert!(said.iter().all(|s| s.lines().count() < 8), "{said:?}");
}

// rule: N12 v1
#[test]
fn an_address_that_nobody_else_can_reach() {
    let mut group = Group::new(3);
    let odd = format!("{},192.0.2.1:7000,192.0.2.2:7000", group.list[0]);
    group.start_with(0, &odd);
    let other = Group::started(3);
    let named = Group::new(1);
    let nobody = format!("{},nobody.invalid:7000", named.list[0]);
    let child = named.run(0, "0", &nobody);
    other.leader();
    sleep(seconds(3));
    assert!(group.stderr(0).contains("reach"), "{:?}", group.stderr(0));
    assert_eq!((0..3).map(|n| other.stderr(n)).collect::<String>(), "");
    assert!(named.stderr(0).contains("nobody.invalid"), "{:?}", named.stderr(0));
    let mut child = child;
    child.kill().unwrap();
    child.wait().unwrap();
}

// rule: N11 v1
#[test]
fn damaged_files_end_a_node() {
    let mut group = Group::started(3);
    let n = (group.leader() + 1) % 3;
    assert!(send_all(&group, &puts(0..200)).iter().all(|a| a.starts_with("ok ")));
    sleep(seconds(1));
    group.kill(n);
    let file = group.dir(n).join("minikv.node");
    let good = std::fs::read(&file).unwrap();
    let all = say(&group.dir(n), "scan");
    // The file has two pages of 4096 bytes in front, and the one with the higher number counts.
    let number = |page: usize| u64::from_le_bytes(good[page + 8..page + 16].try_into().unwrap());
    let (older, newer) = if number(0) < number(4096) { (0, 4096) } else { (4096, 0) };
    for place in [older + 9, good.len() / 2, good.len() - 1] {
        let mut bad = good.clone();
        bad[place] ^= 1;
        std::fs::write(&file, &bad).unwrap();
        assert_eq!(ends(group.run(n, &n.to_string(), &group.list.join(","))), (3, String::new()));
        assert!(group.stderr(n).contains("minikv.node"), "{}", group.stderr(n));
        assert_eq!(say(&group.dir(n), "get key1"), (String::new(), 3));
        assert!(std::fs::read(&file).unwrap() == bad);
    }
    std::fs::remove_file(&file).unwrap();
    assert_eq!(ends(group.run(n, &n.to_string(), &group.list.join(","))), (3, String::new()));
    all_are_there(&group, 200);
    // For the newer page the rest of the file makes up with certainty.
    let mut bad = good.clone();
    bad[newer + 9] ^= 1;
    std::fs::write(&file, &bad).unwrap();
    group.start(n);
    sleep(seconds(1));
    group.kill(n);
    assert_eq!(say(&group.dir(n), "scan"), all);
    // And one whose file goes away while it runs.
    std::fs::write(&file, &good).unwrap();
    group.start(n);
    sleep(seconds(1));
    std::fs::remove_file(&file).unwrap();
    assert_eq!(ends(group.take(n)), (3, String::new()));
}

// rule: N11 v1, N5 v2
#[test]
fn a_disk_without_room() {
    let mut group = Group::new(3);
    group.start(1);
    group.start(2);
    // Its files can't get longer than 400 blocks of 512 bytes.
    let stderr = group.dir(0).with_file_name("stderr0");
    let mut limited = std::process::Command::new("sh");
    limited.args(["-c", "trap '' XFSZ; ulimit -f 400; exec \"$0\" \"$@\"", EXE]).arg(group.dir(0)).args(["node", "0", &group.list.join(",")]);
    let child = limited.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped());
    let child = child.stderr(std::fs::File::create(stderr).unwrap()).spawn().unwrap();
    for n in 0..40 {
        number(&group.ask_all(&format!("put large{n} {}", "v".repeat(20_000))).1);
    }
    assert_eq!(ends(child).0, 3);
    assert!(!group.stderr(0).is_empty());
    assert!(group.ask_all("get large39").1.starts_with("value v"));
    group.start(0);
    sleep(seconds(3));
    let gone = 2 - group.ask_some(&[1, 2], "get a", seconds(1)).map_or(0, |(n, _)| n - 1);
    group.kill(gone);
    assert!(group.ask_all("get large0").1.starts_with("value v"));
}
