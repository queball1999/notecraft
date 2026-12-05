//! Observed structures (docs/onenote-import.md section 13) read from synthetic inputs.
#![allow(
    clippy::indexing_slicing,
    clippy::manual_is_multiple_of,
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used
)]

mod common;

use common::observed::*;
use common::samples::*;
use common::*;
use notecraft_onenote::tree::*;
use notecraft_onenote::{read_section, NoFiles, ReadOptions};

fn read(pages: Vec<SpaceSpec>) -> Section {
    let list = pages
        .into_iter()
        .enumerate()
        .map(|(i, p)| (0x30 + i as u8, 1, p))
        .collect();
    let bytes = build_store(&section_spec("S", list, 1));
    read_section(&bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value
}

fn ink(page: &Page) -> Vec<&InkGroup> {
    page.content
        .iter()
        .filter_map(|c| match c {
            PageContent::Ink(g) => Some(g),
            _ => None,
        })
        .collect()
}

#[test]
fn ink_strokes_decode_with_pressure() {
    let strokes = vec![
        vec![
            vec![100, 150, 140],
            vec![200, 200, 260],
            vec![1000, 900, 800],
        ],
        vec![vec![5, 6], vec![7, 8]],
    ];
    let s = read(vec![ink_page(0x30, "Ink", &strokes, Vec::new())]);
    let groups = ink(&s.pages[0]);
    assert_eq!(groups.len(), 1);
    let g = groups[0];
    assert_eq!((g.strokes.len(), g.skipped), (2, 0));
    let p = &g.strokes[0].points;
    assert_eq!((p[0].x, p[1].x, p[2].x), (100, 150, 140));
    assert_eq!((p[2].y, p[2].pressure), (260, Some(800)));
    assert_eq!(g.strokes[1].points[0].pressure, None);
    assert!(s.pages[0]
        .warnings
        .iter()
        .all(|w| w.kind != notecraft_onenote::WarnKind::UnknownObject));
}

#[test]
fn a_stroke_with_a_bad_blob_is_counted_not_fatal() {
    let mut page = ink_page(0x30, "Ink", &[vec![vec![1, 2], vec![3, 4]]], Vec::new());
    for o in &mut page.revs[0].objects {
        if let Obj::Prop { props, .. } = o {
            for (id, v) in props.iter_mut() {
                if *id == notecraft_onenote::observed::ids::prop::INK_POINTS {
                    *v = V::Bytes(vec![0xFF; 40]);
                }
            }
        }
    }
    let s = read(vec![page]);
    let g = ink(&s.pages[0])[0].clone();
    assert_eq!((g.strokes.len(), g.skipped), (0, 1));
}

#[test]
fn page_color_and_rules_are_read() {
    let mut extra = vec![page_color(0xFE, 0xF8, 0xE6)];
    extra.extend(page_rules(2, 0xFFCA_EBFD));
    let s = read(vec![ink_page(0x30, "Style", &[], extra)]);
    let p = &s.pages[0];
    assert_eq!(p.color, Some(Rgb(0xFE, 0xF8, 0xE6)));
    let r = p.rules.as_ref().unwrap();
    assert_eq!(r.preset, 2);
    assert_eq!(r.sets[0].color, Some([0xCA, 0xEB, 0xFD, 0xFF]));
}

#[test]
fn text_links_come_from_the_field_code() {
    use notecraft_onenote::pid::{jcid, prop};
    let page = page_space(
        0x30,
        "Links",
        1,
        false,
        &|ids, objs| {
            let sp = 0x30u8;
            let fmt = eg(sp, 6);
            *ids += 1;
            let rt = eg(sp, *ids);
            *ids += 1;
            let oe = eg(sp, *ids);
            let text = linked_text("https://example.org/a", "shown");
            objs.push(Obj::prop(
                rt,
                jcid::RICH_TEXT_OE_NODE,
                vec![
                    (prop::TEXT_RUN_FORMATTING, V::Oids(vec![fmt])),
                    (
                        prop::RICH_EDIT_TEXT_UNICODE,
                        V::Bytes(text.encode_utf16().flat_map(u16::to_le_bytes).collect()),
                    ),
                ],
            ));
            objs.push(Obj::prop(
                oe,
                jcid::OUTLINE_ELEMENT_NODE,
                vec![(prop::CONTENT_CHILD_NODES, V::Oids(vec![rt]))],
            ));
            vec![oe]
        },
        Vec::new(),
    );
    let s = read(vec![page]);
    let mut found = None;
    for c in &s.pages[0].content {
        if let PageContent::Outline(o) = c {
            if let OutlineChild::Element(e) = &o.children[0] {
                if let ElementContent::Text(t) = &e.content[0] {
                    found = Some(t.clone());
                }
            }
        }
    }
    let t = found.unwrap();
    assert_eq!(t.text, "shown");
    assert_eq!(t.runs[0].text, "shown");
    assert_eq!(
        t.runs[0].format.link.as_deref(),
        Some("https://example.org/a")
    );
}

/// A page with one outline element whose single content child `make` builds.
fn one_content_page(
    make: &dyn Fn(&mut u32, &mut Vec<Obj>, u8) -> notecraft_onenote::guid::ExGuid,
) -> SpaceSpec {
    page_space(
        0x30,
        "Content",
        1,
        false,
        &|ids, objs| {
            let sp = 0x30u8;
            let child = make(ids, objs, sp);
            *ids += 1;
            let oe = eg(sp, 100 + *ids);
            objs.push(Obj::prop(
                oe,
                notecraft_onenote::pid::jcid::OUTLINE_ELEMENT_NODE,
                vec![(
                    notecraft_onenote::pid::prop::CONTENT_CHILD_NODES,
                    V::Oids(vec![child]),
                )],
            ));
            vec![oe]
        },
        Vec::new(),
    )
}

fn first_element(page: &Page) -> &OutlineElement {
    for c in &page.content {
        if let PageContent::Outline(o) = c {
            if let Some(OutlineChild::Element(e)) = o.children.first() {
                return e;
            }
        }
    }
    panic!("no element");
}

#[test]
fn table_cell_merges_are_read_beside_the_table() {
    use notecraft_onenote::observed::ids::prop as oprop;
    use notecraft_onenote::pid::{jcid, prop};
    let page = one_content_page(&|ids, objs, sp| {
        let mut cells = Vec::new();
        for c in 0..2u32 {
            *ids += 1;
            let cell = eg(sp, 100 + *ids);
            let mut props = Vec::new();
            if c == 0 {
                props.push((oprop::CELL_MERGE_ACROSS, V::U32(2)));
            }
            if c == 1 {
                props.push((oprop::CELL_MERGE_ACROSS, V::U32(0)));
                props.push((oprop::CELL_MERGE_DOWN, V::U32(3)));
            }
            objs.push(Obj::prop(cell, jcid::TABLE_CELL_NODE, props));
            cells.push(cell);
        }
        *ids += 1;
        let row = eg(sp, 100 + *ids);
        objs.push(Obj::prop(
            row,
            jcid::TABLE_ROW_NODE,
            vec![(prop::ELEMENT_CHILD_NODES, V::Oids(cells))],
        ));
        *ids += 1;
        let table = eg(sp, 100 + *ids);
        objs.push(Obj::prop(
            table,
            jcid::TABLE_NODE,
            vec![
                (prop::ROW_COUNT, V::U32(1)),
                (prop::COLUMN_COUNT, V::U32(2)),
                (prop::ELEMENT_CHILD_NODES, V::Oids(vec![row])),
            ],
        ));
        table
    });
    let s = read(vec![page]);
    let e = first_element(&s.pages[0]);
    assert!(matches!(e.content[0], ElementContent::Table(_)));
    let m = &e.table_merges;
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].content_index, 0);
    assert_eq!(m[0].cells.len(), 2);
    let (a, b) = (&m[0].cells[0], &m[0].cells[1]);
    assert_eq!((a.row, a.column, a.across, a.down), (0, 0, Some(2), None));
    assert_eq!(
        (b.row, b.column, b.across, b.down),
        (0, 1, Some(0), Some(3))
    );
}

#[test]
fn a_math_array_is_read_per_run() {
    use notecraft_onenote::observed::ids::prop as oprop;
    use notecraft_onenote::pid::{jcid, prop};
    let page = one_content_page(&|ids, objs, sp| {
        *ids += 1;
        let rt = eg(sp, 100 + *ids);
        let f = eg(sp, 6);
        let text: Vec<u16> = "a\u{FDD0}b".encode_utf16().collect();
        let bytes: Vec<u8> = text.iter().flat_map(|u| u.to_le_bytes()).collect();
        objs.push(Obj::prop(
            rt,
            jcid::RICH_TEXT_OE_NODE,
            vec![
                (prop::TEXT_RUN_FORMATTING, V::Oids(vec![f, f])),
                (prop::TEXT_RUN_INDEX, V::Bytes(vec![1, 0, 0, 0])),
                (prop::RICH_EDIT_TEXT_UNICODE, V::Bytes(bytes)),
                (
                    oprop::MATH_NODES,
                    V::Array(vec![
                        vec![(oprop::MATH_KIND, V::U32(0x9000_0000))],
                        vec![
                            (oprop::MATH_KIND, V::U32(0x1F)),
                            (oprop::MATH_ARGS, V::U32(2)),
                            (oprop::MATH_CHAR, V::U16(0x5E)),
                        ],
                    ]),
                ),
            ],
        ));
        rt
    });
    let s = read(vec![page]);
    let e = first_element(&s.pages[0]);
    let ElementContent::Text(t) = &e.content[0] else {
        panic!("not text")
    };
    assert_eq!(t.runs.len(), t.math.len());
    assert_eq!(t.math[0].kind, 0x9000_0000);
    assert_eq!(
        (t.math[1].kind, t.math[1].args, t.math[1].ch),
        (0x1F, Some(2), Some(0x5E))
    );
}

#[test]
fn a_printout_group_on_a_file_is_read_as_hex() {
    use notecraft_onenote::observed::ids::prop as oprop;
    use notecraft_onenote::pid::{jcid, prop};
    let page = one_content_page(&|ids, objs, sp| {
        *ids += 1;
        let file = eg(sp, 100 + *ids);
        let group: Vec<u8> = (0u8..16).collect();
        objs.push(Obj::prop(
            file,
            jcid::EMBEDDED_FILE_NODE,
            vec![
                (prop::EMBEDDED_FILE_NAME, V::Wz("p.pdf".into())),
                (oprop::PRINTOUT_GROUP, V::Bytes(group)),
            ],
        ));
        file
    });
    let s = read(vec![page]);
    let e = first_element(&s.pages[0]);
    let ElementContent::File(f) = &e.content[0] else {
        panic!("not a file")
    };
    assert_eq!(
        f.printout_group.as_deref(),
        Some("000102030405060708090a0b0c0d0e0f")
    );
}
