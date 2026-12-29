//! A slow and simple version of what `minikv` answers, written from the contract and apart from the program.
//! It keeps everything in a list in memory and knows no files.

/// All keys and values, in no order, and the number of the last write.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reference {
    pairs: Vec<(Vec<u8>, Vec<u8>)>,
    pub number: u64,
}

/// What a command prints on stdout, and its exit code.
pub type Answer = (Vec<u8>, i32);

impl Reference {
    pub fn put(&mut self, key: &[u8], value: &[u8]) -> u64 {
        self.pairs.retain(|(k, _)| k != key);
        self.pairs.push((key.to_vec(), value.to_vec()));
        self.number += 1;
        self.number
    }

    pub fn del(&mut self, key: &[u8]) -> u64 {
        self.pairs.retain(|(k, _)| k != key);
        self.number += 1;
        self.number
    }

    pub fn value(&self, key: &[u8]) -> Option<Vec<u8>> {
        self.pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    }

    /// Sorted by the bytes of the keys.
    pub fn sorted(&self) -> Vec<(Vec<u8>, Vec<u8>)> {
        let mut all = self.pairs.clone();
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
        let lines = self.sorted().into_iter().map(|(k, v)| [k, b"\t".to_vec(), v, b"\n".to_vec()].concat());
        (lines.collect::<Vec<_>>().concat(), 0)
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

    fn line(&mut self, line: &[u8]) -> Option<u64> {
        if line == b"compact" {
            return Some(self.number);
        }
        let mut words = line.splitn(3, |b| *b == b' ');
        let (what, key, value) = (words.next()?, words.next(), words.next());
        let key = key.filter(|k| (1..=1024).contains(&k.len()))?;
        match (what, value) {
            (b"put", Some(value)) if value.len() <= 1_000_000 => Some(self.put(key, value)),
            (b"del", None) => Some(self.del(key)),
            _ => None,
        }
    }
}
