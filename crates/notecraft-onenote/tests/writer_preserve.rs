#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! Preservation: copying untouched pages and re-attaching foreign objects, and the opt-in test
//! on private samples (NOTECRAFT_ONENOTE_SAMPLES names a folder of `.one` files; the test
//! prints counts only, never content).

use notecraft_onenote::error::ReadOptions;
use notecraft_onenote::guid::ExGuid;
use notecraft_onenote::pid::{jcid, prop};
use notecraft_onenote::propset::{Prop, PropSet, PropValue};
use notecraft_onenote::tree::*;
use notecraft_onenote::write::carry::{reattach_foreign, source_spaces};
use notecraft_onenote::write::emit::{write_section, write_section_with, PageSource};
use notecraft_onenote::write::layout::{ObjBody, ObjOut};
use notecraft_onenote::write::strict;
use notecraft_onenote::write::WriteOptions;
use notecraft_onenote::{read_section, NoFiles};

#[path = "common/sample.rs"]
mod common_sample;

fn canon(s: &Section) -> Section {
    let mut c = s.clone();
    c.guid.clear();
    for p in &mut c.pages {
        p.guid = None;
        p.warnings.clear();
    }
    c.warnings.clear();
    c
}

#[test]
fn copied_pages_read_back_identically() {
    let s = common_sample::sample_section();
    let src = write_section(&s, &WriteOptions::default()).unwrap().bytes;
    let tree = read_section(&src, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    let spaces = source_spaces(&src).unwrap();
    assert_eq!(spaces.len(), tree.pages.len());
    let sources: Vec<PageSource> = spaces.into_iter().map(PageSource::Copy).collect();
    let opts = WriteOptions {
        seed: 99,
        ..WriteOptions::default()
    };
    let out = write_section_with(&tree, &sources, &opts).unwrap();
    assert!(strict::check(&out.bytes).is_empty());
    let back = read_section(&out.bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    assert_eq!(canon(&back), canon(&tree));
}

#[test]
fn foreign_objects_are_attached_again() {
    let s = common_sample::sample_section();
    let src = write_section(&s, &WriteOptions::default()).unwrap().bytes;
    let mut spaces = source_spaces(&src).unwrap();
    // Make page 0 carry an object of a kind this crate does not model (not the ink container
    // 0x00060014, which the reader reads since PR 3.18).
    let sp = &mut spaces[0];
    let foreign = ExGuid::new(sp.objects[0].oid.guid, 200);
    sp.objects.push(ObjOut {
        oid: foreign,
        jcid: 0x0006_0FEE,
        body: ObjBody::Props(PropSet {
            props: vec![Prop {
                id: 0x1D7A,
                ty: 5,
                value: PropValue::U32(7),
            }],
        }),
    });
    let pn = sp
        .objects
        .iter_mut()
        .find(|o| o.jcid & jcid::MASK == jcid::PAGE_NODE)
        .unwrap();
    let ObjBody::Props(ps) = &mut pn.body else {
        panic!()
    };
    let p = ps
        .props
        .iter_mut()
        .find(|p| p.id == prop::ELEMENT_CHILD_NODES)
        .unwrap();
    let PropValue::Oids(v) = &mut p.value else {
        panic!()
    };
    v.push(foreign);
    let old = spaces[0].clone();
    // A regenerated page 0 and a fresh write of the same tree.
    let tree = read_section(&src, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    let sources = vec![PageSource::Regenerate(old.clone())];
    let out = write_section_with(&tree, &sources, &WriteOptions::default()).unwrap();
    let again = source_spaces(&out.bytes).unwrap();
    assert!(again[0]
        .objects
        .iter()
        .any(|o| o.oid == foreign && o.jcid == 0x0006_0FEE));
    // The page itself still reads the same.
    let back = read_section(&out.bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    assert_eq!(back.pages.len(), tree.pages.len());
    assert_eq!(back.pages[0].content, tree.pages[0].content);
    // And the helper alone reports how many it attached.
    let mut fresh = source_spaces(&src).unwrap().remove(0);
    assert_eq!(reattach_foreign(&old, &mut fresh), 1);
}

/// Opt-in: read each sample, write it, read the result again, and check the structure
/// survived. Prints only counts.
#[test]
fn private_samples_survive_a_rewrite() {
    let Ok(dir) = std::env::var("NOTECRAFT_ONENOTE_SAMPLES") else {
        return;
    };
    let mut n = 0;
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().and_then(|x| x.to_str()) != Some("one") {
            continue;
        }
        let bytes = std::fs::read(&p).unwrap();
        let Ok(first) = read_section(&bytes, &NoFiles, &ReadOptions::default()) else {
            continue;
        };
        let w = write_section(&first.value, &WriteOptions::default()).unwrap();
        let back = read_section(&w.bytes, &NoFiles, &ReadOptions::default()).unwrap();
        assert_eq!(back.value.pages.len(), first.value.pages.len());
        for (a, b) in back.value.pages.iter().zip(&first.value.pages) {
            assert_eq!(a.title, b.title);
            // Ink is written one container per stroke (docs/onenote-write.md section 17), so
            // compare the other content by count and the strokes flattened.
            let no_ink = |c: &[PageContent]| {
                c.iter()
                    .filter(|x| !matches!(x, PageContent::Ink(_)))
                    .count()
            };
            assert_eq!(no_ink(&a.content), no_ink(&b.content));
            let flat = |c: &[PageContent]| -> Vec<InkStroke> {
                c.iter()
                    .filter_map(|x| match x {
                        PageContent::Ink(g) => Some(g.strokes.clone()),
                        _ => None,
                    })
                    .flatten()
                    .collect()
            };
            assert_eq!(flat(&a.content), flat(&b.content), "{}", a.title);
        }
        // Hybrid: copy every page unchanged.
        if let Ok(spaces) = source_spaces(&bytes) {
            let src: Vec<PageSource> = spaces.into_iter().map(PageSource::Copy).collect();
            let h = write_section_with(&first.value, &src, &WriteOptions::default()).unwrap();
            let hb = read_section(&h.bytes, &NoFiles, &ReadOptions::default()).unwrap();
            assert_eq!(hb.value.pages.len(), first.value.pages.len());
        }
        n += 1;
    }
    eprintln!("rewrote {n} private samples");
}
