//! Synthetic builders for the observed structures (docs/onenote-import.md section 13). They
//! produce the shapes seen in the maintainer's samples with invented values; no sample bytes
//! are copied.
#![allow(dead_code)]

use super::samples::*;
use super::*;
use notecraft_onenote::observed::ids::{jcid as ojcid, prop as oprop};
use notecraft_onenote::pid::{jcid, prop};

fn varint(mut v: u64, out: &mut Vec<u8>) {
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

fn sign_lsb(v: i64) -> u64 {
    if v < 0 {
        ((-v) as u64) << 1 | 1
    } else {
        (v as u64) << 1
    }
}

/// A stroke blob: `streams` runs of absolute values (x, y, then pressure), delta coded.
pub fn stroke_blob(streams: &[Vec<i64>]) -> Vec<u8> {
    let count = streams.first().map_or(0, Vec::len);
    let mut out = Vec::new();
    varint((count * streams.len() * 2) as u64, &mut out);
    for run in streams {
        let mut prev = 0i64;
        for (k, v) in run.iter().enumerate() {
            let d = if k == 0 { *v } else { v - prev };
            prev = *v;
            varint(sign_lsb(d), &mut out);
        }
    }
    out
}

/// A descriptor blob with `streams` 32 byte entries (the entries are not interpreted).
pub fn layout_blob(streams: usize) -> Vec<u8> {
    vec![7u8; 32 * streams]
}

/// Add an ink container with these strokes (each `[x, y]` or `[x, y, pressure]` runs) to the
/// page object space: the container is appended to the page node's children.
pub fn add_ink(space: &mut SpaceSpec, sp: u8, strokes: &[Vec<Vec<i64>>]) {
    let rev = &mut space.revs[0];
    let mut n = 0x90u32;
    let mut next = || {
        n += 1;
        eg(sp, n)
    };
    let container = next();
    let group = next();
    let mut stroke_ids = Vec::new();
    let mut objs = Vec::new();
    for s in strokes {
        let attrs = next();
        let stroke = next();
        objs.push(Obj::prop(
            attrs,
            ojcid::INK_ATTRIBUTES,
            vec![(oprop::INK_LAYOUT, V::Bytes(layout_blob(s.len())))],
        ));
        objs.push(Obj::prop(
            stroke,
            ojcid::INK_STROKE,
            vec![
                (oprop::INK_POINTS, V::Bytes(stroke_blob(s))),
                (oprop::INK_ATTRS, V::Oid(attrs)),
            ],
        ));
        stroke_ids.push(stroke);
    }
    objs.push(Obj::prop(
        group,
        ojcid::INK_GROUP,
        vec![(oprop::INK_STROKES, V::Oids(stroke_ids))],
    ));
    objs.push(Obj::prop(
        container,
        ojcid::INK_CONTAINER,
        vec![
            (oprop::INK_GROUP, V::Oid(group)),
            (prop::OFFSET_FROM_PARENT_HORIZ, V::F32(0.0)),
            (prop::OFFSET_FROM_PARENT_VERT, V::F32(0.0)),
        ],
    ));
    for o in &mut rev.objects {
        if let Obj::Prop { jcid: j, props, .. } = o {
            if *j == jcid::PAGE_NODE {
                for (id, v) in props.iter_mut() {
                    if *id == prop::ELEMENT_CHILD_NODES {
                        if let V::Oids(list) = v {
                            list.push(container);
                        }
                    }
                }
            }
        }
    }
    rev.objects.extend(objs);
}

/// A page with ink and the given extra page properties.
pub fn ink_page(
    sp: u8,
    title: &str,
    strokes: &[Vec<Vec<i64>>],
    page_extra: Vec<(u32, V)>,
) -> SpaceSpec {
    let mut s = page_space(sp, title, 1, false, &|_, _| Vec::new(), page_extra);
    add_ink(&mut s, sp, strokes);
    s
}

/// The page color property: a COLORREF.
pub fn page_color(r: u8, g: u8, b: u8) -> (u32, V) {
    (
        oprop::PAGE_COLOR,
        V::U32(u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16),
    )
}

/// The rule line properties: a preset id and a horizontal set with an ARGB color.
pub fn page_rules(preset: u8, argb: u32) -> Vec<(u32, V)> {
    let line = vec![(oprop::RULE_COLOR, V::U32(argb))];
    vec![
        (oprop::PAGE_RULE_PRESET, V::U8(preset)),
        (
            oprop::PAGE_RULE_SETS,
            V::Array(vec![vec![
                (oprop::RULE_LINES, V::Array(vec![line])),
                (oprop::RULE_ANGLE, V::F32(0.0)),
                (oprop::RULE_SPACING, V::F32(0.02)),
            ]]),
        ),
    ]
}

/// Rich text whose single run starts with a field code link.
pub fn linked_text(target: &str, shown: &str) -> String {
    format!("\u{FDDF}HYPERLINK \"{target}\"{shown}")
}
