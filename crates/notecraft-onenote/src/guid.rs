//! GUIDs and extended GUIDs ([MS-ONESTORE] 2.2.1, [MS-DTYP] GUID persistence format).

use std::fmt;

/// A GUID in its persisted form: Data1 (u32), Data2 (u16), Data3 (u16) little endian, then 8
/// bytes in order ([MS-DTYP] 2.3.4.2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Guid(pub [u8; 16]);

impl Guid {
    pub const ZERO: Guid = Guid([0; 16]);

    /// Build from the usual text fields, for example
    /// `Guid::from_fields(0x7B5C52E4, 0xD88C, 0x4DA7, [0xAE, 0xB1, 0x53, 0x78, 0xD0, 0x29, 0x96, 0xD3])`.
    pub const fn from_fields(d1: u32, d2: u16, d3: u16, d4: [u8; 8]) -> Guid {
        let a = d1.to_le_bytes();
        let b = d2.to_le_bytes();
        let c = d3.to_le_bytes();
        Guid([
            a[0], a[1], a[2], a[3], b[0], b[1], c[0], c[1], d4[0], d4[1], d4[2], d4[3], d4[4],
            d4[5], d4[6], d4[7],
        ])
    }

    pub fn is_zero(&self) -> bool {
        self.0 == [0; 16]
    }

    /// Parse `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}` (braces optional, any case).
    pub fn parse(s: &str) -> Option<Guid> {
        let t = s.trim().trim_start_matches('{').trim_end_matches('}');
        let hex: Vec<u8> = t.bytes().filter(|b| *b != b'-').collect();
        if hex.len() != 32 || t.len() != 36 {
            return None;
        }
        let mut raw = [0u8; 16];
        for (i, slot) in raw.iter_mut().enumerate() {
            let hi = hex_val(*hex.get(i * 2)?)?;
            let lo = hex_val(*hex.get(i * 2 + 1)?)?;
            *slot = (hi << 4) | lo;
        }
        // `raw` is in text order; reorder the first three fields to the persisted form.
        let d1 = u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]);
        let d2 = u16::from_be_bytes([raw[4], raw[5]]);
        let d3 = u16::from_be_bytes([raw[6], raw[7]]);
        let mut d4 = [0u8; 8];
        d4.copy_from_slice(&raw[8..16]);
        Some(Guid::from_fields(d1, d2, d3, d4))
    }
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

impl fmt::Display for Guid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let b = &self.0;
        write!(
            f,
            "{{{:02X}{:02X}{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
            b[3], b[2], b[1], b[0], b[5], b[4], b[7], b[6], b[8], b[9], b[10], b[11], b[12], b[13],
            b[14], b[15]
        )
    }
}

impl fmt::Debug for Guid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// An ExtendedGUID: a GUID and a 32-bit number ([MS-ONESTORE] 2.2.1). The null value is a zero
/// GUID with n equal to zero.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Debug)]
pub struct ExGuid {
    pub guid: Guid,
    pub n: u32,
}

impl ExGuid {
    pub const NULL: ExGuid = ExGuid {
        guid: Guid::ZERO,
        n: 0,
    };

    pub fn new(guid: Guid, n: u32) -> Self {
        Self { guid, n }
    }

    pub fn is_null(&self) -> bool {
        self.guid.is_zero() && self.n == 0
    }
}

impl fmt::Display for ExGuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{{},{}}}", self.guid, self.n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_round_trip_and_persisted_order() {
        let g = Guid::parse("{7B5C52E4-D88C-4DA7-AEB1-5378D02996D3}").unwrap();
        assert_eq!(g.0[0], 0xE4);
        assert_eq!(g.0[3], 0x7B);
        assert_eq!(g.0[4], 0x8C);
        assert_eq!(g.0[5], 0xD8);
        assert_eq!(g.0[8], 0xAE);
        assert_eq!(g.to_string(), "{7B5C52E4-D88C-4DA7-AEB1-5378D02996D3}");
        assert_eq!(
            g,
            Guid::from_fields(
                0x7B5C52E4,
                0xD88C,
                0x4DA7,
                [0xAE, 0xB1, 0x53, 0x78, 0xD0, 0x29, 0x96, 0xD3]
            )
        );
    }

    #[test]
    fn bad_text_is_none() {
        assert!(Guid::parse("").is_none());
        assert!(Guid::parse("{7B5C52E4-D88C-4DA7-AEB1}").is_none());
        assert!(Guid::parse("{ZB5C52E4-D88C-4DA7-AEB1-5378D02996D3}").is_none());
    }
}
