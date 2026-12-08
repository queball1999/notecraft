//! Reading sections: the revision store layout and the object model, from spec made inputs.
//! Which assertions must be re-checked against the real corpus is listed in tests/README.md.
#![allow(
    clippy::indexing_slicing,
    clippy::manual_is_multiple_of,
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used
)]

mod common;

use common::samples::*;
use common::*;
use notecraft_onenote::pid::{jcid, prop};
use notecraft_onenote::store::read_store;
use notecraft_onenote::tree::*;
use notecraft_onenote::{
    read_section, sniff, ExGuid, FileKind, Limits, NoFiles, ReadErrorKind, ReadOptions, WarnKind,
};

fn opts() -> ReadOptions {
    ReadOptions::default()
}

fn first_text(page: &Page) -> &RichText {
    for c in &page.content {
        if let PageContent::Outline(o) = c {
            for ch in &o.children {
                if let OutlineChild::Element(e) = ch {
                    for ct in &e.content {
                        if let ElementContent::Text(t) = ct {
                            return t;
                        }
                    }
                }
            }
        }
    }
    panic!("no text on page");
}

#[test]
fn example_section_of_ms_one_3_1() {
    let bytes = build_store(&example_section());
    assert_eq!(sniff(&bytes), FileKind::Section);
    let r = read_section(&bytes, &NoFiles, &opts()).unwrap();
    let s = &r.value;
    assert_eq!(s.display_name.as_deref(), Some("Example"));
    assert_eq!(s.pages.len(), 1);
    let p = &s.pages[0];
    assert_eq!(p.title, "Page Title");
    assert_eq!(p.level, 1);
    assert_eq!(p.created, Some(1_262_347_200)); // 2010-01-01 12:00:00 UTC
    assert_eq!(p.modified, Some(1_262_304_000)); // Time32 946771200 s after 1980
    assert_eq!(p.author.as_deref(), Some("Microsoft"));
    assert_eq!(p.width, Some(17.0));
    assert!(!p.deleted && !p.conflict && !p.encrypted);
    let t = first_text(p);
    assert_eq!(t.text, "Text with formatting");
    assert_eq!(t.style.as_deref(), Some("Normal"));
    let runs: Vec<(&str, bool)> = t
        .runs
        .iter()
        .map(|r| (r.text.as_str(), r.format.bold))
        .collect();
    assert_eq!(
        runs,
        vec![("Text ", false), ("with", true), (" formatting", false)]
    );
    assert_eq!(t.language, Some(0x0409));
    assert_eq!(p.title_outlines.len(), 1);
    // The outline position and width (half inches).
    let PageContent::Outline(o) = &p.content[0] else {
        panic!("not an outline")
    };
    assert_eq!(o.x, Some(1.0));
    assert_eq!(o.y, Some(2.4));
    assert_eq!(o.width, Some(6.0));
    assert!(p.unreadable.is_none());
}

/// A null reference (CompactID 0) in a revision whose global identification table has an
/// entry at index 0, as a page NoteCraft wrote and OneNote then edited has (hand check on
/// 662690f, docs/onenote-write.md section 29): it refers to no object, so it is skipped
/// without a DanglingObjectReference warning, and the paragraphs around it are read.
#[test]
fn a_null_reference_with_a_table_entry_at_index_0_is_no_object() {
    let page = page_space(
        3,
        "Null ref",
        1,
        false,
        &|ids, objs| {
            let normal = o(3, 4);
            let f = (o(3, 6), o(3, 7));
            let a = text_paragraph(ids, 3, "Before", normal, f, objs);
            let b = text_paragraph(ids, 3, "After", normal, f, objs);
            vec![a, ExGuid::NULL, b, ExGuid::NULL]
        },
        Vec::new(),
    );
    let bytes = build_store_gid_from_zero(&section_spec("Nulls", vec![(3, 1, page)], 0));
    let r = read_section(&bytes, &NoFiles, &opts()).unwrap();
    let dangling: Vec<_> = r
        .warnings
        .iter()
        .chain(r.value.warnings.iter())
        .chain(r.value.pages.iter().flat_map(|p| p.warnings.iter()))
        .filter(|w| w.kind == WarnKind::DanglingObjectReference)
        .collect();
    assert!(dangling.is_empty(), "{dangling:?}");
    let p = &r.value.pages[0];
    let PageContent::Outline(out) = &p.content[0] else {
        panic!("not an outline")
    };
    assert_eq!(out.children.len(), 2);
}

#[test]
fn reading_twice_is_identical() {
    let bytes = build_store(&example_section());
    let a = read_section(&bytes, &NoFiles, &opts()).unwrap();
    let b = read_section(&bytes, &NoFiles, &opts()).unwrap();
    assert_eq!(a, b);
}

#[test]
fn pages_series_levels_and_order() {
    let spec = section_spec(
        "Levels",
        vec![
            (0x30, 1, example_page(0x30, "One", 1)),
            (0x31, 2, example_page(0x31, "Two sub", 2)),
            (0x32, 1, example_page(0x32, "Three", 1)),
        ],
        2,
    );
    let r = read_section(&build_store(&spec), &NoFiles, &opts()).unwrap();
    let titles: Vec<(&str, u8)> = r
        .value
        .pages
        .iter()
        .map(|p| (p.title.as_str(), p.level))
        .collect();
    assert_eq!(titles, vec![("One", 1), ("Two sub", 2), ("Three", 1)]);
}

#[test]
fn deleted_pages_are_marked_and_reported() {
    let del = page_space(
        0x31,
        "Gone",
        1,
        true,
        &|ids, objs| {
            let normal = eg(0x31, 4);
            vec![text_paragraph(
                ids,
                0x31,
                "x",
                normal,
                (eg(0x31, 6), eg(0x31, 7)),
                objs,
            )]
        },
        Vec::new(),
    );
    let spec = section_spec(
        "S",
        vec![(0x30, 1, example_page(0x30, "Kept", 1)), (0x31, 1, del)],
        2,
    );
    let r = read_section(&build_store(&spec), &NoFiles, &opts()).unwrap();
    assert_eq!(r.value.pages.len(), 2);
    assert!(!r.value.pages[0].deleted);
    let gone = &r.value.pages[1];
    assert!(gone.deleted);
    assert!(gone
        .warnings
        .iter()
        .any(|w| w.kind == WarnKind::DeletedPage));
}

/// Content types of docs/onenote-import.md section 5, one page.
fn rich_page(space: u8) -> SpaceSpec {
    page_space(
        space,
        "Rich",
        1,
        false,
        &|ids, objs| {
            let sp = space;
            let next = |ids: &mut u32| {
                *ids += 1;
                eg(sp, 100 + *ids)
            };
            let normal = eg(sp, 4);
            let f1 = eg(sp, 6);
            let mut oes = Vec::new();
            // A tagged to do paragraph, a bullet, and a numbered item.
            let tagdef = next(ids);
            objs.push(Obj::prop(
                tagdef,
                jcid::NOTE_TAG_SHARED_DEFINITION,
                vec![
                    (prop::NOTE_TAG_LABEL, V::Wz("To Do".into())),
                    (prop::NOTE_TAG_SHAPE, V::U16(1)),
                    (prop::ACTION_ITEM_TYPE, V::U16(3)),
                    (prop::NOTE_TAG_TEXT_COLOR, V::U32(0x0000_00FF)),
                ],
            ));
            let rt = next(ids);
            let oe = next(ids);
            objs.push(Obj::prop(
                rt,
                jcid::RICH_TEXT_OE_NODE,
                vec![
                    (prop::TEXT_RUN_FORMATTING, V::Oids(vec![f1])),
                    (prop::PARAGRAPH_STYLE, V::Oid(normal)),
                    (
                        prop::RICH_EDIT_TEXT_UNICODE,
                        V::Wz("Buy milk \u{20AC}".into()),
                    ),
                    (
                        prop::NOTE_TAG_STATES,
                        V::Array(vec![vec![
                            (prop::NOTE_TAG_DEFINITION_OID, V::Oid(tagdef)),
                            (prop::NOTE_TAG_CREATED, V::U32(946_771_200)),
                            (prop::NOTE_TAG_COMPLETED, V::U32(946_771_300)),
                            (prop::ACTION_ITEM_STATUS, V::U16(1)),
                        ]]),
                    ),
                ],
            ));
            let bullet = next(ids);
            objs.push(Obj::prop(
                bullet,
                jcid::NUMBER_LIST_NODE,
                vec![
                    (prop::LIST_FONT, V::Wz("Symbol".into())),
                    (
                        prop::NUMBER_LIST_FORMAT,
                        V::Bytes(
                            [1u16, 0x2022]
                                .iter()
                                .flat_map(|u| u.to_le_bytes())
                                .collect(),
                        ),
                    ),
                ],
            ));
            objs.push(Obj::prop(
                oe,
                jcid::OUTLINE_ELEMENT_NODE,
                vec![
                    (prop::CONTENT_CHILD_NODES, V::Oids(vec![rt])),
                    (prop::LIST_NODES, V::Oids(vec![bullet])),
                    (prop::OUTLINE_ELEMENT_CHILD_LEVEL, V::U8(1)),
                ],
            ));
            oes.push(oe);
            // A numbered item with a hyperlink run.
            let link_fmt = next(ids);
            objs.push(Obj::prop(
                link_fmt,
                jcid::PARAGRAPH_STYLE_OBJECT,
                vec![
                    (prop::HYPERLINK, V::Bool(true)),
                    (prop::UNDERLINE, V::Bool(true)),
                    (prop::FONT_COLOR, V::U32(0x00FF_0000)),
                ],
            ));
            let rt2 = next(ids);
            let oe2 = next(ids);
            let num = next(ids);
            objs.push(Obj::prop(
                rt2,
                jcid::RICH_TEXT_OE_NODE,
                vec![
                    (prop::TEXT_RUN_FORMATTING, V::Oids(vec![link_fmt])),
                    (prop::PARAGRAPH_STYLE, V::Oid(normal)),
                    (prop::RICH_EDIT_TEXT_UNICODE, V::Wz("a link".into())),
                ],
            ));
            objs.push(Obj::prop(
                num,
                jcid::NUMBER_LIST_NODE,
                vec![
                    (prop::FONT, V::Wz("Calibri".into())),
                    (prop::LIST_RESTART, V::U32(3)),
                    (
                        prop::NUMBER_LIST_FORMAT,
                        V::Bytes(
                            [3u16, 0xFFFD, 0, u16::from(b'.')]
                                .iter()
                                .flat_map(|u| u.to_le_bytes())
                                .collect(),
                        ),
                    ),
                ],
            ));
            objs.push(Obj::prop(
                oe2,
                jcid::OUTLINE_ELEMENT_NODE,
                vec![
                    (prop::CONTENT_CHILD_NODES, V::Oids(vec![rt2])),
                    (prop::LIST_NODES, V::Oids(vec![num])),
                ],
            ));
            oes.push(oe2);
            // A 2 x 2 table with shading and widths.
            let mut cells = Vec::new();
            for (r, c) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                let crt = next(ids);
                let coe = next(ids);
                let cell = next(ids);
                objs.push(Obj::prop(
                    crt,
                    jcid::RICH_TEXT_OE_NODE,
                    vec![
                        (prop::TEXT_RUN_FORMATTING, V::Oids(vec![f1])),
                        (prop::PARAGRAPH_STYLE, V::Oid(normal)),
                        (prop::RICH_EDIT_TEXT_UNICODE, V::Wz(format!("r{r}c{c}"))),
                    ],
                ));
                objs.push(Obj::prop(
                    coe,
                    jcid::OUTLINE_ELEMENT_NODE,
                    vec![(prop::CONTENT_CHILD_NODES, V::Oids(vec![crt]))],
                ));
                let mut cp = vec![(prop::ELEMENT_CHILD_NODES, V::Oids(vec![coe]))];
                if (r, c) == (0, 1) {
                    cp.push((prop::CELL_SHADING_COLOR, V::U32(0x0000_FF00)));
                }
                objs.push(Obj::prop(cell, jcid::TABLE_CELL_NODE, cp));
                cells.push(cell);
            }
            let row1 = next(ids);
            let row2 = next(ids);
            objs.push(Obj::prop(
                row1,
                jcid::TABLE_ROW_NODE,
                vec![(prop::ELEMENT_CHILD_NODES, V::Oids(cells[..2].to_vec()))],
            ));
            objs.push(Obj::prop(
                row2,
                jcid::TABLE_ROW_NODE,
                vec![(prop::ELEMENT_CHILD_NODES, V::Oids(cells[2..].to_vec()))],
            ));
            let table = next(ids);
            let toe = next(ids);
            let mut widths = vec![2u8];
            widths.extend_from_slice(&3.0f32.to_le_bytes());
            widths.extend_from_slice(&1.5f32.to_le_bytes());
            objs.push(Obj::prop(
                table,
                jcid::TABLE_NODE,
                vec![
                    (prop::ROW_COUNT, V::U32(2)),
                    (prop::COLUMN_COUNT, V::U32(2)),
                    (prop::TABLE_BORDERS_VISIBLE, V::Bool(false)),
                    (prop::TABLE_COLUMN_WIDTHS, V::Bytes(widths)),
                    (prop::ELEMENT_CHILD_NODES, V::Oids(vec![row1, row2])),
                    // A property the specification does not list (for example merged cells).
                    (0x3FFE, V::U32(1)),
                ],
            ));
            objs.push(Obj::prop(
                toe,
                jcid::OUTLINE_ELEMENT_NODE,
                vec![(prop::CONTENT_CHILD_NODES, V::Oids(vec![table]))],
            ));
            oes.push(toe);
            // Picture (file data store), with alt text, and an embedded file in the onefiles folder.
            let pic = next(ids);
            let pic_data = eg(sp, 200);
            let img = next(ids);
            let ioe = next(ids);
            objs.push(Obj::File {
                oid: pic_data,
                jcid: 0x0008_0039,
                reference: format!("<ifndf>{}", guid(0x77)),
                extension: ".png".into(),
                bytes: Some(PNG.to_vec()),
            });
            let _ = pic;
            objs.push(Obj::prop(
                img,
                jcid::IMAGE_NODE,
                vec![
                    (prop::PICTURE_CONTAINER, V::Oid(pic_data)),
                    (prop::IMAGE_ALT_TEXT, V::Wz("a tiny picture".into())),
                    (prop::PICTURE_WIDTH, V::F32(2.0)),
                    (prop::PICTURE_HEIGHT, V::F32(1.0)),
                ],
            ));
            objs.push(Obj::prop(
                ioe,
                jcid::OUTLINE_ELEMENT_NODE,
                vec![(prop::CONTENT_CHILD_NODES, V::Oids(vec![img]))],
            ));
            oes.push(ioe);
            let file_data = eg(sp, 201);
            let file = next(ids);
            let foe = next(ids);
            objs.push(Obj::File {
                oid: file_data,
                jcid: 0x0008_0036,
                reference: "<file>{00000000-0000-0000-0000-0000000000AA}.onebin".into(),
                extension: ".txt".into(),
                bytes: Some(b"attached".to_vec()),
            });
            objs.push(Obj::prop(
                file,
                jcid::EMBEDDED_FILE_NODE,
                vec![
                    (prop::EMBEDDED_FILE_CONTAINER, V::Oid(file_data)),
                    (prop::EMBEDDED_FILE_NAME, V::Wz("note.txt".into())),
                    (prop::SOURCE_FILEPATH, V::Wz("C:\\tmp\\note.txt".into())),
                ],
            ));
            objs.push(Obj::prop(
                foe,
                jcid::OUTLINE_ELEMENT_NODE,
                vec![(prop::CONTENT_CHILD_NODES, V::Oids(vec![file]))],
            ));
            oes.push(foe);
            // An object whose JCID the specification does not list (ink or a shape).
            let ink = next(ids);
            let ioe2 = next(ids);
            objs.push(Obj::prop(ink, 0x0006_0099, vec![(0x3FF0, V::U32(7))]));
            objs.push(Obj::prop(
                ioe2,
                jcid::OUTLINE_ELEMENT_NODE,
                vec![(prop::CONTENT_CHILD_NODES, V::Oids(vec![ink]))],
            ));
            oes.push(ioe2);
            oes
        },
        vec![(0x3FFD, V::U32(5))],
    )
}

const PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0, b'I', b'E', b'N', b'D',
];

fn rich_spec(packaged_files: bool) -> StoreSpec {
    let mut spec = section_spec("Rich", vec![(0x30, 1, rich_page(0x30))], 1);
    if !packaged_files {
        spec.file_data.push((guid(0x77), PNG.to_vec()));
    }
    spec
}

fn element_contents(page: &Page) -> Vec<&ElementContent> {
    fn walk<'a>(children: &'a [OutlineChild], out: &mut Vec<&'a ElementContent>) {
        for c in children {
            match c {
                OutlineChild::Element(e) => {
                    out.extend(e.content.iter());
                    walk(&e.children, out);
                }
                OutlineChild::Group(g) => walk(g, out),
            }
        }
    }
    let mut out = Vec::new();
    for c in &page.content {
        if let PageContent::Outline(o) = c {
            walk(&o.children, &mut out);
        }
    }
    out
}

fn onefiles(name: &str) -> Option<Vec<u8>> {
    (name == "{00000000-0000-0000-0000-0000000000AA}.onebin").then(|| b"attached".to_vec())
}

#[test]
fn rich_content_types() {
    let bytes = build_store(&rich_spec(false));
    let r = read_section(&bytes, &onefiles, &opts()).unwrap();
    let page = &r.value.pages[0];
    let items = element_contents(page);
    // Tagged text, with a euro sign from RichEditTextUnicode.
    let ElementContent::Text(t) = items[0] else {
        panic!("not text")
    };
    assert_eq!(t.text, "Buy milk \u{20AC}");
    assert_eq!(t.tags.len(), 1);
    let tag = &t.tags[0];
    assert_eq!(tag.label.as_deref(), Some("To Do"));
    assert_eq!(tag.shape, 1);
    assert_eq!(tag.action_item_type, 3);
    assert!(tag.checkable && tag.completed && !tag.task);
    assert_eq!(tag.text_color, Some(Rgb(255, 0, 0)));
    // The link run: the flag is kept, the target is reported dropped.
    let ElementContent::Text(link) = items[1] else {
        panic!("not text")
    };
    assert!(link.runs[0].format.hyperlink);
    assert!(link.runs[0].format.underline);
    assert_eq!(link.runs[0].format.color, Some(Rgb(0, 0, 255)));
    assert!(page
        .warnings
        .iter()
        .any(|w| w.kind == WarnKind::LinkTargetDropped));
}

#[test]
fn table_images_files_and_unknown_content() {
    let bytes = build_store(&rich_spec(false));
    let r = read_section(&bytes, &onefiles, &opts()).unwrap();
    let page = &r.value.pages[0];
    let all = element_contents(page);
    let table = all
        .iter()
        .find_map(|c| {
            if let ElementContent::Table(t) = c {
                Some(t)
            } else {
                None
            }
        })
        .unwrap();
    assert_eq!((table.rows, table.columns), (2, 2));
    assert_eq!(table.column_widths, vec![3.0, 1.5]);
    assert!(!table.borders_visible);
    assert_eq!(table.cells.len(), 2);
    assert_eq!(table.cells[0][1].shading, Some(Rgb(0, 255, 0)));
    let ElementContent::Image(img) = all
        .iter()
        .find(|c| matches!(c, ElementContent::Image(_)))
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(img.alt_text.as_deref(), Some("a tiny picture"));
    assert_eq!(img.format, ImageFormat::Png);
    assert_eq!(img.data.as_deref().map(|d| d.len()), Some(PNG.len()));
    assert_eq!((img.width, img.height), (Some(2.0), Some(1.0)));
    let ElementContent::File(f) = all
        .iter()
        .find(|c| matches!(c, ElementContent::File(_)))
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(f.name.as_deref(), Some("note.txt"));
    assert_eq!(f.extension.as_deref(), Some(".txt"));
    assert_eq!(
        f.data.as_deref().map(|d| d.as_slice()),
        Some(&b"attached"[..])
    );
    // Warnings: an unknown JCID (ink or shapes) is "not readable"; unknown properties on the
    // page and the table are listed as unknown properties only. Real files carry unlisted
    // properties on every page, so they are no proof that anything was lost.
    let kinds: Vec<WarnKind> = page.warnings.iter().map(|w| w.kind).collect();
    assert!(kinds.contains(&WarnKind::UnknownObject));
    assert!(kinds.contains(&WarnKind::NotReadable));
    let details: String = page.warnings.iter().map(|w| w.detail.clone()).collect();
    assert!(!details.contains("page color, rule lines"), "{details}");
    assert!(!details.contains("merged cells"), "{details}");
    // The unknown properties are also listed once for the whole read.
    assert!(r
        .value
        .pages
        .iter()
        .flat_map(|p| p.warnings.iter())
        .any(|w| w.kind == WarnKind::UnknownProperty));
}

#[test]
fn missing_onefiles_data_is_a_warning() {
    let bytes = build_store(&rich_spec(false));
    let r = read_section(&bytes, &NoFiles, &opts()).unwrap();
    let page = &r.value.pages[0];
    assert!(page
        .warnings
        .iter()
        .any(|w| w.kind == WarnKind::MissingFileData));
    let all = element_contents(page);
    let f = all
        .iter()
        .find_map(|c| {
            if let ElementContent::File(f) = c {
                Some(f)
            } else {
                None
            }
        })
        .unwrap();
    assert!(f.data.is_none());
    assert_eq!(f.name.as_deref(), Some("note.txt"));
}

#[test]
fn transaction_log_limits_the_nodes_read() {
    // Built with one transaction holding every list: all pages read. Cut the committed count of
    // the root list to hide the root object space reference.
    let spec = example_section();
    let mut bytes = build_store(&spec);
    let w = &mut notecraft_onenote::error::Warnings::new(10);
    let store = read_store(&bytes, &Limits::default(), w).unwrap();
    assert_eq!(store.spaces.len(), 2);
    // Find the transaction log entry of the root list (the last list written, id 0x10 + n) and
    // reduce its count so the file node list ends before the ObjectSpaceManifestRootFND.
    let header = notecraft_onenote::header::parse_header(&bytes, w).unwrap();
    let log_at = header.fcr_transaction_log.stp as usize;
    let table_len = header.fcr_transaction_log.cb as usize - 12;
    let mut off = log_at;
    let mut last_entry = None;
    while off + 8 <= log_at + table_len {
        let id = u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap());
        if id == 1 {
            break;
        }
        last_entry = Some(off);
        off += 8;
    }
    let e = last_entry.unwrap();
    let count = u32::from_le_bytes(bytes[e + 4..e + 8].try_into().unwrap());
    assert!(count >= 3);
    bytes[e + 4..e + 8].copy_from_slice(&1u32.to_le_bytes());
    // The root list now has one node and no ObjectSpaceManifestRootFND.
    let err = read_section(&bytes, &NoFiles, &opts()).unwrap_err();
    assert_eq!(err.kind, ReadErrorKind::BadReference);
}

#[test]
fn encrypted_section_is_reported() {
    let mut spec = example_section();
    spec.spaces[0].revs[0].encrypted = true;
    let err = read_section(&build_store(&spec), &NoFiles, &opts()).unwrap_err();
    assert_eq!(err.kind, ReadErrorKind::Encrypted);
}

#[test]
fn encrypted_page_is_reported_and_other_pages_read() {
    let mut spec = section_spec(
        "S",
        vec![
            (0x30, 1, example_page(0x30, "Open", 1)),
            (0x31, 1, example_page(0x31, "Locked", 1)),
        ],
        2,
    );
    spec.spaces[2].revs[0].encrypted = true;
    let r = read_section(&build_store(&spec), &NoFiles, &opts()).unwrap();
    assert_eq!(r.value.pages[0].title, "Open");
    assert!(r.value.pages[1].encrypted);
    assert!(r.value.pages[1]
        .warnings
        .iter()
        .any(|w| w.kind == WarnKind::EncryptedSpace));
}

#[test]
fn revisions_with_dependency_keep_earlier_objects() {
    // A second revision that depends on the first and replaces only the page title text.
    let mut spec = example_section();
    let page_idx = 1;
    let base = spec.spaces[page_idx].revs[0].clone();
    let new_meta = Obj::prop(
        eg(0x30, 3),
        jcid::PAGE_META_DATA,
        vec![
            (prop::CACHED_TITLE_STRING, V::Wz("Renamed".into())),
            (prop::PAGE_LEVEL, V::U32(1)),
        ],
    );
    let mut rev2 = RevSpec::new(eg(0x30, 0x72), base.roots.clone(), vec![new_meta]);
    rev2.dependent = base.rid;
    spec.spaces[page_idx].revs.push(rev2);
    let r = read_section(&build_store(&spec), &NoFiles, &opts()).unwrap();
    let p = &r.value.pages[0];
    assert_eq!(p.title, "Renamed");
    // Objects of the first revision are still there.
    assert_eq!(first_text(p).text, "Text with formatting");
}

#[test]
fn spec_made_file_has_expected_header_facts() {
    let bytes = build_store(&example_section());
    let mut w = notecraft_onenote::error::Warnings::new(10);
    let h = notecraft_onenote::header::parse_header(&bytes, &mut w).unwrap();
    assert!(!h.is_toc);
    assert_eq!(h.ffv_last, 0x2A);
    assert_eq!(h.transactions_in_log, 1);
    assert_eq!(h.expected_file_length, bytes.len() as u64);
    assert!(w.is_empty(), "{:?}", w.finish());
}

#[test]
fn toc_reads_entries_in_order() {
    let toc = toc_spec(&["A.one", "B.one"]);
    assert!(sniff(&build_store(&toc)) == FileKind::TableOfContents);
    let r = notecraft_onenote::read_toc(&build_store(&toc), &opts()).unwrap();
    let names: Vec<&str> = r
        .value
        .sections
        .iter()
        .map(|s| s.file_name.as_str())
        .collect();
    assert_eq!(names, vec!["A.one", "B.one"]);
    assert_eq!(r.value.sections[0].guid, guid(0x60).to_string());
    assert_eq!(r.value.enable_history, Some(true));
    assert!(r
        .warnings
        .iter()
        .any(|w| w.kind == WarnKind::UnknownProperty));
}

#[test]
fn wrong_kind_of_file_is_a_clear_error() {
    let toc = build_store(&toc_spec(&["A.one"]));
    let e = read_section(&toc, &NoFiles, &opts()).unwrap_err();
    assert_eq!(e.kind, ReadErrorKind::UnknownFileType);
    let e = read_section(
        b"just some text, long enough to have a first 64 bytes of it........",
        &NoFiles,
        &opts(),
    )
    .unwrap_err();
    assert_eq!(e.kind, ReadErrorKind::NotARevisionStore);
    assert!(e.hint.is_some());
}
