//! The packaged layout (FSSHTTPB data elements). The inputs are built from the structure
//! definitions; real files decide the open points listed in tests/README.md.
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
use notecraft_onenote::{
    read_section, sniff, FileKind, NoFiles, ReadErrorKind, ReadOptions, WarnKind,
};

fn opts() -> ReadOptions {
    ReadOptions::default()
}

#[test]
fn packaged_layout_reads_like_the_desktop_layout() {
    let spec = example_section();
    let desk = read_section(&build_store(&spec), &NoFiles, &opts()).unwrap();
    let bytes = build_packaged(&spec);
    assert_eq!(sniff(&bytes), FileKind::PackagedSection);
    let pack = read_section(&bytes, &NoFiles, &opts()).unwrap();
    assert_eq!(pack.value.display_name, desk.value.display_name);
    assert_eq!(pack.value.pages.len(), 1);
    assert_eq!(pack.value.pages[0], desk.value.pages[0]);
}

#[test]
fn packaged_pages_in_two_series_keep_order_and_levels() {
    let spec = section_spec(
        "P",
        vec![
            (0x30, 1, example_page(0x30, "One", 1)),
            (0x31, 2, example_page(0x31, "Sub", 2)),
            (0x32, 1, example_page(0x32, "Two", 1)),
        ],
        2,
    );
    let pack = read_section(&build_packaged(&spec), &NoFiles, &opts()).unwrap();
    let t: Vec<(&str, u8)> = pack
        .value
        .pages
        .iter()
        .map(|p| (p.title.as_str(), p.level))
        .collect();
    assert_eq!(t, vec![("One", 1), ("Sub", 2), ("Two", 1)]);
}

#[test]
fn packaged_file_data_comes_from_the_blob_elements() {
    use notecraft_onenote::pid::{jcid, prop};
    use notecraft_onenote::tree::*;
    let file_oid = eg(0x30, 200);
    let page = page_space(
        0x30,
        "Files",
        1,
        false,
        &|ids, objs| {
            *ids += 1;
            let file = eg(0x30, 100 + *ids);
            *ids += 1;
            let oe = eg(0x30, 100 + *ids);
            objs.push(Obj::File {
                oid: file_oid,
                jcid: 0x0008_0036,
                reference: String::new(),
                extension: ".bin".into(),
                bytes: Some(vec![1, 2, 3, 4, 5]),
            });
            objs.push(Obj::prop(
                file,
                jcid::EMBEDDED_FILE_NODE,
                vec![
                    (prop::EMBEDDED_FILE_CONTAINER, V::Oid(file_oid)),
                    (prop::EMBEDDED_FILE_NAME, V::Wz("a.bin".into())),
                ],
            ));
            objs.push(Obj::prop(
                oe,
                jcid::OUTLINE_ELEMENT_NODE,
                vec![(prop::CONTENT_CHILD_NODES, V::Oids(vec![file]))],
            ));
            vec![oe]
        },
        Vec::new(),
    );
    let spec = section_spec("F", vec![(0x30, 1, page)], 1);
    let r = read_section(&build_packaged(&spec), &NoFiles, &opts()).unwrap();
    let p = &r.value.pages[0];
    let PageContent::Outline(o) = &p.content[0] else {
        panic!()
    };
    let OutlineChild::Element(e) = &o.children[0] else {
        panic!()
    };
    let ElementContent::File(f) = &e.content[0] else {
        panic!()
    };
    assert_eq!(f.name.as_deref(), Some("a.bin"));
    assert_eq!(f.extension.as_deref(), Some(".bin"));
    assert_eq!(
        f.data.as_deref().map(|d| d.as_slice()),
        Some(&[1u8, 2, 3, 4, 5][..])
    );
}

#[test]
fn packaged_toc_is_recognized() {
    let bytes = build_packaged(&toc_spec(&["A.one"]));
    assert_eq!(sniff(&bytes), FileKind::PackagedTableOfContents);
    let r = notecraft_onenote::read_toc(&bytes, &opts()).unwrap();
    assert_eq!(r.value.sections.len(), 1);
}

#[test]
fn packaged_truncation_never_panics() {
    let bytes = build_packaged(&example_section());
    for len in (0..bytes.len()).step_by(7) {
        if let Err(e) = read_section(&bytes[..len], &NoFiles, &opts()) {
            assert!(
                e.offset <= len as u64,
                "offset {} for length {len}",
                e.offset
            );
        }
    }
}

#[test]
fn packaged_with_bad_package_end_warns() {
    let mut bytes = build_packaged(&example_section());
    let n = bytes.len();
    bytes[n - 2] = 0;
    bytes[n - 1] = 0;
    let r = read_section(&bytes, &NoFiles, &opts()).unwrap();
    assert!(r.warnings.iter().any(|w| w.kind == WarnKind::SpecMismatch));
}

#[test]
fn unknown_schema_is_unknown_file_type() {
    let mut bytes = build_packaged(&example_section());
    // The schema GUID follows the 64 byte GUID block, 4 reserved bytes, the 4 byte start header,
    // and the Storage Index extended GUID.
    let schema_at = 64 + 4 + 4 + 17;
    bytes[schema_at] ^= 0xFF;
    assert_eq!(sniff(&bytes), FileKind::Unknown);
    let e = read_section(&bytes, &NoFiles, &opts()).unwrap_err();
    assert_eq!(e.kind, ReadErrorKind::NotARevisionStore);
}
