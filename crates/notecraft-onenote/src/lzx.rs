//! LZX decoding for Cabinet folders with compression type 3 ([MS-PATCH] 2.2, the LZXD format
//! without reference data, which is what a Cabinet uses; Cabinet Format documentation,
//! CFFOLDER.typeCompress).
//!
//! The compressed stream is a sequence of 16 bit little endian words read most significant bit
//! first. The output is cut into frames of 32768 bytes, one frame per CFDATA block; the window
//! (the history for back references) is kept across frames. A frame ends on a 16 bit boundary:
//! the bits left in the last word are dropped and the next frame starts with the next CFDATA
//! block's bytes. Blocks have a 3 bit type (1 verbatim, 2 aligned offset, 3 uncompressed) and a
//! 24 bit size in output bytes; a block may span frames.
//!
//! Everything is bounded: the window is at most 2 MiB, a frame at most 32768 bytes, every
//! length is checked, and bad input is an [`LzxError`] value, never a panic.

/// Bytes in one frame ([MS-PATCH] 2.2: the output is divided into 32768 byte frames).
pub const FRAME_SIZE: usize = 32768;
/// Smallest and largest window sizes a Cabinet may use, as powers of two.
pub const MIN_WINDOW_BITS: u32 = 15;
pub const MAX_WINDOW_BITS: u32 = 21;

const NUM_PRETREE: usize = 20;
const NUM_LENGTH_SYMBOLS: usize = 249;
const NUM_ALIGNED: usize = 8;
const MIN_MATCH: usize = 2;
const MAX_CODE_LEN: usize = 16;

/// Why a frame did not decode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LzxError {
    /// The window size is outside 2^15 to 2^21.
    BadWindow,
    /// The input ended inside a frame.
    Truncated,
    /// A block header named a type that does not exist, or a size that does not fit.
    BadBlock,
    /// A Huffman code length table was over-subscribed or malformed.
    BadTree,
    /// A bit pattern that no code of the table matches.
    BadCode,
    /// A back reference reached before the start of the history or past the window.
    BadOffset,
    /// A match ran past the end of its frame or block.
    BadLength,
}

/// Position slots per window size ([MS-PATCH] 2.2.2.1: 30 for 2^15 up to 50 for 2^21).
fn position_slots(window_bits: u32) -> usize {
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

/// Extra bits of a position slot: 0 for slots 0 to 3, then 1, 1, 2, 2, 3, 3, ... up to 17.
fn extra_bits(slot: usize) -> u32 {
    if slot < 4 {
        0
    } else {
        ((slot as u32 - 2) / 2).min(17)
    }
}

/// First formatted offset of each position slot.
fn slot_bases(slots: usize) -> Vec<u32> {
    let mut v = Vec::with_capacity(slots + 1);
    let mut base = 0u32;
    for s in 0..slots {
        v.push(base);
        base = base.saturating_add(1u32 << extra_bits(s));
    }
    v
}

/// The input of one frame, as 16 bit words read most significant bit first.
struct Bits<'a> {
    data: &'a [u8],
    /// Bytes consumed, counting a missing byte of an odd tail as consumed.
    pos: usize,
    buf: u64,
    /// Bits in `buf` (they are its low bits).
    cnt: u32,
    /// How many of the low bits of `buf` are zero bits past the end of the input.
    virt: u32,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            buf: 0,
            cnt: 0,
            virt: 0,
        }
    }

    /// Load words until at least `n` bits (at most 32) are buffered. Words past the end of the
    /// input are zeros that cannot be consumed.
    fn fill(&mut self, n: u32) {
        while self.cnt < n {
            let word = match self.data.get(self.pos..) {
                Some([a, b, ..]) => {
                    self.pos += 2;
                    u64::from(*a) | (u64::from(*b) << 8)
                }
                Some([a]) => {
                    self.pos += 2;
                    u64::from(*a)
                }
                _ => {
                    self.virt += 16;
                    0
                }
            };
            self.buf = (self.buf << 16) | word;
            self.cnt += 16;
        }
    }

    fn peek(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        self.fill(n);
        ((self.buf >> (self.cnt - n)) & ((1u64 << n) - 1)) as u32
    }

    fn consume(&mut self, n: u32) -> Result<(), LzxError> {
        if self.cnt < n || self.cnt - n < self.virt {
            return Err(LzxError::Truncated);
        }
        self.cnt -= n;
        self.buf &= if self.cnt == 0 {
            0
        } else {
            (1u64 << self.cnt) - 1
        };
        Ok(())
    }

    fn bits(&mut self, n: u32) -> Result<u32, LzxError> {
        let v = self.peek(n);
        self.consume(n)?;
        Ok(v)
    }

    /// Drop the bits up to the next 16 bit boundary; when the position is already on one, a
    /// whole word of padding is dropped (the uncompressed block header, [MS-PATCH] 2.2.3.3).
    /// Afterwards the buffer is empty and `pos` is the next byte to read.
    fn align_for_raw(&mut self) -> Result<(), LzxError> {
        let drop = if self.cnt.is_multiple_of(16) {
            16
        } else {
            self.cnt % 16
        };
        self.fill(drop);
        self.consume(drop)?;
        // Hand back the whole words that were read ahead and not used.
        let real = (self.cnt - self.virt.min(self.cnt)) / 8;
        self.pos = self.pos.saturating_sub(real as usize);
        self.buf = 0;
        self.cnt = 0;
        self.virt = 0;
        Ok(())
    }
}

/// A canonical Huffman code (codes are assigned by length, then by symbol, and read most
/// significant bit first).
struct Huff {
    /// Codes of each length.
    count: [u16; MAX_CODE_LEN + 1],
    /// Symbols ordered by length, then by value.
    symbols: Vec<u16>,
}

impl Huff {
    fn new(lens: &[u8]) -> Result<Self, LzxError> {
        let mut count = [0u16; MAX_CODE_LEN + 1];
        for l in lens {
            let l = usize::from(*l);
            if l > MAX_CODE_LEN {
                return Err(LzxError::BadTree);
            }
            if let Some(c) = count.get_mut(l) {
                *c += 1;
            }
        }
        let mut left: i32 = 1;
        for c in count.iter().skip(1) {
            left <<= 1;
            left -= i32::from(*c);
            if left < 0 {
                return Err(LzxError::BadTree);
            }
        }
        let mut offsets = [0usize; MAX_CODE_LEN + 2];
        let mut total = 0usize;
        for (len, c) in count.iter().enumerate().skip(1) {
            if let Some(o) = offsets.get_mut(len) {
                *o = total;
            }
            total += usize::from(*c);
        }
        let mut symbols = vec![0u16; total];
        for (sym, l) in lens.iter().enumerate() {
            let l = usize::from(*l);
            if l != 0 {
                if let Some(o) = offsets.get_mut(l) {
                    if let Some(slot) = symbols.get_mut(*o) {
                        *slot = sym as u16;
                    }
                    *o += 1;
                }
            }
        }
        Ok(Self { count, symbols })
    }

    fn decode(&self, br: &mut Bits<'_>) -> Result<u16, LzxError> {
        let window = br.peek(MAX_CODE_LEN as u32);
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for len in 1..=MAX_CODE_LEN {
            code |= ((window >> (MAX_CODE_LEN - len)) & 1) as i32;
            let count = i32::from(self.count.get(len).copied().unwrap_or(0));
            if code - count < first {
                let at = (index + (code - first)) as usize;
                br.consume(len as u32)?;
                return self.symbols.get(at).copied().ok_or(LzxError::BadCode);
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err(LzxError::BadCode)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Verbatim,
    Aligned,
    Uncompressed,
}

struct Block {
    kind: Kind,
    remaining: usize,
    main: Option<Huff>,
    lengths: Option<Huff>,
    aligned: Option<Huff>,
    /// An uncompressed block of odd size is followed by one pad byte.
    odd_pad: bool,
}

/// The decoder state of one Cabinet folder: kept across its CFDATA blocks.
pub struct Lzx {
    window: Vec<u8>,
    wpos: usize,
    /// Bytes ever written to the window (saturating at its size).
    filled: usize,
    wbits: u32,
    bases: Vec<u32>,
    main_size: usize,
    main_lens: Vec<u8>,
    length_lens: Vec<u8>,
    r: [u32; 3],
    header_read: bool,
    e8_size: u32,
    frames: u32,
    block: Option<Block>,
}

impl Lzx {
    /// A decoder for a window of 2^`window_bits` bytes (15 to 21).
    pub fn new(window_bits: u32) -> Result<Self, LzxError> {
        if !(MIN_WINDOW_BITS..=MAX_WINDOW_BITS).contains(&window_bits) {
            return Err(LzxError::BadWindow);
        }
        let slots = position_slots(window_bits);
        let main_size = 256 + 8 * slots;
        Ok(Self {
            window: vec![0u8; 1usize << window_bits],
            wpos: 0,
            filled: 0,
            wbits: window_bits,
            bases: slot_bases(slots),
            main_size,
            main_lens: vec![0u8; main_size],
            length_lens: vec![0u8; NUM_LENGTH_SYMBOLS],
            r: [1, 1, 1],
            header_read: false,
            e8_size: 0,
            frames: 0,
            block: None,
        })
    }

    /// Decode one frame: `input` is the CFDATA payload, `frame_len` the CFDATA uncompressed size
    /// (at most 32768). The decoded bytes are appended to `out`.
    pub fn decode_frame(
        &mut self,
        input: &[u8],
        frame_len: usize,
        out: &mut Vec<u8>,
    ) -> Result<(), LzxError> {
        if frame_len > FRAME_SIZE {
            return Err(LzxError::BadBlock);
        }
        let mut br = Bits::new(input);
        if !self.header_read {
            // The Intel E8 header: one bit, then a 32 bit translation size when it is set.
            if br.bits(1)? == 1 {
                let hi = br.bits(16)?;
                let lo = br.bits(16)?;
                self.e8_size = (hi << 16) | lo;
            }
            self.header_read = true;
        }
        let mut frame: Vec<u8> = Vec::with_capacity(frame_len);
        while frame.len() < frame_len {
            if self.block.as_ref().is_none_or(|b| b.remaining == 0) {
                self.block = None;
                self.block = Some(self.read_block_header(&mut br)?);
            }
            let want = frame_len - frame.len();
            self.run_block(&mut br, want, &mut frame)?;
        }
        // A block that ends exactly at the end of the frame still owes its pad byte, which is
        // the end of this frame's input: nothing to read.
        self.frames = self.frames.saturating_add(1);
        self.translate_e8(&mut frame);
        out.extend_from_slice(&frame);
        Ok(())
    }

    fn read_block_header(&mut self, br: &mut Bits<'_>) -> Result<Block, LzxError> {
        let kind = match br.bits(3)? {
            1 => Kind::Verbatim,
            2 => Kind::Aligned,
            3 => Kind::Uncompressed,
            _ => return Err(LzxError::BadBlock),
        };
        let hi = br.bits(8)?;
        let lo = br.bits(16)?;
        let size = ((hi << 16) | lo) as usize;
        if size == 0 {
            return Err(LzxError::BadBlock);
        }
        let mut block = Block {
            kind,
            remaining: size,
            main: None,
            lengths: None,
            aligned: None,
            odd_pad: false,
        };
        match kind {
            Kind::Uncompressed => {
                br.align_for_raw()?;
                let bytes = input_take(br, 12)?;
                for (i, r) in self.r.iter_mut().enumerate() {
                    let at = i * 4;
                    let w: [u8; 4] = bytes
                        .get(at..at + 4)
                        .and_then(|w| w.try_into().ok())
                        .ok_or(LzxError::Truncated)?;
                    *r = u32::from_le_bytes(w);
                }
                block.odd_pad = size % 2 == 1;
            }
            Kind::Verbatim | Kind::Aligned => {
                if kind == Kind::Aligned {
                    let mut lens = [0u8; NUM_ALIGNED];
                    for l in lens.iter_mut() {
                        *l = br.bits(3)? as u8;
                    }
                    block.aligned = Some(Huff::new(&lens)?);
                }
                read_lengths(br, &mut self.main_lens, 0, 256)?;
                let main_size = self.main_size;
                read_lengths(br, &mut self.main_lens, 256, main_size)?;
                read_lengths(br, &mut self.length_lens, 0, NUM_LENGTH_SYMBOLS)?;
                block.main = Some(Huff::new(&self.main_lens)?);
                block.lengths = Some(Huff::new(&self.length_lens)?);
            }
        }
        Ok(block)
    }

    /// Decode up to `want` bytes of the current block into `frame`.
    fn run_block(
        &mut self,
        br: &mut Bits<'_>,
        want: usize,
        frame: &mut Vec<u8>,
    ) -> Result<(), LzxError> {
        let Some(mut block) = self.block.take() else {
            return Err(LzxError::BadBlock);
        };
        let todo = want.min(block.remaining);
        let target = frame.len() + todo;
        let res = if block.kind == Kind::Uncompressed {
            self.run_raw(br, todo, frame)
        } else {
            self.run_symbols(br, &block, target, frame)
        };
        block.remaining -= todo;
        if block.kind == Kind::Uncompressed && block.remaining == 0 && block.odd_pad {
            // The pad byte keeps the next block on a 16 bit boundary (at the end of a frame it
            // is the last byte of the frame's input).
            br.pos = br.pos.saturating_add(1);
        }
        self.block = Some(block);
        res
    }

    fn run_raw(
        &mut self,
        br: &mut Bits<'_>,
        todo: usize,
        frame: &mut Vec<u8>,
    ) -> Result<(), LzxError> {
        let bytes = input_take(br, todo)?;
        for b in bytes {
            self.put(*b, frame);
        }
        Ok(())
    }

    fn put(&mut self, b: u8, frame: &mut Vec<u8>) {
        if let Some(w) = self.window.get_mut(self.wpos) {
            *w = b;
        }
        self.wpos = (self.wpos + 1) & (self.window.len() - 1);
        if self.filled < self.window.len() {
            self.filled += 1;
        }
        frame.push(b);
    }

    fn run_symbols(
        &mut self,
        br: &mut Bits<'_>,
        block: &Block,
        target: usize,
        frame: &mut Vec<u8>,
    ) -> Result<(), LzxError> {
        let (Some(main), Some(lengths)) = (&block.main, &block.lengths) else {
            return Err(LzxError::BadBlock);
        };
        while frame.len() < target {
            let sym = usize::from(main.decode(br)?);
            if sym < 256 {
                self.put(sym as u8, frame);
                continue;
            }
            let m = sym - 256;
            let slot = m >> 3;
            let header = m & 7;
            let len = if header == 7 {
                usize::from(lengths.decode(br)?) + 7 + MIN_MATCH
            } else {
                header + MIN_MATCH
            };
            let offset: u32 = match slot {
                0 => self.r[0],
                1 => {
                    self.r.swap(0, 1);
                    self.r[0]
                }
                2 => {
                    self.r.swap(0, 2);
                    self.r[0]
                }
                s => {
                    let extra = extra_bits(s);
                    let base = *self.bases.get(s).ok_or(LzxError::BadCode)?;
                    let formatted = if block.kind == Kind::Aligned && extra >= 3 {
                        let high = if extra > 3 { br.bits(extra - 3)? } else { 0 };
                        let low = match &block.aligned {
                            Some(a) => u32::from(a.decode(br)?),
                            None => return Err(LzxError::BadBlock),
                        };
                        base + (high << 3) + low
                    } else if extra > 0 {
                        base + br.bits(extra)?
                    } else {
                        base
                    };
                    let off = formatted.checked_sub(2).ok_or(LzxError::BadOffset)?;
                    self.r[2] = self.r[1];
                    self.r[1] = self.r[0];
                    self.r[0] = off;
                    off
                }
            };
            let offset = offset as usize;
            if offset == 0 || offset > self.filled || offset > self.window.len() {
                return Err(LzxError::BadOffset);
            }
            if frame.len() + len > target {
                return Err(LzxError::BadLength);
            }
            let mask = self.window.len() - 1;
            let mut src = (self.wpos + self.window.len() - offset) & mask;
            for _ in 0..len {
                let b = self.window.get(src).copied().unwrap_or(0);
                self.put(b, frame);
                src = (src + 1) & mask;
            }
        }
        Ok(())
    }

    /// The Intel E8 call translation of a finished frame ([MS-PATCH] 2.2.4): absolute call
    /// targets are turned back into relative ones. Only the first 32768 frames, only when the
    /// stream said so, and the last 10 bytes of a frame are not scanned.
    fn translate_e8(&self, frame: &mut [u8]) {
        let frame_no = self.frames.saturating_sub(1);
        if self.e8_size == 0 || frame_no >= 32768 || frame.len() <= 10 {
            return;
        }
        let cur0 = i64::from(frame_no) * FRAME_SIZE as i64;
        let size = i64::from(self.e8_size);
        let end = frame.len() - 10;
        let mut i = 0usize;
        while i < end {
            if frame.get(i) != Some(&0xE8) {
                i += 1;
                continue;
            }
            let at = cur0 + i as i64;
            let abs = match frame.get(i + 1..i + 5) {
                Some([a, b, c, d]) => i64::from(i32::from_le_bytes([*a, *b, *c, *d])),
                _ => break,
            };
            if abs >= -at && abs < size {
                let rel = if abs >= 0 { abs - at } else { abs + size };
                let bytes = (rel as i32).to_le_bytes();
                if let Some(dst) = frame.get_mut(i + 1..i + 5) {
                    dst.copy_from_slice(&bytes);
                }
            }
            i += 5;
        }
    }

    /// The window size as a power of two.
    pub fn window_bits(&self) -> u32 {
        self.wbits
    }
}

/// Take `n` raw bytes at the reader's byte position (after an alignment).
fn input_take<'a>(br: &mut Bits<'a>, n: usize) -> Result<&'a [u8], LzxError> {
    let end = br.pos.checked_add(n).ok_or(LzxError::Truncated)?;
    let s = br.data.get(br.pos..end).ok_or(LzxError::Truncated)?;
    br.pos = end;
    Ok(s)
}

/// Read the code lengths of `lens[from..to]` with a pretree ([MS-PATCH] 2.2.2.2): lengths are
/// stored as differences (modulo 17) from the previous block's lengths, with runs of zeros and
/// runs of one value.
fn read_lengths(
    br: &mut Bits<'_>,
    lens: &mut [u8],
    from: usize,
    to: usize,
) -> Result<(), LzxError> {
    let mut pre = [0u8; NUM_PRETREE];
    for l in pre.iter_mut() {
        *l = br.bits(4)? as u8;
    }
    let pretree = Huff::new(&pre)?;
    let mut x = from;
    while x < to {
        let z = usize::from(pretree.decode(br)?);
        let (run, value) = match z {
            0..=16 => {
                let prev = usize::from(lens.get(x).copied().unwrap_or(0));
                if let Some(l) = lens.get_mut(x) {
                    *l = ((prev + 17 - z) % 17) as u8;
                }
                x += 1;
                continue;
            }
            17 => (br.bits(4)? as usize + 4, 0u8),
            18 => (br.bits(5)? as usize + 20, 0u8),
            _ => {
                let n = br.bits(1)? as usize + 4;
                let d = usize::from(pretree.decode(br)?);
                if d > 16 {
                    return Err(LzxError::BadTree);
                }
                let prev = usize::from(lens.get(x).copied().unwrap_or(0));
                (n, ((prev + 17 - d) % 17) as u8)
            }
        };
        let end = x.checked_add(run).filter(|e| *e <= to);
        let Some(end) = end else {
            return Err(LzxError::BadTree);
        };
        for l in lens.iter_mut().take(end).skip(x) {
            *l = value;
        }
        x = end;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_tables_follow_the_specification() {
        assert_eq!(position_slots(15), 30);
        assert_eq!(position_slots(21), 50);
        let b = slot_bases(10);
        assert_eq!(b, vec![0, 1, 2, 3, 4, 6, 8, 12, 16, 24]);
        assert_eq!(extra_bits(36), 17);
        assert_eq!(extra_bits(49), 17);
    }

    #[test]
    fn bad_window_sizes_are_errors() {
        assert!(Lzx::new(14).is_err());
        assert!(Lzx::new(22).is_err());
        assert!(Lzx::new(15).is_ok());
    }

    #[test]
    fn garbage_is_an_error_not_a_panic() {
        let mut lzx = Lzx::new(16).unwrap();
        let mut out = Vec::new();
        let junk: Vec<u8> = (0..200u32).map(|i| (i * 37 % 251) as u8).collect();
        let _ = lzx.decode_frame(&junk, 1000, &mut out);
        let mut lzx = Lzx::new(16).unwrap();
        assert!(lzx.decode_frame(&[], 10, &mut out).is_err());
    }
}
