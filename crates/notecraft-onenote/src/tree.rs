//! The in-memory OneNote tree: the object model of [MS-ONE] without NoteCraft content types.
//!
//! Names follow [MS-ONE] structures (docs/onenote-import.md section 4.1). PR 3.17 maps this tree
//! to the NoteCraft model. Measures keep the specification's units: offsets, widths, and
//! margins are in half-inch increments ([MS-ONE] 2.3.18, 2.3.21), font sizes in half points
//! (2.3.16).

use crate::error::{ReadError, ReadWarning};
use std::sync::Arc;

/// A color as red, green, blue bytes. `None` where the specification says automatic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

/// Seconds since the Unix epoch (UTC). Converted from FILETIME ([MS-ONE] 2.3.32) or Time32
/// ([MS-ONE] 2.3.1).
pub type UnixTime = i64;

/// A notebook: a table of contents and its sections and section groups.
#[derive(Debug, Clone, PartialEq)]
pub struct Notebook {
    /// Display name, taken from the package or folder name by the caller (not stored in the
    /// table of contents).
    pub name: Option<String>,
    pub color: Option<Rgb>,
    pub entries: Vec<NotebookEntry>,
    /// Section groups found as subfolders (decision 7: ordered by name).
    pub groups: Vec<SectionGroup>,
}

/// One entry of a notebook folder.
#[derive(Debug, Clone, PartialEq)]
pub enum NotebookEntry {
    Section(Box<Section>),
    /// A section that could not be read; the rest of the notebook still imports.
    Skipped(SkippedSection),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SkippedSection {
    pub name: String,
    pub error: ReadError,
}

/// A subfolder with its own table of contents.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionGroup {
    pub name: String,
    pub color: Option<Rgb>,
    pub entries: Vec<NotebookEntry>,
    pub groups: Vec<SectionGroup>,
}

/// The contents of a `.onetoc2` ([MS-ONE] 2.1.15, 2.2.14, 2.2.15).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Toc {
    pub guid_file: String,
    pub color: Option<Rgb>,
    pub enable_history: Option<bool>,
    /// Section entries in notebook order (NotebookElementOrderingID).
    pub sections: Vec<TocSection>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TocSection {
    /// FileIdentityGuid: equals the section file's Header.guidFile (2.2.93).
    pub guid: String,
    /// FolderChildFilename (2.2.94).
    pub file_name: String,
    pub color: Option<Rgb>,
    pub order: u32,
}

/// A section ([MS-ONE] 1.3.1, 2.2.17, 2.2.31).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Section {
    /// SectionDisplayName (2.2.91), when set.
    pub display_name: Option<String>,
    pub color: Option<Rgb>,
    /// Header.guidFile as text.
    pub guid: String,
    pub created: Option<UnixTime>,
    pub pages: Vec<Page>,
    /// Section level warnings (file and object space level). Page warnings are on the pages.
    pub warnings: Vec<ReadWarning>,
}

/// A page ([MS-ONE] 1.3.2, 2.2.19, 2.2.30).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Page {
    pub title: String,
    /// PageLevel (2.3.74): 1 is a top level page, larger values are subpages.
    pub level: u8,
    pub created: Option<UnixTime>,
    pub modified: Option<UnixTime>,
    /// NotebookManagementEntityGuid of the page (2.2.58), as text.
    pub guid: Option<String>,
    pub author: Option<String>,
    /// IsDeletedGraphSpaceContent (2.3.73): the import skips it.
    pub deleted: bool,
    pub conflict: bool,
    pub encrypted: bool,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub margins: Option<[f32; 4]>,
    pub landscape: bool,
    /// The page color (observed, docs/onenote-import.md section 13.3); `None` for the default.
    pub color: Option<Rgb>,
    /// The rule lines of the page (observed, section 13.3).
    pub rules: Option<PageRules>,
    /// The title block (2.1.16): its outlines.
    pub title_outlines: Vec<Outline>,
    /// Content directly on the page, in file order.
    pub content: Vec<PageContent>,
    /// Which pictures of `content` are the pages of a file printout (observed, section 13.10).
    pub printout_pages: Vec<PrintoutPage>,
    /// Set when the page could not be read at all.
    pub unreadable: Option<ReadError>,
    pub warnings: Vec<ReadWarning>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PageContent {
    Outline(Outline),
    Image(Image),
    File(EmbeddedFile),
    /// Ink strokes on the page (observed, section 13.2).
    Ink(InkGroup),
}

/// A picture of `Page::content` that is one page of a file printout (observed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintoutPage {
    /// Index of the picture in `Page::content`.
    pub content_index: usize,
    /// The printout: the group of the embedded file (`EmbeddedFile::printout_group`).
    pub group: String,
    /// Page number of the printed file, counted from 1.
    pub page: u32,
}

/// Rule lines of a page (observed): a preset id and its line sets.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PageRules {
    /// The preset id of the Rule Lines menu choice.
    pub preset: u8,
    pub sets: Vec<RuleSet>,
}

/// One set of parallel rule lines (observed).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RuleSet {
    /// Degrees: 0 for horizontal lines, 90 for vertical lines.
    pub angle: Option<f32>,
    pub spacing: Option<f32>,
    /// ARGB of the first line style of the set.
    pub color: Option<[u8; 4]>,
}

/// An ink container (observed): its offset and its strokes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InkGroup {
    /// Offset of the container in half inches (zero in every observed file, where the strokes
    /// carry page positions).
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub strokes: Vec<InkStroke>,
    /// Strokes of the container whose points could not be decoded.
    pub skipped: usize,
    /// The shape the container is, when OneNote's Shapes gallery (or the ink to shape
    /// conversion) made it (observed, section 13.5). `strokes` then hold its drawn outline.
    pub shape: Option<crate::observed::shape::InkShape>,
}

/// One ink stroke (observed): points in hundredths of a millimeter, and the pen that drew it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InkStroke {
    pub points: Vec<crate::observed::ink::Sample>,
    pub pen: InkPen,
}

/// The look of a pen, from the attribute object of a stroke (observed, docs/onenote-import.md
/// section 13.2). `None` means the property is absent, which is the default pen: black, 1 mm
/// wide and high, round, opaque.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct InkPen {
    pub color: Option<Rgb>,
    /// Width in hundredths of a millimeter.
    pub width: Option<u32>,
    /// Height in hundredths of a millimeter.
    pub height: Option<u32>,
    /// True on the highlighter.
    pub highlighter: bool,
    /// Pen tip code (1 on the highlighter).
    pub tip: Option<u8>,
    /// Raster operation code (9 on the highlighter).
    pub raster_op: Option<u8>,
    /// 0 opaque to 255 clear.
    pub transparency: Option<u8>,
}

/// An outline ([MS-ONE] 1.3.2.1, 2.2.20).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Outline {
    /// OffsetFromParentHoriz and Vert (half inches), when set.
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub min_width: Option<f32>,
    pub is_title_text: bool,
    pub is_title_date: bool,
    /// OutlineElementChildLevel of the outline (2.3.8, MUST be set): the indentation of its
    /// elements. `None` is the usual value 1 (observed: 1 for outlines of text, 2 for two
    /// outlines of list items).
    pub child_level: Option<u8>,
    pub children: Vec<OutlineChild>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OutlineChild {
    Element(Box<OutlineElement>),
    /// A jcidOutlineGroup (2.2.22): children with one extra level of indentation.
    Group(Vec<OutlineChild>),
}

/// An outline element ([MS-ONE] 1.3.2.2, 2.2.21).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OutlineElement {
    /// OutlineElementChildLevel (2.3.8) of this element's own children.
    pub child_level: Option<u8>,
    pub created: Option<UnixTime>,
    pub modified: Option<UnixTime>,
    pub author: Option<String>,
    /// ListNodes (2.2.57): list items of this element.
    pub lists: Vec<ListItem>,
    pub content: Vec<ElementContent>,
    pub children: Vec<OutlineChild>,
    pub is_title_text: bool,
    /// Merged cells of the tables in `content` (observed, section 13.8).
    pub table_merges: Vec<TableMerges>,
}

/// The merged cells of one table of `OutlineElement::content` (observed).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TableMerges {
    /// Index of the table in `OutlineElement::content`.
    pub content_index: usize,
    pub cells: Vec<CellMerge>,
}

/// One cell that starts a merge, or is covered by one (observed): the raw numbers of the cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CellMerge {
    pub row: usize,
    pub column: usize,
    /// Columns the cell spans (2 or more on the first cell of a horizontal merge, 0 on a cell
    /// that it covers); `None` when the cell has no such property.
    pub across: Option<u32>,
    /// Rows the cell spans, the same way.
    pub down: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ElementContent {
    Text(RichText),
    Table(Table),
    Image(Image),
    File(EmbeddedFile),
}

/// Rich text ([MS-ONE] 2.2.23).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RichText {
    /// The whole text of the paragraph.
    pub text: String,
    /// Text runs in order; their texts concatenate to `text`.
    pub runs: Vec<TextRun>,
    /// One entry per run of an equation, in run order (observed, section 13.9); empty for text
    /// with no math structure.
    pub math: Vec<MathMark>,
    /// ParagraphStyleId (2.2.83) of the paragraph style, for example "Normal" or "Heading 1".
    pub style: Option<String>,
    /// The character formatting of the paragraph style object itself (jcidParagraphStyleObject,
    /// 2.2.44), which styles such as headings carry.
    pub style_format: Option<CharFormat>,
    /// ParagraphAlignment (2.3.94): 0 left, 1 center, 2 right.
    pub alignment: Option<u8>,
    pub space_before: Option<f32>,
    pub space_after: Option<f32>,
    pub line_spacing: Option<f32>,
    pub language: Option<u16>,
    pub tags: Vec<NoteTag>,
    /// IsTitleText, IsTitleDate, IsTitleTime (2.3.41, 2.3.42, 2.3.34): this text is part of the
    /// page title block.
    pub is_title_text: bool,
    pub is_title_date: bool,
    pub is_title_time: bool,
}

/// What the file says about one run of an equation (observed): the run is a structure marker
/// or plain math text. Raw values; the importer gives them meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MathMark {
    /// The kind code (`0x90000000` for plain math text).
    pub kind: u32,
    /// Argument count (on the run that starts an object) or argument number (on an argument).
    pub args: Option<u32>,
    /// Operator character, for example 0x5E for a superscript.
    pub ch: Option<u16>,
    /// Closing character of a delimiter object.
    pub ch2: Option<u16>,
}

/// One text run with its character formatting (jcidParagraphStyleObjectForText, 2.2.43).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextRun {
    pub text: String,
    pub format: CharFormat,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CharFormat {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub superscript: bool,
    pub subscript: bool,
    pub font: Option<String>,
    /// Half points (2.3.16).
    pub size: Option<u16>,
    pub color: Option<Rgb>,
    pub highlight: Option<Rgb>,
    pub hidden: bool,
    /// Hyperlink (2.3.75): the run is a link. The target is not described by the specification.
    pub hyperlink: bool,
    /// The target of the link (observed, section 13.4), taken from the field code in the text.
    pub link: Option<String>,
    /// HyperlinkProtected (2.3.77): the run is link display text.
    pub hyperlink_display: bool,
    /// MathFormatting (2.3.80).
    pub math: bool,
    /// TextRunIsEmbeddedObject (2.3.79): the run is the placeholder U+FFFC.
    pub embedded_object: bool,
    pub language: Option<u32>,
    pub charset: Option<u8>,
}

/// A bullet or number list item (jcidNumberListNode, 2.2.25).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ListItem {
    /// NumberListFormat (2.3.20) without its length prefix.
    pub format: String,
    /// The format contains the numbering character U+FFFD.
    pub numbered: bool,
    /// The MSONFC numbering format character that follows U+FFFD, when numbered.
    pub number_style: Option<u16>,
    /// ListRestart (2.3.43).
    pub restart: Option<u32>,
    pub font: Option<String>,
    pub font_size: Option<u16>,
    pub color: Option<Rgb>,
    pub bold: bool,
    pub italic: bool,
}

/// A table ([MS-ONE] 2.2.26 to 2.2.28).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Table {
    pub rows: u32,
    pub columns: u32,
    /// TableColumnWidths (2.2.66), half inches.
    pub column_widths: Vec<f32>,
    pub borders_visible: bool,
    pub cells: Vec<Vec<TableCell>>,
    pub tags: Vec<NoteTag>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TableCell {
    /// CellShadingColor (2.2.97).
    pub shading: Option<Rgb>,
    pub content: Vec<OutlineChild>,
}

/// Picture format by file signature (the specification lists DIB, EMF, JPEG, PNG, TIFF, and
/// WMF for jcidPictureContainer14, 2.2.36).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Gif,
    Bmp,
    Tiff,
    Emf,
    Wmf,
    Unknown,
}

/// A picture (jcidImageNode, 2.2.24).
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub data: Option<Arc<Vec<u8>>>,
    pub format: ImageFormat,
    pub alt_text: Option<String>,
    pub file_name: Option<String>,
    /// WzHyperlinkUrl (2.2.78): the link of the picture.
    pub hyperlink: Option<String>,
    /// PictureWidth and PictureHeight (2.3.100, 2.3.101), half inches.
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub max_width: Option<f32>,
    pub max_height: Option<f32>,
    pub x: Option<f32>,
    pub y: Option<f32>,
    /// IsBackground (2.3.61).
    pub is_background: bool,
    pub tags: Vec<NoteTag>,
}

/// Audio or video kind of an embedded file (IRecordMedia, 2.3.62).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Audio,
    Video,
}

/// An embedded file (jcidEmbeddedFileNode, 2.2.32).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EmbeddedFile {
    pub name: Option<String>,
    pub source_path: Option<String>,
    pub extension: Option<String>,
    pub data: Option<Arc<Vec<u8>>>,
    /// The icon picture (PictureContainer).
    pub icon: Option<Arc<Vec<u8>>>,
    pub media: Option<MediaKind>,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub tags: Vec<NoteTag>,
    /// The GUID (as 32 lowercase hex digits) that ties this file to the pictures that are the
    /// pages of its printout (observed, section 13.10).
    pub printout_group: Option<String>,
}

/// A note tag on an object ([MS-ONE] 2.1.9, 2.2.41, 2.2.42).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NoteTag {
    /// NoteTagShape (2.3.86): the icon.
    pub shape: u16,
    /// ActionItemType (2.3.85): 0 to 99 normal tags, 100 to 105 task tags.
    pub action_item_type: u16,
    /// NoteTagLabel (2.2.3) of a normal tag.
    pub label: Option<String>,
    /// The tag is a task (follow-up) tag.
    pub task: bool,
    /// The icon is a check box (the Checkable column of 2.3.86).
    pub checkable: bool,
    /// ActionItemStatus.Completed (2.3.91) and NoteTagCompleted (2.3.90).
    pub completed: bool,
    pub highlight: Option<Rgb>,
    pub text_color: Option<Rgb>,
    pub created: Option<UnixTime>,
    pub completed_at: Option<UnixTime>,
    pub due: Option<UnixTime>,
}
