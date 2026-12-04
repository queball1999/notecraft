//! Property sets and typed property values.
//!
//! [MS-ONESTORE] 2.6.1 ObjectSpaceObjectPropSet, 2.6.2 to 2.6.4 the object streams, 2.6.5
//! ObjectSpaceObjectStreamHeader, 2.6.6 PropertyID, 2.6.7 PropertySet, 2.6.8
//! prtFourBytesOfLengthFollowedByData, 2.6.9 prtArrayOfPropertyValues, 2.1.1 Property Set;
//! docs/onenote-import.md section 4.2 (layer 6).

use crate::cursor::{le_uint, Cur};
use crate::error::{Limit, Limits, ReadError, ReadErrorKind, Result, WarnKind, Warnings};
use crate::guid::{ExGuid, Guid};

/// Which of the three reference streams a CompactID is read from ([MS-ONESTORE] 2.1.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    Oids,
    Osids,
    Contexts,
}

/// Turns the raw CompactIDs of one stream into extended GUIDs. The revision store layout uses
/// the global identification table ([MS-ONESTORE] 2.1.3, 2.2.2); the packaged layout uses the
/// mapping table of [MS-ONESTORE] 2.7.8.
pub trait Resolver {
    fn resolve_all(&self, stream: Stream, raw: &[u32]) -> Vec<ExGuid>;
}

/// A property value, by PropertyID type ([MS-ONESTORE] 2.6.6).
#[derive(Debug, Clone, PartialEq)]
pub enum PropValue {
    NoData,
    Bool(bool),
    U8(u8),
    U16(u16),
    U32(u32),
    U64(u64),
    /// prtFourBytesOfLengthFollowedByData data.
    Bytes(Vec<u8>),
    Oid(ExGuid),
    Oids(Vec<ExGuid>),
    Osid(ExGuid),
    Osids(Vec<ExGuid>),
    Context(ExGuid),
    Contexts(Vec<ExGuid>),
    /// prtArrayOfPropertyValues: child property sets.
    Array(Vec<PropSet>),
    /// A child PropertySet.
    Set(PropSet),
}

/// One property: the 26-bit id and the 5-bit type of its PropertyID ([MS-ONESTORE] 2.6.6).
#[derive(Debug, Clone, PartialEq)]
pub struct Prop {
    pub id: u32,
    pub ty: u8,
    pub value: PropValue,
}

/// A decoded PropertySet: properties in file order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PropSet {
    pub props: Vec<Prop>,
}

impl PropSet {
    pub fn get(&self, id: u32) -> Option<&PropValue> {
        self.props.iter().find(|p| p.id == id).map(|p| &p.value)
    }

    pub fn bool(&self, id: u32) -> Option<bool> {
        match self.get(id)? {
            PropValue::Bool(b) => Some(*b),
            PropValue::U8(v) => Some(*v != 0),
            _ => None,
        }
    }

    pub fn u8(&self, id: u32) -> Option<u8> {
        match self.get(id)? {
            PropValue::U8(v) => Some(*v),
            _ => None,
        }
    }

    pub fn u16(&self, id: u32) -> Option<u16> {
        match self.get(id)? {
            PropValue::U16(v) => Some(*v),
            PropValue::U8(v) => Some(u16::from(*v)),
            _ => None,
        }
    }

    /// Any integer property up to four bytes, as u32.
    pub fn u32(&self, id: u32) -> Option<u32> {
        match self.get(id)? {
            PropValue::U32(v) => Some(*v),
            PropValue::U16(v) => Some(u32::from(*v)),
            PropValue::U8(v) => Some(u32::from(*v)),
            _ => None,
        }
    }

    pub fn u64(&self, id: u32) -> Option<u64> {
        match self.get(id)? {
            PropValue::U64(v) => Some(*v),
            _ => None,
        }
    }

    /// A four byte property read as an IEEE float (the half-inch measures of [MS-ONE] 2.3).
    pub fn f32(&self, id: u32) -> Option<f32> {
        match self.get(id)? {
            PropValue::U32(v) => Some(f32::from_bits(*v)),
            _ => None,
        }
    }

    pub fn bytes(&self, id: u32) -> Option<&[u8]> {
        match self.get(id)? {
            PropValue::Bytes(b) => Some(b),
            _ => None,
        }
    }

    pub fn oid(&self, id: u32) -> Option<ExGuid> {
        match self.get(id)? {
            PropValue::Oid(o) if !o.is_null() => Some(*o),
            _ => None,
        }
    }

    pub fn oids(&self, id: u32) -> Vec<ExGuid> {
        match self.get(id) {
            Some(PropValue::Oids(v)) => v.clone(),
            _ => Vec::new(),
        }
    }

    pub fn osids(&self, id: u32) -> Vec<ExGuid> {
        match self.get(id) {
            Some(PropValue::Osids(v)) => v.clone(),
            _ => Vec::new(),
        }
    }

    pub fn contexts(&self, id: u32) -> Vec<ExGuid> {
        match self.get(id) {
            Some(PropValue::Contexts(v)) => v.clone(),
            _ => Vec::new(),
        }
    }

    pub fn array(&self, id: u32) -> &[PropSet] {
        match self.get(id) {
            Some(PropValue::Array(v)) => v,
            _ => &[],
        }
    }

    /// A WzInAtom string property ([MS-ONE] 2.2.9): null terminated UTF-16.
    pub fn wz(&self, id: u32, limits: &Limits, warnings: &mut Warnings) -> Option<String> {
        let b = self.bytes(id)?;
        Some(decode_wz(b, limits, warnings))
    }

    /// An ArrayOfUINT32s property sent as raw data ([MS-ONE] 2.2.11).
    pub fn u32_array(&self, id: u32, limits: &Limits) -> Vec<u32> {
        let Some(b) = self.bytes(id) else {
            return Vec::new();
        };
        b.chunks_exact(4)
            .take(limits.max_array_len)
            .map(|c| le_uint(c) as u32)
            .collect()
    }

    pub fn guid(&self, id: u32) -> Option<Guid> {
        let b = self.bytes(id)?;
        let arr: [u8; 16] = b.get(..16)?.try_into().ok()?;
        Some(Guid(arr))
    }
}

/// Decode a null terminated UTF-16LE string (WzInAtom, [MS-ONE] 2.2.9). Cut at the string cap
/// with `LimitedString`; invalid surrogates become U+FFFD with `BadText`.
pub fn decode_wz(b: &[u8], limits: &Limits, warnings: &mut Warnings) -> String {
    let mut units: Vec<u16> = Vec::new();
    for ch in b.chunks_exact(2) {
        let u = le_uint(ch) as u16;
        if u == 0 {
            break;
        }
        if units.len() >= limits.max_string_chars {
            warnings.push(WarnKind::LimitedString, 0, "string cut at the length cap");
            break;
        }
        units.push(u);
    }
    decode_units(&units, warnings)
}

/// Decode UTF-16 units, replacing unpaired surrogates and warning once.
pub fn decode_units(units: &[u16], warnings: &mut Warnings) -> String {
    let mut s = String::with_capacity(units.len());
    let mut bad = false;
    for r in char::decode_utf16(units.iter().copied()) {
        match r {
            Ok(c) => s.push(c),
            Err(_) => {
                bad = true;
                s.push('\u{FFFD}');
            }
        }
    }
    if bad {
        warnings.push(WarnKind::BadText, 0, "unpaired UTF-16 surrogate replaced");
    }
    s
}

/// Parse an ObjectSpaceObjectPropSet ([MS-ONESTORE] 2.6.1).
///
/// `base` is the absolute file offset of `data[0]`, used for error offsets.
pub fn parse_object_propset(
    data: &[u8],
    base: u64,
    resolver: &dyn Resolver,
    limits: &Limits,
    warnings: &mut Warnings,
) -> Result<PropSet> {
    if data.len() > limits.max_propset_bytes {
        return Err(ReadError::new(
            ReadErrorKind::LimitExceeded(Limit::PropertySetSize),
            base,
            "ObjectSpaceObjectPropSet",
        )
        .clamp_to(base as usize + data.len()));
    }
    let mut c = Cur::new(data, base, "ObjectSpaceObjectPropSet");
    // OIDs stream header: Count (24 bits), Reserved (6), ExtendedStreamsPresent, OsidStreamNotPresent.
    let (oid_raw, oid_flags) = read_stream(&mut c, limits)?;
    let osid_not_present = oid_flags & 0x8000_0000 != 0;
    let mut osid_raw = Vec::new();
    let mut ctx_raw = Vec::new();
    if !osid_not_present {
        let (raw, flags) = read_stream(&mut c, limits)?;
        osid_raw = raw;
        if flags & 0x4000_0000 != 0 {
            let (raw, _) = read_stream(&mut c, limits)?;
            ctx_raw = raw;
        }
    }
    let mut state = State {
        oids: resolver.resolve_all(Stream::Oids, &oid_raw),
        osids: resolver.resolve_all(Stream::Osids, &osid_raw),
        ctxs: resolver.resolve_all(Stream::Contexts, &ctx_raw),
        oi: 0,
        si: 0,
        ci: 0,
        limits,
        props_left: limits.max_properties.saturating_mul(4),
    };
    parse_property_set(&mut c, &mut state, 0, warnings)
}

fn read_stream(c: &mut Cur<'_>, limits: &Limits) -> Result<(Vec<u32>, u32)> {
    let header = c.u32()?;
    let count = (header & 0x00FF_FFFF) as usize;
    if count > limits.max_array_len {
        return Err(c.err(ReadErrorKind::LimitExceeded(Limit::ArrayLength)));
    }
    let need = count.checked_mul(4).ok_or_else(|| c.eof())?;
    if need > c.remaining() {
        return Err(c.eof());
    }
    let mut v = Vec::with_capacity(count);
    for _ in 0..count {
        v.push(c.u32()?);
    }
    Ok((v, header))
}

struct State<'l> {
    oids: Vec<ExGuid>,
    osids: Vec<ExGuid>,
    ctxs: Vec<ExGuid>,
    oi: usize,
    si: usize,
    ci: usize,
    limits: &'l Limits,
    /// Total properties allowed across nested sets.
    props_left: usize,
}

impl State<'_> {
    fn next(&mut self, stream: Stream) -> ExGuid {
        let (list, idx) = match stream {
            Stream::Oids => (&self.oids, &mut self.oi),
            Stream::Osids => (&self.osids, &mut self.si),
            Stream::Contexts => (&self.ctxs, &mut self.ci),
        };
        let v = list.get(*idx).copied().unwrap_or(ExGuid::NULL);
        *idx = idx.saturating_add(1);
        v
    }
}

const MAX_NESTING: usize = 16;

/// PropertySet ([MS-ONESTORE] 2.6.7): cProperties (2), rgPrids, then rgData.
fn parse_property_set(
    c: &mut Cur<'_>,
    st: &mut State<'_>,
    depth: usize,
    warnings: &mut Warnings,
) -> Result<PropSet> {
    if depth > MAX_NESTING {
        return Err(c.err(ReadErrorKind::LimitExceeded(Limit::Depth)));
    }
    let n = usize::from(c.u16()?);
    if n > st.limits.max_properties {
        return Err(c.err(ReadErrorKind::LimitExceeded(Limit::Properties)));
    }
    if n > st.props_left {
        return Err(c.err(ReadErrorKind::LimitExceeded(Limit::Properties)));
    }
    st.props_left -= n;
    if n.checked_mul(4).ok_or_else(|| c.eof())? > c.remaining() {
        return Err(c.eof());
    }
    let mut prids = Vec::with_capacity(n);
    for _ in 0..n {
        prids.push(c.u32()?);
    }
    let mut props = Vec::with_capacity(n);
    for raw in prids {
        let id = raw & 0x03FF_FFFF;
        let ty = ((raw >> 26) & 0x1F) as u8;
        let bool_value = raw >> 31 != 0;
        let value = parse_value(c, st, depth, ty, bool_value, warnings)?;
        props.push(Prop { id, ty, value });
    }
    Ok(PropSet { props })
}

fn parse_value(
    c: &mut Cur<'_>,
    st: &mut State<'_>,
    depth: usize,
    ty: u8,
    bool_value: bool,
    warnings: &mut Warnings,
) -> Result<PropValue> {
    Ok(match ty {
        0x1 => PropValue::NoData,
        0x2 => PropValue::Bool(bool_value),
        0x3 => PropValue::U8(c.u8()?),
        0x4 => PropValue::U16(c.u16()?),
        0x5 => PropValue::U32(c.u32()?),
        0x6 => PropValue::U64(c.u64()?),
        0x7 => {
            let cb = c.u32()?;
            // 2.6.8: cb MUST be less than 0x40000000.
            if cb >= 0x4000_0000 {
                return Err(c.err(ReadErrorKind::BadProperty));
            }
            let cb = cb as usize;
            if cb > st.limits.max_propset_bytes {
                return Err(c.err(ReadErrorKind::LimitExceeded(Limit::PropertySetSize)));
            }
            PropValue::Bytes(c.take(cb)?.to_vec())
        }
        0x8 => PropValue::Oid(st.next(Stream::Oids)),
        0x9 => PropValue::Oids(take_many(c, st, Stream::Oids)?),
        0xA => PropValue::Osid(st.next(Stream::Osids)),
        0xB => PropValue::Osids(take_many(c, st, Stream::Osids)?),
        0xC => PropValue::Context(st.next(Stream::Contexts)),
        0xD => PropValue::Contexts(take_many(c, st, Stream::Contexts)?),
        0x10 => {
            // prtArrayOfPropertyValues (2.6.9): cProperties (4), prid (4, only when cProperties
            // is not zero, type MUST be 0x11), then that many child PropertySets.
            let count = c.u32()? as usize;
            if count > st.limits.max_array_len {
                return Err(c.err(ReadErrorKind::LimitExceeded(Limit::ArrayLength)));
            }
            let mut sets = Vec::new();
            if count > 0 {
                let prid = c.u32()?;
                if (prid >> 26) & 0x1F != 0x11 {
                    return Err(c.err(ReadErrorKind::BadProperty));
                }
                for _ in 0..count {
                    sets.push(parse_property_set(c, st, depth + 1, warnings)?);
                }
            }
            PropValue::Array(sets)
        }
        0x11 => PropValue::Set(parse_property_set(c, st, depth + 1, warnings)?),
        other => {
            warnings.push(
                WarnKind::UnknownProperty,
                c.offset(),
                format!("PropertyID type {other:#x}"),
            );
            return Err(c.err(ReadErrorKind::BadProperty));
        }
    })
}

/// An array of references: a 4 byte count in rgData, then that many entries from the stream
/// ([MS-ONESTORE] 2.1.1).
fn take_many(c: &mut Cur<'_>, st: &mut State<'_>, stream: Stream) -> Result<Vec<ExGuid>> {
    let n = c.u32()? as usize;
    if n > st.limits.max_array_len {
        return Err(c.err(ReadErrorKind::LimitExceeded(Limit::ArrayLength)));
    }
    let mut v = Vec::with_capacity(n.min(4096));
    for _ in 0..n {
        v.push(st.next(stream));
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guid::Guid;

    struct Plain;
    impl Resolver for Plain {
        fn resolve_all(&self, _s: Stream, raw: &[u32]) -> Vec<ExGuid> {
            raw.iter()
                .map(|r| ExGuid::new(Guid([*r as u8; 16]), *r))
                .collect()
        }
    }

    fn prid(id: u32, ty: u32) -> u32 {
        id | (ty << 26)
    }

    #[test]
    fn scalars_bool_bytes_and_refs() {
        let mut d = Vec::new();
        // OIDs: count 1, OsidStreamNotPresent set.
        d.extend_from_slice(&(1u32 | 0x8000_0000).to_le_bytes());
        d.extend_from_slice(&7u32.to_le_bytes());
        d.extend_from_slice(&5u16.to_le_bytes());
        for p in [
            prid(1, 2) | 0x8000_0000, // Bool true
            prid(2, 3),               // u8
            prid(3, 5),               // u32
            prid(4, 7),               // bytes
            prid(5, 8),               // oid
        ] {
            d.extend_from_slice(&p.to_le_bytes());
        }
        d.push(9);
        d.extend_from_slice(&0x1234_5678u32.to_le_bytes());
        d.extend_from_slice(&3u32.to_le_bytes());
        d.extend_from_slice(b"abc");
        let mut w = Warnings::new(10);
        let ps = parse_object_propset(&d, 0, &Plain, &Limits::default(), &mut w).unwrap();
        assert_eq!(ps.bool(1), Some(true));
        assert_eq!(ps.u8(2), Some(9));
        assert_eq!(ps.u32(3), Some(0x1234_5678));
        assert_eq!(ps.bytes(4), Some(&b"abc"[..]));
        assert_eq!(ps.oid(5).map(|o| o.n), Some(7));
    }

    #[test]
    fn truncated_and_hostile_inputs_are_errors() {
        let mut w = Warnings::new(10);
        let lim = Limits::default();
        for len in 0..40 {
            let d = vec![0xFFu8; len];
            let _ = parse_object_propset(&d, 0, &Plain, &lim, &mut w);
        }
        // Unknown type 0x1F.
        let mut d = Vec::new();
        d.extend_from_slice(&0x8000_0000u32.to_le_bytes());
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&prid(1, 0x1F).to_le_bytes());
        assert!(parse_object_propset(&d, 0, &Plain, &lim, &mut w).is_err());
    }

    #[test]
    fn wz_strings() {
        let mut w = Warnings::new(10);
        let b = [b'h', 0, b'i', 0, 0, 0, b'x', 0];
        assert_eq!(decode_wz(&b, &Limits::default(), &mut w), "hi");
        let lim = Limits {
            max_string_chars: 1,
            ..Limits::default()
        };
        assert_eq!(decode_wz(&b, &lim, &mut w), "h");
        let bad = [0x00, 0xD8, b'a', 0];
        assert_eq!(decode_wz(&bad, &Limits::default(), &mut w), "\u{FFFD}a");
    }
}
