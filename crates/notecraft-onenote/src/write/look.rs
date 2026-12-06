//! The look of a page: its color and its rule lines (observed, docs/onenote-import.md 13.3).
//!
//! The page color is property 0x1D2A on the page node, a COLORREF. Rule lines are a preset id
//! (0x352D), an array of two line sets (0x352C), and six more page node properties that
//! OneNote writes with them (0x1CD3 to 0x1CD8), plus the four layout floats 0x1C9E to 0x1CA1,
//! whose first two change with the preset. The numbers below are the property sets the maintainer's
//! samples show for the presets 1, 2, and 7 (docs/onenote-write.md section 18); only those
//! three are written in full. Another preset id keeps its id and its line sets but not the
//! numbers that are not known for it.

use super::emit::Ps;
use super::{NoteKind, WriteNote};
use crate::propset::PropValue;
use crate::tree::{PageRules, Rgb, RuleSet};

/// The ids of the page node properties of the look (observed).
mod id {
    pub use crate::observed::ids::prop::{
        PAGE_COLOR, PAGE_LAYOUT_A as LAYOUT_A, PAGE_LAYOUT_B as LAYOUT_B,
        PAGE_LAYOUT_C as LAYOUT_C, PAGE_LAYOUT_D as LAYOUT_D, PAGE_RULE_COUNT_A as LINE_COUNT_A,
        PAGE_RULE_COUNT_B as LINE_COUNT_B, PAGE_RULE_LINE_COLOR as LINE_COLOR,
        PAGE_RULE_MARGIN_COLOR as MARGIN_COLOR, PAGE_RULE_PRESET as PRESET, PAGE_RULE_SETS as SETS,
        PAGE_RULE_SPACING_A as SPACING_A, PAGE_RULE_SPACING_B as SPACING_B, RULE_ANGLE as ANGLE,
        RULE_COLOR as LINE_ARGB, RULE_LINES as LINES, RULE_LINE_A as LINE_A, RULE_LINE_B as LINE_B,
        RULE_SPACING as SPACING,
    };
}

/// The line color of the samples: 0xFFCAEBFD (a light blue).
const DEFAULT_LINE: [u8; 4] = [0xCA, 0xEB, 0xFD, 0xFF];
/// The margin line color of the lined presets: 0xFFFF5050 (red).
const MARGIN: [u8; 4] = [0xFF, 0x50, 0x50, 0xFF];
/// The angle of the vertical set, in degrees.
const VERTICAL: f32 = 90.0;

/// What differs between the observed presets.
struct Preset {
    /// 0x1C9E and 0x1C9F (a float each).
    layout: f32,
    /// The two numbers of the entries of the horizontal set (0x3530, 0x3531).
    horizontal: (u32, u32),
    /// The same for the vertical set.
    vertical: (u32, u32),
    /// The spacing of both sets (0x3532).
    spacing: f32,
    /// 0x1CD3, 0x1CD4, 0x1CD6, 0x1CD7.
    count_a: u32,
    spacing_a: f32,
    count_b: u32,
    spacing_b: f32,
    /// The vertical set is the red margin line (lined paper) and not a grid line.
    margin: bool,
}

/// The observed presets: 1 (lines), 2 (college), 7 (large grid).
fn preset(id: u8) -> Option<Preset> {
    Some(match id {
        1 => Preset {
            layout: f32::from_bits(0x3EBE_F8D2),
            horizontal: (0x12, 1),
            vertical: (0, 0x23),
            spacing: f32::from_bits(0x3CAA_AAAB),
            count_a: 2,
            spacing_a: f32::from_bits(0x3EBE_F8D2),
            count_b: 3,
            spacing_b: 0.0,
            margin: true,
        },
        2 => Preset {
            layout: f32::from_bits(0x3EA8_F5C3),
            horizontal: (0x20, 0x16),
            vertical: (0, 0x23),
            spacing: f32::from_bits(0x3CAA_AAAB),
            count_a: 2,
            spacing_a: f32::from_bits(0x3F28_F5C3),
            count_b: 3,
            spacing_b: 0.0,
            margin: true,
        },
        7 => Preset {
            layout: f32::from_bits(0x3EC9_930C),
            horizontal: (0xF, 0),
            vertical: (0xF, 0),
            spacing: f32::from_bits(0x3DA1_4285),
            count_a: 1,
            spacing_a: f32::from_bits(0x3F97_2E49),
            count_b: 1,
            spacing_b: f32::from_bits(0x3F97_2E49),
            margin: false,
        },
        _ => return None,
    })
}

fn argb(c: [u8; 4]) -> u32 {
    u32::from_be_bytes([c[3], c[0], c[1], c[2]])
}

/// One entry of the line array of a set: the color and the two numbers.
fn line(color: [u8; 4], numbers: (u32, u32)) -> crate::propset::PropSet {
    let mut ps = Ps::new();
    ps.u32(id::LINE_A, numbers.0);
    ps.u32(id::LINE_B, numbers.1);
    ps.u32(id::LINE_ARGB, argb(color));
    ps.set()
}

fn set(angle: f32, spacing: f32, color: [u8; 4], numbers: (u32, u32)) -> crate::propset::PropSet {
    let mut ps = Ps::new();
    ps.f32(id::ANGLE, angle);
    ps.put(id::LINES, PropValue::Array(vec![line(color, numbers)]));
    ps.f32(id::SPACING, spacing);
    ps.set()
}

/// Add the page color and the rule lines to the properties of a page node. A preset that was
/// not observed keeps its sets as the tree holds them, with unknown numbers of zero, and a
/// note says so.
pub(crate) fn add(
    ps: &mut Ps,
    color: Option<Rgb>,
    rules: Option<&PageRules>,
    page: &str,
    notes: &mut Vec<WriteNote>,
) {
    if let Some(Rgb(r, g, b)) = color {
        ps.u32(
            id::PAGE_COLOR,
            u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16),
        );
    }
    let Some(rules) = rules else {
        return;
    };
    let line_color = |s: Option<&RuleSet>| s.and_then(|s| s.color);
    let horizontal = line_color(rules.sets.first()).unwrap_or(DEFAULT_LINE);
    let Some(p) = preset(rules.preset) else {
        notes.push(WriteNote {
            kind: NoteKind::Dropped,
            where_: page.to_owned(),
            detail: format!(
                "rule lines preset {} was not observed; its line sets were written without their extra numbers",
                rules.preset
            ),
        });
        ps.u8(id::PRESET, rules.preset);
        let sets = rules
            .sets
            .iter()
            .take(8)
            .map(|s| {
                set(
                    s.angle.unwrap_or(0.0),
                    s.spacing.unwrap_or(0.0),
                    s.color.unwrap_or(DEFAULT_LINE),
                    (0, 0),
                )
            })
            .collect();
        ps.put(id::SETS, PropValue::Array(sets));
        return;
    };
    let vertical = if p.margin {
        line_color(rules.sets.get(1)).unwrap_or(MARGIN)
    } else {
        horizontal
    };
    ps.f32(id::LAYOUT_A, p.layout);
    ps.f32(id::LAYOUT_B, p.layout);
    ps.f32(id::LAYOUT_C, 0.25);
    ps.f32(id::LAYOUT_D, 0.25);
    ps.u8(id::PRESET, rules.preset);
    ps.put(
        id::SETS,
        PropValue::Array(vec![
            set(0.0, p.spacing, horizontal, p.horizontal),
            set(VERTICAL, p.spacing, vertical, p.vertical),
        ]),
    );
    ps.u32(id::LINE_COLOR, argb(horizontal));
    ps.u32(id::LINE_COUNT_A, p.count_a);
    ps.f32(id::SPACING_A, p.spacing_a);
    ps.u32(id::LINE_COUNT_B, p.count_b);
    ps.f32(id::SPACING_B, p.spacing_b);
    ps.u32(id::MARGIN_COLOR, argb(vertical));
}
