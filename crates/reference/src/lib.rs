//! A slow and simple version of what `minikv` answers, written from the contract and apart from the program.
//! It keeps everything in a list in memory and knows no files.

/// All keys and values, in no order, and the number of the last write.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reference {
    pairs: Vec<Pair>,
    pub number: u64,
    /// The time, in milliseconds. It goes on only if somebody changes it.
    pub now: u64,
}

#[derive(Clone, Debug, PartialEq)]
struct Pair {
    key: Vec<u8>,
    value: Vec<u8>,
    /// The time at which it is gone. Nothing for one that stays.
    end: Option<u64>,
}

/// What a command prints on stdout, and its exit code.
pub type Answer = (Vec<u8>, i32);

impl Reference {
    pub fn put(&mut self, key: &[u8], value: &[u8]) -> u64 {
        self.store(key, value, None)
    }

    pub fn put_for(&mut self, key: &[u8], value: &[u8], seconds: u64) -> u64 {
        self.store(key, value, Some(self.now + 1000 * seconds))
    }

    fn store(&mut self, key: &[u8], value: &[u8], end: Option<u64>) -> u64 {
        self.pairs.retain(|p| p.key != key);
        self.pairs.push(Pair { key: key.to_vec(), value: value.to_vec(), end });
        self.number += 1;
        self.number
    }

    pub fn del(&mut self, key: &[u8]) -> u64 {
        self.pairs.retain(|p| p.key != key);
        self.number += 1;
        self.number
    }

    /// The number of the write, or nothing if the value isn't the old one.
    pub fn swap(&mut self, key: &[u8], old: &[u8], new: &[u8]) -> Option<u64> {
        (self.value(key)? == old).then(|| self.put(key, new))
    }

    pub fn value(&self, key: &[u8]) -> Option<Vec<u8>> {
        self.sorted().into_iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// What is there now, sorted by the bytes of the keys.
    pub fn sorted(&self) -> Vec<(Vec<u8>, Vec<u8>)> {
        let there = self.pairs.iter().filter(|p| p.end.is_none_or(|end| self.now < end));
        let mut all: Vec<_> = there.map(|p| (p.key.clone(), p.value.clone())).collect();
        all.sort();
        all
    }

    pub fn get(&self, key: &[u8]) -> Answer {
        match self.value(key) {
            Some(value) => ([value, b"\n".to_vec()].concat(), 0),
            None => (vec![], 1),
        }
    }

    pub fn scan(&self) -> Answer {
        self.part(None, usize::MAX)
    }

    /// The first so many lines of a scan, or the first after this key.
    // rule: S27 v1
    pub fn part(&self, after: Option<&[u8]>, limit: usize) -> Answer {
        let left = self.sorted().into_iter().filter(|(k, _)| after.is_none_or(|after| &k[..] > after));
        let lines = left.take(limit).map(|(k, v)| [k, b"\t".to_vec(), v, b"\n".to_vec()].concat());
        (lines.collect::<Vec<_>>().concat(), 0)
    }

    // rule: S26 v1
    pub fn count(&self, prefix: &[u8]) -> Answer {
        let n = self.sorted().iter().filter(|(k, _)| k.len() >= prefix.len() && k.iter().zip(prefix).all(|(a, b)| a == b)).count();
        (format!("{n}\n").into_bytes(), 0)
    }

    /// Carries out the text that `load` gets on stdin.
    pub fn load(&mut self, text: &[u8]) -> Answer {
        let mut out = vec![];
        let mut lines: Vec<&[u8]> = text.split(|b| *b == b'\n').collect();
        if lines.last() == Some(&&b""[..]) {
            lines.pop();
        }
        for line in lines {
            let Some(number) = self.line(line) else { return (out, 2) };
            out.extend(format!("ok {number}\n").bytes());
        }
        (out, 0)
    }

    /// Carries out the text that `batch` gets on stdin.
    pub fn batch(&mut self, text: &[u8]) -> Answer {
        let mut after = self.clone();
        let has_compact = text.split(|b| *b == b'\n').any(|line| line == b"compact");
        if has_compact || after.load(text).1 != 0 {
            return (vec![], 2);
        }
        *self = after;
        (format!("ok {}\n", self.number).into_bytes(), 0)
    }

    fn line(&mut self, line: &[u8]) -> Option<u64> {
        if line == b"compact" {
            return Some(self.number);
        }
        let mut words = line.splitn(3, |b| *b == b' ');
        let (what, key, value) = (words.next()?, words.next(), words.next());
        let key = key.filter(|k| (1..=1024).contains(&k.len()))?;
        match (what, value) {
            (b"put", Some(value)) => match time_behind(value) {
                Some((value, seconds)) if value.len() <= 1_000_000 => Some(self.put_for(key, value, seconds?)),
                None if value.len() <= 1_000_000 => Some(self.put(key, value)),
                _ => None,
            },
            (b"del", None) => Some(self.del(key)),
            _ => None,
        }
    }
}

/// What stands before ` ttl ` and digits at the end of a text, and the seconds, if there can be so many. Nothing if the
/// text doesn't end like that.
fn time_behind(text: &[u8]) -> Option<(&[u8], Option<u64>)> {
    let digits = text.iter().rev().take_while(|b| b.is_ascii_digit()).count();
    let (before, digits) = text.split_at(text.len() - digits);
    let value = before.strip_suffix(b" ttl ").filter(|_| !digits.is_empty())?;
    // As long as it may still be right, one digit after the other.
    let seconds = digits.iter().try_fold(0, |all, d| Some(all * 10 + u64::from(d - b'0')).filter(|all| *all <= 1_000_000_000));
    Some((value, seconds.filter(|all| *all > 0)))
}
