//! The checksum of the files: CRC-64/XZ. It goes on from the one before, so it covers everything up to its place.

const POLYNOMIAL: u64 = 0xc96c_5795_d787_0f42;

/// `TABLES[n][b]` is what the byte `b` does to the checksum when `n` more bytes come after it.
static TABLES: [[u64; 256]; 8] = tables();

const fn tables() -> [[u64; 256]; 8] {
    let mut tables = [[0; 256]; 8];
    let mut i = 0;
    while i < 8 * 256 {
        let (n, b) = (i / 256, i % 256);
        tables[n][b] = if n == 0 {
            shifted(b as u64)
        } else {
            let before = tables[n - 1][b];
            (before >> 8) ^ tables[0][(before & 0xff) as usize]
        };
        i += 1;
    }
    tables
}

const fn shifted(mut value: u64) -> u64 {
    let mut bit = 0;
    while bit < 8 {
        value = if value & 1 == 1 { (value >> 1) ^ POLYNOMIAL } else { value >> 1 };
        bit += 1;
    }
    value
}

/// The checksum of everything that `before` covers, and then `bytes`.
pub(crate) fn checksum(before: u64, bytes: &[u8]) -> u64 {
    let mut sum = !before;
    let (eights, rest) = bytes.as_chunks::<8>();
    for eight in eights {
        let mixed = sum ^ u64::from_le_bytes(*eight);
        sum = 0;
        for (place, byte) in mixed.to_le_bytes().into_iter().enumerate() {
            sum ^= TABLES[7 - place][byte as usize];
        }
    }
    for byte in rest {
        sum = (sum >> 8) ^ TABLES[0][((sum ^ u64::from(*byte)) & 0xff) as usize];
    }
    !sum
}

/// What `before` must have been if the checksum of it and these bytes is `after`.
pub(crate) fn before(after: u64, bytes: &[u8]) -> u64 {
    // The highest byte says which entry of the table was used last.
    let mut which = [0; 256];
    (0..256).for_each(|b| which[(TABLES[0][b] >> 56) as usize] = b as u64);
    !bytes.iter().rev().fold(!after, |sum, byte| {
        let used = which[(sum >> 56) as usize];
        (sum ^ TABLES[0][used as usize]) << 8 | (used ^ u64::from(*byte))
    })
}

#[cfg(test)]
mod tests {
    use super::{before, checksum};

    // rule: S11 v2, S21 v1
    #[test]
    fn is_the_known_one_and_goes_on() {
        assert_eq!(checksum(0, b"123456789"), 0x995d_c9bb_df19_39fa);
        let text = b"whatever comes, in pieces of any length";
        for cut in 0..text.len() {
            assert_eq!(checksum(checksum(0, &text[..cut]), &text[cut..]), checksum(0, text));
            assert_eq!(before(checksum(0, text), &text[cut..]), checksum(0, &text[..cut]));
        }
    }
}
