//! JCIDs and property ids that [MS-ONE] does not list and that were read from the maintainer's
//! sample files (docs/onenote-import.md section 13, all (observed)). The names are NoteCraft's
//! own; they say what the bytes were seen to do, not what an implementation calls them.

/// JCIDs (without the reserved upper bits).
pub mod jcid {
    /// The ink container: a child of the page whose `INK_GROUP` property leads to its strokes.
    pub const INK_CONTAINER: u32 = 0x0006_0014;
    /// A list of stroke objects (`INK_STROKES`).
    pub const INK_GROUP: u32 = 0x0002_003B;
    /// One stroke: a point blob and a link to its attributes.
    pub const INK_STROKE: u32 = 0x0002_0047;
    /// The point layout of a stroke: one 32 byte descriptor per value stream.
    pub const INK_ATTRIBUTES: u32 = 0x0012_0048;

    /// Every JCID of this module, so the reader loads them instead of reporting them unknown.
    pub const ALL: &[u32] = &[INK_CONTAINER, INK_GROUP, INK_STROKE, INK_ATTRIBUTES];
}

/// Property ids (the 26 bit id, without the type bits).
pub mod prop {
    /// Ink container: the object id of its stroke list.
    pub const INK_GROUP: u32 = 0x3415;
    /// Stroke list: the stroke object ids.
    pub const INK_STROKES: u32 = 0x3416;
    /// Stroke: the point blob.
    pub const INK_POINTS: u32 = 0x340B;
    /// Stroke: the attribute object id.
    pub const INK_ATTRS: u32 = 0x3409;
    /// Attributes: the descriptor blob (32 bytes per value stream).
    pub const INK_LAYOUT: u32 = 0x340A;

    /// Page: the page color as a COLORREF.
    pub const PAGE_COLOR: u32 = 0x1D2A;
    /// Page: the rule line preset id.
    pub const PAGE_RULE_PRESET: u32 = 0x352D;
    /// Page: the rule line sets (an array of property sets).
    pub const PAGE_RULE_SETS: u32 = 0x352C;
    /// Rule set: the line color (ARGB) is inside its `RULE_LINES` array.
    pub const RULE_LINES: u32 = 0x352F;
    pub const RULE_COLOR: u32 = 0x3533;
    /// Rule set: the angle in degrees (0 horizontal lines, 90 vertical lines).
    pub const RULE_ANGLE: u32 = 0x352E;
    /// Rule set: the spacing between lines.
    pub const RULE_SPACING: u32 = 0x3532;

    /// Section file metadata and table of contents entry: the section color (COLORREF).
    pub const SECTION_COLOR: u32 = 0x1CBE;
    /// Table of contents entry: the position of the section in the notebook.
    pub const TOC_ORDER: u32 = 0x1CB9;

    /// Every property id of this module (the reader does not report them as unknown).
    pub const ALL: &[u32] = &[
        INK_GROUP,
        INK_STROKES,
        INK_POINTS,
        INK_ATTRS,
        INK_LAYOUT,
        PAGE_COLOR,
        PAGE_RULE_PRESET,
        PAGE_RULE_SETS,
        RULE_LINES,
        RULE_COLOR,
        RULE_ANGLE,
        RULE_SPACING,
        SECTION_COLOR,
        TOC_ORDER,
    ];
}
