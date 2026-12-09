//! The OneNote object model walk: from the revision store to the in-memory tree.
//!
//! [MS-ONE] 2.1.8 Root Object, 2.1.10 PageObjectSpace, 2.1.14 SectionObjectSpace, 2.1.16 Title,
//! 2.2.x property sets and 2.3.x simple types; docs/onenote-import.md sections 4.2 (layer 7), 5,
//! and 6. Objects whose JCID or properties the specifications do not list are reported as
//! warnings and never fail the read.

use crate::cursor::le_uint;
use crate::error::{Limits, ReadError, ReadErrorKind, Result, WarnKind, Warnings};
use crate::guid::{ExGuid, Guid};
use crate::observed;
use crate::pid::{jcid, prop, shape_is_checkable};
use crate::propset::{decode_units, PropSet, PropValue};
use crate::store::{DeclBody, Store, View, ViewObj, ROLE_ACTIVE};
use crate::tree::{
    CellMerge, CharFormat, ElementContent, EmbeddedFile, Image, ImageFormat, InkGroup, InkPen,
    InkStroke, ListItem, MathMark, MediaKind, NoteTag, Outline, OutlineChild, OutlineElement, Page,
    PageContent, PageRules, PrintoutPage, Rgb, RichText, RuleSet, Section, Table, TableCell,
    TableMerges, TextRun, UnixTime,
};
use std::collections::HashSet;
use std::sync::Arc;

/// Sibling files the caller can reach: the `<name>_onefiles` folder ([MS-ONE] glossary,
/// [MS-ONESTORE] 2.5.27). The reader has no file I/O; the caller maps the name to a path.
pub trait Files {
    /// Bytes of the file named `name` (for example `{GUID}.onebin`), or `None` when missing.
    fn read(&self, name: &str) -> Option<Vec<u8>>;
}

impl<F: Fn(&str) -> Option<Vec<u8>>> Files for F {
    fn read(&self, name: &str) -> Option<Vec<u8>> {
        self(name)
    }
}

/// No sibling files at all: file data stored outside the section is reported as missing.
pub struct NoFiles;

impl Files for NoFiles {
    fn read(&self, _name: &str) -> Option<Vec<u8>> {
        None
    }
}

/// Most merged cells kept for one table (observed structures are bounded like everything else).
const MAX_MERGES: usize = 4096;
/// Most math runs read for one paragraph.
const MAX_MATH_RUNS: usize = 4096;

const FILETIME_UNIX_EPOCH_SECS: u64 = 11_644_473_600;
/// 1980-01-01 00:00:00 UTC as Unix seconds ([MS-ONE] 2.3.1 Time32).
const TIME32_EPOCH_UNIX: i64 = 315_532_800;

/// FILETIME (100 ns ticks since 1601) to Unix seconds ([MS-ONE] 2.3.32, 2.3.66).
pub fn filetime_to_unix(ft: u64) -> UnixTime {
    (ft / 10_000_000) as i64 - FILETIME_UNIX_EPOCH_SECS as i64
}

/// Time32 (seconds since 1980-01-01 UTC) to Unix seconds ([MS-ONE] 2.3.1).
pub fn time32_to_unix(t: u32) -> UnixTime {
    TIME32_EPOCH_UNIX + i64::from(t)
}

/// COLORREF ([MS-ONE] 2.2.8): 0x00BBGGRR, or 0xFF000000 for automatic.
pub fn colorref(v: u32) -> Option<Rgb> {
    if v & 0xFF00_0000 != 0 {
        return None;
    }
    Some(Rgb(
        (v & 0xFF) as u8,
        ((v >> 8) & 0xFF) as u8,
        ((v >> 16) & 0xFF) as u8,
    ))
}

/// Windows-1252 for the bytes 0x80 to 0x9F, the part that differs from Latin-1.
fn cp1252(b: u8) -> u16 {
    const HIGH: [u16; 32] = [
        0x20AC, 0x0081, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160,
        0x2039, 0x0152, 0x008D, 0x017D, 0x008F, 0x0090, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022,
        0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x009D, 0x017E, 0x0178,
    ];
    if (0x80..0xA0).contains(&b) {
        HIGH.get(usize::from(b - 0x80))
            .copied()
            .unwrap_or(u16::from(b))
    } else {
        u16::from(b)
    }
}

/// Counters shared by every page of one section.
#[derive(Default)]
pub struct Counters {
    pub visited: usize,
    pub file_bytes: usize,
    unknown_props: HashSet<(u32, u32)>,
}

/// The walk of one object space (one page, or the section).
pub struct Walk<'s> {
    pub store: &'s Store<'s>,
    pub view: &'s View<'s>,
    pub files: &'s dyn Files,
    pub limits: &'s Limits,
    pub warn: &'s mut Warnings,
    pub ctr: &'s mut Counters,
    once: HashSet<String>,
    /// Offset used for warnings about missing objects.
    context_offset: u64,
}

impl<'s> Walk<'s> {
    pub fn new(
        store: &'s Store<'s>,
        view: &'s View<'s>,
        files: &'s dyn Files,
        limits: &'s Limits,
        warn: &'s mut Warnings,
        ctr: &'s mut Counters,
    ) -> Self {
        Self {
            store,
            view,
            files,
            limits,
            warn,
            ctr,
            once: HashSet::new(),
            context_offset: 0,
        }
    }

    /// Warn once per page for the same kind and detail.
    fn warn_once(&mut self, kind: WarnKind, offset: u64, detail: String) {
        let key = format!("{kind:?}|{detail}");
        if self.once.insert(key) {
            self.warn.push(kind, offset, detail);
        }
    }

    /// Visit an object: depth and total object caps, lookup, JCID, property set.
    fn load(&mut self, oid: ExGuid, depth: usize) -> Option<(ViewObj<'s>, PropSet)> {
        // A null reference refers to no object; it is not a dangling one.
        if oid.is_null() {
            return None;
        }
        if depth > self.limits.max_depth {
            self.warn_once(
                WarnKind::LimitReached,
                self.context_offset,
                "reference depth limit reached".into(),
            );
            return None;
        }
        self.ctr.visited += 1;
        if self.ctr.visited > self.limits.max_total_objects {
            self.warn_once(
                WarnKind::LimitReached,
                self.context_offset,
                "object visit limit reached".into(),
            );
            return None;
        }
        let Some(vo) = self.view.objects.get(&oid).copied() else {
            self.warn.push(
                WarnKind::DanglingObjectReference,
                self.context_offset,
                format!("object {oid} is not declared"),
            );
            return None;
        };
        self.context_offset = vo.decl.offset;
        let j = vo.jcid & jcid::MASK;
        if !jcid::ALL.contains(&j) && !observed::ids::jcid::ALL.contains(&j) {
            self.unknown_object(vo.jcid, vo.decl.offset);
            return None;
        }
        if matches!(vo.decl.body, DeclBody::File { .. }) {
            return Some((vo, PropSet::default()));
        }
        match self.store.propset(&vo, self.limits, self.warn) {
            Ok(ps) => {
                self.check_unknown_props(&ps, j, vo.decl.offset);
                Some((vo, ps))
            }
            Err(e) => {
                self.warn.push(
                    WarnKind::UnreadablePage,
                    e.offset,
                    format!("property set of object {oid} unreadable: {e}"),
                );
                None
            }
        }
    }

    /// Like `load`, requiring a specific JCID.
    fn load_as(&mut self, oid: ExGuid, depth: usize, want: u32) -> Option<PropSet> {
        let (vo, ps) = self.load_any(oid, depth)?;
        if vo.jcid & jcid::MASK == want {
            Some(ps)
        } else {
            None
        }
    }

    /// `load` but returning unknown JCIDs' absence as `None` after warning, keeping known ones.
    fn load_any(&mut self, oid: ExGuid, depth: usize) -> Option<(ViewObj<'s>, PropSet)> {
        self.load(oid, depth)
    }

    fn unknown_object(&mut self, jcid_value: u32, offset: u64) {
        self.warn_once(
            WarnKind::UnknownObject,
            offset,
            format!(
                "object with JCID {:#010x} is not described by [MS-ONE] (ink, shapes, file printouts, or other content); it is not read",
                jcid_value & jcid::MASK
            ),
        );
        self.warn_once(
            WarnKind::NotReadable,
            offset,
            "content this reader cannot read: ink, shapes, or file printouts".into(),
        );
    }

    /// Unknown properties are listed once per (JCID, property) for the whole read. They are
    /// not turned into a "content not readable" note: OneNote writes properties the
    /// specifications do not list on every page, picture, and file (observed in real files),
    /// so their presence says nothing about page color, crop, rotation, or merged cells.
    fn check_unknown_props(&mut self, ps: &PropSet, j: u32, offset: u64) {
        for p in &ps.props {
            if prop::ALL.contains(&p.id) || observed::ids::prop::ALL.contains(&p.id) {
                continue;
            }
            if self.ctr.unknown_props.insert((j, p.id)) {
                self.warn.push(
                    WarnKind::UnknownProperty,
                    offset,
                    format!("property {:#x} (type {:#x}) on JCID {j:#010x}", p.id, p.ty),
                );
            }
        }
    }

    fn wz(&mut self, ps: &PropSet, id: u32) -> Option<String> {
        ps.wz(id, self.limits, self.warn)
    }

    fn unix_time32(ps: &PropSet, id: u32) -> Option<UnixTime> {
        ps.u32(id).map(time32_to_unix)
    }

    fn color(ps: &PropSet, id: u32) -> Option<Rgb> {
        ps.u32(id).and_then(colorref)
    }

    /// The name inside a jcidReadOnlyPersistablePropertyContainerForAuthor ([MS-ONE] 2.2.16).
    fn author_name(&mut self, oid: ExGuid, depth: usize) -> Option<String> {
        let ps = self.load_as(oid, depth, jcid::AUTHOR)?;
        self.wz(&ps, prop::AUTHOR)
    }

    // ----- character and paragraph formatting -----

    /// jcidParagraphStyleObjectForText and jcidParagraphStyleObject properties ([MS-ONE]
    /// 2.2.43, 2.2.44).
    fn char_format(&mut self, ps: &PropSet) -> CharFormat {
        CharFormat {
            bold: ps.bool(prop::BOLD).unwrap_or(false),
            italic: ps.bool(prop::ITALIC).unwrap_or(false),
            underline: ps.bool(prop::UNDERLINE).unwrap_or(false),
            strikethrough: ps.bool(prop::STRIKETHROUGH).unwrap_or(false),
            superscript: ps.bool(prop::SUPERSCRIPT).unwrap_or(false),
            subscript: ps.bool(prop::SUBSCRIPT).unwrap_or(false),
            font: self.wz(ps, prop::FONT),
            size: ps.u16(prop::FONT_SIZE),
            color: Self::color(ps, prop::FONT_COLOR),
            highlight: Self::color(ps, prop::HIGHLIGHT),
            hidden: ps.bool(prop::HIDDEN).unwrap_or(false),
            hyperlink: ps.bool(prop::HYPERLINK).unwrap_or(false),
            hyperlink_display: ps.bool(prop::HYPERLINK_PROTECTED).unwrap_or(false),
            math: ps.bool(prop::MATH_FORMATTING).unwrap_or(false),
            embedded_object: ps.bool(prop::TEXT_RUN_IS_EMBEDDED_OBJECT).unwrap_or(false),
            language: ps.u32(prop::LANGUAGE_ID),
            charset: ps.u8(prop::CHARSET),
            link: None,
        }
    }

    /// One run's entry of the math array (observed, section 13.9).
    fn math_mark(set: &PropSet) -> MathMark {
        use observed::ids::prop as op;
        MathMark {
            kind: set.u32(op::MATH_KIND).unwrap_or(0),
            args: set.u32(op::MATH_ARGS),
            ch: set.u16(op::MATH_CHAR),
            ch2: set.u16(op::MATH_CHAR2),
        }
    }

    /// jcidRichTextOENode ([MS-ONE] 2.2.23).
    fn rich_text(&mut self, ps: &PropSet, depth: usize) -> RichText {
        let limits = self.limits;
        // RichEditTextUnicode wins over TextExtendedAscii when both are set (2.2.23).
        let mut ascii = false;
        let mut units: Vec<u16> = Vec::new();
        if let Some(b) = ps.bytes(prop::RICH_EDIT_TEXT_UNICODE) {
            for ch in b.chunks_exact(2) {
                let u = le_uint(ch) as u16;
                if u == 0 {
                    break;
                }
                if units.len() >= limits.max_string_chars {
                    self.warn_once(
                        WarnKind::LimitedString,
                        self.context_offset,
                        "text cut at the length cap".into(),
                    );
                    break;
                }
                units.push(u);
            }
        } else if let Some(b) = ps.bytes(prop::TEXT_EXTENDED_ASCII) {
            ascii = true;
            for byte in b.iter().take(limits.max_string_chars) {
                units.push(cp1252(*byte));
            }
        }
        // Text run boundaries: TextRunIndex gives the CP where each run ends (2.2.76).
        let mut cps = ps.u32_array(prop::TEXT_RUN_INDEX, limits);
        let fmt_oids = ps.oids(prop::TEXT_RUN_FORMATTING);
        let mut bounds: Vec<usize> = Vec::new();
        let mut last = 0usize;
        cps.truncate(self.limits.max_properties);
        for cp in cps {
            let cp = (cp as usize).min(units.len());
            if cp > last {
                bounds.push(cp);
                last = cp;
            }
        }
        bounds.push(units.len());
        let mut runs = Vec::new();
        // One property set per run in an equation (observed, section 13.9).
        let math_sets: &[PropSet] = ps.array(observed::ids::prop::MATH_NODES);
        let mut text_override: Option<String> = None;
        let mut start = 0usize;
        let mut first_charset: Option<u8> = None;
        for (i, end) in bounds.iter().enumerate() {
            let fmt_oid = fmt_oids.get(i).or_else(|| fmt_oids.last()).copied();
            let format = match fmt_oid {
                Some(o) => match self.load_as(o, depth + 1, jcid::PARAGRAPH_STYLE_OBJECT) {
                    Some(fps) => self.char_format(&fps),
                    None => CharFormat::default(),
                },
                None => CharFormat::default(),
            };
            if first_charset.is_none() {
                first_charset = format.charset;
            }
            let slice = units.get(start..*end).unwrap_or(&[]);
            let text = decode_units(slice, self.warn);
            runs.push(TextRun { text, format });
            start = *end;
        }
        let math = if !math_sets.is_empty()
            && math_sets.len() == runs.len()
            && math_sets.len() <= MAX_MATH_RUNS
        {
            math_sets.iter().map(Self::math_mark).collect()
        } else {
            Vec::new()
        };
        let linked = observed::links::apply(&mut runs);
        if linked > 0 {
            // The field codes are gone from the runs; the paragraph text follows them.
            text_override = Some(runs.iter().map(|r| r.text.as_str()).collect::<String>());
        }
        if runs
            .iter()
            .any(|r| r.format.hyperlink && r.format.link.is_none())
        {
            self.warn_once(
                WarnKind::LinkTargetDropped,
                self.context_offset,
                "a hyperlink in text with no target in the field code".into(),
            );
        }
        if ascii {
            if let Some(cs) = first_charset {
                if cs != 0 && cs != 1 {
                    self.warn_once(
                        WarnKind::BadText,
                        self.context_offset,
                        format!("character set {cs} decoded as Windows-1252"),
                    );
                }
            }
        }
        let text = match text_override {
            Some(t) => t,
            None => decode_units(&units, self.warn),
        };
        // Paragraph style (2.2.80, 2.2.44, 2.2.83).
        let mut style = None;
        let mut style_format = None;
        if let Some(so) = ps.oid(prop::PARAGRAPH_STYLE) {
            if let Some(sps) = self.load_as(so, depth + 1, jcid::PARAGRAPH_STYLE_OBJECT) {
                style = self.wz(&sps, prop::PARAGRAPH_STYLE_ID);
                style_format = Some(self.char_format(&sps));
            }
        }
        RichText {
            text,
            runs,
            math,
            style,
            style_format,
            alignment: ps.u8(prop::PARAGRAPH_ALIGNMENT),
            space_before: ps.f32(prop::PARAGRAPH_SPACE_BEFORE),
            space_after: ps.f32(prop::PARAGRAPH_SPACE_AFTER),
            line_spacing: ps.f32(prop::PARAGRAPH_LINE_SPACING_EXACT),
            language: ps.u16(prop::RICH_EDIT_TEXT_LANG_ID),
            tags: self.note_tags(ps, depth),
            is_title_text: ps.bool(prop::IS_TITLE_TEXT).unwrap_or(false),
            is_title_date: ps.bool(prop::IS_TITLE_DATE).unwrap_or(false),
            is_title_time: ps.bool(prop::IS_TITLE_TIME).unwrap_or(false),
        }
    }

    // ----- note tags -----

    /// NoteTagStates ([MS-ONE] 2.2.88): an array of NoteTagState property sets (2.2.42).
    fn note_tags(&mut self, ps: &PropSet, depth: usize) -> Vec<NoteTag> {
        let mut out = Vec::new();
        for st in ps.array(prop::NOTE_TAG_STATES).iter().take(9) {
            let mut tag = NoteTag::default();
            let mut def = PropSet::default();
            if let Some(d) = st.oid(prop::NOTE_TAG_DEFINITION_OID) {
                if let Some(dps) = self.load_as(d, depth + 1, jcid::NOTE_TAG_SHARED_DEFINITION) {
                    def = dps;
                }
            }
            let pick_u16 = |id: u32| st.u16(id).or_else(|| def.u16(id));
            tag.shape = pick_u16(prop::NOTE_TAG_SHAPE).unwrap_or(0);
            tag.action_item_type = pick_u16(prop::ACTION_ITEM_TYPE).unwrap_or(0);
            tag.task = (100..=105).contains(&tag.action_item_type);
            tag.checkable = shape_is_checkable(tag.shape);
            let status = st.u16(prop::ACTION_ITEM_STATUS).unwrap_or(0);
            tag.completed = tag.checkable && status & 0x0001 != 0;
            tag.label = self.wz(&def, prop::NOTE_TAG_LABEL);
            tag.highlight = Self::color(&def, prop::NOTE_TAG_HIGHLIGHT_COLOR);
            tag.text_color = Self::color(&def, prop::NOTE_TAG_TEXT_COLOR);
            tag.created = Self::unix_time32(st, prop::NOTE_TAG_CREATED);
            tag.completed_at =
                Self::unix_time32(st, prop::NOTE_TAG_COMPLETED).filter(|t| *t != TIME32_EPOCH_UNIX);
            tag.due = Self::unix_time32(st, prop::TASK_TAG_DUE_DATE);
            out.push(tag);
        }
        out
    }

    // ----- lists -----

    /// jcidNumberListNode ([MS-ONE] 2.2.25, 2.3.20 NumberListFormat).
    fn list_item(&mut self, ps: &PropSet) -> ListItem {
        let mut item = ListItem::default();
        if let Some(b) = ps.bytes(prop::NUMBER_LIST_FORMAT) {
            let units: Vec<u16> = b.chunks_exact(2).map(|c| le_uint(c) as u16).collect();
            // The first character is the length of the rest.
            let n = units.first().copied().map(usize::from).unwrap_or(0);
            let body: Vec<u16> = units.iter().skip(1).take(n).copied().collect();
            if let Some(pos) = body.iter().position(|u| *u == 0xFFFD) {
                item.numbered = true;
                item.number_style = body.get(pos + 1).copied();
            }
            item.format = decode_units(&body, self.warn);
        }
        item.restart = ps.u32(prop::LIST_RESTART);
        item.font = self.wz(ps, prop::LIST_FONT);
        if item.font.is_none() {
            item.font = self.wz(ps, prop::FONT);
        }
        item.font_size = ps.u16(prop::FONT_SIZE);
        item.color = Self::color(ps, prop::FONT_COLOR);
        item.bold = ps.bool(prop::BOLD).unwrap_or(false);
        item.italic = ps.bool(prop::ITALIC).unwrap_or(false);
        item
    }

    // ----- file data -----

    /// The bytes of a file data object ([MS-ONESTORE] 2.5.27): `<file>` in the onefiles folder,
    /// `<ifndf>` in the file data store, `<invfdo>` invalid.
    fn file_bytes(&mut self, oid: ExGuid, depth: usize) -> Option<(Arc<Vec<u8>>, String)> {
        let (vo, _) = self.load_any(oid, depth)?;
        let DeclBody::File {
            reference,
            extension,
            bytes,
        } = &vo.decl.body
        else {
            return None;
        };
        let offset = vo.decl.offset;
        let ext = extension.clone();
        let data: Option<Vec<u8>> = if let Some(b) = bytes {
            Some(b.to_vec())
        } else if let Some(name) = reference.strip_prefix("<file>") {
            let got = self.files.read(name.trim());
            if got.is_none() {
                self.warn_once(
                    WarnKind::MissingFileData,
                    offset,
                    format!("file {name} in the onefiles folder was not supplied"),
                );
            }
            got
        } else if let Some(g) = reference.strip_prefix("<ifndf>") {
            let found = Guid::parse(g)
                .and_then(|guid| self.store.file_data_store_object(guid, self.limits))
                .map(<[u8]>::to_vec);
            if found.is_none() {
                self.warn_once(
                    WarnKind::MissingFileData,
                    offset,
                    format!("file data store object {g} not found"),
                );
            }
            found
        } else {
            if !reference.starts_with("<invfdo>") {
                self.warn_once(
                    WarnKind::MissingFileData,
                    offset,
                    "file data reference has an unknown prefix".into(),
                );
            }
            None
        };
        let data = data?;
        if data.len() > self.limits.max_blob {
            self.warn_once(
                WarnKind::LimitReached,
                offset,
                "embedded file larger than the blob cap, skipped".into(),
            );
            return None;
        }
        self.ctr.file_bytes = self.ctr.file_bytes.saturating_add(data.len());
        if self.ctr.file_bytes > self.limits.max_file_data_total {
            self.warn_once(
                WarnKind::LimitReached,
                offset,
                "file data total cap reached, skipped".into(),
            );
            return None;
        }
        Some((Arc::new(data), ext))
    }

    // ----- content -----

    /// The printout group GUID of a file or picture, as 32 hex digits (observed, section
    /// 13.10).
    fn printout_group_of(ps: &PropSet) -> Option<String> {
        let b = ps.bytes(observed::ids::prop::PRINTOUT_GROUP)?;
        if b.len() != 16 {
            return None;
        }
        Some(b.iter().map(|x| format!("{x:02x}")).collect())
    }

    /// The group and page number of a picture that is one page of a file printout.
    fn printout_page_of(ps: &PropSet) -> Option<(String, u32)> {
        let group = Self::printout_group_of(ps)?;
        let page = ps
            .u32(observed::ids::prop::PRINTOUT_PAGE)
            .filter(|p| *p > 0)?;
        Some((group, page))
    }

    fn image(&mut self, ps: &PropSet, depth: usize) -> Image {
        let data = ps
            .oid(prop::PICTURE_CONTAINER)
            .and_then(|o| self.file_bytes(o, depth + 1))
            .map(|(d, _)| d);
        let format = data
            .as_ref()
            .map(|d| sniff_image(d))
            .unwrap_or(ImageFormat::Unknown);
        Image {
            data,
            format,
            alt_text: self.wz(ps, prop::IMAGE_ALT_TEXT),
            file_name: self.wz(ps, prop::IMAGE_FILENAME),
            hyperlink: self.wz(ps, prop::WZ_HYPERLINK_URL),
            width: ps.f32(prop::PICTURE_WIDTH),
            height: ps.f32(prop::PICTURE_HEIGHT),
            max_width: ps.f32(prop::LAYOUT_MAX_WIDTH),
            max_height: ps.f32(prop::LAYOUT_MAX_HEIGHT),
            x: ps.f32(prop::OFFSET_FROM_PARENT_HORIZ),
            y: ps.f32(prop::OFFSET_FROM_PARENT_VERT),
            is_background: ps.bool(prop::IS_BACKGROUND).unwrap_or(false),
            tags: self.note_tags(ps, depth),
        }
    }

    fn embedded_file(&mut self, ps: &PropSet, depth: usize) -> EmbeddedFile {
        let mut f = EmbeddedFile {
            name: self.wz(ps, prop::EMBEDDED_FILE_NAME),
            source_path: self.wz(ps, prop::SOURCE_FILEPATH),
            width: ps.f32(prop::PICTURE_WIDTH),
            height: ps.f32(prop::PICTURE_HEIGHT),
            x: ps.f32(prop::OFFSET_FROM_PARENT_HORIZ),
            y: ps.f32(prop::OFFSET_FROM_PARENT_VERT),
            tags: self.note_tags(ps, depth),
            printout_group: Self::printout_group_of(ps),
            ..EmbeddedFile::default()
        };
        if let Some((d, ext)) = ps
            .oid(prop::EMBEDDED_FILE_CONTAINER)
            .and_then(|o| self.file_bytes(o, depth + 1))
        {
            f.data = Some(d);
            if !ext.is_empty() {
                f.extension = Some(ext);
            }
        }
        f.icon = ps
            .oid(prop::PICTURE_CONTAINER)
            .and_then(|o| self.file_bytes(o, depth + 1))
            .map(|(d, _)| d);
        f.media = match ps.u32(prop::I_RECORD_MEDIA) {
            Some(1) => Some(MediaKind::Audio),
            Some(2) => Some(MediaKind::Video),
            _ => None,
        };
        f
    }

    /// jcidTableNode, jcidTableRowNode, jcidTableCellNode ([MS-ONE] 2.2.26 to 2.2.28).
    fn table(&mut self, ps: &PropSet, depth: usize) -> (Table, Vec<CellMerge>) {
        let mut merges: Vec<CellMerge> = Vec::new();
        let mut t = Table {
            rows: ps.u32(prop::ROW_COUNT).unwrap_or(0),
            columns: ps.u32(prop::COLUMN_COUNT).unwrap_or(0),
            borders_visible: ps.bool(prop::TABLE_BORDERS_VISIBLE).unwrap_or(false),
            tags: self.note_tags(ps, depth),
            ..Table::default()
        };
        // TableColumnWidths (2.2.66): cColumns (1 byte) then that many floats.
        if let Some(b) = ps.bytes(prop::TABLE_COLUMN_WIDTHS) {
            let n = b.first().copied().map(usize::from).unwrap_or(0);
            t.column_widths = b
                .get(1..)
                .unwrap_or(&[])
                .chunks_exact(4)
                .take(n)
                .map(|c| f32::from_bits(le_uint(c) as u32))
                .collect();
        }
        for row_oid in ps.oids(prop::ELEMENT_CHILD_NODES) {
            let Some(rps) = self.load_as(row_oid, depth + 1, jcid::TABLE_ROW_NODE) else {
                continue;
            };
            let mut row = Vec::new();
            for cell_oid in rps.oids(prop::ELEMENT_CHILD_NODES) {
                let Some(cps) = self.load_as(cell_oid, depth + 2, jcid::TABLE_CELL_NODE) else {
                    continue;
                };
                let across = cps.u32(observed::ids::prop::CELL_MERGE_ACROSS);
                let down = cps.u32(observed::ids::prop::CELL_MERGE_DOWN);
                if (across.is_some() || down.is_some()) && merges.len() < MAX_MERGES {
                    merges.push(CellMerge {
                        row: t.cells.len(),
                        column: row.len(),
                        across,
                        down,
                    });
                }
                row.push(TableCell {
                    shading: Self::color(&cps, prop::CELL_SHADING_COLOR),
                    content: self.children(&cps, depth + 3),
                });
            }
            t.cells.push(row);
        }
        (t, merges)
    }

    /// One content child of an outline element ([MS-ONE] 2.2.46).
    fn content_child(
        &mut self,
        oid: ExGuid,
        depth: usize,
    ) -> Option<(ElementContent, Vec<CellMerge>)> {
        let (vo, ps) = self.load_any(oid, depth)?;
        let plain = |c: ElementContent| Some((c, Vec::new()));
        match vo.jcid & jcid::MASK {
            jcid::RICH_TEXT_OE_NODE => plain(ElementContent::Text(self.rich_text(&ps, depth))),
            jcid::TABLE_NODE => {
                let (t, merges) = self.table(&ps, depth);
                Some((ElementContent::Table(t), merges))
            }
            jcid::IMAGE_NODE => plain(ElementContent::Image(self.image(&ps, depth))),
            jcid::EMBEDDED_FILE_NODE => plain(ElementContent::File(self.embedded_file(&ps, depth))),
            other => {
                self.unknown_object(other, vo.decl.offset);
                None
            }
        }
    }

    /// Children listed by ElementChildNodes: outline elements and outline groups.
    fn children(&mut self, ps: &PropSet, depth: usize) -> Vec<OutlineChild> {
        let mut out = Vec::new();
        for oid in ps.oids(prop::ELEMENT_CHILD_NODES) {
            let Some((vo, cps)) = self.load_any(oid, depth + 1) else {
                continue;
            };
            match vo.jcid & jcid::MASK {
                jcid::OUTLINE_ELEMENT_NODE => {
                    out.push(OutlineChild::Element(Box::new(
                        self.outline_element(&cps, depth + 1),
                    )));
                }
                jcid::OUTLINE_GROUP => {
                    let inner = self.children(&cps, depth + 1);
                    out.push(OutlineChild::Group(inner));
                }
                other => self.unknown_object(other, vo.decl.offset),
            }
        }
        out
    }

    /// jcidOutlineElementNode ([MS-ONE] 2.2.21).
    fn outline_element(&mut self, ps: &PropSet, depth: usize) -> OutlineElement {
        let mut e = OutlineElement {
            child_level: ps.u8(prop::OUTLINE_ELEMENT_CHILD_LEVEL),
            created: Self::unix_time32(ps, prop::CREATION_TIME_STAMP),
            modified: Self::unix_time32(ps, prop::LAST_MODIFIED_TIME),
            is_title_text: ps.bool(prop::IS_TITLE_TEXT).unwrap_or(false),
            ..OutlineElement::default()
        };
        if let Some(a) = ps.oid(prop::AUTHOR_ORIGINAL) {
            e.author = self.author_name(a, depth + 1);
        }
        for l in ps.oids(prop::LIST_NODES) {
            if let Some(lps) = self.load_as(l, depth + 1, jcid::NUMBER_LIST_NODE) {
                let item = self.list_item(&lps);
                e.lists.push(item);
            }
        }
        for c in ps.oids(prop::CONTENT_CHILD_NODES) {
            if let Some((content, merges)) = self.content_child(c, depth + 1) {
                if !merges.is_empty() {
                    e.table_merges.push(TableMerges {
                        content_index: e.content.len(),
                        cells: merges,
                    });
                }
                e.content.push(content);
            }
        }
        e.children = self.children(ps, depth + 1);
        e
    }

    /// jcidOutlineNode ([MS-ONE] 2.2.20).
    fn outline(&mut self, ps: &PropSet, depth: usize) -> Outline {
        Outline {
            x: ps.f32(prop::OFFSET_FROM_PARENT_HORIZ),
            y: ps.f32(prop::OFFSET_FROM_PARENT_VERT),
            width: ps.f32(prop::LAYOUT_MAX_WIDTH),
            height: ps.f32(prop::LAYOUT_MAX_HEIGHT),
            min_width: ps.f32(prop::LAYOUT_MINIMUM_OUTLINE_WIDTH),
            is_title_text: ps.bool(prop::IS_TITLE_TEXT).unwrap_or(false),
            is_title_date: ps.bool(prop::IS_TITLE_DATE).unwrap_or(false),
            child_level: ps.u8(prop::OUTLINE_ELEMENT_CHILD_LEVEL).filter(|l| *l != 1),
            children: self.children(ps, depth),
        }
    }

    /// Rule lines of a page (observed, docs/onenote-import.md section 13.3).
    fn page_rules(ps: &PropSet) -> Option<PageRules> {
        let preset = ps.u8(observed::ids::prop::PAGE_RULE_PRESET)?;
        let mut sets = Vec::new();
        for set in ps.array(observed::ids::prop::PAGE_RULE_SETS).iter().take(8) {
            let color = set
                .array(observed::ids::prop::RULE_LINES)
                .first()
                .and_then(|l| l.u32(observed::ids::prop::RULE_COLOR))
                .map(|c| {
                    let [a, r, g, b] = c.to_be_bytes();
                    [r, g, b, a]
                });
            sets.push(RuleSet {
                angle: set.f32(observed::ids::prop::RULE_ANGLE),
                spacing: set.f32(observed::ids::prop::RULE_SPACING),
                color,
            });
        }
        Some(PageRules { preset, sets })
    }

    /// An ink container and its strokes (observed, section 13.2).
    fn ink_group(&mut self, ps: &PropSet, depth: usize) -> InkGroup {
        let mut g = InkGroup {
            x: ps.f32(prop::OFFSET_FROM_PARENT_HORIZ),
            y: ps.f32(prop::OFFSET_FROM_PARENT_VERT),
            ..InkGroup::default()
        };
        g.shape = ps.u8(observed::ids::prop::SHAPE_KIND).and_then(|kind| {
            let id = if kind == observed::shape::KIND_LINE {
                observed::ids::prop::SHAPE_LINE
            } else {
                observed::ids::prop::SHAPE_CLOSED
            };
            observed::shape::decode(
                kind,
                ps.bytes(id)?,
                ps.u32(observed::ids::prop::SHAPE_ARROW),
            )
        });
        let Some(list) = ps.oid(observed::ids::prop::INK_GROUP) else {
            return g;
        };
        let Some(lps) = self.load_as(list, depth, observed::ids::jcid::INK_GROUP) else {
            return g;
        };
        for so in lps
            .oids(observed::ids::prop::INK_STROKES)
            .into_iter()
            .take(self.limits.max_array_len)
        {
            let Some(sps) = self.load_as(so, depth + 1, observed::ids::jcid::INK_STROKE) else {
                g.skipped += 1;
                continue;
            };
            let attrs = ink_attrs(self, &sps, depth + 1);
            let (layout, pen) = match attrs {
                Some((l, p)) => (Some(l), p),
                None => (None, InkPen::default()),
            };
            let samples = match (sps.bytes(observed::ids::prop::INK_POINTS), layout) {
                (Some(b), Some(l)) => observed::ink::decode(b, &l),
                _ => None,
            };
            match samples {
                Some(points) => g.strokes.push(InkStroke { points, pen }),
                None => g.skipped += 1,
            }
        }
        g
    }

    /// The page: jcidPageManifestNode, jcidPageNode, the title, and the content
    /// ([MS-ONE] 2.1.10, 2.2.34, 2.2.47, 2.2.19, 2.1.16).
    pub fn page_content(&mut self, root: ExGuid, page: &mut Page) {
        let Some(manifest) = self.load_as(root, 0, jcid::PAGE_MANIFEST_NODE) else {
            return;
        };
        for pn in manifest.oids(prop::CONTENT_CHILD_NODES) {
            let Some(pps) = self.load_as(pn, 1, jcid::PAGE_NODE) else {
                continue;
            };
            page.modified = Self::unix_time32(&pps, prop::LAST_MODIFIED_TIME);
            page.author = self.wz(&pps, prop::AUTHOR);
            page.width = pps.f32(prop::PAGE_WIDTH);
            page.height = pps.f32(prop::PAGE_HEIGHT);
            if let (Some(t), Some(b), Some(l), Some(r)) = (
                pps.f32(prop::PAGE_MARGIN_TOP),
                pps.f32(prop::PAGE_MARGIN_BOTTOM),
                pps.f32(prop::PAGE_MARGIN_LEFT),
                pps.f32(prop::PAGE_MARGIN_RIGHT),
            ) {
                page.margins = Some([t, b, l, r]);
            }
            page.landscape = pps.bool(prop::PORTRAIT_PAGE) == Some(false);
            page.color = Self::color(&pps, observed::ids::prop::PAGE_COLOR);
            page.rules = Self::page_rules(&pps);
            page.conflict |= pps.bool(prop::IS_CONFLICT_PAGE).unwrap_or(false);
            if page.title.is_empty() {
                page.title = self
                    .wz(&pps, prop::CACHED_TITLE_STRING_FROM_PAGE)
                    .unwrap_or_default();
            }
            // StructureElementChildNodes: exactly one jcidTitleNode (2.2.64, 2.1.16).
            for tn in pps.oids(prop::STRUCTURE_ELEMENT_CHILD_NODES) {
                let Some(tps) = self.load_as(tn, 2, jcid::TITLE_NODE) else {
                    continue;
                };
                for on in tps.oids(prop::ELEMENT_CHILD_NODES) {
                    if let Some(ops) = self.load_as(on, 3, jcid::OUTLINE_NODE) {
                        let o = self.outline(&ops, 3);
                        page.title_outlines.push(o);
                    }
                }
            }
            for c in pps.oids(prop::ELEMENT_CHILD_NODES) {
                let Some((vo, cps)) = self.load_any(c, 2) else {
                    continue;
                };
                match vo.jcid & jcid::MASK {
                    jcid::OUTLINE_NODE => {
                        let o = self.outline(&cps, 2);
                        page.content.push(PageContent::Outline(o));
                    }
                    jcid::IMAGE_NODE => {
                        let i = self.image(&cps, 2);
                        if let Some((group, number)) = Self::printout_page_of(&cps) {
                            page.printout_pages.push(PrintoutPage {
                                content_index: page.content.len(),
                                group,
                                page: number,
                            });
                        }
                        page.content.push(PageContent::Image(i));
                    }
                    jcid::EMBEDDED_FILE_NODE => {
                        let f = self.embedded_file(&cps, 2);
                        page.content.push(PageContent::File(f));
                    }
                    observed::ids::jcid::INK_CONTAINER => {
                        let g = self.ink_group(&cps, 3);
                        page.content.push(PageContent::Ink(g));
                    }
                    other => self.unknown_object(other, vo.decl.offset),
                }
            }
        }
        if page.title.is_empty() {
            page.title = first_title_text(page);
        }
    }

    /// Page metadata: jcidPageMetaData or jcidConflictPageMetaData ([MS-ONE] 2.2.30, 2.2.35).
    pub fn page_metadata(&mut self, root: ExGuid, page: &mut Page) {
        let Some((vo, ps)) = self.load_any(root, 0) else {
            return;
        };
        let j = vo.jcid & jcid::MASK;
        if j == jcid::CONFLICT_PAGE_META_DATA {
            page.conflict = true;
        } else if j != jcid::PAGE_META_DATA {
            return;
        }
        if let Some(t) = self.wz(&ps, prop::CACHED_TITLE_STRING) {
            page.title = t;
        }
        page.level = ps
            .u32(prop::PAGE_LEVEL)
            .map(|l| l.clamp(1, 255) as u8)
            .unwrap_or(0);
        page.created = ps
            .u64(prop::TOPOLOGY_CREATION_TIME_STAMP)
            .map(filetime_to_unix);
        page.guid = ps
            .guid(prop::NOTEBOOK_MANAGEMENT_ENTITY_GUID)
            .map(|g| g.to_string());
        page.deleted = match ps.get(prop::IS_DELETED_GRAPH_SPACE_CONTENT) {
            Some(PropValue::Bool(b)) => *b,
            Some(PropValue::Bytes(b)) => b.iter().any(|x| *x != 0),
            Some(PropValue::U8(v)) => *v != 0,
            _ => false,
        };
    }

    /// The section: jcidSectionNode and jcidSectionMetaData ([MS-ONE] 2.1.14, 2.2.17, 2.2.31).
    pub fn section_head(&mut self, section: &mut Section) -> Vec<Vec<ExGuid>> {
        self.section_series(section)
            .into_iter()
            .map(|s| s.spaces)
            .collect()
    }

    /// The section head with, for each page series, the cached titles of the page metadata the
    /// series node repeats under MetaDataObjectsAboveGraphSpace (jcidPageSeriesNode, [MS-ONE]
    /// 2.2.18; CachedTitleString 2.2.62 of jcidPageMetaData 2.2.30; docs/onenote-write.md
    /// section 8 item 10). They name a page whose own object space cannot be read.
    fn section_series(&mut self, section: &mut Section) -> Vec<SeriesHead> {
        let mut series: Vec<SeriesHead> = Vec::new();
        if let Some(root) = self.view.roots.get(&ROLE_ACTIVE).copied() {
            if let Some(sps) = self.load_as(root, 0, jcid::SECTION_NODE) {
                section.created = sps
                    .u64(prop::TOPOLOGY_CREATION_TIME_STAMP)
                    .map(filetime_to_unix);
                for so in sps.oids(prop::ELEMENT_CHILD_NODES) {
                    if let Some(series_ps) = self.load_as(so, 1, jcid::PAGE_SERIES_NODE) {
                        let mut titles = Vec::new();
                        for mo in series_ps.oids(prop::META_DATA_OBJECTS_ABOVE_GRAPH_SPACE) {
                            if let Some(mps) = self.load_as(mo, 2, jcid::PAGE_META_DATA) {
                                titles.push(
                                    self.wz(&mps, prop::CACHED_TITLE_STRING).unwrap_or_default(),
                                );
                            }
                        }
                        series.push(SeriesHead {
                            spaces: series_ps.osids(prop::CHILD_GRAPH_SPACE_ELEMENT_NODES),
                            titles,
                        });
                    }
                }
            }
        }
        if let Some(meta) = self.view.roots.get(&2).copied() {
            if let Some(mps) = self.load_as(meta, 0, jcid::SECTION_META_DATA) {
                section.display_name = self.wz(&mps, prop::SECTION_DISPLAY_NAME);
                section.color = Self::color(&mps, observed::ids::prop::SECTION_COLOR);
            }
        }
        series
    }
}

/// One page series of the section head.
struct SeriesHead {
    /// ChildGraphSpaceElementNodes: the page object spaces, in order.
    spaces: Vec<ExGuid>,
    /// The cached titles of the series' page metadata objects, in order.
    titles: Vec<String>,
}

impl SeriesHead {
    /// The cached title for the page at `index` of the series: by position when the series
    /// has one metadata object per page; otherwise, for a series of one page, the first title
    /// that is not empty (OneNote's series of one page can hold two metadata objects with the
    /// same title, observed in docs/onenote-write.md section 30).
    fn title(&self, index: usize) -> Option<String> {
        let t = if self.titles.len() == self.spaces.len() {
            self.titles.get(index)
        } else if self.spaces.len() == 1 {
            self.titles.iter().find(|t| !t.trim().is_empty())
        } else {
            None
        };
        t.filter(|t| !t.trim().is_empty()).cloned()
    }
}

/// The pen width and height of the default pen, in hundredths of a millimeter (observed).
const INK_DEFAULT_SIZE: u32 = 100;

/// The attribute object of a stroke: the value stream layout and the pen look (observed,
/// section 13.2).
fn ink_attrs(w: &mut Walk<'_>, stroke: &PropSet, depth: usize) -> Option<(Vec<u8>, InkPen)> {
    use observed::ids::prop as ip;
    let a = stroke.oid(ip::INK_ATTRS)?;
    let aps = w.load_as(a, depth, observed::ids::jcid::INK_ATTRIBUTES)?;
    let layout = aps.bytes(ip::INK_LAYOUT).map(<[u8]>::to_vec)?;
    // The default size (100, which OneNote writes as the float 100.00002) reads as absent.
    let size = |id: u32| {
        aps.f32(id)
            .filter(|v| v.is_finite() && *v >= 0.0)
            .map(|v| v.round().min(100_000.0) as u32)
            .filter(|v| *v != INK_DEFAULT_SIZE)
    };
    let pen = InkPen {
        color: aps.u32(ip::INK_PEN_COLOR).and_then(colorref),
        width: size(ip::INK_PEN_WIDTH),
        height: size(ip::INK_PEN_HEIGHT),
        highlighter: aps.bool(ip::INK_PEN_HIGHLIGHTER).unwrap_or(false),
        tip: aps.u8(ip::INK_PEN_TIP),
        raster_op: aps.u8(ip::INK_PEN_RASTER_OP),
        transparency: aps.u8(ip::INK_PEN_TRANSPARENCY),
    };
    Some((layout, pen))
}

/// The first title text found: the title outline's text, as a plain string.
fn first_title_text(page: &Page) -> String {
    fn walk(children: &[OutlineChild], out: &mut String) {
        for c in children {
            match c {
                OutlineChild::Element(e) => {
                    for ct in &e.content {
                        if let ElementContent::Text(t) = ct {
                            if (e.is_title_text || t.is_title_text) && out.is_empty() {
                                out.push_str(&t.text);
                            }
                        }
                    }
                    walk(&e.children, out);
                }
                OutlineChild::Group(g) => walk(g, out),
            }
        }
    }
    let mut s = String::new();
    for o in &page.title_outlines {
        walk(&o.children, &mut s);
    }
    s
}

/// Picture format by signature ([MS-ONE] 2.2.36 lists DIB, EMF, JPEG, PNG, TIFF, WMF).
pub fn sniff_image(d: &[u8]) -> ImageFormat {
    if d.starts_with(&[0x89, b'P', b'N', b'G']) {
        ImageFormat::Png
    } else if d.starts_with(&[0xFF, 0xD8, 0xFF]) {
        ImageFormat::Jpeg
    } else if d.starts_with(b"GIF8") {
        ImageFormat::Gif
    } else if d.starts_with(b"BM") {
        ImageFormat::Bmp
    } else if d.starts_with(&[b'I', b'I', 0x2A, 0x00]) || d.starts_with(&[b'M', b'M', 0x00, 0x2A]) {
        ImageFormat::Tiff
    } else if d.starts_with(&[0xD7, 0xCD, 0xC6, 0x9A]) {
        ImageFormat::Wmf
    } else if d.get(40..44) == Some(b" EMF") {
        ImageFormat::Emf
    } else {
        ImageFormat::Unknown
    }
}

/// Read a whole section from an already parsed store.
pub fn read_section_from_store(
    store: &Store<'_>,
    files: &dyn Files,
    limits: &Limits,
    warnings: &mut Warnings,
) -> Result<Section> {
    let mut section = Section {
        guid: store.guid_file.to_string(),
        ..Section::default()
    };
    let mut ctr = Counters::default();
    let Some(root_space) = store.space(store.root_space) else {
        return Err(ReadError::new(
            ReadErrorKind::BadReference,
            0,
            "root object space is not declared",
        ));
    };
    if let Some(e) = &root_space.error {
        return Err(e.clone());
    }
    let mut head_warn = Warnings::new(limits.max_warnings);
    let Some(view) = root_space.active_view(limits, &mut head_warn) else {
        return Err(ReadError::new(
            ReadErrorKind::BadReference,
            0,
            "the root object space has no active revision",
        ));
    };
    if view.encrypted {
        return Err(ReadError::new(
            ReadErrorKind::Encrypted,
            0,
            "root object space",
        ));
    }
    let series = {
        let mut w = Walk::new(store, &view, files, limits, &mut head_warn, &mut ctr);
        w.section_series(&mut section)
    };
    section.warnings.extend(head_warn.finish());
    let mut page_count = 0usize;
    for head in &series {
        for (pi, osid) in head.spaces.iter().enumerate() {
            page_count += 1;
            if page_count > limits.max_object_spaces {
                warnings.push(WarnKind::LimitReached, 0, "page count limit reached");
                break;
            }
            let mut page = read_page(store, *osid, pi, files, limits, &mut ctr);
            // A page that could not be read keeps the title the section caches for it, so the
            // report names the page OneNote shows.
            if (page.unreadable.is_some() || page.encrypted) && page.title.trim().is_empty() {
                if let Some(t) = head.title(pi) {
                    page.title = t;
                }
            }
            section.pages.push(page);
        }
    }
    Ok(section)
}

fn read_page(
    store: &Store<'_>,
    osid: ExGuid,
    index_in_series: usize,
    files: &dyn Files,
    limits: &Limits,
    ctr: &mut Counters,
) -> Page {
    let mut page = Page {
        level: if index_in_series == 0 { 1 } else { 2 },
        ..Page::default()
    };
    let mut w = Warnings::new(limits.max_warnings);
    let Some(space) = store.space(osid) else {
        let e = ReadError::new(
            ReadErrorKind::BadReference,
            0,
            "page object space is not declared",
        );
        w.push(WarnKind::UnreadablePage, 0, e.to_string());
        page.unreadable = Some(e);
        page.warnings = w.finish();
        return page;
    };
    if let Some(e) = &space.error {
        w.push(WarnKind::UnreadablePage, e.offset, e.to_string());
        page.unreadable = Some(e.clone());
        page.warnings = w.finish();
        return page;
    }
    let Some(view) = space.active_view(limits, &mut w) else {
        // A page object space holds the page in the default context and its version history
        // in another context (observed in every OneNote sample). One that holds only other
        // contexts is a page OneNote listed but whose content is not in the file
        // (docs/onenote-write.md section 30): say so, rather than call the file damaged.
        let e = if space.has_other_contexts_only() {
            ReadError::new(
                ReadErrorKind::ContentMissing,
                0,
                "page object space (it holds only the page's version history)",
            )
            .with_hint("OneNote lists this page, but the file holds no content for it")
        } else {
            ReadError::new(
                ReadErrorKind::BadReference,
                0,
                "page object space has no active revision",
            )
        };
        w.push(WarnKind::UnreadablePage, 0, e.to_string());
        page.unreadable = Some(e);
        page.warnings = w.finish();
        return page;
    };
    if view.encrypted {
        page.encrypted = true;
        w.push(
            WarnKind::EncryptedSpace,
            0,
            "this page is password protected; unlock it in OneNote and import again",
        );
        page.warnings = w.finish();
        return page;
    }
    let level_default = page.level;
    {
        let mut walk = Walk::new(store, &view, files, limits, &mut w, ctr);
        if let Some(meta) = view.roots.get(&2).copied() {
            walk.page_metadata(meta, &mut page);
        }
        if page.level == 0 {
            page.level = level_default;
        }
        if let Some(content) = view.roots.get(&ROLE_ACTIVE).copied() {
            walk.page_content(content, &mut page);
        }
    }
    if page.level == 0 {
        page.level = level_default;
    }
    if page.deleted {
        w.push(
            WarnKind::DeletedPage,
            0,
            "the page is marked deleted (IsDeletedGraphSpaceContent) and is skipped by the import",
        );
    }
    if page.conflict {
        w.push(WarnKind::ConflictPage, 0, "the page is a conflict page");
    }
    page.warnings = w.finish();
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_conversions() {
        // 2010-01-01 00:00:00 UTC is 1262304000 Unix seconds.
        assert_eq!(filetime_to_unix(129_067_776_000_000_000), 1_262_304_000);
        assert_eq!(time32_to_unix(0), 315_532_800);
        assert_eq!(time32_to_unix(946_771_200), 1_262_304_000);
    }

    #[test]
    fn colorref_auto_and_rgb() {
        assert_eq!(colorref(0xFF00_0000), None);
        assert_eq!(colorref(0x00FF_8040), Some(Rgb(0x40, 0x80, 0xFF)));
    }

    #[test]
    fn windows_1252_high_range() {
        assert_eq!(cp1252(0x80), 0x20AC);
        assert_eq!(cp1252(0x41), 0x41);
        assert_eq!(cp1252(0xE9), 0xE9);
    }

    #[test]
    fn image_signatures() {
        assert_eq!(
            sniff_image(&[0x89, b'P', b'N', b'G', 0, 0]),
            ImageFormat::Png
        );
        assert_eq!(sniff_image(&[0xFF, 0xD8, 0xFF, 0xE0]), ImageFormat::Jpeg);
        assert_eq!(sniff_image(b"xx"), ImageFormat::Unknown);
    }
}
