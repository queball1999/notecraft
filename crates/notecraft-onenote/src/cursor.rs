//! A bounds checked little endian reader with absolute offsets
//! (docs/onenote-import.md section 4.2, layer 1). Every overrun is an `Eof` error value.

use crate::error::{ReadError, ReadErrorKind, Result};
use crate::guid::{ExGuid, Guid};

/// Reads from `data`, reporting offsets as `base + position` so errors point into the file.
#[derive(Clone)]
pub struct Cur<'a> {
    data: &'a [u8],
    pos: usize,
    base: u64,
    context: &'static str,
}

impl<'a> Cur<'a> {
    pub fn new(data: &'a [u8], base: u64, context: &'static str) -> Self {
        Self {
            data,
            pos: 0,
            base,
            context,
        }
    }

    pub fn offset(&self) -> u64 {
        self.base.saturating_add(self.pos as u64)
    }

    pub fn position(&self) -> usize {
        self.pos
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    pub fn at_end(&self) -> bool {
        self.pos >= self.data.len()
    }

    pub fn context(&self) -> &'static str {
        self.context
    }

    pub fn set_context(&mut self, context: &'static str) {
        self.context = context;
    }

    pub fn err(&self, kind: ReadErrorKind) -> ReadError {
        ReadError::new(kind, self.offset(), self.context)
    }

    pub fn eof(&self) -> ReadError {
        self.err(ReadErrorKind::Eof)
    }

    /// Take the next `n` bytes.
    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(n).ok_or_else(|| self.eof())?;
        let s = self.data.get(self.pos..end).ok_or_else(|| self.eof())?;
        self.pos = end;
        Ok(s)
    }

    /// Look at the next `n` bytes without consuming them.
    pub fn peek(&self, n: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(n).ok_or_else(|| self.eof())?;
        self.data.get(self.pos..end).ok_or_else(|| self.eof())
    }

    pub fn skip(&mut self, n: usize) -> Result<()> {
        self.take(n).map(|_| ())
    }

    /// The rest of the data, consumed.
    pub fn rest(&mut self) -> &'a [u8] {
        let s = self.data.get(self.pos..).unwrap_or(&[]);
        self.pos = self.data.len();
        s
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?.first().copied().unwrap_or(0))
    }

    pub fn u16(&mut self) -> Result<u16> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([
            b.first().copied().unwrap_or(0),
            b.get(1).copied().unwrap_or(0),
        ]))
    }

    pub fn u32(&mut self) -> Result<u32> {
        let b = self.take(4)?;
        let mut a = [0u8; 4];
        a.copy_from_slice(b);
        Ok(u32::from_le_bytes(a))
    }

    pub fn u64(&mut self) -> Result<u64> {
        let b = self.take(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(b);
        Ok(u64::from_le_bytes(a))
    }

    pub fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_bits(self.u32()?))
    }

    pub fn guid(&mut self) -> Result<Guid> {
        let b = self.take(16)?;
        let mut a = [0u8; 16];
        a.copy_from_slice(b);
        Ok(Guid(a))
    }

    /// An ExtendedGUID in the revision store form: GUID then a 4 byte n ([MS-ONESTORE] 2.2.1).
    pub fn exguid(&mut self) -> Result<ExGuid> {
        let guid = self.guid()?;
        let n = self.u32()?;
        Ok(ExGuid { guid, n })
    }
}

/// Read a little endian unsigned integer of 1 to 8 bytes from a slice (zero when short).
pub fn le_uint(b: &[u8]) -> u64 {
    let mut v: u64 = 0;
    for (i, byte) in b.iter().take(8).enumerate() {
        v |= u64::from(*byte) << (8 * i);
    }
    v
}

/// Slice `data[start..start+len]` or `None` when out of range.
pub fn sub(data: &[u8], start: u64, len: u64) -> Option<&[u8]> {
    let s = usize::try_from(start).ok()?;
    let l = usize::try_from(len).ok()?;
    let e = s.checked_add(l)?;
    data.get(s..e)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_reports_offsets() {
        let d = [1u8, 2, 0, 3, 0, 0, 0];
        let mut c = Cur::new(&d, 100, "T");
        assert_eq!(c.u8().unwrap(), 1);
        assert_eq!(c.u16().unwrap(), 2);
        assert_eq!(c.offset(), 103);
        assert_eq!(c.u32().unwrap(), 3);
        let e = c.u8().unwrap_err();
        assert_eq!(e.kind, ReadErrorKind::Eof);
        assert_eq!(e.offset, 107);
    }

    #[test]
    fn huge_take_does_not_overflow() {
        let d = [0u8; 4];
        let mut c = Cur::new(&d, 0, "T");
        assert!(c.take(usize::MAX).is_err());
        assert!(sub(&d, u64::MAX, 2).is_none());
        assert!(sub(&d, 1, 3).is_some());
    }

    #[test]
    fn le_uint_short_and_long() {
        assert_eq!(le_uint(&[0x34, 0x12]), 0x1234);
        assert_eq!(le_uint(&[]), 0);
    }
}
