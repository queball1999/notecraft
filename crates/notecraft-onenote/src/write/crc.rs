//! The two checksums of the revision store file layouts.
//!
//! [MS-ONESTORE] 2.1.2 and 2.4.3 (MsoCrc32Compute): the transaction log sentinel and the
//! reference count check of a `.one` use the zlib CRC-32 (reflected, polynomial 0xEDB88320,
//! initial and final xor 0xFFFFFFFF); a `.onetoc2` uses MsoCrc32Compute (MSB first, polynomial
//! 0xAF, initial value 0, no final xor). Both choices were checked against files OneNote wrote
//! (docs/onenote-write.md section 1.1, observed).

#[allow(clippy::indexing_slicing)]
const fn zlib_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}

#[allow(clippy::indexing_slicing)]
const fn mso_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut v = (i as u32) << 24;
        let mut k = 0;
        while k < 8 {
            v = if v & 0x8000_0000 != 0 {
                (v << 1) ^ 0xAF
            } else {
                v << 1
            };
            k += 1;
        }
        t[i] = v;
        i += 1;
    }
    t
}

static ZLIB: [u32; 256] = zlib_table();
static MSO: [u32; 256] = mso_table();

/// Which checksum a file kind uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrcKind {
    Zlib,
    Mso,
}

impl CrcKind {
    pub fn compute(self, data: &[u8]) -> u32 {
        match self {
            CrcKind::Zlib => crc32(data),
            CrcKind::Mso => mso_crc32(data),
        }
    }
}

/// zlib CRC-32.
pub fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for b in data {
        let idx = ((c ^ u32::from(*b)) & 0xFF) as usize;
        c = ZLIB.get(idx).copied().unwrap_or(0) ^ (c >> 8);
    }
    !c
}

/// MsoCrc32Compute with an initial value of zero.
pub fn mso_crc32(data: &[u8]) -> u32 {
    let mut c = 0u32;
    for b in data {
        let idx = (((c >> 24) ^ u32::from(*b)) & 0xFF) as usize;
        c = (c << 8) ^ MSO.get(idx).copied().unwrap_or(0);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_values() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        // Observed: the first transaction of OneNote files holds the entry (0x10, 0).
        let e = [0x10, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(crc32(&e), 0x1999_EE42);
        assert_eq!(mso_crc32(&e), 0x5002_95D3);
    }

    #[test]
    fn reference_count_checks() {
        // Three objects with a reference count of one (observed in a section and a TOC).
        let raw: Vec<u8> = [1u32, 1, 1].iter().flat_map(|v| v.to_le_bytes()).collect();
        assert_eq!(crc32(&raw), 0x9466_EDFB);
        assert_eq!(mso_crc32(&raw), 0xD910_3979);
    }
}
