//! The ink point blob (observed, docs/onenote-import.md section 13.2).
//!
//! A stroke's blob is a stream of unsigned LEB128 varints (7 bits per byte, low bits first, the
//! high bit says another byte follows):
//!
//! 1. a count `N`, which is twice the number of values that follow;
//! 2. the values: one run per value stream, `count` varints each. The attribute descriptor blob
//!    has one 32 byte entry per stream, so `streams = descriptor length / 32` and
//!    `count = N / 2 / streams`.
//!
//! Within a run the first value is absolute and each next value is a delta from the one before.
//! A value is sign coded in its lowest bit: `v >> 1` is the magnitude and `v & 1` set means
//! negative. Stream 0 is x and stream 1 is y, both in hundredths of a millimeter from the page
//! origin; a third stream, when present, is pressure from 0 to 32767. The descriptor entries
//! (a GUID, a minimum, a maximum, a unit code, and a resolution) are not interpreted.
//!
//! The reader decodes only when the blob is consumed exactly; anything else is rejected.

/// One decoded point in the file's units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    /// Hundredths of a millimeter from the page origin.
    pub x: i32,
    pub y: i32,
    /// Pressure 0 to 32767 when the stroke has a pressure stream.
    pub pressure: Option<i32>,
}

/// Most points one stroke may hold.
pub const MAX_POINTS: usize = 100_000;
/// Hundredths of a millimeter in half an inch (the unit of positions and sizes elsewhere).
pub const UNITS_PER_HALF_INCH: f32 = 1270.0;
/// The largest pressure value (observed).
pub const MAX_PRESSURE: i32 = 32_767;

fn varint(b: &[u8], at: &mut usize) -> Option<u64> {
    let mut v: u64 = 0;
    let mut shift = 0u32;
    loop {
        let byte = *b.get(*at)?;
        *at += 1;
        if shift >= 63 {
            return None;
        }
        v |= u64::from(byte & 0x7F) << shift;
        shift += 7;
        if byte & 0x80 == 0 {
            return Some(v);
        }
    }
}

fn signed(v: u64) -> i64 {
    let m = (v >> 1) as i64;
    if v & 1 == 1 {
        -m
    } else {
        m
    }
}

/// Decode a stroke blob with the descriptor blob of its attribute object. `None` when the
/// layout is not the observed one (fewer than two streams, a size that does not divide, or bytes
/// left over or missing).
pub fn decode(blob: &[u8], layout: &[u8]) -> Option<Vec<Sample>> {
    if layout.is_empty() || layout.len() % 32 != 0 {
        return None;
    }
    let streams = layout.len() / 32;
    if !(2..=8).contains(&streams) {
        return None;
    }
    let mut at = 0usize;
    let n = varint(blob, &mut at)?;
    if n % 2 != 0 {
        return None;
    }
    let total = usize::try_from(n / 2).ok()?;
    if total % streams != 0 {
        return None;
    }
    let count = total / streams;
    if count == 0 || count > MAX_POINTS {
        return None;
    }
    let mut runs: Vec<Vec<i64>> = Vec::with_capacity(streams);
    for _ in 0..streams {
        let mut run = Vec::with_capacity(count);
        let mut acc: i64 = 0;
        for k in 0..count {
            let d = signed(varint(blob, &mut at)?);
            acc = if k == 0 { d } else { acc.checked_add(d)? };
            run.push(acc);
        }
        runs.push(run);
    }
    if at != blob.len() {
        return None;
    }
    let xs = runs.first()?;
    let ys = runs.get(1)?;
    let ps = runs.get(2);
    let mut out = Vec::with_capacity(count);
    for k in 0..count {
        let x = i32::try_from(*xs.get(k)?).ok()?;
        let y = i32::try_from(*ys.get(k)?).ok()?;
        let pressure = ps
            .and_then(|p| p.get(k))
            .and_then(|p| i32::try_from(*p).ok())
            .map(|p| p.clamp(0, MAX_PRESSURE));
        out.push(Sample { x, y, pressure });
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn enc(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let b = (v & 0x7F) as u8;
            v >>= 7;
            if v == 0 {
                out.push(b);
                return;
            }
            out.push(b | 0x80);
        }
    }

    fn zig(v: i64) -> u64 {
        if v < 0 {
            ((-v) as u64) << 1 | 1
        } else {
            (v as u64) << 1
        }
    }

    #[test]
    fn decodes_deltas_and_signs() {
        let layout = vec![0u8; 64];
        let mut blob = Vec::new();
        enc(8, &mut blob); // 4 values: 2 streams of 2
        for v in [100i64, -30, 200, 5] {
            enc(zig(v), &mut blob);
        }
        let s = decode(&blob, &layout).unwrap_or_default();
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].x, s[1].x), (100, 70));
        assert_eq!((s[0].y, s[1].y), (200, 205));
        assert_eq!(s[0].pressure, None);
    }

    #[test]
    fn rejects_leftovers_and_bad_layouts() {
        let layout = vec![0u8; 64];
        let mut blob = Vec::new();
        enc(4, &mut blob);
        for v in [1i64, 1] {
            enc(zig(v), &mut blob);
        }
        for v in [1i64, 1] {
            enc(zig(v), &mut blob);
        }
        assert!(decode(&blob, &layout).is_some());
        blob.push(0);
        assert!(decode(&blob, &layout).is_none());
        assert!(decode(&blob, &[0u8; 31]).is_none());
        assert!(decode(&[], &layout).is_none());
        assert!(decode(&[0xFF; 20], &layout).is_none());
    }
}
