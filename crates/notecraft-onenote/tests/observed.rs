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
