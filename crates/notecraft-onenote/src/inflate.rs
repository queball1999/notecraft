//! DEFLATE decoding for MSZIP ([RFC1951], as used by [MS-MCI] 2 and 1.3).
//!
//! Written from RFC 1951 sections 3.2.1 to 3.2.7. The only twist is the one [MS-MCI] 2 states:
//! each MSZIP block is a separate deflate stream, "decoding trees MUST be discarded after each
//! RFC 1951 block, but the history buffer MUST be maintained". So the decoder appends to one
//! output vector for a whole folder and lets back references reach into earlier blocks.

use crate::cursor::le_uint;

/// Why a block did not decode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InflateError {
    /// The input ended inside a block.
    Truncated,
    /// A stored block length check failed (RFC 1951 3.2.4).
    BadStored,
    /// A Huffman table was over-subscribed or a code was not in the table.
    BadCode,
    /// A back reference reached before the start of the history.
    BadDistance,
    /// Reserved block type 3.
    BadBlockType,
    /// The output would exceed the cap.
    TooLarge,
}

const MAX_BITS: usize = 15;
const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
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
/// Order of the code length code lengths (RFC 1951 3.2.7).
const CL_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    bitbuf: u32,
    bitcnt: u32,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            bitbuf: 0,
            bitcnt: 0,
        }
    }

    /// Read `n` bits (at most 16), least significant bit first.
    fn bits(&mut self, n: u32) -> Result<u32, InflateError> {
        while self.bitcnt < n {
            let b = *self.data.get(self.pos).ok_or(InflateError::Truncated)?;
            self.pos += 1;
            self.bitbuf |= u32::from(b) << self.bitcnt;
            self.bitcnt += 8;
        }
        let v = self.bitbuf & ((1u32 << n) - 1);
        self.bitbuf >>= n;
        self.bitcnt -= n;
        Ok(v)
    }

    fn align_byte(&mut self) {
        self.bitbuf = 0;
        self.bitcnt = 0;
    }
}

/// A canonical Huffman code: how many codes of each length, and the symbols in code order.
struct Huffman {
    count: [u16; MAX_BITS + 1],
    symbol: Vec<u16>,
}

impl Huffman {
    /// Build from code lengths. An over-subscribed set is an error; an incomplete set is allowed
    /// (a single distance code is legal, RFC 1951 3.2.7).
    fn new(lengths: &[u8]) -> Result<Self, InflateError> {
        let mut count = [0u16; MAX_BITS + 1];
        for l in lengths {
            if let Some(c) = count.get_mut(usize::from(*l)) {
                *c += 1;
            }
        }
        let mut left: i32 = 1;
        for len in 1..=MAX_BITS {
            left <<= 1;
            left -= i32::from(count.get(len).copied().unwrap_or(0));
            if left < 0 {
                return Err(InflateError::BadCode);
            }
        }
        let mut offs = [0u16; MAX_BITS + 2];
        for len in 1..=MAX_BITS {
            let prev = offs.get(len).copied().unwrap_or(0);
            let c = count.get(len).copied().unwrap_or(0);
            if let Some(o) = offs.get_mut(len + 1) {
                *o = prev + c;
            }
        }
        let mut symbol = vec![0u16; lengths.len()];
        for (sym, l) in lengths.iter().enumerate() {
            let l = usize::from(*l);
            if l != 0 {
                if let Some(o) = offs.get_mut(l) {
                    if let Some(slot) = symbol.get_mut(usize::from(*o)) {
                        *slot = sym as u16;
                    }
                    *o += 1;
                }
            }
        }
        Ok(Self { count, symbol })
    }

    /// Decode one symbol bit by bit (RFC 1951 3.2.2 canonical codes).
    fn decode(&self, br: &mut Bits<'_>) -> Result<u16, InflateError> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for len in 1..=MAX_BITS {
            code |= br.bits(1)? as i32;
            let count = i32::from(self.count.get(len).copied().unwrap_or(0));
            if code - count < first {
                let i =
                    usize::try_from(index + (code - first)).map_err(|_| InflateError::BadCode)?;
                return self.symbol.get(i).copied().ok_or(InflateError::BadCode);
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err(InflateError::BadCode)
    }
}

fn fixed_tables() -> Result<(Huffman, Huffman), InflateError> {
    let mut l = [0u8; 288];
    for (i, v) in l.iter_mut().enumerate() {
        *v = match i {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    Ok((Huffman::new(&l)?, Huffman::new(&[5u8; 30])?))
}

fn dynamic_tables(br: &mut Bits<'_>) -> Result<(Huffman, Huffman), InflateError> {
    let nlen = br.bits(5)? as usize + 257;
    let ndist = br.bits(5)? as usize + 1;
    let ncode = br.bits(4)? as usize + 4;
    if nlen > 286 || ndist > 30 {
        return Err(InflateError::BadCode);
    }
    let mut cl = [0u8; 19];
    for i in 0..ncode {
        let v = br.bits(3)? as u8;
        if let Some(slot) = CL_ORDER.get(i).and_then(|k| cl.get_mut(*k)) {
            *slot = v;
        }
    }
    let clh = Huffman::new(&cl)?;
    let mut lengths = vec![0u8; nlen + ndist];
    let mut i = 0usize;
    while i < nlen + ndist {
        let sym = clh.decode(br)?;
        if sym < 16 {
            if let Some(s) = lengths.get_mut(i) {
                *s = sym as u8;
            }
            i += 1;
        } else {
            let (prev, rep) = match sym {
                16 => {
                    if i == 0 {
                        return Err(InflateError::BadCode);
                    }
                    (
                        lengths.get(i - 1).copied().unwrap_or(0),
                        3 + br.bits(2)? as usize,
                    )
                }
                17 => (0, 3 + br.bits(3)? as usize),
                _ => (0, 11 + br.bits(7)? as usize),
            };
            if i + rep > nlen + ndist {
                return Err(InflateError::BadCode);
            }
            for _ in 0..rep {
                if let Some(s) = lengths.get_mut(i) {
                    *s = prev;
                }
                i += 1;
            }
        }
    }
    // The end-of-block code must be present (RFC 1951 3.2.7).
    if lengths.get(256).copied().unwrap_or(0) == 0 {
        return Err(InflateError::BadCode);
    }
    let lit = Huffman::new(lengths.get(..nlen).unwrap_or(&[]))?;
    let dist = Huffman::new(lengths.get(nlen..).unwrap_or(&[]))?;
    Ok((lit, dist))
}

/// Decode one deflate stream (blocks up to and including the one marked final) from `input`,
/// appending to `out`. Back references may reach into `out` as it was before the call (the
/// history buffer of [MS-MCI] 2). `max_total` caps `out.len()`.
///
/// Returns the number of input bytes consumed.
pub fn inflate_append(
    input: &[u8],
    out: &mut Vec<u8>,
    max_total: usize,
) -> Result<usize, InflateError> {
    let mut br = Bits::new(input);
    loop {
        let last = br.bits(1)?;
        let ty = br.bits(2)?;
        match ty {
            0 => {
                // Stored: skip to a byte boundary, LEN and NLEN (RFC 1951 3.2.4).
                br.align_byte();
                let len_bytes = input
                    .get(br.pos..br.pos + 4)
                    .ok_or(InflateError::Truncated)?;
                let len = le_uint(len_bytes.get(..2).unwrap_or(&[])) as usize;
                let nlen = le_uint(len_bytes.get(2..).unwrap_or(&[])) as usize;
                if len != (!nlen & 0xFFFF) {
                    return Err(InflateError::BadStored);
                }
                br.pos += 4;
                let body = input
                    .get(br.pos..br.pos + len)
                    .ok_or(InflateError::Truncated)?;
                if out.len() + len > max_total {
                    return Err(InflateError::TooLarge);
                }
                out.extend_from_slice(body);
                br.pos += len;
            }
            1 => {
                let (lit, dist) = fixed_tables()?;
                codes(&mut br, out, &lit, &dist, max_total)?;
            }
            2 => {
                let (lit, dist) = dynamic_tables(&mut br)?;
                codes(&mut br, out, &lit, &dist, max_total)?;
            }
            _ => return Err(InflateError::BadBlockType),
        }
        if last == 1 {
            break;
        }
    }
    Ok(br.pos)
}

fn codes(
    br: &mut Bits<'_>,
    out: &mut Vec<u8>,
    lit: &Huffman,
    dist: &Huffman,
    max_total: usize,
) -> Result<(), InflateError> {
    loop {
        let sym = lit.decode(br)?;
        if sym < 256 {
            if out.len() >= max_total {
                return Err(InflateError::TooLarge);
            }
            out.push(sym as u8);
        } else if sym == 256 {
            return Ok(());
        } else {
            let li = usize::from(sym - 257);
            let base = *LENGTH_BASE.get(li).ok_or(InflateError::BadCode)?;
            let extra = *LENGTH_EXTRA.get(li).ok_or(InflateError::BadCode)?;
            let len = usize::from(base) + br.bits(u32::from(extra))? as usize;
            let ds = usize::from(dist.decode(br)?);
            let dbase = *DIST_BASE.get(ds).ok_or(InflateError::BadCode)?;
            let dextra = *DIST_EXTRA.get(ds).ok_or(InflateError::BadCode)?;
            let d = usize::from(dbase) + br.bits(u32::from(dextra))? as usize;
            if d > out.len() {
                return Err(InflateError::BadDistance);
            }
            if out.len() + len > max_total {
                return Err(InflateError::TooLarge);
            }
            let start = out.len() - d;
            for k in 0..len {
                let b = out
                    .get(start + k)
                    .copied()
                    .ok_or(InflateError::BadDistance)?;
                out.push(b);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const B1: &[u8] = &[
        0xCB, 0x48, 0xCD, 0xC9, 0xC9, 0x57, 0xC8, 0x40, 0x90, 0x3A, 0x0A, 0xE5, 0xF9, 0x45, 0x39,
        0x29, 0x8A, 0xC8, 0x62, 0x44, 0xCB, 0x00, 0x00,
    ];
    // Compressed with the first block as its history (a preset dictionary in the compressor).
    const B2: &[u8] = &[0xA3, 0x40, 0x2B, 0x49, 0x32, 0x00];

    #[test]
    fn dynamic_block_with_history_across_blocks() {
        let mut out = Vec::new();
        inflate_append(B1, &mut out, 1 << 20).unwrap();
        assert_eq!(out, "hello hello hello, world! ".repeat(3).as_bytes());
        let first_len = out.len();
        inflate_append(B2, &mut out, 1 << 20).unwrap();
        let tail = out.get(first_len..).unwrap();
        assert_eq!(tail, "world! hello hello hello, ".repeat(4).as_bytes());
        // The second block alone cannot decode: its references reach into the first block.
        let mut fresh = Vec::new();
        assert_eq!(
            inflate_append(B2, &mut fresh, 1 << 20),
            Err(InflateError::BadDistance)
        );
    }

    #[test]
    fn stored_and_fixed_blocks() {
        let mut out = Vec::new();
        inflate_append(
            &[0x01, 0x03, 0x00, 0xFC, 0xFF, 0x61, 0x62, 0x63],
            &mut out,
            100,
        )
        .unwrap();
        assert_eq!(out, b"abc");
        let mut out = Vec::new();
        inflate_append(&[0x4B, 0x4C, 0x4A, 0x4E, 0x84, 0x21, 0x00], &mut out, 100).unwrap();
        assert_eq!(out, b"abcabcabcabc");
    }

    #[test]
    fn caps_and_garbage() {
        let mut out = Vec::new();
        assert_eq!(
            inflate_append(B1, &mut out, 10),
            Err(InflateError::TooLarge)
        );
        for len in 0..B1.len() {
            let mut o = Vec::new();
            let _ = inflate_append(B1.get(..len).unwrap(), &mut o, 1000);
        }
        let mut o = Vec::new();
        assert!(inflate_append(&[0x07], &mut o, 10).is_err()); // block type 3
        let mut o = Vec::new();
        assert!(inflate_append(&[0x01, 0x03, 0x00, 0x00, 0x00], &mut o, 10).is_err());
    }
}
