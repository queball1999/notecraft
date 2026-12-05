//! PropertyIDs and JCIDs of the OneNote file format ([MS-ONE] 2.1.12 and 2.1.13).
//!
//! Property ids are the low 26 bits of the PropertyID value the specification prints (the
//! upper bits are the type and the boolean value, [MS-ONESTORE] 2.6.6). Matching by the 26 bit
//! id also tolerates the one place where the specification table prints a type that differs from
//! the structure (NoteTagStates, 0x04003489 in 2.1.12 but an array of property sets in 2.2.88).

macro_rules! pids {
    ($($name:ident = $value:expr,)*) => {
        $(pub const $name: u32 = $value;)*
        /// Every property id listed in [MS-ONE] 2.1.12, plus the file identity ids of
        /// [MS-ONESTORE] 2.7.2.
        pub const ALL: &[u32] = &[$($value,)*];
    };
}

/// Property ids ([MS-ONE] 2.1.12).
pub mod prop {
    pids! {
        LAYOUT_TIGHT_LAYOUT = 0x1C00,
        PAGE_WIDTH = 0x1C01,
        PAGE_HEIGHT = 0x1C02,
        OUTLINE_ELEMENT_CHILD_LEVEL = 0x1C03,
        BOLD = 0x1C04,
        ITALIC = 0x1C05,
        UNDERLINE = 0x1C06,
        STRIKETHROUGH = 0x1C07,
        SUPERSCRIPT = 0x1C08,
        SUBSCRIPT = 0x1C09,
        FONT = 0x1C0A,
        FONT_SIZE = 0x1C0B,
        FONT_COLOR = 0x1C0C,
        HIGHLIGHT = 0x1C0D,
        RG_OUTLINE_INDENT_DISTANCE = 0x1C12,
        BODY_TEXT_ALIGNMENT = 0x1C13,
        OFFSET_FROM_PARENT_HORIZ = 0x1C14,
        OFFSET_FROM_PARENT_VERT = 0x1C15,
        NUMBER_LIST_FORMAT = 0x1C1A,
        LAYOUT_MAX_WIDTH = 0x1C1B,
        LAYOUT_MAX_HEIGHT = 0x1C1C,
        CONTENT_CHILD_NODES = 0x1C1F,
        ELEMENT_CHILD_NODES = 0x1C20,
        ENABLE_HISTORY = 0x1E1E,
        RICH_EDIT_TEXT_UNICODE = 0x1C22,
        LIST_NODES = 0x1C26,
        NOTEBOOK_MANAGEMENT_ENTITY_GUID = 0x1C30,
        OUTLINE_ELEMENT_RTL = 0x1C34,
        LANGUAGE_ID = 0x1C3B,
        LAYOUT_ALIGNMENT_IN_PARENT = 0x1C3E,
        PICTURE_CONTAINER = 0x1C3F,
        PAGE_MARGIN_TOP = 0x1C4C,
        PAGE_MARGIN_BOTTOM = 0x1C4D,
        PAGE_MARGIN_LEFT = 0x1C4E,
        PAGE_MARGIN_RIGHT = 0x1C4F,
        LIST_FONT = 0x1C52,
        TOPOLOGY_CREATION_TIME_STAMP = 0x1C65,
        LAYOUT_ALIGNMENT_SELF = 0x1C84,
        IS_TITLE_TIME = 0x1C87,
        IS_BOILER_TEXT = 0x1C88,
        PAGE_SIZE = 0x1C8B,
        PORTRAIT_PAGE = 0x1C8E,
        ENFORCE_OUTLINE_STRUCTURE = 0x1C91,
        EDIT_ROOT_RTL = 0x1C92,
        CANNOT_BE_SELECTED = 0x1CB2,
        IS_TITLE_TEXT = 0x1CB4,
        IS_TITLE_DATE = 0x1CB5,
        LIST_RESTART = 0x1CB7,
        IS_LAYOUT_SIZE_SET_BY_USER = 0x1CBD,
        LIST_SPACING_MU = 0x1CCB,
        LAYOUT_OUTLINE_RESERVED_WIDTH = 0x1CDB,
        LAYOUT_RESOLVE_CHILD_COLLISIONS = 0x1CDC,
        IS_READ_ONLY = 0x1CDE,
        LAYOUT_MINIMUM_OUTLINE_WIDTH = 0x1CEC,
        LAYOUT_COLLISION_PRIORITY = 0x1CF1,
        CACHED_TITLE_STRING = 0x1CF3,
        DESCENDANTS_CANNOT_BE_MOVED = 0x1CF9,
        RICH_EDIT_TEXT_LANG_ID = 0x1CFE,
        LAYOUT_TIGHT_ALIGNMENT = 0x1CFF,
        CHARSET = 0x1D01,
        CREATION_TIME_STAMP = 0x1D09,
        DELETABLE = 0x1D0C,
        LIST_MSAA_INDEX = 0x1D0E,
        PAGE_MARGIN_ORIGIN_X = 0x1D0F,
        PAGE_MARGIN_ORIGIN_Y = 0x1D10,
        IS_BACKGROUND = 0x1D13,
        I_RECORD_MEDIA = 0x1D24,
        CACHED_TITLE_STRING_FROM_PAGE = 0x1D3C,
        ROW_COUNT = 0x1D57,
        COLUMN_COUNT = 0x1D58,
        TABLE_BORDERS_VISIBLE = 0x1D5E,
        STRUCTURE_ELEMENT_CHILD_NODES = 0x1D5F,
        CHILD_GRAPH_SPACE_ELEMENT_NODES = 0x1D63,
        TABLE_COLUMN_WIDTHS = 0x1D66,
        AUTHOR = 0x1D75,
        LAST_MODIFIED_TIME_STAMP = 0x1D77,
        AUTHOR_ORIGINAL = 0x1D78,
        AUTHOR_MOST_RECENT = 0x1D79,
        LAST_MODIFIED_TIME = 0x1D7A,
        IS_CONFLICT_PAGE = 0x1D7C,
        TABLE_COLUMNS_LOCKED = 0x1D7D,
        SCHEMA_REVISION_IN_ORDER_TO_READ = 0x1D82,
        SCHEMA_REVISION_IN_ORDER_TO_WRITE = 0x348B,
        IS_CONFLICT_OBJECT_FOR_RENDER = 0x1D96,
        EMBEDDED_FILE_CONTAINER = 0x1D9B,
        EMBEDDED_FILE_NAME = 0x1D9C,
        SOURCE_FILEPATH = 0x1D9D,
        CONFLICTING_USER_NAME = 0x1D9E,
        IMAGE_FILENAME = 0x1DD7,
        IS_CONFLICT_OBJECT_FOR_SELECTION = 0x1DDB,
        IS_DELETED_GRAPH_SPACE_CONTENT = 0x1DE9,
        PAGE_LEVEL = 0x1DFF,
        TEXT_RUN_INDEX = 0x1E12,
        TEXT_RUN_FORMATTING = 0x1E13,
        HYPERLINK = 0x1E14,
        UNDERLINE_TYPE = 0x1E15,
        HIDDEN = 0x1E16,
        HYPERLINK_PROTECTED = 0x1E19,
        WZ_HYPERLINK_URL = 0x1E20,
        TEXT_RUN_IS_EMBEDDED_OBJECT = 0x1E22,
        CELL_SHADING_COLOR = 0x1E26,
        IMAGE_ALT_TEXT = 0x1E58,
        MATH_FORMATTING = 0x3401,
        PARAGRAPH_STYLE = 0x342C,
        PARAGRAPH_SPACE_BEFORE = 0x342E,
        PARAGRAPH_SPACE_AFTER = 0x342F,
        PARAGRAPH_LINE_SPACING_EXACT = 0x3430,
        META_DATA_OBJECTS_ABOVE_GRAPH_SPACE = 0x3442,
        TEXT_RUN_DATA_OBJECT = 0x3458,
        TEXT_RUN_DATA = 0x3499,
        PARAGRAPH_STYLE_ID = 0x345A,
        HAS_VERSION_PAGES = 0x3462,
        ACTION_ITEM_TYPE = 0x3463,
        NOTE_TAG_SHAPE = 0x3464,
        NOTE_TAG_HIGHLIGHT_COLOR = 0x3465,
        NOTE_TAG_TEXT_COLOR = 0x3466,
        NOTE_TAG_PROPERTY_STATUS = 0x3467,
        NOTE_TAG_LABEL = 0x3468,
        TASK_TAG_DUE_DATE = 0x346B,
        NOTE_TAG_CREATED = 0x346E,
        NOTE_TAG_COMPLETED = 0x346F,
        ACTION_ITEM_STATUS = 0x3470,
        ACTION_ITEM_SCHEMA_VERSION = 0x3473,
        READING_ORDER_RTL = 0x3476,
        PARAGRAPH_ALIGNMENT = 0x3477,
        VERSION_HISTORY_GRAPH_SPACE_CONTEXT_NODES = 0x347B,
        DISPLAYED_PAGE_NUMBER = 0x3480,
        NOTE_TAG_DEFINITION_OID = 0x3488,
        NOTE_TAG_STATES = 0x3489,
        NEXT_STYLE = 0x348A,
        TEXT_EXTENDED_ASCII = 0x3498,
        SECTION_DISPLAY_NAME = 0x349B,
        WEB_PICTURE_CONTAINER14 = 0x34C8,
        IMAGE_UPLOAD_STATE = 0x34CB,
        PICTURE_WIDTH = 0x34CD,
        PICTURE_HEIGHT = 0x34CE,
        // [MS-ONESTORE] 2.7.2: the header cell and file identity properties.
        FILE_IDENTITY_GUID = 0x1D94,
        FILE_ANCESTOR_IDENTITY_GUID = 0x1D95,
        FILE_NAME_CRC = 0x1D93,
        FILE_LAST_CODE_VERSION = 0x1D99,
        // [MS-ONESTORE] 2.7.6: file data object properties.
        FILE_DATA_OBJECT_GUID = 0x343E,
        FILE_DATA_OBJECT_INVALID = 0x343D,
        FILE_DATA_OBJECT_EXTENSION = 0x3424,
    }
}

/// JCIDs ([MS-ONE] 2.1.13), without the reserved upper bits.
pub mod jcid {
    pub const MASK: u32 = 0x001F_FFFF;
    pub const AUTHOR: u32 = 0x0012_0001;
    pub const TOC: u32 = 0x0002_0001;
    pub const SECTION_NODE: u32 = 0x0006_0007;
    pub const PAGE_SERIES_NODE: u32 = 0x0006_0008;
    pub const PAGE_NODE: u32 = 0x0006_000B;
    pub const OUTLINE_NODE: u32 = 0x0006_000C;
    pub const OUTLINE_ELEMENT_NODE: u32 = 0x0006_000D;
    pub const RICH_TEXT_OE_NODE: u32 = 0x0006_000E;
    pub const IMAGE_NODE: u32 = 0x0006_0011;
    pub const NUMBER_LIST_NODE: u32 = 0x0006_0012;
    pub const OUTLINE_GROUP: u32 = 0x0006_0019;
    pub const TABLE_NODE: u32 = 0x0006_0022;
    pub const TABLE_ROW_NODE: u32 = 0x0006_0023;
    pub const TABLE_CELL_NODE: u32 = 0x0006_0024;
    pub const TITLE_NODE: u32 = 0x0006_002C;
    pub const PAGE_META_DATA: u32 = 0x0002_0030;
    pub const SECTION_META_DATA: u32 = 0x0002_0031;
    pub const EMBEDDED_FILE_NODE: u32 = 0x0006_0035;
    pub const PAGE_MANIFEST_NODE: u32 = 0x0006_0037;
    pub const CONFLICT_PAGE_META_DATA: u32 = 0x0002_0038;
    pub const VERSION_HISTORY_CONTENT: u32 = 0x0006_003C;
    pub const VERSION_PROXY: u32 = 0x0006_003D;
    pub const NOTE_TAG_SHARED_DEFINITION: u32 = 0x0012_0043;
    pub const REVISION_META_DATA: u32 = 0x0002_0044;
    pub const VERSION_HISTORY_META_DATA: u32 = 0x0002_0046;
    pub const PARAGRAPH_STYLE_OBJECT: u32 = 0x0012_004D;
    pub const EMBEDDED_FILE_CONTAINER: u32 = 0x0008_0036;
    pub const PICTURE_CONTAINER14: u32 = 0x0008_0039;

    /// Every JCID the specification lists (2.1.13 and the file data objects of 2.1.5).
    pub const ALL: &[u32] = &[
        AUTHOR,
        TOC,
        SECTION_NODE,
        PAGE_SERIES_NODE,
        PAGE_NODE,
        OUTLINE_NODE,
        OUTLINE_ELEMENT_NODE,
        RICH_TEXT_OE_NODE,
        IMAGE_NODE,
        NUMBER_LIST_NODE,
        OUTLINE_GROUP,
        TABLE_NODE,
        TABLE_ROW_NODE,
        TABLE_CELL_NODE,
        TITLE_NODE,
        PAGE_META_DATA,
        SECTION_META_DATA,
        EMBEDDED_FILE_NODE,
        PAGE_MANIFEST_NODE,
        CONFLICT_PAGE_META_DATA,
        VERSION_HISTORY_CONTENT,
        VERSION_PROXY,
        NOTE_TAG_SHARED_DEFINITION,
        REVISION_META_DATA,
        VERSION_HISTORY_META_DATA,
        PARAGRAPH_STYLE_OBJECT,
        EMBEDDED_FILE_CONTAINER,
        PICTURE_CONTAINER14,
    ];
}

/// NoteTagShape values that are check boxes: the Checkable column of [MS-ONE] 2.3.86.
pub fn shape_is_checkable(shape: u16) -> bool {
    matches!(
        shape,
        1..=12 | 28 | 30 | 32 | 48 | 50 | 52 | 69 | 71 | 73 | 89..=99
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_match_the_table_examples() {
        let mut v: Vec<u32> = prop::ALL.to_vec();
        v.sort_unstable();
        let n = v.len();
        v.dedup();
        assert_eq!(v.len(), n, "duplicate property id");
        // [MS-ONE] 2.1.12: Bold is 0x08001C04 (Bool type 2 in bits 26 to 30).
        assert_eq!(prop::BOLD, 0x0800_1C04 & 0x03FF_FFFF);
        assert_eq!(prop::TEXT_RUN_DATA, 0x4000_3499 & 0x03FF_FFFF);
        assert_eq!(prop::NOTE_TAG_STATES, 0x0400_3489 & 0x03FF_FFFF);
        assert_eq!(prop::ELEMENT_CHILD_NODES, 0x2400_1C20 & 0x03FF_FFFF);
        // [MS-ONESTORE] 2.7.2: FileIdentityGuid is 0x1C001D94.
        assert_eq!(prop::FILE_IDENTITY_GUID, 0x1C00_1D94 & 0x03FF_FFFF);
    }

    #[test]
    fn checkable_shapes() {
        assert!(shape_is_checkable(1));
        assert!(shape_is_checkable(89));
        assert!(!shape_is_checkable(13));
        assert!(!shape_is_checkable(0));
        assert!(shape_is_checkable(99));
        assert!(!shape_is_checkable(100));
    }
}
