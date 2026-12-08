//! Section writer: the OneNote tree ([`crate::tree`]) to a `.one` file.
//!
//! This inverts `model.rs`: each tree type becomes the objects and properties of [MS-ONE]
//! (2.2.x property sets, 2.1.x structure) that the reader reads it from. PropertyID types come
//! from the table of [MS-ONE] 2.1.12. docs/onenote-write.md section 1.3.

use super::ids::{Fingerprint, IdSource, OidAlloc};
use super::layout::{build, prop, FileOut, Kind, ObjBody, ObjOut, SpaceOut};
use super::md5::md5;
use super::{
    LinkLayout, NoteKind, PageDetail, WriteError, WriteNote, WriteOptions, WriteResult, Written,
};
use crate::guid::{ExGuid, Guid};
use crate::observed::links::{FIELD_MARK, MAX_TARGET};
use crate::observed::shape::{InkShape, InkShapeKind};
/// The observed ids and the ink codec under one name (docs/onenote-import.md section 13).
mod observed {
    pub use crate::observed::ids::{jcid, prop};
    pub use crate::observed::ink;
    pub use crate::observed::shape;
}
use crate::pid::{jcid, prop as pid};
use crate::propset::{PropSet, PropValue};
use crate::tree::{
    CharFormat, ElementContent, EmbeddedFile, Image, ImageFormat, InkGroup, InkPen, InkStroke,
    ListItem, MediaKind, NoteTag, Outline, OutlineChild, OutlineElement, Page, PageContent, Rgb,
    RichText, Section, Table, UnixTime,
};
use std::collections::HashMap;
use std::sync::Arc;

/// Deepest nesting of outline children the writer accepts (the reader stops at its own limit).
const MAX_DEPTH: usize = 40;
const TIME32_EPOCH_UNIX: i64 = 315_532_800;
const FILETIME_UNIX_EPOCH_SECS: i64 = 11_644_473_600;
/// SchemaRevisionInOrderToRead of OneNote 2016 and later (observed: 0x28 in every sample).
const SCHEMA_REVISION: u32 = 0x28;
/// The time used where one is required and nothing in the tree gives it (2025-01-01 UTC).
const DEFAULT_TIME: UnixTime = 1_735_689_600;
/// en-US, the language of text objects that need one ([MS-ONE] 2.3.26).
const LANG_EN_US: u32 = 1033;

// ----- value helpers -----

pub(crate) fn wz(s: &str) -> Vec<u8> {
    let mut v: Vec<u8> = s.encode_utf16().flat_map(u16::to_le_bytes).collect();
    v.extend_from_slice(&[0, 0]);
    v
}

pub(crate) fn colorref(c: Rgb) -> u32 {
    u32::from(c.0) | (u32::from(c.1) << 8) | (u32::from(c.2) << 16)
}

pub(crate) fn time32(t: UnixTime) -> u32 {
    (t - TIME32_EPOCH_UNIX).clamp(0, i64::from(u32::MAX)) as u32
}

pub(crate) fn filetime(t: UnixTime) -> u64 {
    ((t + FILETIME_UNIX_EPOCH_SECS).max(0) as u64).saturating_mul(10_000_000)
}

/// A property set under construction.
#[derive(Default)]
pub(crate) struct Ps(pub Vec<crate::propset::Prop>);

impl Ps {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn put(&mut self, id: u32, v: PropValue) {
        self.0.push(prop(id, v));
    }
    pub fn bool(&mut self, id: u32, v: bool) {
        self.put(id, PropValue::Bool(v));
    }
    /// Only when true.
    pub fn flag(&mut self, id: u32, v: bool) {
        if v {
            self.bool(id, true);
        }
    }
    pub fn u8(&mut self, id: u32, v: u8) {
        self.put(id, PropValue::U8(v));
    }
    pub fn u16(&mut self, id: u32, v: u16) {
        self.put(id, PropValue::U16(v));
    }
    pub fn u32(&mut self, id: u32, v: u32) {
        self.put(id, PropValue::U32(v));
    }
    pub fn u64(&mut self, id: u32, v: u64) {
        self.put(id, PropValue::U64(v));
    }
    pub fn f32(&mut self, id: u32, v: f32) {
        self.u32(id, v.to_bits());
    }
    pub fn opt_f32(&mut self, id: u32, v: Option<f32>) {
        if let Some(v) = v {
            self.f32(id, v);
        }
    }
    pub fn wz(&mut self, id: u32, v: &str) {
        self.put(id, PropValue::Bytes(wz(v)));
    }
    pub fn opt_wz(&mut self, id: u32, v: &Option<String>) {
        if let Some(v) = v {
            self.wz(id, v);
        }
    }
    pub fn color(&mut self, id: u32, v: Option<Rgb>) {
        if let Some(c) = v {
            self.u32(id, colorref(c));
        }
    }
    pub fn time(&mut self, id: u32, v: Option<UnixTime>) {
        if let Some(t) = v {
            self.u32(id, time32(t));
        }
    }
    pub fn oid(&mut self, id: u32, o: ExGuid) {
        self.put(id, PropValue::Oid(o));
    }
    pub fn oids(&mut self, id: u32, v: Vec<ExGuid>) {
        if !v.is_empty() {
            self.put(id, PropValue::Oids(v));
        }
    }
    /// The same properties in ascending id order (stable).
    pub fn sorted(mut self) -> Self {
        self.0.sort_by_key(|p| p.id);
        self
    }
    pub fn set(self) -> PropSet {
        PropSet { props: self.0 }
    }
}

/// One object space under construction.
pub(crate) struct Space<'a> {
    pub objs: Vec<ObjOut>,
    al: OidAlloc,
    pub ids: &'a mut IdSource,
}

impl<'a> Space<'a> {
    pub fn new(ids: &'a mut IdSource) -> Self {
        let al = OidAlloc::new(ids);
        Self {
            objs: Vec::new(),
            al,
            ids,
        }
    }

    pub fn add(&mut self, jc: u32, ps: Ps) -> ExGuid {
        let oid = self.al.next(self.ids);
        self.objs.push(ObjOut {
            oid,
            jcid: jc,
            body: ObjBody::Props(ps.set()),
        });
        oid
    }

    pub fn file(&mut self, jc: u32, ext: &str, data: &Arc<Vec<u8>>) -> ExGuid {
        let oid = self.al.next(self.ids);
        let guid = self.ids.guid();
        self.objs.push(ObjOut {
            oid,
            jcid: jc,
            body: ObjBody::File {
                guid,
                extension: ext.to_owned(),
                data: data.clone(),
            },
        });
        oid
    }
}

/// The source path written for an embedded file: the one given, kept as it is (a file read from
/// OneNote and written again keeps its path), else a full path made from the file name,
/// `C:\name`, the shape of the files that opened without a sync mark. OneNote's own files
/// always have the full path the file had when it was inserted, never a bare name. `None` when
/// the file has neither a source path nor a name.
pub(crate) fn source_path_of(f: &EmbeddedFile) -> Option<String> {
    fn given(s: &Option<String>) -> Option<&str> {
        s.as_deref().map(str::trim).filter(|p| !p.is_empty())
    }
    if let Some(p) = given(&f.source_path) {
        return Some(p.to_owned());
    }
    given(&f.name).map(|n| format!("C:\\{n}"))
}

/// A link target as it goes into a field code: no double quote (it ends the target), no control
/// characters, at most [`MAX_TARGET`] characters.
fn clean_target(t: &str) -> String {
    t.chars()
        .filter(|c| *c != '"' && !c.is_control())
        .take(MAX_TARGET)
        .collect()
}

/// The format contains the numbering character U+FFFD ([MS-ONE] 2.3.20).
fn numbered_format(f: &str) -> bool {
    f.contains('\u{FFFD}')
}

fn parse_guid(s: &Option<String>, ids: &mut IdSource) -> Guid {
    s.as_deref()
        .and_then(Guid::parse)
        .unwrap_or_else(|| ids.guid())
}

fn image_ext(f: ImageFormat) -> &'static str {
    match f {
        ImageFormat::Png => ".png",
        ImageFormat::Jpeg => ".jpg",
        ImageFormat::Gif => ".gif",
        ImageFormat::Bmp => ".bmp",
        ImageFormat::Tiff => ".tif",
        ImageFormat::Emf => ".emf",
        ImageFormat::Wmf => ".wmf",
        ImageFormat::Unknown => ".bin",
    }
}

/// NoteTagPropertyStatus of a normal tag ([MS-ONE] 2.3.87): bit 0 has a label, bit 1 has a font
/// color, bit 2 has a highlight color, bit 3 has an icon. Observed: OneNote writes 15 for its
/// own default tags (identities below 30) also when no color property is written (their colors
/// come from the program), and only the label bit for a custom tag without icon or color.
fn normal_status_bits(t: &NoteTag) -> u32 {
    let mut b = 0u32;
    if t.label.as_deref().is_some_and(|l| !l.is_empty()) {
        b |= 1;
    }
    if t.text_color.is_some() || t.action_item_type < 30 {
        b |= 2;
    }
    if t.highlight.is_some() || t.action_item_type < 30 {
        b |= 4;
    }
    if t.shape != 0 {
        b |= 8;
    }
    b
}

/// NoteTagPropertyStatus of a task tag: label, font color, highlight and icon bits, plus the
/// bit of its due date kind (bits 6 to 11 for 100 to 105).
fn task_status_bits(action_type: u16, shape: u16) -> u32 {
    let mut b = 0b0111;
    if shape != 0 {
        b |= 8;
    }
    b | (1u32 << (6 + u32::from(action_type.saturating_sub(100).min(5))))
}

// ----- the page emitter -----

struct PageWriter<'a, 'n> {
    sp: Space<'a>,
    notes: &'n mut Vec<WriteNote>,
    where_: String,
    formats: HashMap<String, ExGuid>,
    styles: HashMap<String, ExGuid>,
    tag_defs: HashMap<String, ExGuid>,
    /// The time written where a time is required and the tree has none (page modified time).
    now: UnixTime,
    link_layout: LinkLayout,
    /// Strokes written so far on the page (the ordinal of the next one is this plus 1).
    ink_count: u32,
    /// One attribute object per distinct pen and stream layout (observed: strokes of one pen
    /// share it).
    ink_attrs: HashMap<(InkPen, bool), ExGuid>,
}

/// The default pen width and height as OneNote wrote them (observed: 100.00002, the float with
/// the bits 0x42C80003).
const PEN_DEFAULT_SIZE_BITS: u32 = 0x42C8_0003;
/// Highlighter defaults (observed): a rectangular tip, mask-pen raster operation, half clear.
const HIGHLIGHTER_TIP: u8 = 1;
const HIGHLIGHTER_RASTER_OP: u8 = 9;
const HIGHLIGHTER_TRANSPARENCY: u8 = 0x7F;
/// Most strokes the writer writes on one page.
const MAX_INK_STROKES: u32 = 20_000;

impl PageWriter<'_, '_> {
    fn note(&mut self, kind: NoteKind, detail: impl Into<String>) {
        self.notes.push(WriteNote {
            kind,
            where_: self.where_.clone(),
            detail: detail.into(),
        });
    }

    /// jcidParagraphStyleObjectForText and jcidParagraphStyleObject character properties
    /// ([MS-ONE] 2.2.43, 2.2.44).
    fn char_props(&self, f: &CharFormat, ps: &mut Ps) {
        let start = ps.0.len();
        ps.bool(pid::BOLD, f.bold);
        ps.bool(pid::ITALIC, f.italic);
        ps.bool(pid::UNDERLINE, f.underline);
        ps.bool(pid::STRIKETHROUGH, f.strikethrough);
        ps.bool(pid::SUPERSCRIPT, f.superscript);
        ps.bool(pid::SUBSCRIPT, f.subscript);
        ps.opt_wz(pid::FONT, &f.font);
        if let Some(s) = f.size {
            ps.u16(pid::FONT_SIZE, s);
        }
        ps.color(pid::FONT_COLOR, f.color);
        ps.color(pid::HIGHLIGHT, f.highlight);
        ps.flag(pid::HIDDEN, f.hidden);
        ps.flag(pid::HYPERLINK, f.hyperlink);
        ps.flag(pid::HYPERLINK_PROTECTED, f.hyperlink_display);
        ps.flag(pid::MATH_FORMATTING, f.math);
        ps.flag(pid::TEXT_RUN_IS_EMBEDDED_OBJECT, f.embedded_object);
        if let Some(l) = f.language {
            ps.u32(pid::LANGUAGE_ID, l);
        }
        if let Some(c) = f.charset {
            ps.u8(pid::CHARSET, c);
        }
        // Ascending property id order, as OneNote's own files list them. The batch 3 and 4
        // files listed Hidden (0x1E16) before Hyperlink (0x1E14); `Legacy` keeps that.
        if self.link_layout != LinkLayout::Legacy {
            if let Some(mine) = ps.0.get_mut(start..) {
                mine.sort_by_key(|p| p.id);
            }
        }
    }

    fn format_oid(&mut self, f: &CharFormat) -> ExGuid {
        let key = format!("{f:?}");
        if let Some(o) = self.formats.get(&key) {
            return *o;
        }
        let mut ps = Ps::new();
        self.char_props(f, &mut ps);
        let o = self.sp.add(jcid::PARAGRAPH_STYLE_OBJECT, ps);
        self.formats.insert(key, o);
        o
    }

    fn style_oid(&mut self, name: &Option<String>, f: &Option<CharFormat>) -> Option<ExGuid> {
        if name.is_none() && f.is_none() {
            return None;
        }
        let key = format!("{name:?}|{f:?}");
        if let Some(o) = self.styles.get(&key) {
            return Some(*o);
        }
        let mut ps = Ps::new();
        ps.opt_wz(pid::PARAGRAPH_STYLE_ID, name);
        if let Some(f) = f {
            self.char_props(f, &mut ps);
        }
        let o = self.sp.add(jcid::PARAGRAPH_STYLE_OBJECT, ps);
        self.styles.insert(key, o);
        Some(o)
    }

    /// NoteTagStates ([MS-ONE] 2.2.88): one NoteTagState per tag. A normal tag points at a
    /// shared definition (2.2.41); a task tag carries its definition in the state (2.2.42).
    fn tags(&mut self, tags: &[NoteTag], ps: &mut Ps) {
        if tags.is_empty() {
            return;
        }
        let mut sets: Vec<PropSet> = Vec::new();
        let mut used: Vec<u16> = Vec::new();
        for t in tags.iter().take(9) {
            // The identities in one array MUST be unique (2.2.88).
            if used.contains(&t.action_item_type) {
                continue;
            }
            used.push(t.action_item_type);
            let created = t.created.unwrap_or(self.now);
            let mut st = Ps::new();
            if t.task {
                // ActionItemType 100 to 105, shape, status bits, schema version, due date.
                let at = t.action_item_type.clamp(100, 105);
                st.u16(pid::ACTION_ITEM_TYPE, at);
                st.u16(pid::NOTE_TAG_SHAPE, t.shape);
                st.u32(pid::NOTE_TAG_PROPERTY_STATUS, task_status_bits(at, t.shape));
                st.u8(pid::ACTION_ITEM_SCHEMA_VERSION, 0);
                st.time(pid::TASK_TAG_DUE_DATE, Some(t.due.unwrap_or(created)));
            } else {
                let key = format!(
                    "{}|{}|{:?}|{:?}|{:?}",
                    t.shape, t.action_item_type, t.label, t.highlight, t.text_color
                );
                let def = match self.tag_defs.get(&key) {
                    Some(o) => *o,
                    None => {
                        let mut d = Ps::new();
                        d.u8(pid::ACTION_ITEM_SCHEMA_VERSION, 0);
                        d.u16(pid::ACTION_ITEM_TYPE, t.action_item_type.min(99));
                        d.u16(pid::NOTE_TAG_SHAPE, t.shape);
                        d.u32(pid::NOTE_TAG_PROPERTY_STATUS, normal_status_bits(t));
                        d.opt_wz(pid::NOTE_TAG_LABEL, &t.label);
                        d.color(pid::NOTE_TAG_HIGHLIGHT_COLOR, t.highlight);
                        d.color(pid::NOTE_TAG_TEXT_COLOR, t.text_color);
                        let o = self.sp.add(jcid::NOTE_TAG_SHARED_DEFINITION, d);
                        self.tag_defs.insert(key, o);
                        o
                    }
                };
                st.oid(pid::NOTE_TAG_DEFINITION_OID, def);
            }
            // A tag with no check box is always complete, and its completion time is its
            // creation time (2.1.9); an open check box has completion time zero.
            let boxed = t.checkable || t.task;
            let done = t.completed || !boxed;
            st.u32(pid::NOTE_TAG_CREATED, time32(created));
            let completed_at = match (done, boxed) {
                (false, _) => 0,
                (true, false) => time32(created),
                (true, true) => time32(t.completed_at.unwrap_or(created)),
            };
            st.u32(pid::NOTE_TAG_COMPLETED, completed_at);
            let mut status = u16::from(done);
            if t.task {
                status |= 0b100;
            }
            st.u16(pid::ACTION_ITEM_STATUS, status);
            sets.push(st.set());
        }
        ps.put(pid::NOTE_TAG_STATES, PropValue::Array(sets));
    }

    fn rich_text(&mut self, rt: &RichText) -> ExGuid {
        // A link keeps its target in the text (observed, docs/onenote-import.md 13.4). The field
        // code is a run of its own, ending with the closing quote, with the Hidden, Hyperlink,
        // and HyperlinkProtected flags; the display text follows in runs with Hyperlink and
        // HyperlinkProtected. The target is not a property of the formatting, so it is cleared
        // for the formatting object.
        let mut linked: Vec<(String, CharFormat)> = Vec::new();
        let mut prev_link: Option<&str> = None;
        for r in &rt.runs {
            let mut f = r.format.clone();
            f.link = None;
            match r.format.link.as_deref() {
                Some(target) => {
                    f.hyperlink = true;
                    f.hyperlink_display = self.link_layout != LinkLayout::NoProtected;
                    if prev_link != Some(target) {
                        let mut code = f.clone();
                        code.hidden = self.link_layout != LinkLayout::NoHidden;
                        linked.push((
                            format!("{FIELD_MARK}HYPERLINK \"{}\"", clean_target(target)),
                            code,
                        ));
                    }
                    prev_link = Some(target);
                    if !r.text.is_empty() {
                        linked.push((r.text.clone(), f));
                    }
                }
                None => {
                    prev_link = None;
                    linked.push((r.text.clone(), f));
                }
            }
        }
        let runs: Vec<(&str, &CharFormat)> = linked.iter().map(|(t, f)| (t.as_str(), f)).collect();
        let text: String = if runs.is_empty() {
            rt.text.clone()
        } else {
            runs.iter().map(|(t, _)| *t).collect()
        };
        let mut ps = Ps::new();
        if let Some(l) = rt.language {
            ps.u16(pid::RICH_EDIT_TEXT_LANG_ID, l);
        }
        if text.is_ascii() {
            ps.put(
                pid::TEXT_EXTENDED_ASCII,
                PropValue::Bytes(text.clone().into_bytes()),
            );
        } else {
            // Null-terminated (WzInAtom, [MS-ONE] 2.2.5 and 2.2.9; observed: every value in
            // the samples ends with one U+0000, outside the run index). Without it OneNote
            // refuses the page (docs/onenote-write.md 16).
            let b: Vec<u8> = text
                .encode_utf16()
                .chain(std::iter::once(0))
                .flat_map(u16::to_le_bytes)
                .collect();
            ps.put(pid::RICH_EDIT_TEXT_UNICODE, PropValue::Bytes(b));
        }
        // Text runs (2.2.76, 2.2.77): the CP where each run but the last ends, and one
        // formatting object per run.
        let fmts: Vec<ExGuid> = if runs.is_empty() {
            vec![self.format_oid(&CharFormat::default())]
        } else {
            let list: Vec<CharFormat> = runs.iter().map(|(_, f)| (*f).clone()).collect();
            list.iter().map(|f| self.format_oid(f)).collect()
        };
        if runs.len() > 1 {
            let mut idx: Vec<u8> = Vec::new();
            let mut cp = 0u32;
            for (t, _) in runs.iter().take(runs.len() - 1) {
                cp += t.encode_utf16().count() as u32;
                idx.extend_from_slice(&cp.to_le_bytes());
            }
            ps.put(pid::TEXT_RUN_INDEX, PropValue::Bytes(idx));
        }
        ps.put(pid::TEXT_RUN_FORMATTING, PropValue::Oids(fmts));
        // The built-up structure of an equation: one entry per run (observed, docs/
        // onenote-import.md section 13.9). It is only written when it lines up with the runs.
        if !rt.math.is_empty() && rt.math.len() == runs.len() {
            let sets: Vec<PropSet> = rt
                .math
                .iter()
                .map(|m| {
                    let mut s = Ps::new();
                    s.u32(observed::prop::MATH_KIND, m.kind);
                    if let Some(a) = m.args {
                        s.u32(observed::prop::MATH_ARGS, a);
                    }
                    if let Some(c) = m.ch {
                        s.u16(observed::prop::MATH_CHAR, c);
                    }
                    if let Some(c) = m.ch2 {
                        s.u16(observed::prop::MATH_CHAR2, c);
                    }
                    s.set()
                })
                .collect();
            ps.put(observed::prop::MATH_NODES, PropValue::Array(sets));
        }
        if rt
            .runs
            .iter()
            .any(|r| r.format.hyperlink && r.format.link.is_none())
        {
            self.note(
                NoteKind::LinkTarget,
                "a hyperlink in text with no target: the link flag was written without a target",
            );
        }
        if let Some(s) = self.style_oid(&rt.style, &rt.style_format) {
            ps.oid(pid::PARAGRAPH_STYLE, s);
        }
        if let Some(a) = rt.alignment {
            ps.u8(pid::PARAGRAPH_ALIGNMENT, a);
        }
        ps.opt_f32(pid::PARAGRAPH_SPACE_BEFORE, rt.space_before);
        ps.opt_f32(pid::PARAGRAPH_SPACE_AFTER, rt.space_after);
        ps.opt_f32(pid::PARAGRAPH_LINE_SPACING_EXACT, rt.line_spacing);
        ps.flag(pid::IS_TITLE_TEXT, rt.is_title_text);
        ps.flag(pid::IS_TITLE_DATE, rt.is_title_date);
        ps.flag(pid::IS_TITLE_TIME, rt.is_title_time);
        self.tags(&rt.tags, &mut ps);
        self.sp.add(jcid::RICH_TEXT_OE_NODE, ps)
    }

    fn list_item(&mut self, l: &ListItem) -> ExGuid {
        let mut ps = Ps::new();
        let units: Vec<u16> = l.format.encode_utf16().collect();
        let mut b: Vec<u8> = Vec::with_capacity(units.len() * 2 + 2);
        b.extend_from_slice(&(units.len().min(0xFFFF) as u16).to_le_bytes());
        for u in units.iter().take(0xFFFF) {
            b.extend_from_slice(&u.to_le_bytes());
        }
        ps.put(pid::NUMBER_LIST_FORMAT, PropValue::Bytes(b));
        if let Some(r) = l.restart {
            ps.u32(pid::LIST_RESTART, r);
        }
        // ListFont MUST be set for a bulleted item, and exactly one of ListFont and Font is
        // set ([MS-ONE] 2.2.25); a number gets it too.
        match &l.font {
            Some(f) => ps.wz(pid::LIST_FONT, f),
            None if numbered_format(&l.format) => ps.wz(pid::LIST_FONT, "Calibri"),
            None => ps.wz(pid::LIST_FONT, "Arial"),
        }
        if let Some(s) = l.font_size {
            ps.u16(pid::FONT_SIZE, s);
        }
        ps.color(pid::FONT_COLOR, l.color);
        ps.flag(pid::BOLD, l.bold);
        ps.flag(pid::ITALIC, l.italic);
        self.sp.add(jcid::NUMBER_LIST_NODE, ps)
    }

    fn image(&mut self, img: &Image) -> ExGuid {
        let mut ps = Ps::new();
        match &img.data {
            Some(d) => {
                let c = self
                    .sp
                    .file(jcid::PICTURE_CONTAINER14, image_ext(img.format), d);
                ps.oid(pid::PICTURE_CONTAINER, c);
            }
            None => self.note(
                NoteKind::MissingData,
                "a picture without bytes was written empty",
            ),
        }
        // Observed: OneNote writes a modified time and the language of every complete picture
        // (LanguageID MUST be set when the upload is complete, [MS-ONE] 2.2.24).
        ps.u32(pid::LAST_MODIFIED_TIME, time32(self.now));
        if img.data.is_some() {
            ps.u32(pid::LANGUAGE_ID, LANG_EN_US);
        }
        ps.opt_wz(pid::IMAGE_ALT_TEXT, &img.alt_text);
        ps.opt_wz(pid::IMAGE_FILENAME, &img.file_name);
        ps.opt_wz(pid::WZ_HYPERLINK_URL, &img.hyperlink);
        ps.opt_f32(pid::PICTURE_WIDTH, img.width);
        ps.opt_f32(pid::PICTURE_HEIGHT, img.height);
        ps.opt_f32(pid::LAYOUT_MAX_WIDTH, img.max_width);
        ps.opt_f32(pid::LAYOUT_MAX_HEIGHT, img.max_height);
        ps.opt_f32(pid::OFFSET_FROM_PARENT_HORIZ, img.x);
        ps.opt_f32(pid::OFFSET_FROM_PARENT_VERT, img.y);
        ps.flag(pid::IS_BACKGROUND, img.is_background);
        self.tags(&img.tags, &mut ps);
        self.sp.add(jcid::IMAGE_NODE, ps)
    }

    /// The attribute object of a pen (observed, docs/onenote-import.md 13.2): the value stream
    /// layout, the width and height, and, for a pen that is not the default, the color and the
    /// highlighter properties. Properties go in ascending id order.
    fn ink_attrs(&mut self, pen: &InkPen, pressure: bool) -> ExGuid {
        if let Some(o) = self.ink_attrs.get(&(*pen, pressure)) {
            return *o;
        }
        let mut ps = Ps::new();
        ps.put(
            observed::prop::INK_LAYOUT,
            PropValue::Bytes(observed::ink::layout_for(pressure)),
        );
        let size = |v: Option<u32>| v.map_or(PEN_DEFAULT_SIZE_BITS, |v| (v as f32).to_bits());
        ps.u32(observed::prop::INK_PEN_WIDTH, size(pen.width));
        ps.u32(observed::prop::INK_PEN_HEIGHT, size(pen.height));
        ps.color(observed::prop::INK_PEN_COLOR, pen.color);
        if pen.highlighter {
            ps.bool(observed::prop::INK_PEN_HIGHLIGHTER, true);
        }
        let hl = |v: Option<u8>, d: u8| {
            if pen.highlighter {
                Some(v.unwrap_or(d))
            } else {
                v
            }
        };
        if let Some(t) = hl(pen.tip, HIGHLIGHTER_TIP) {
            ps.u8(observed::prop::INK_PEN_TIP, t);
        }
        if let Some(r) = hl(pen.raster_op, HIGHLIGHTER_RASTER_OP) {
            ps.u8(observed::prop::INK_PEN_RASTER_OP, r);
        }
        if let Some(t) = hl(pen.transparency, HIGHLIGHTER_TRANSPARENCY) {
            ps.u8(observed::prop::INK_PEN_TRANSPARENCY, t);
        }
        let oid = self.sp.add(observed::jcid::INK_ATTRIBUTES, ps.sorted());
        self.ink_attrs.insert((*pen, pressure), oid);
        oid
    }

    /// Ink (observed, docs/onenote-import.md 13.2): one container per stroke, each with a
    /// stroke list of one stroke and the stroke's attribute object, as OneNote writes them.
    /// Returns the container ids in drawing order.
    fn ink(&mut self, g: &InkGroup) -> Vec<ExGuid> {
        if let Some(shape) = &g.shape {
            return self.shape(g, shape);
        }
        let mut out = Vec::new();
        let mut lost = 0usize;
        for s in &g.strokes {
            let Some((blob, _)) = observed::ink::encode(&s.points) else {
                lost += 1;
                continue;
            };
            if self.ink_count >= MAX_INK_STROKES {
                lost += 1;
                continue;
            }
            self.ink_count += 1;
            let ordinal = self.ink_count;
            let pressure = s.points.iter().any(|p| p.pressure.is_some());
            let attrs = self.ink_attrs(&s.pen, pressure);
            let mut sp = Ps::new();
            sp.oid(observed::prop::INK_ATTRS, attrs);
            sp.put(observed::prop::INK_POINTS, PropValue::Bytes(blob));
            sp.u32(observed::prop::INK_ORDINAL, ordinal);
            let id = self.sp.ids.guid();
            sp.put(
                observed::prop::INK_STROKE_ID,
                PropValue::Bytes(id.0.to_vec()),
            );
            sp.u16(observed::prop::INK_LANGUAGE, LANG_EN_US as u16);
            sp.u8(observed::prop::INK_FLAGS_A, 0);
            let when = filetime(self.now).saturating_add(u64::from(ordinal));
            sp.put(
                observed::prop::INK_TIME,
                PropValue::Bytes(when.to_le_bytes().to_vec()),
            );
            sp.u8(observed::prop::INK_FLAGS_B, 0);
            let stroke = self.sp.add(observed::jcid::INK_STROKE, sp.sorted());
            let mut lp = Ps::new();
            lp.oids(observed::prop::INK_STROKES, vec![stroke]);
            let list = self.sp.add(observed::jcid::INK_GROUP, lp);
            let mut cp = Ps::new();
            cp.f32(pid::OFFSET_FROM_PARENT_HORIZ, g.x.unwrap_or(0.0));
            cp.f32(pid::OFFSET_FROM_PARENT_VERT, g.y.unwrap_or(0.0));
            cp.u32(observed::prop::INK_CONTAINER_KIND, 1);
            cp.u32(pid::LAST_MODIFIED_TIME, time32(self.now));
            cp.oid(observed::prop::INK_GROUP, list);
            out.push(self.sp.add(observed::jcid::INK_CONTAINER, cp.sorted()));
        }
        if lost > 0 {
            self.note(
                NoteKind::Dropped,
                format!("{lost} ink strokes could not be written"),
            );
        }
        out
    }

    /// A shape (observed, docs/onenote-import.md 13.5): one container with the kind byte, the
    /// geometry array, and a stroke list that holds its outline (an arrow's second stroke is the
    /// head). The strokes of the group are written when it has them, else the outline the
    /// geometry gives. The stroke properties follow the samples: a line stroke has its number on
    /// the page, an arrow head has neither number nor identifier, a closed shape's stroke has an
    /// identifier of its own. Properties go in ascending id order.
    fn shape(&mut self, g: &InkGroup, shape: &InkShape) -> Vec<ExGuid> {
        use observed::shape as sh;
        let drawn: Vec<InkStroke> = if g.strokes.is_empty() {
            let pen = InkPen::default();
            sh::outline(shape)
                .into_iter()
                .map(|points| InkStroke { points, pen })
                .collect()
        } else {
            g.strokes.clone()
        };
        let encoded: Vec<(Vec<u8>, &InkStroke)> = drawn
            .iter()
            .filter_map(|s| observed::ink::encode(&s.points).map(|(b, _)| (b, s)))
            .collect();
        if encoded.is_empty()
            || self.ink_count.saturating_add(encoded.len() as u32) > MAX_INK_STROKES
        {
            self.note(
                NoteKind::Dropped,
                "a shape with no usable outline could not be written",
            );
            return Vec::new();
        }
        let is_line = matches!(shape.kind, InkShapeKind::Line | InkShapeKind::Arrow);
        let mut stroke_ids = Vec::new();
        for (k, (blob, s)) in encoded.iter().enumerate() {
            self.ink_count += 1;
            let pressure = s.points.iter().any(|p| p.pressure.is_some());
            let attrs = self.ink_attrs(&s.pen, pressure);
            let mut sp = Ps::new();
            sp.oid(observed::prop::INK_ATTRS, attrs);
            sp.put(observed::prop::INK_POINTS, PropValue::Bytes(blob.clone()));
            if is_line && k == 0 {
                sp.u32(observed::prop::INK_ORDINAL, self.ink_count);
            } else if !is_line {
                let id = self.sp.ids.guid();
                sp.put(
                    observed::prop::INK_STROKE_ID,
                    PropValue::Bytes(id.0.to_vec()),
                );
            }
            stroke_ids.push(self.sp.add(observed::jcid::INK_STROKE, sp.sorted()));
        }
        let mut lp = Ps::new();
        lp.oids(observed::prop::INK_STROKES, stroke_ids);
        let list = self.sp.add(observed::jcid::INK_GROUP, lp);
        let mut cp = Ps::new();
        cp.f32(pid::OFFSET_FROM_PARENT_HORIZ, 0.0);
        cp.f32(pid::OFFSET_FROM_PARENT_VERT, 0.0);
        cp.u32(observed::prop::INK_CONTAINER_KIND, sh::variant(shape.kind));
        cp.u8(observed::prop::SHAPE_KIND, sh::kind_byte(shape.kind));
        cp.u32(pid::LAST_MODIFIED_TIME, time32(self.now));
        let (geometry_id, flags) = if is_line {
            (observed::prop::SHAPE_LINE, true)
        } else {
            (observed::prop::SHAPE_CLOSED, false)
        };
        cp.put(geometry_id, PropValue::Bytes(sh::encode(shape)));
        cp.oid(observed::prop::INK_GROUP, list);
        if flags {
            cp.u32(observed::prop::SHAPE_ARROW, sh::arrow_flag(shape.kind));
        }
        vec![self.sp.add(observed::jcid::INK_CONTAINER, cp.sorted())]
    }

    fn embedded_file(&mut self, f: &EmbeddedFile) -> ExGuid {
        let mut ps = Ps::new();
        ps.u32(pid::LAST_MODIFIED_TIME, time32(self.now));
        match &f.data {
            Some(d) => {
                let ext = f.extension.clone().unwrap_or_default();
                let c = self.sp.file(jcid::EMBEDDED_FILE_CONTAINER, &ext, d);
                ps.oid(pid::EMBEDDED_FILE_CONTAINER, c);
            }
            None => self.note(
                NoteKind::MissingData,
                "an attachment without bytes was written empty",
            ),
        }
        // The icon MUST be set ([MS-ONE] 2.2.32; every embedded file of an OneNote file has
        // one, observed). Without one, the drawn default is used.
        let (icon, icon_default) = match &f.icon {
            Some(i) => (i.clone(), false),
            None => (Arc::new(super::icon::file_icon_png()), true),
        };
        let c = self.sp.file(jcid::PICTURE_CONTAINER14, ".png", &icon);
        ps.oid(pid::PICTURE_CONTAINER, c);
        let name = f.name.clone().unwrap_or_default();
        ps.wz(pid::EMBEDDED_FILE_NAME, &name);
        // SourceFilepath: OneNote writes the full path the file had when it was inserted, never
        // a bare name (observed on every embedded file; the files that opened without a sync
        // mark had a drive path). docs/onenote-write.md section 25.
        ps.opt_wz(pid::SOURCE_FILEPATH, &source_path_of(f));
        // RichEditTextUnicode MUST be set; observed: the file name and one more character.
        let text: String = name
            .chars()
            .filter(|c| *c != '\n' && *c != '\r')
            .chain(std::iter::once('\0'))
            .collect();
        ps.put(
            pid::RICH_EDIT_TEXT_UNICODE,
            PropValue::Bytes(text.encode_utf16().flat_map(u16::to_le_bytes).collect()),
        );
        ps.u32(pid::LANGUAGE_ID, LANG_EN_US);
        if f.x.is_none() && f.y.is_none() {
            // Observed on every file inside an outline element.
            ps.u32(pid::LAYOUT_ALIGNMENT_IN_PARENT, 1);
            ps.u32(pid::LAYOUT_ALIGNMENT_SELF, 1);
        }
        match f.media {
            Some(MediaKind::Audio) => ps.u32(pid::I_RECORD_MEDIA, 1),
            Some(MediaKind::Video) => ps.u32(pid::I_RECORD_MEDIA, 2),
            None => {}
        }
        let dim = |v: Option<f32>| v.or(icon_default.then_some(super::icon::ICON_HALF_INCHES));
        ps.opt_f32(pid::PICTURE_WIDTH, dim(f.width));
        ps.opt_f32(pid::PICTURE_HEIGHT, dim(f.height));
        ps.opt_f32(pid::OFFSET_FROM_PARENT_HORIZ, f.x);
        ps.opt_f32(pid::OFFSET_FROM_PARENT_VERT, f.y);
        self.tags(&f.tags, &mut ps);
        self.sp.add(jcid::EMBEDDED_FILE_NODE, ps)
    }

    fn table(&mut self, t: &Table, depth: usize) -> WriteResult<ExGuid> {
        let mut rows: Vec<ExGuid> = Vec::new();
        for row in &t.cells {
            let mut cells: Vec<ExGuid> = Vec::new();
            for cell in row {
                let kids = self.children(&cell.content, depth + 1)?;
                let mut cps = Ps::new();
                cps.color(pid::CELL_SHADING_COLOR, cell.shading);
                cps.oids(pid::ELEMENT_CHILD_NODES, kids);
                cells.push(self.sp.add(jcid::TABLE_CELL_NODE, cps));
            }
            let mut rps = Ps::new();
            rps.oids(pid::ELEMENT_CHILD_NODES, cells);
            rows.push(self.sp.add(jcid::TABLE_ROW_NODE, rps));
        }
        let mut ps = Ps::new();
        ps.u32(pid::ROW_COUNT, t.rows);
        ps.u32(pid::COLUMN_COUNT, t.columns);
        ps.bool(pid::TABLE_BORDERS_VISIBLE, t.borders_visible);
        if !t.column_widths.is_empty() {
            let n = t.column_widths.len().min(255);
            let mut b = vec![n as u8];
            for w in t.column_widths.iter().take(n) {
                b.extend_from_slice(&w.to_bits().to_le_bytes());
            }
            ps.put(pid::TABLE_COLUMN_WIDTHS, PropValue::Bytes(b));
        }
        ps.oids(pid::ELEMENT_CHILD_NODES, rows);
        self.tags(&t.tags, &mut ps);
        Ok(self.sp.add(jcid::TABLE_NODE, ps))
    }

    fn author(&mut self, name: &str) -> ExGuid {
        let mut ps = Ps::new();
        ps.wz(pid::AUTHOR, name);
        self.sp.add(jcid::AUTHOR, ps)
    }

    fn outline_element(&mut self, e: &OutlineElement, depth: usize) -> WriteResult<ExGuid> {
        let mut content = Vec::new();
        for c in &e.content {
            content.push(match c {
                ElementContent::Text(t) => self.rich_text(t),
                ElementContent::Table(t) => self.table(t, depth + 1)?,
                ElementContent::Image(i) => self.image(i),
                ElementContent::File(f) => self.embedded_file(f),
            });
        }
        let lists: Vec<ExGuid> = e.lists.iter().map(|l| self.list_item(l)).collect();
        let kids = self.children(&e.children, depth + 1)?;
        let mut ps = Ps::new();
        if let Some(l) = e.child_level {
            ps.u8(pid::OUTLINE_ELEMENT_CHILD_LEVEL, l);
        }
        ps.time(pid::CREATION_TIME_STAMP, e.created);
        ps.time(pid::LAST_MODIFIED_TIME, e.modified);
        if let Some(a) = &e.author {
            let o = self.author(a);
            ps.oid(pid::AUTHOR_ORIGINAL, o);
        }
        ps.flag(pid::IS_TITLE_TEXT, e.is_title_text);
        ps.oids(pid::CONTENT_CHILD_NODES, content);
        ps.oids(pid::LIST_NODES, lists);
        ps.oids(pid::ELEMENT_CHILD_NODES, kids);
        Ok(self.sp.add(jcid::OUTLINE_ELEMENT_NODE, ps))
    }

    fn children(&mut self, kids: &[OutlineChild], depth: usize) -> WriteResult<Vec<ExGuid>> {
        if depth > MAX_DEPTH {
            return Err(WriteError::TooLarge("outline nesting"));
        }
        let mut out = Vec::new();
        for k in kids {
            out.push(match k {
                OutlineChild::Element(e) => self.outline_element(e, depth)?,
                OutlineChild::Group(g) => {
                    let inner = self.children(g, depth + 1)?;
                    let mut ps = Ps::new();
                    ps.oids(pid::ELEMENT_CHILD_NODES, inner);
                    self.sp.add(jcid::OUTLINE_GROUP, ps)
                }
            });
        }
        Ok(out)
    }

    fn outline(&mut self, o: &Outline) -> WriteResult<ExGuid> {
        let kids = self.children(&o.children, 0)?;
        let mut ps = Ps::new();
        ps.opt_f32(pid::OFFSET_FROM_PARENT_HORIZ, o.x);
        ps.opt_f32(pid::OFFSET_FROM_PARENT_VERT, o.y);
        ps.opt_f32(pid::LAYOUT_MAX_WIDTH, o.width);
        ps.opt_f32(pid::LAYOUT_MAX_HEIGHT, o.height);
        ps.opt_f32(pid::LAYOUT_MINIMUM_OUTLINE_WIDTH, o.min_width);
        // [MS-ONE] 2.2.20: MUST be set (observed on every outline: 1).
        ps.u8(
            pid::OUTLINE_ELEMENT_CHILD_LEVEL,
            o.child_level.unwrap_or(1).max(1),
        );
        ps.flag(pid::IS_TITLE_TEXT, o.is_title_text);
        ps.flag(pid::IS_TITLE_DATE, o.is_title_date);
        ps.oids(pid::ELEMENT_CHILD_NODES, kids);
        Ok(self.sp.add(jcid::OUTLINE_NODE, ps))
    }
}

/// Everything the section file needs to know about one page.
struct PageSpace {
    gosid: ExGuid,
    meta_title: String,
    level: u32,
    created: Option<UnixTime>,
    guid: Guid,
    deleted: bool,
    space: SpaceOut,
}

fn write_page(
    page: &Page,
    ids: &mut IdSource,
    notes: &mut Vec<WriteNote>,
    detail: PageDetail,
    link_layout: LinkLayout,
) -> WriteResult<PageSpace> {
    let gosid = ExGuid::new(ids.guid(), 1);
    let rid = ExGuid::new(ids.guid(), 1);
    let guid = parse_guid(&page.guid, ids);
    let mut w = PageWriter {
        sp: Space::new(ids),
        notes,
        where_: page.title.clone(),
        formats: HashMap::new(),
        styles: HashMap::new(),
        tag_defs: HashMap::new(),
        now: page.modified.or(page.created).unwrap_or(DEFAULT_TIME),
        link_layout,
        ink_count: 0,
        ink_attrs: HashMap::new(),
    };
    // Title block (2.1.16).
    let mut title_outlines = Vec::new();
    for o in &page.title_outlines {
        title_outlines.push(w.outline(o)?);
    }
    let mut tps = Ps::new();
    // The layout properties OneNote writes on every title node (observed: offsets zero, the
    // alignment 0x0009000C, self alignment and collision priority zero; [MS-ONE] 2.2.29).
    tps.time(pid::LAST_MODIFIED_TIME, page.modified);
    tps.u32(pid::OFFSET_FROM_PARENT_HORIZ, 0);
    tps.u32(pid::OFFSET_FROM_PARENT_VERT, 0);
    tps.u32(pid::LAYOUT_ALIGNMENT_IN_PARENT, 0x0009_000C);
    tps.u32(pid::LAYOUT_ALIGNMENT_SELF, 0);
    tps.u32(pid::LAYOUT_COLLISION_PRIORITY, 0);
    tps.oids(pid::ELEMENT_CHILD_NODES, title_outlines);
    let title = w.sp.add(jcid::TITLE_NODE, tps);
    // Page content.
    let mut content = Vec::new();
    for c in &page.content {
        content.push(match c {
            PageContent::Outline(o) => w.outline(o)?,
            PageContent::Image(i) => w.image(i),
            PageContent::File(f) => w.embedded_file(f),
            PageContent::Ink(g) => {
                content.extend(w.ink(g));
                continue;
            }
        });
    }
    // Observed: a page with ink has an ink summary object, and counters of the strokes, on its
    // page node.
    let ink_summary = (w.ink_count > 0).then(|| {
        let mut ps = Ps::new();
        ps.put(
            observed::prop::INK_SUMMARY_ZEROS,
            PropValue::Bytes(vec![0; 20]),
        );
        ps.u32(observed::prop::INK_SUMMARY_COUNT, w.ink_count);
        w.sp.add(observed::jcid::INK_SUMMARY, ps)
    });
    let author = w.author(page.author.as_deref().unwrap_or(""));
    let mut pn = Ps::new();
    pn.time(pid::LAST_MODIFIED_TIME, page.modified);
    pn.opt_wz(pid::AUTHOR, &page.author);
    if detail != PageDetail::Basic {
        // Observed: the page node of every OneNote page has an entity identifier of its own,
        // different from the one of the page metadata object.
        pn.put(
            pid::NOTEBOOK_MANAGEMENT_ENTITY_GUID,
            PropValue::Bytes(node_guid(guid).0.to_vec()),
        );
    }
    if detail == PageDetail::Full {
        // Observed on every page node: both authors, the text direction of the page, and the
        // origin of the page margins.
        pn.oid(pid::AUTHOR_ORIGINAL, author);
        pn.oid(pid::AUTHOR_MOST_RECENT, author);
        pn.bool(pid::EDIT_ROOT_RTL, false);
        pn.f32(pid::PAGE_MARGIN_ORIGIN_X, 1.0);
        pn.f32(pid::PAGE_MARGIN_ORIGIN_Y, 0.4);
    }
    pn.opt_f32(pid::PAGE_WIDTH, page.width);
    pn.opt_f32(pid::PAGE_HEIGHT, page.height);
    if let Some([t, b, l, r]) = page.margins {
        pn.f32(pid::PAGE_MARGIN_TOP, t);
        pn.f32(pid::PAGE_MARGIN_BOTTOM, b);
        pn.f32(pid::PAGE_MARGIN_LEFT, l);
        pn.f32(pid::PAGE_MARGIN_RIGHT, r);
    }
    // Observed: the page color and the rule lines are properties of the page node.
    super::look::add(
        &mut pn,
        page.color,
        page.rules.as_ref(),
        &page.title,
        w.notes,
    );
    pn.bool(pid::PORTRAIT_PAGE, !page.landscape);
    pn.flag(pid::IS_CONFLICT_PAGE, page.conflict);
    pn.bool(pid::LAYOUT_RESOLVE_CHILD_COLLISIONS, true);
    pn.wz(pid::CACHED_TITLE_STRING_FROM_PAGE, &page.title);
    pn.oids(pid::STRUCTURE_ELEMENT_CHILD_NODES, vec![title]);
    pn.oids(pid::ELEMENT_CHILD_NODES, content);
    if let Some(summary) = ink_summary {
        pn.u32(observed::prop::PAGE_INK_COUNT_A, w.ink_count);
        pn.put(observed::prop::PAGE_INK_MARK, PropValue::Bytes(vec![0]));
        pn.oid(observed::prop::PAGE_INK_SUMMARY, summary);
        pn.u32(observed::prop::PAGE_INK_COUNT_B, w.ink_count);
    }
    let page_node = w.sp.add(jcid::PAGE_NODE, pn);
    let mut mp = Ps::new();
    mp.oids(pid::CONTENT_CHILD_NODES, vec![page_node]);
    let manifest = w.sp.add(jcid::PAGE_MANIFEST_NODE, mp);
    let meta = {
        let mut ps = Ps::new();
        meta_props(&mut ps, page, guid);
        w.sp.add(jcid::PAGE_META_DATA, ps)
    };
    let mut rm = Ps::new();
    rm.oid(pid::AUTHOR_MOST_RECENT, author);
    if let Some(m) = page.modified {
        rm.u64(pid::LAST_MODIFIED_TIME_STAMP, filetime(m));
    }
    let revmeta = w.sp.add(jcid::REVISION_META_DATA, rm);
    Ok(PageSpace {
        gosid,
        meta_title: page.title.clone(),
        level: u32::from(page.level.max(1)),
        created: page.created,
        guid,
        deleted: page.deleted,
        space: SpaceOut {
            gosid,
            rid,
            roots: vec![(1, manifest), (2, meta), (4, revmeta)],
            objects: w.sp.objs,
        },
    })
}

/// The entity identifier of the page node, derived from the one of the page metadata so a page
/// written again keeps it (observed: the two differ in OneNote's files).
fn node_guid(meta: Guid) -> Guid {
    let mut data = meta.0.to_vec();
    data.extend_from_slice(b"page-node");
    let mut g = md5(&data);
    g[7] = (g[7] & 0x0F) | 0x40;
    g[8] = (g[8] & 0x3F) | 0x80;
    Guid(g)
}

/// The properties of jcidPageMetaData ([MS-ONE] 2.2.30).
fn meta_props(ps: &mut Ps, page: &Page, guid: Guid) {
    ps.wz(pid::CACHED_TITLE_STRING, &page.title);
    ps.put(
        pid::NOTEBOOK_MANAGEMENT_ENTITY_GUID,
        PropValue::Bytes(guid.0.to_vec()),
    );
    ps.u32(pid::PAGE_LEVEL, u32::from(page.level.max(1)));
    ps.u32(pid::SCHEMA_REVISION_IN_ORDER_TO_READ, SCHEMA_REVISION);
    // [MS-ONE] 2.3.97: MUST be 0x28; every page and section metadata object of OneNote has it.
    ps.u32(pid::SCHEMA_REVISION_IN_ORDER_TO_WRITE, SCHEMA_REVISION);
    if let Some(c) = page.created {
        ps.u64(pid::TOPOLOGY_CREATION_TIME_STAMP, filetime(c));
    }
    if page.deleted {
        ps.put(
            pid::IS_DELETED_GRAPH_SPACE_CONTENT,
            PropValue::Bytes(vec![1]),
        );
    }
}

/// Where a page of a hybrid write comes from (docs/onenote-write.md section 2.2).
#[derive(Debug, Clone)]
pub enum PageSource {
    /// Written from the tree.
    Fresh,
    /// The object space of the source file, copied unchanged (the tree page is only used for
    /// the section level index).
    Copy(SpaceOut),
    /// Written from the tree, with the foreign top-level objects of the old object space
    /// (ink, shapes, printouts) attached again.
    Regenerate(SpaceOut),
    /// Like [`PageSource::Regenerate`], but the old ink and shape containers are not attached:
    /// the tree page carries the ink to write (docs/onenote-write.md 19.1).
    RegenerateNoInk(SpaceOut),
}

/// What makes a section different from another one: its name and the titles, levels, and text
/// of its pages. Mixed into the seed (see [`Fingerprint`]).
fn section_fingerprint(s: &Section) -> u64 {
    let mut f = Fingerprint::default();
    f.str(s.display_name.as_deref().unwrap_or(""));
    f.num(s.pages.len() as i64);
    for p in s.pages.iter().take(1000) {
        f.str(&p.title).num(i64::from(p.level));
        f.num(p.created.unwrap_or(0));
        f.num(p.content.len() as i64);
        for c in p.content.iter().take(64) {
            if let PageContent::Outline(o) = c {
                for k in o.children.iter().take(64) {
                    if let OutlineChild::Element(e) = k {
                        for c in e.content.iter().take(4) {
                            if let ElementContent::Text(t) = c {
                                f.str(&t.text);
                            }
                        }
                    }
                }
            }
        }
    }
    f.value()
}

/// Write a section as a `.one` file.
pub fn write_section(section: &Section, opts: &WriteOptions) -> WriteResult<Written> {
    write_section_with(section, &[], opts)
}

/// Write a section; `sources[i]` says where page `i` comes from (missing entries are fresh).
pub fn write_section_with(
    section: &Section,
    sources: &[PageSource],
    opts: &WriteOptions,
) -> WriteResult<Written> {
    let mut ids = IdSource::new(opts.seed ^ section_fingerprint(section));
    let mut notes: Vec<WriteNote> = Vec::new();
    let guid_file = parse_guid(&Some(section.guid.clone()), &mut ids);
    let mut pages: Vec<PageSpace> = Vec::new();
    for (pi, p) in section.pages.iter().enumerate() {
        if let Some(PageSource::Copy(old)) = sources.get(pi) {
            let guid = parse_guid(&p.guid, &mut ids);
            pages.push(PageSpace {
                gosid: old.gosid,
                meta_title: p.title.clone(),
                level: u32::from(p.level.max(1)),
                created: p.created,
                guid,
                deleted: p.deleted,
                space: old.clone(),
            });
            continue;
        }
        if p.unreadable.is_some() || p.encrypted {
            notes.push(WriteNote {
                kind: NoteKind::Dropped,
                where_: p.title.clone(),
                detail: "a page that could not be read was not written".into(),
            });
            continue;
        }
        let mut ps = write_page(p, &mut ids, &mut notes, opts.page_detail, opts.link_layout)?;
        if let Some(PageSource::Regenerate(old)) = sources.get(pi) {
            super::carry::reattach_foreign(old, &mut ps.space);
        } else if let Some(PageSource::RegenerateNoInk(old)) = sources.get(pi) {
            super::carry::reattach_foreign_with(old, &mut ps.space, true);
        }
        pages.push(ps);
    }
    // The root object space: the section node, its page series, and the section metadata.
    let root_gosid = ExGuid::new(ids.guid(), 1);
    let root_rid = ExGuid::new(ids.guid(), 1);
    let mut sp = Space::new(&mut ids);
    let mut series_ids: Vec<ExGuid> = Vec::new();
    let mut i = 0usize;
    while i < pages.len() {
        let mut j = i + 1;
        while j < pages.len() && pages.get(j).is_some_and(|p| p.level > 1) {
            j += 1;
        }
        let group = pages.get(i..j).unwrap_or(&[]);
        let mut metas = Vec::new();
        for p in group {
            let mut ps = Ps::new();
            ps.wz(pid::CACHED_TITLE_STRING, &p.meta_title);
            ps.put(
                pid::NOTEBOOK_MANAGEMENT_ENTITY_GUID,
                PropValue::Bytes(p.guid.0.to_vec()),
            );
            ps.u32(pid::PAGE_LEVEL, p.level);
            ps.u32(pid::SCHEMA_REVISION_IN_ORDER_TO_READ, SCHEMA_REVISION);
            ps.u32(pid::SCHEMA_REVISION_IN_ORDER_TO_WRITE, SCHEMA_REVISION);
            if let Some(c) = p.created {
                ps.u64(pid::TOPOLOGY_CREATION_TIME_STAMP, filetime(c));
            }
            let _ = p.deleted;
            metas.push(sp.add(jcid::PAGE_META_DATA, ps));
        }
        let sg = sp.ids.guid();
        let mut ps = Ps::new();
        ps.put(
            pid::CHILD_GRAPH_SPACE_ELEMENT_NODES,
            PropValue::Osids(group.iter().map(|p| p.gosid).collect()),
        );
        ps.put(
            pid::NOTEBOOK_MANAGEMENT_ENTITY_GUID,
            PropValue::Bytes(sg.0.to_vec()),
        );
        // [MS-ONE] 2.2.18: the page series has a creation time (OneNote writes it always).
        if let Some(c) = group.iter().find_map(|p| p.created).or(section.created) {
            ps.u64(pid::TOPOLOGY_CREATION_TIME_STAMP, filetime(c));
        }
        ps.oids(pid::META_DATA_OBJECTS_ABOVE_GRAPH_SPACE, metas);
        series_ids.push(sp.add(jcid::PAGE_SERIES_NODE, ps));
        i = j;
    }
    let mut sn = Ps::new();
    sn.put(
        pid::NOTEBOOK_MANAGEMENT_ENTITY_GUID,
        PropValue::Bytes(guid_file.0.to_vec()),
    );
    if let Some(c) = section.created {
        sn.u64(pid::TOPOLOGY_CREATION_TIME_STAMP, filetime(c));
    }
    sn.oids(pid::ELEMENT_CHILD_NODES, series_ids);
    let section_node = sp.add(jcid::SECTION_NODE, sn);
    let mut mp = Ps::new();
    mp.u32(pid::SCHEMA_REVISION_IN_ORDER_TO_READ, SCHEMA_REVISION);
    mp.u32(pid::SCHEMA_REVISION_IN_ORDER_TO_WRITE, SCHEMA_REVISION);
    mp.opt_wz(pid::SECTION_DISPLAY_NAME, &section.display_name);
    let meta = sp.add(jcid::SECTION_META_DATA, mp);
    let root_objs = sp.objs;
    if section.color.is_some() {
        notes.push(WriteNote {
            kind: NoteKind::Dropped,
            where_: section.display_name.clone().unwrap_or_default(),
            detail: "the section color is stored in the table of contents".into(),
        });
    }
    let mut spaces = vec![SpaceOut {
        gosid: root_gosid,
        rid: root_rid,
        roots: vec![(1, section_node), (2, meta)],
        objects: root_objs,
    }];
    spaces.extend(pages.into_iter().map(|p| p.space));
    let bytes = build(
        &FileOut {
            kind: Kind::Section,
            guid_file,
            root_space: root_gosid,
            spaces,
        },
        &mut ids,
    )?;
    Ok(Written { bytes, notes })
}
