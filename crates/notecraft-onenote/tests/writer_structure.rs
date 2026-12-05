#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! Structural match with the files OneNote itself writes (docs/onenote-write.md section 11).
//! The expectations are synthetic: they state the rules and the observed layout as numbers and
//! never contain bytes of a sample file.

use notecraft_onenote::error::ReadOptions;
use notecraft_onenote::observed::structure::{compare, render, rule_problems, structure};
use notecraft_onenote::tree::*;
use notecraft_onenote::write::emit::write_section;
use notecraft_onenote::write::md5::md5;
use notecraft_onenote::write::strict;
use notecraft_onenote::write::toc::write_toc;
use notecraft_onenote::write::WriteOptions;
use notecraft_onenote::{read_section, NoFiles};

#[path = "common/sample.rs"]
mod sample;
use sample::sample_section;

fn lines(bytes: &[u8]) -> Vec<String> {
    render(&structure(bytes))
        .lines()
        .map(str::to_owned)
        .collect()
}

fn has(l: &[String], needle: &str) -> bool {
    l.iter().any(|x| x.contains(needle))
}

fn pages(n: usize) -> Section {
    let mut s = Section {
        display_name: Some("Many".into()),
        ..Section::default()
    };
    for i in 0..n {
        s.pages.push(Page {
            title: format!("Page {i}"),
            level: 1,
            created: Some(1_760_000_000),
            ..Page::default()
        });
    }
    s
}

#[test]
fn header_and_regions_sit_where_onenote_puts_them() {
    let w = write_section(&sample_section(), &WriteOptions::default()).unwrap();
    let l = lines(&w.bytes);
    // Observed in every OneNote file: root list at 1024 (1024 bytes), transaction log at 2048
    // (2408 bytes), a hashed chunk list, no free chunk list, a legacy header as specified.
    assert!(
        has(&l, "header fcrFileNodeListRoot set cb=1024\t# stp=0x400"),
        "{l:#?}"
    );
    assert!(has(&l, "header fcrTransactionLog set cb=2408\t# stp=0x800"));
    assert!(has(&l, "header fcrHashedChunkList set"));
    assert!(has(&l, "header fcrFreeChunkList nil"));
    assert!(has(&l, "header cbExpectedFileLength matches=true"));
    assert!(has(&l, "header ffvOldestCodeThatMayReadThisFile 0x2a"));
    assert!(has(&l, "header crcName 0x0"));
    assert!(has(&l, "header rgbReserved zero=true"));
    assert!(has(&l, "layout list-fragment Root start-align=1024"));
}

#[test]
fn manifest_lists_have_the_preallocated_size() {
    let w = write_section(&sample_section(), &WriteOptions::default()).unwrap();
    let l = lines(&w.bytes);
    let sizes: Vec<&String> = l
        .iter()
        .filter(|x| x.contains("ManifestListReference fragment"))
        .collect();
    assert!(!sizes.is_empty());
    for x in sizes {
        assert!(x.contains("size=288 "), "{x}");
        assert!(x.contains("magic=true footer=true"), "{x}");
    }
}

#[test]
fn nodes_without_a_reference_carry_stp_format_one() {
    let w = write_section(&sample_section(), &WriteOptions::default()).unwrap();
    let l = lines(&w.bytes);
    assert!(has(
        &l,
        "ObjectSpaceManifestRoot size=24 bits=(sf1,cf0,bt0,res1)"
    ));
    assert!(has(&l, "GlobalIdTableEnd size=4 bits=(sf1,cf0,bt0,res1)"));
    assert!(has(
        &l,
        "RevisionManifestEnd size=4 bits=(sf1,cf0,bt0,res1)"
    ));
}

#[test]
fn read_only_objects_use_the_read_only_declarations_and_the_hashed_list() {
    let w = write_section(&sample_section(), &WriteOptions::default()).unwrap();
    // The structural walk finds no rule violation: every JCID.IsReadOnly object is declared
    // with 0x0C4 or 0x0C5, every read-only chunk is in the hashed chunk list, and every hashed
    // list entry is the MD5 of its chunk.
    assert!(
        rule_problems(&w.bytes).is_empty(),
        "{:?}",
        rule_problems(&w.bytes)
    );
    let l = lines(&w.bytes);
    let decls: Vec<String> = l
        .iter()
        .filter(|x| x.contains("ReadOnlyObjectDeclaration2RefCount size="))
        .map(|x| {
            x.split("# md5 ")
                .nth(1)
                .unwrap()
                .split(' ')
                .next()
                .unwrap()
                .to_owned()
        })
        .collect();
    let hashed: Vec<String> = l
        .iter()
        .filter(|x| x.contains("HashedChunkDescriptor2 "))
        .map(|x| {
            x.split("# hash ")
                .nth(1)
                .unwrap()
                .split(' ')
                .next()
                .unwrap()
                .to_owned()
        })
        .collect();
    assert!(!decls.is_empty());
    // The same MD5 values, in the same order, in the declarations and in the hashed list (a
    // declaration md5 is the MD5 of the chunk, per [MS-ONESTORE] 2.5.29).
    assert_eq!(decls, hashed);
    // No ordinary declaration is used for a read-only JCID.
    assert!(!l
        .iter()
        .any(|x| x.contains(" ObjectDeclaration2RefCount size=") && x.contains("jcid=0x0012")));
}

#[test]
fn a_misdeclared_read_only_object_is_found() {
    // Declaring the author object of a written file with the ordinary node id breaks the rule;
    // the check must say so. Patch the node id of the first read-only declaration (0x0C4 to
    // 0x0A4): the node header keeps its size, so the file stays walkable.
    let w = write_section(&sample_section(), &WriteOptions::default()).unwrap();
    let mut b = w.bytes.clone();
    let mut patched = false;
    for p in (1024..b.len().saturating_sub(4)).step_by(4) {
        let h = u32::from_le_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]]);
        // id 0x0C4, size 33, stp format 2, cb format 2, base type 1, reserved bit.
        if h & 0x3FF == 0x0C4 && (h >> 10) & 0x1FFF == 33 && (h >> 27) & 0xF == 1 {
            let n = (h & !0x3FF) | 0x0A4;
            b[p..p + 4].copy_from_slice(&n.to_le_bytes());
            patched = true;
            break;
        }
    }
    assert!(patched);
    let found = rule_problems(&b);
    assert!(
        found.iter().any(|x| x.contains("read-only objects use")),
        "{found:?}"
    );
}

#[test]
fn page_and_section_metadata_carry_the_write_schema_revision() {
    let w = write_section(&sample_section(), &WriteOptions::default()).unwrap();
    let l = lines(&w.bytes);
    // [MS-ONE] 2.3.97: SchemaRevisionInOrderToWrite (0x348B) is 0x28 on page and section
    // metadata, next to SchemaRevisionInOrderToRead (0x1D82).
    for jc in ["jcid=0x00020030", "jcid=0x00020031"] {
        let objs: Vec<&String> = l
            .iter()
            .filter(|x| x.trim_start().starts_with("object ") && x.contains(jc))
            .collect();
        assert!(!objs.is_empty(), "{jc}");
        for o in objs {
            assert!(o.contains("0x348b:5=40"), "{o}");
            assert!(o.contains("0x1d82:5=40"), "{o}");
        }
    }
}

#[test]
fn a_long_root_list_continues_in_a_second_fragment() {
    // 60 pages: 60 object space references do not fit the 1024 bytes of the first fragment.
    let s = pages(60);
    let w = write_section(&s, &WriteOptions::default()).unwrap();
    assert!(
        strict::check(&w.bytes).is_empty(),
        "{:?}",
        strict::check(&w.bytes)
    );
    let l = lines(&w.bytes);
    assert!(has(&l, "Root fragment seq=0 size=1024"));
    assert!(has(&l, "terminator=true"));
    assert!(has(&l, "Root fragment seq=1 size=1024"));
    let r = read_section(&w.bytes, &NoFiles, &ReadOptions::default()).unwrap();
    assert_eq!(r.value.pages.len(), 60);
    assert_eq!(r.value.pages[59].title, "Page 59");
}

#[test]
fn a_big_transaction_log_grows_past_the_observed_size() {
    // 200 pages need 3 * 201 + 1 list entries: more than the 299 of the observed 2408 bytes.
    let s = pages(200);
    let w = write_section(&s, &WriteOptions::default()).unwrap();
    assert!(
        strict::check(&w.bytes).is_empty(),
        "{:?}",
        strict::check(&w.bytes)
    );
    let l = lines(&w.bytes);
    assert!(l
        .iter()
        .any(|x| x.starts_with("header fcrTransactionLog set cb=") && !x.contains("cb=2408")));
    assert!(has(&l, "header fcrTransactionLog set"));
    let r = read_section(&w.bytes, &NoFiles, &ReadOptions::default()).unwrap();
    assert_eq!(r.value.pages.len(), 200);
}

#[test]
fn table_of_contents_has_no_hashed_list_and_a_creation_time() {
    let toc = Toc {
        guid_file: "{11111111-2222-4333-8444-555555555555}".into(),
        sections: vec![TocSection {
            guid: "{66666666-7777-4888-9999-AAAAAAAAAAAA}".into(),
            file_name: "One.one".into(),
            color: None,
            order: 0,
        }],
        ..Toc::default()
    };
    let w = write_toc(&toc, &WriteOptions::default()).unwrap();
    let l = lines(&w.bytes);
    assert!(has(&l, "header guidFileType onetoc2"));
    assert!(has(&l, "header fcrHashedChunkList nil"));
    assert!(has(&l, "header ffvLastCodeThatWroteToThisFile 0x1b"));
    assert!(has(
        &l,
        "RevisionManifestStart4 size=58 bits=(sf1,cf0,bt0,res1) dependent-null=true time=true"
    ));
    assert!(has(
        &l,
        "header fcrFileNodeListRoot set cb=1024\t# stp=0x400"
    ));
    assert!(has(&l, "header fcrTransactionLog set cb=2408\t# stp=0x800"));
}

#[test]
fn compare_lists_only_the_differences() {
    let a = write_section(&sample_section(), &WriteOptions::default()).unwrap();
    let same = compare(&a.bytes, &a.bytes);
    assert!(same.contains("0 structural differences"), "{same}");
    let mut s2 = sample_section();
    s2.pages.truncate(1);
    let b = write_section(&s2, &WriteOptions::default()).unwrap();
    let d = compare(&a.bytes, &b.bytes);
    assert!(d.contains("A only:"), "{d}");
    assert!(!d.contains("0 structural differences"));
}

#[test]
fn md5_matches_the_published_vectors() {
    let hex: String = md5(b"abc").iter().map(|x| format!("{x:02x}")).collect();
    assert_eq!(hex, "900150983cd24fb0d6963f7d28e17f72");
}
