//! A small LZX encoder for tests, written from the LZXD format of [MS-PATCH] 2.2 (the format
//! a Cabinet uses for compression type 3). It does no matching of its own: the test names the
//! tokens (literals and matches) and the block layout, and the encoder writes the bit stream
//! with fixed complete Huffman codes. The decoded data is computed by replaying the tokens.
#![allow(dead_code, clippy::needless_range_loop, clippy::manual_range_contains)]

/// Block types of the format.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BlockKind {
    Verbatim,
    Aligned,
    Uncompressed,
}

#[derive(Clone, Copy, Debug)]
pub enum Token {
    Lit(u8),
    /// A match of `len` bytes (2 to 257) `offset` bytes back.
    Match {
        len: usize,
        offset: usize,
    },
}

struct Writer {
    out: Vec<u8>,
    word: u32,
    bits: u32,
}

impl Writer {
    fn new() -> Self {
        Self {
            out: Vec::new(),
            word: 0,
            bits: 0,
        }
    }

    fn put(&mut self, value: u32, n: u32) {
        for i in (0..n).rev() {
            self.word = (self.word << 1) | ((value >> i) & 1);
            self.bits += 1;
            if self.bits == 16 {
                self.out
                    .extend_from_slice(&(self.word as u16).to_le_bytes());
                self.word = 0;
                self.bits = 0;
            }
        }
    }

    /// Pad with zero bits to the next 16 bit boundary (nothing when already on one).
    fn pad(&mut self) {
        while self.bits != 0 {
            self.put(0, 1);
        }
    }

    fn at_boundary(&self) -> bool {
        self.bits == 0
    }
}

/// Code lengths of a complete code over the symbols `used` says yes to: with `u` such symbols
/// and `k` the least number with `2^k >= u`, `2^k - u` of them get `k - 1` bits and the rest
/// `k` bits. Other symbols get length 0.
fn complete_lens_where(n: usize, used: impl Fn(usize) -> bool) -> Vec<u8> {
    let count = (0..n).filter(|i| used(*i)).count().max(1);
    let mut k = 0u32;
    while (1usize << k) < count {
        k += 1;
    }
    let short = (1usize << k) - count;
    let mut lens = vec![0u8; n];
    let mut seen = 0usize;
    for (i, l) in lens.iter_mut().enumerate() {
        if used(i) {
            *l = if count == 1 {
                1
            } else if seen < short {
                (k - 1) as u8
            } else {
                k as u8
            };
            seen += 1;
        }
    }
    lens
}

fn complete_lens(n: usize, used: usize) -> Vec<u8> {
    complete_lens_where(n, |i| i < used)
}

/// Canonical codes for `lens`: (code, length) per symbol.
fn codes(lens: &[u8]) -> Vec<(u32, u32)> {
    let mut out = vec![(0u32, 0u32); lens.len()];
    let mut code = 0u32;
    for len in 1..=16u32 {
        for (sym, l) in lens.iter().enumerate() {
            if u32::from(*l) == len {
                out[sym] = (code, len);
                code += 1;
            }
        }
        code <<= 1;
    }
    out
}

fn extra_bits(slot: usize) -> u32 {
    if slot < 4 {
        0
    } else {
        ((slot as u32 - 2) / 2).min(17)
    }
}

fn bases(slots: usize) -> Vec<u32> {
    let mut v = Vec::new();
    let mut b = 0u32;
    for s in 0..slots {
        v.push(b);
        b += 1 << extra_bits(s);
    }
    v
}

pub fn slots_for(window_bits: u32) -> usize {
    match window_bits {
        15 => 30,
        16 => 32,
        17 => 34,
        18 => 36,
        19 => 38,
        20 => 42,
        _ => 50,
    }
}

/// Write `new` as differences from `prev` with a pretree: single deltas, zero runs (symbols 17
/// and 18), and runs of one new value (symbol 19).
fn write_lengths(w: &mut Writer, prev: &mut [u8], new: &[u8], from: usize, to: usize) {
    // The pretree: 20 symbols, a complete code.
    let pre = complete_lens(20, 20);
    for l in &pre {
        w.put(u32::from(*l), 4);
    }
    let pc = codes(&pre);
    let emit = |w: &mut Writer, sym: usize| {
        let (c, l) = pc[sym];
        w.put(c, l);
    };
    let mut x = from;
    while x < to {
        // A run of zeros.
        let mut zeros = 0;
        while x + zeros < to && new[x + zeros] == 0 {
            zeros += 1;
        }
        if zeros >= 20 {
            let n = zeros.min(51);
            emit(w, 18);
            w.put((n - 20) as u32, 5);
            for i in x..x + n {
                prev[i] = 0;
            }
            x += n;
            continue;
        }
        if zeros >= 4 {
            let n = zeros.min(19);
            emit(w, 17);
            w.put((n - 4) as u32, 4);
            for i in x..x + n {
                prev[i] = 0;
            }
            x += n;
            continue;
        }
        // A run of one nonzero value of at least 4.
        let mut same = 1;
        while x + same < to && new[x + same] == new[x] && same < 5 {
            same += 1;
        }
        if new[x] != 0 && same >= 4 {
            let n = same;
            emit(w, 19);
            w.put((n - 4) as u32, 1);
            let z = (usize::from(prev[x]) + 17 - usize::from(new[x])) % 17;
            emit(w, z);
            for i in x..x + n {
                prev[i] = new[x];
            }
            x += n;
            continue;
        }
        let z = (usize::from(prev[x]) + 17 - usize::from(new[x])) % 17;
        emit(w, z);
        prev[x] = new[x];
        x += 1;
    }
}

pub struct Encoded {
    /// One compressed payload and its output size per frame (CFDATA block).
    pub frames: Vec<(Vec<u8>, usize)>,
    /// What the decoder must produce.
    pub data: Vec<u8>,
}

/// Encode `tokens` into frames of 32768 bytes, cut into blocks as `blocks` says (kind and size
/// in output bytes, summing to the size of the tokens). A token must not cross a frame or a
/// block boundary. `e8` writes the Intel E8 header with that translation size.
pub fn encode(
    window_bits: u32,
    blocks: &[(BlockKind, usize)],
    tokens: &[Token],
    e8: Option<u32>,
) -> Encoded {
    // Only the literals the stream uses have codes, so the length table has zero runs.
    let mut lit_used = [false; 256];
    for t in tokens {
        if let Token::Lit(b) = t {
            lit_used[usize::from(*b)] = true;
        }
    }
    let slots = slots_for(window_bits);
    let main_n = 256 + 8 * slots;
    let base = bases(slots);
    let mut data: Vec<u8> = Vec::new();
    let mut frames: Vec<(Vec<u8>, usize)> = Vec::new();
    let mut w = Writer::new();
    let mut frame_start = 0usize;
    let mut prev_main = vec![0u8; main_n];
    let mut prev_len = vec![0u8; 249];
    let mut r = [1usize; 3];
    let mut first = true;
    let mut toks = tokens.iter().peekable();
    for (kind, size) in blocks {
        let (kind, size) = (*kind, *size);
        if first {
            match e8 {
                Some(s) => {
                    w.put(1, 1);
                    w.put(s >> 16, 16);
                    w.put(s & 0xFFFF, 16);
                }
                None => w.put(0, 1),
            }
            first = false;
        }
        // Block header.
        w.put(
            match kind {
                BlockKind::Verbatim => 1,
                BlockKind::Aligned => 2,
                BlockKind::Uncompressed => 3,
            },
            3,
        );
        w.put((size >> 16) as u32, 8);
        w.put((size & 0xFFFF) as u32, 16);
        let main_lens;
        let len_lens;
        let aligned_lens = [3u8; 8];
        if kind == BlockKind::Uncompressed {
            // Padding to the next 16 bit boundary; a whole word when already on one.
            if w.at_boundary() {
                w.put(0, 16);
            } else {
                w.pad();
            }
            for v in r {
                w.out.extend_from_slice(&(v as u32).to_le_bytes());
            }
        } else {
            if kind == BlockKind::Aligned {
                for l in aligned_lens {
                    w.put(u32::from(l), 3);
                }
            }
            // Every match symbol has a code.
            main_lens = complete_lens_where(main_n, |i| i >= 256 || lit_used[i]);
            len_lens = complete_lens(249, 249);
            let mut pm = prev_main.clone();
            write_lengths(&mut w, &mut pm, &main_lens, 0, 256);
            write_lengths(&mut w, &mut pm, &main_lens, 256, main_n);
            prev_main = pm;
            let mut pl = prev_len.clone();
            write_lengths(&mut w, &mut pl, &len_lens, 0, 249);
            prev_len = pl;
            let mc = codes(&main_lens);
            let lc = codes(&len_lens);
            // Tokens of this block.
            let mut done = 0usize;
            while done < size {
                let Some(t) = toks.next() else { break };
                match *t {
                    Token::Lit(b) => {
                        let (c, l) = mc[usize::from(b)];
                        w.put(c, l);
                        data.push(b);
                        done += 1;
                    }
                    Token::Match { len, offset } => {
                        assert!(len >= 2 && len <= 257 && offset >= 1 && offset <= data.len());
                        let slot = if offset == r[0] {
                            0
                        } else if offset == r[1] {
                            r.swap(0, 1);
                            1
                        } else if offset == r[2] {
                            r.swap(0, 2);
                            2
                        } else {
                            let formatted = (offset + 2) as u32;
                            let mut s = 3;
                            while s + 1 < slots && base[s + 1] <= formatted {
                                s += 1;
                            }
                            r[2] = r[1];
                            r[1] = r[0];
                            r[0] = offset;
                            s
                        };
                        let header = (len - 2).min(7);
                        let (c, l) = mc[256 + slot * 8 + header];
                        w.put(c, l);
                        if header == 7 {
                            let (c, l) = lc[len - 9];
                            w.put(c, l);
                        }
                        if slot >= 3 {
                            let formatted = (offset + 2) as u32;
                            let extra = extra_bits(slot);
                            let v = formatted - base[slot];
                            if kind == BlockKind::Aligned && extra >= 3 {
                                if extra > 3 {
                                    w.put(v >> 3, extra - 3);
                                }
                                w.put(v & 7, 3);
                            } else if extra > 0 {
                                w.put(v, extra);
                            }
                        }
                        for _ in 0..len {
                            let b = data[data.len() - offset];
                            data.push(b);
                        }
                        done += len;
                    }
                }
                // Frame boundary reached: cut the frame.
                if data.len() - frame_start >= 32768 {
                    assert_eq!(data.len() - frame_start, 32768, "token crossed a frame");
                    w.pad();
                    frames.push((std::mem::take(&mut w.out), 32768));
                    frame_start = data.len();
                }
            }
            assert_eq!(done, size, "token crossed a block");
            continue;
        }
        // Raw bytes of an uncompressed block: taken from the tokens as literals.
        let mut done = 0usize;
        while done < size {
            let Some(t) = toks.next() else { break };
            let Token::Lit(b) = *t else {
                panic!("matches cannot be in an uncompressed block");
            };
            w.out.push(b);
            data.push(b);
            done += 1;
            if data.len() - frame_start >= 32768 {
                // The frame's input is the bytes written so far.
                if size % 2 == 1 && done == size {
                    w.out.push(0);
                }
                frames.push((std::mem::take(&mut w.out), 32768));
                frame_start = data.len();
            }
        }
        if size % 2 == 1 && done == size && data.len() != frame_start {
            w.out.push(0);
        }
    }
    if data.len() > frame_start {
        w.pad();
        let n = data.len() - frame_start;
        frames.push((std::mem::take(&mut w.out), n));
    }
    Encoded { frames, data }
}

/// A deterministic token stream of `total` bytes: literals, near and far matches, and repeats
/// of the last offsets, never crossing a frame or a block boundary.
pub fn gen_tokens(window_bits: u32, blocks: &[(BlockKind, usize)], seed: u64) -> Vec<Token> {
    let mut s = seed | 1;
    let mut next = move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s
    };
    let mut tokens = Vec::new();
    let mut pos = 0usize;
    let mut last: Vec<usize> = Vec::new();
    for (kind, size) in blocks {
        let end = pos + size;
        while pos < end {
            let frame_left = 32768 - pos % 32768;
            let room = (end - pos).min(frame_left);
            let r = next();
            let max_off = 1usize << window_bits;
            let want_match = *kind != BlockKind::Uncompressed && pos > 8 && room >= 2 && r % 3 != 0;
            if !want_match {
                tokens.push(Token::Lit(letter(r >> 8)));
                pos += 1;
                continue;
            }
            let len = (2 + (r >> 16) as usize % 60).min(room);
            let pick = (r >> 24) % 4;
            let offset = if pick == 0 && !last.is_empty() {
                last[(r >> 30) as usize % last.len()]
            } else if pick == 1 {
                1 + (r >> 32) as usize % pos.min(40)
            } else if pick == 2 {
                1 + (r >> 32) as usize % pos
            } else {
                1 + (r >> 32) as usize % pos.min(3000)
            };
            if offset > pos || offset > max_off {
                tokens.push(Token::Lit(b'z'));
                pos += 1;
                continue;
            }
            last.insert(0, offset);
            last.truncate(3);
            tokens.push(Token::Match { len, offset });
            pos += len;
        }
    }
    tokens
}

fn letter(r: u64) -> u8 {
    b'a' + (r % 17) as u8
}

/// Tokens for arbitrary bytes: literals, and matches found by a short backward search that
/// never cross a frame boundary.
pub fn simple_tokens(data: &[u8]) -> Vec<Token> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < data.len() {
        let room = (32768 - pos % 32768).min(data.len() - pos).min(257);
        let mut best = (0usize, 0usize);
        if room >= 3 {
            for back in 1..=pos.min(512) {
                let mut n = 0;
                while n < room && data[pos + n] == data[pos + n - back] {
                    n += 1;
                }
                if n > best.0 {
                    best = (n, back);
                }
            }
        }
        if best.0 >= 3 {
            out.push(Token::Match {
                len: best.0,
                offset: best.1,
            });
            pos += best.0;
        } else {
            out.push(Token::Lit(data[pos]));
            pos += 1;
        }
    }
    out
}

/// `data` as one block of `kind` (matches only in compressed blocks).
pub fn compress(data: &[u8], window_bits: u32, kind: BlockKind) -> Encoded {
    let tokens = if kind == BlockKind::Uncompressed {
        data.iter().map(|b| Token::Lit(*b)).collect()
    } else {
        simple_tokens(data)
    };
    encode(window_bits, &[(kind, data.len())], &tokens, None)
}
