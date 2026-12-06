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
    /// The ink summary object of a page with ink: the stroke count (`INK_SUMMARY_COUNT`).
    pub const INK_SUMMARY: u32 = 0x0002_0054;

    /// Every JCID of this module, so the reader loads them instead of reporting them unknown.
    pub const ALL: &[u32] = &[
        INK_CONTAINER,
        INK_GROUP,
        INK_STROKE,
        INK_ATTRIBUTES,
        INK_SUMMARY,
    ];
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
    /// Attributes: the pen width, in hundredths of a millimeter (a float; observed 25, 50, 100,
    /// 350, and 500).
    pub const INK_PEN_WIDTH: u32 = 0x340C;
    /// Attributes: the pen height, in hundredths of a millimeter (a float).
    pub const INK_PEN_HEIGHT: u32 = 0x340D;
    /// Attributes: the pen color as a COLORREF (absent for the default black pen).
    pub const INK_PEN_COLOR: u32 = 0x340F;
    /// Attributes: true on the highlighter pen only.
    pub const INK_PEN_HIGHLIGHTER: u32 = 0x3411;
    /// Attributes: the pen tip (1 on the highlighter, absent on a round pen).
    pub const INK_PEN_TIP: u32 = 0x3412;
    /// Attributes: the raster operation (9 on the highlighter).
    pub const INK_PEN_RASTER_OP: u32 = 0x3413;
    /// Attributes: the transparency, 0 opaque to 255 clear (0x7F on the highlighter).
    pub const INK_PEN_TRANSPARENCY: u32 = 0x3414;
    /// Stroke: the number of the stroke on the page, counted from 1 in drawing order.
    pub const INK_ORDINAL: u32 = 0x3419;
    /// Stroke: a GUID of its own.
    pub const INK_STROKE_ID: u32 = 0x341A;
    /// Stroke: the language id (en-US, 0x0409, in every sample).
    pub const INK_LANGUAGE: u32 = 0x341B;
    /// Stroke: two bytes that are zero in every sample.
    pub const INK_FLAGS_A: u32 = 0x341C;
    pub const INK_FLAGS_B: u32 = 0x3610;
    /// Stroke: when it was drawn, as a FILETIME (8 bytes).
    pub const INK_TIME: u32 = 0x341D;
    /// Container: 1 for plain ink; 2 to 4 on the shape containers of section 13.5.
    pub const INK_CONTAINER_KIND: u32 = 0x1D4E;
    /// Container: the shape kind byte, 11 for a line or arrow and 12 for the closed shapes
    /// (observed, section 13.5).
    pub const SHAPE_KIND: u32 = 0x1D4F;
    /// Container of a closed shape: the geometry array (a matrix and unit square points).
    pub const SHAPE_CLOSED: u32 = 0x1DAA;
    /// Container of a line or arrow: the start and end points as four floats.
    pub const SHAPE_LINE: u32 = 0x1DAC;
    /// Container of a line or arrow: 1 when the line has an arrow head, else 0.
    pub const SHAPE_ARROW: u32 = 0x3630;
    /// Container of some shapes: two floats whose meaning is not known (seen on one triangle).
    pub const SHAPE_EXTRA_A: u32 = 0x1C46;
    pub const SHAPE_EXTRA_B: u32 = 0x1C47;
    /// Page: counters of its ink (equal to the stroke count on a page that was only drawn on).
    pub const PAGE_INK_COUNT_A: u32 = 0x1D5C;
    pub const PAGE_INK_COUNT_B: u32 = 0x3653;
    /// Page: one zero byte on a page with ink.
    pub const PAGE_INK_MARK: u32 = 0x1D5D;
    /// Page: the object id of its ink summary object.
    pub const PAGE_INK_SUMMARY: u32 = 0x35D7;
    /// Ink summary: 20 zero bytes.
    pub const INK_SUMMARY_ZEROS: u32 = 0x35D8;
    /// Ink summary: the stroke count.
    pub const INK_SUMMARY_COUNT: u32 = 0x3654;

    /// Page: the page color as a COLORREF.
    pub const PAGE_COLOR: u32 = 0x1D2A;
    /// Page: the rule line preset id.
    pub const PAGE_RULE_PRESET: u32 = 0x352D;
    /// Page: the rule line sets (an array of property sets).
    pub const PAGE_RULE_SETS: u32 = 0x352C;
    /// Page with rule lines: four floats OneNote writes with them (docs/onenote-import.md 13.3).
    /// The first two follow the preset (0.373, 0.33, and 0.3937 for presets 1, 2, and 7), the
    /// last two were 0.25 in every sample, with and without rule lines.
    pub const PAGE_LAYOUT_A: u32 = 0x1C9E;
    pub const PAGE_LAYOUT_B: u32 = 0x1C9F;
    pub const PAGE_LAYOUT_C: u32 = 0x1CA0;
    pub const PAGE_LAYOUT_D: u32 = 0x1CA1;
    /// Page with rule lines: three numbers and the colors of the two sets, repeated from them.
    pub const PAGE_RULE_COUNT_A: u32 = 0x1CD3;
    pub const PAGE_RULE_SPACING_A: u32 = 0x1CD4;
    pub const PAGE_RULE_LINE_COLOR: u32 = 0x1CD5;
    pub const PAGE_RULE_COUNT_B: u32 = 0x1CD6;
    pub const PAGE_RULE_SPACING_B: u32 = 0x1CD7;
    pub const PAGE_RULE_MARGIN_COLOR: u32 = 0x1CD8;
    /// Rule set: the line color (ARGB) is inside its `RULE_LINES` array.
    pub const RULE_LINES: u32 = 0x352F;
    pub const RULE_COLOR: u32 = 0x3533;
    /// Line entry: two numbers that follow the preset and are not understood.
    pub const RULE_LINE_A: u32 = 0x3530;
    pub const RULE_LINE_B: u32 = 0x3531;
    /// Rule set: the angle in degrees (0 horizontal lines, 90 vertical lines).
    pub const RULE_ANGLE: u32 = 0x352E;
    /// Rule set: the spacing between lines.
    pub const RULE_SPACING: u32 = 0x3532;

    /// Section file metadata and table of contents entry: the section color (COLORREF).
    pub const SECTION_COLOR: u32 = 0x1CBE;
    /// Table of contents entry: the position of the section in the notebook.
    pub const TOC_ORDER: u32 = 0x1CB9;

    /// Table cell: the number of columns the cell spans when it is the first of a horizontal
    /// merge (2 for two merged cells); 0 on the cell that the merge covers (section 13.8).
    pub const CELL_MERGE_ACROSS: u32 = 0x35DD;
    /// Table cell: the same for a vertical merge (rows).
    pub const CELL_MERGE_DOWN: u32 = 0x35DE;

    /// Rich text of an equation: an array with one property set per text run (section 13.9).
    pub const MATH_NODES: u32 = 0x3499;
    /// Math run set: the kind code of the math object that starts at this run.
    pub const MATH_KIND: u32 = 0x344F;
    /// Math run set: the number of arguments of an object, or the argument number of a run.
    pub const MATH_ARGS: u32 = 0x3450;
    /// Math run set: the operator character of an object (for example `^`).
    pub const MATH_CHAR: u32 = 0x3453;
    /// Math run set: the closing character of a delimiter object.
    pub const MATH_CHAR2: u32 = 0x3454;

    /// Embedded file and picture of a file printout: the GUID that ties the pages to the file
    /// (section 13.10).
    pub const PRINTOUT_GROUP: u32 = 0x1D84;
    /// Picture of a file printout: its page number, counted from 1 (0 on every other picture).
    pub const PRINTOUT_PAGE: u32 = 0x1DF9;

    /// Every property id of this module (the reader does not report them as unknown).
    pub const ALL: &[u32] = &[
        CELL_MERGE_ACROSS,
        CELL_MERGE_DOWN,
        MATH_NODES,
        MATH_KIND,
        MATH_ARGS,
        MATH_CHAR,
        MATH_CHAR2,
        PRINTOUT_GROUP,
        PRINTOUT_PAGE,
        INK_GROUP,
        INK_STROKES,
        INK_POINTS,
        INK_ATTRS,
        INK_LAYOUT,
        INK_PEN_WIDTH,
        INK_PEN_HEIGHT,
        INK_PEN_COLOR,
        INK_PEN_HIGHLIGHTER,
        INK_PEN_TIP,
        INK_PEN_RASTER_OP,
        INK_PEN_TRANSPARENCY,
        INK_ORDINAL,
        INK_STROKE_ID,
        INK_LANGUAGE,
        INK_FLAGS_A,
        INK_FLAGS_B,
        INK_TIME,
        INK_CONTAINER_KIND,
        SHAPE_KIND,
        SHAPE_CLOSED,
        SHAPE_LINE,
        SHAPE_ARROW,
        SHAPE_EXTRA_A,
        SHAPE_EXTRA_B,
        PAGE_INK_COUNT_A,
        PAGE_INK_COUNT_B,
        PAGE_INK_MARK,
        PAGE_INK_SUMMARY,
        INK_SUMMARY_ZEROS,
        INK_SUMMARY_COUNT,
        PAGE_COLOR,
        PAGE_LAYOUT_A,
        PAGE_LAYOUT_B,
        PAGE_LAYOUT_C,
        PAGE_LAYOUT_D,
        PAGE_RULE_COUNT_A,
        PAGE_RULE_SPACING_A,
        PAGE_RULE_LINE_COLOR,
        PAGE_RULE_COUNT_B,
        PAGE_RULE_SPACING_B,
        PAGE_RULE_MARGIN_COLOR,
        RULE_LINE_A,
        RULE_LINE_B,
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
