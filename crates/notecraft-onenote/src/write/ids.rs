//! Deterministic identifiers: a seeded source, so a write is reproducible byte for byte
//! (docs/onenote-write.md section 1.4). Not random and not secret: the GUIDs only have to be
//! unique inside one notebook, and the caller picks the seed.

use crate::guid::{ExGuid, Guid};

/// SplitMix64 as a source of identifiers.
#[derive(Debug, Clone)]
pub struct IdSource {
    state: u64,
}

impl IdSource {
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed ^ 0x9E37_79B9_7F4A_7C15,
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A GUID with the version 4 and variant bits set (the same shape as one OneNote makes).
    pub fn guid(&mut self) -> Guid {
        let a = self.next_u64().to_le_bytes();
        let b = self.next_u64().to_le_bytes();
        let mut g = [0u8; 16];
        g[..8].copy_from_slice(&a);
        g[8..].copy_from_slice(&b);
        g[7] = (g[7] & 0x0F) | 0x40;
        g[8] = (g[8] & 0x3F) | 0x80;
        Guid(g)
    }

    pub fn exguid(&mut self) -> ExGuid {
        ExGuid::new(self.guid(), 1)
    }
}

/// FNV-1a over strings and numbers: the content fingerprint that is mixed into the seed, so two
/// different sections written with the same seed still get different identifiers. OneNote
/// treats files with the same file or page identifiers as the same notebook entity (a second
/// copy opened beside the first shows a warning mark), so the identifiers must differ between
/// files, and still be the same for the same content (a write is reproducible).
#[derive(Debug, Clone, Copy)]
pub struct Fingerprint(u64);

impl Default for Fingerprint {
    fn default() -> Self {
        Self(0xCBF2_9CE4_8422_2325)
    }
}

impl Fingerprint {
    pub fn bytes(&mut self, b: &[u8]) -> &mut Self {
        for x in b {
            self.0 ^= u64::from(*x);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01B3);
        }
        // A separator, so ("ab", "c") and ("a", "bc") differ.
        self.0 ^= 0xFF;
        self.0 = self.0.wrapping_mul(0x0000_0100_0000_01B3);
        self
    }

    pub fn str(&mut self, s: &str) -> &mut Self {
        self.bytes(s.as_bytes())
    }

    pub fn num(&mut self, n: i64) -> &mut Self {
        self.bytes(&n.to_le_bytes())
    }

    pub fn value(&self) -> u64 {
        self.0
    }
}

/// Hands out object ids inside one object space: up to 255 numbers per GUID, so the global
/// identification table of a space stays small (CompactID keeps `n` in 8 bits,
/// [MS-ONESTORE] 2.2.2). Observed: OneNote does the same.
#[derive(Debug, Clone)]
pub struct OidAlloc {
    guid: Guid,
    n: u32,
}

impl OidAlloc {
    pub fn new(ids: &mut IdSource) -> Self {
        Self {
            guid: ids.guid(),
            n: 0,
        }
    }

    pub fn next(&mut self, ids: &mut IdSource) -> ExGuid {
        if self.n >= 255 {
            self.guid = ids.guid();
            self.n = 0;
        }
        self.n += 1;
        ExGuid::new(self.guid, self.n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fingerprint_depends_on_every_part() {
        let a = *Fingerprint::default().str("ab").str("c");
        let b = *Fingerprint::default().str("a").str("bc");
        assert_ne!(a.value(), b.value());
        assert_eq!(a.value(), Fingerprint::default().str("ab").str("c").value());
    }

    #[test]
    fn same_seed_same_ids() {
        let mut a = IdSource::new(7);
        let mut b = IdSource::new(7);
        assert_eq!(a.guid(), b.guid());
        assert_ne!(a.guid(), IdSource::new(8).guid());
    }

    #[test]
    fn oids_stay_unique_across_the_255_limit() {
        let mut ids = IdSource::new(1);
        let mut al = OidAlloc::new(&mut ids);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..1000 {
            let o = al.next(&mut ids);
            assert!(o.n >= 1 && o.n <= 255);
            assert!(seen.insert(o));
        }
    }
}
