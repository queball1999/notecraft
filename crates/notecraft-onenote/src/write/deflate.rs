//! A small deflate encoder for MSZIP blocks: one final block with the fixed Huffman code and a
//! greedy match search (RFC 1951 3.2.6). It compresses less than zlib does but every decoder
//! reads it, and it needs no dependency. Each MSZIP block is coded alone, which [MS-MCI] 2
//! allows (history may be used, not required).

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

struct Bits {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl Bits {
    fn put(&mut self, value: u32, count: u32) {
        self.acc |= u64::from(value) << self.n;
        self.n += count;
        while self.n >= 8 {
            self.out.push((self.acc & 0xFF) as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }

    /// A Huffman code goes out most significant bit first.
    fn code(&mut self, code: u32, len: u32) {
        let mut rev = 0u32;
        for i in 0..len {
            rev |= ((code >> i) & 1) << (len - 1 - i);
        }
        self.put(rev, len);
    }

    fn lit(&mut self, sym: u32) {
        match sym {
            0..=143 => self.code(0x30 + sym, 8),
            144..=255 => self.code(0x190 + sym - 144, 9),
            256..=279 => self.code(sym - 256, 7),
            _ => self.code(0xC0 + sym - 280, 8),
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.n > 0 {
            self.out.push((self.acc & 0xFF) as u8);
        }
        self.out
    }
}

fn at(b: &[u8], i: usize) -> u8 {
    b.get(i).copied().unwrap_or(0)
}

fn index_of<T: Copy + PartialOrd>(table: &[T], v: T) -> usize {
    let mut best = 0usize;
    for (i, t) in table.iter().enumerate() {
        if *t <= v {
            best = i;
        }
    }
    best
}

/// Compress `input` into one final fixed Huffman block.
pub fn deflate_fixed(input: &[u8]) -> Vec<u8> {
    let mut w = Bits {
        out: Vec::new(),
        acc: 0,
        n: 0,
    };
    w.put(1, 1); // BFINAL
    w.put(1, 2); // BTYPE 01: fixed Huffman
    let mut head: Vec<i64> = vec![-1; 1 << 14];
    let hash = |i: usize| -> usize {
        let v = (u32::from(at(input, i)) << 16)
            | (u32::from(at(input, i + 1)) << 8)
            | u32::from(at(input, i + 2));
        (v.wrapping_mul(0x9E37_79B1) >> 18) as usize
    };
    let mut i = 0usize;
    while i < input.len() {
        let mut best_len = 0usize;
        let mut best_dist = 0usize;
        if i + 3 <= input.len() {
            let h = hash(i);
            let cand = head.get(h).copied().unwrap_or(-1);
            if cand >= 0 {
                let c = cand as usize;
                let dist = i - c;
                if dist <= 32768 {
                    let mut l = 0usize;
                    while l < 258 && i + l < input.len() && at(input, c + l) == at(input, i + l) {
                        l += 1;
                    }
                    if l >= 3 {
                        best_len = l;
                        best_dist = dist;
                    }
                }
            }
            if let Some(s) = head.get_mut(h) {
                *s = i as i64;
            }
        }
        if best_len >= 3 {
            let li = index_of(&LEN_BASE, best_len as u16);
            w.lit(257 + li as u32);
            let extra = LEN_EXTRA.get(li).copied().unwrap_or(0);
            let base = LEN_BASE.get(li).copied().unwrap_or(3);
            w.put((best_len as u32) - u32::from(base), u32::from(extra));
            let di = index_of(&DIST_BASE, best_dist as u16);
            w.code(di as u32, 5);
            let dextra = DIST_EXTRA.get(di).copied().unwrap_or(0);
            let dbase = DIST_BASE.get(di).copied().unwrap_or(1);
            w.put((best_dist as u32) - u32::from(dbase), u32::from(dextra));
            // Index the skipped positions too so later matches can find them.
            for k in 1..best_len {
                if i + k + 3 <= input.len() {
                    let h = hash(i + k);
                    if let Some(s) = head.get_mut(h) {
                        *s = (i + k) as i64;
                    }
                }
            }
            i += best_len;
        } else {
            w.lit(u32::from(at(input, i)));
            i += 1;
        }
    }
    w.lit(256);
    w.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inflate::inflate_append;

    fn round(data: &[u8]) {
        let c = deflate_fixed(data);
        let mut out = Vec::new();
        inflate_append(&c, &mut out, 1 << 24).unwrap_or_default();
        assert_eq!(out, data);
    }

    #[test]
    fn small_and_repetitive_inputs() {
        round(b"");
        round(b"a");
        round(b"abcabcabcabcabcabc");
        round(&vec![7u8; 100_000][..32768]);
        let mixed: Vec<u8> = (0..20_000u32).map(|i| (i * i % 251) as u8).collect();
        round(&mixed);
        let high: Vec<u8> = (0..=255u8).cycle().take(5000).collect();
        round(&high);
    }
}
