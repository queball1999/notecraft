#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! The properties OneNote refuses a file without (docs/onenote-write.md section 12): the font of
//! a list item, the icon and text of an attachment, the definition and state properties of a
//! note tag, and identifiers that differ between files. Synthetic trees only.

use notecraft_onenote::observed::structure::{render, structure};
use notecraft_onenote::tree::*;
use notecraft_onenote::write::emit::write_section;
use notecraft_onenote::write::strict;
use notecraft_onenote::write::WriteOptions;
use notecraft_onenote::{read_section, NoFiles, ReadOptions};
use std::sync::Arc;

fn element(content: Vec<ElementContent>, lists: Vec<ListItem>) -> OutlineChild {
    OutlineChild::Element(Box::new(OutlineElement {
        content,
        lists,
        child_level: Some(1),
        ..OutlineElement::default()
    }))
}

fn text(t: &str) -> RichText {
    RichText {
        text: t.into(),
        runs: vec![TextRun {
            text: t.into(),
            format: CharFormat::default(),
        }],
        ..RichText::default()
    }
}

fn section_with(name: &str, children: Vec<OutlineChild>) -> Section {
    Section {
        display_name: Some(name.into()),
        pages: vec![Page {
            title: "Page".into(),
            level: 1,
            created: Some(1_760_000_000),
            modified: Some(1_760_003_600),
            content: vec![PageContent::Outline(Outline {
                x: Some(1.0),
                y: Some(3.0),
                children,
                ..Outline::default()
            })],
            ..Page::default()
        }],
        ..Section::default()
    }
}

fn dump(s: &Section) -> Vec<String> {
    let w = write_section(s, &WriteOptions::default()).unwrap();
    assert!(
        strict::check(&w.bytes).is_empty(),
        "{:#?}",
        strict::check(&w.bytes)
    );
    render(&structure(&w.bytes))
        .lines()
        .map(str::to_owned)
        .collect()
}

fn objects<'a>(l: &'a [String], jcid: &str) -> Vec<&'a String> {
    l.iter()
        .filter(|x| x.contains("object ") && x.contains(&format!("jcid={jcid}")))
        .collect()
}

#[test]
fn every_list_item_has_exactly_one_font() {
    let bullet = ListItem {
        format: "\u{2022}".into(),
        ..ListItem::default()
    };
    let number = ListItem {
        format: "\u{FFFD}\u{0}.".into(),
        numbered: true,
        number_style: Some(0),
        ..ListItem::default()
    };
    let s = section_with(
        "Lists",
        vec![
            element(vec![ElementContent::Text(text("a"))], vec![bullet]),
            element(vec![ElementContent::Text(text("b"))], vec![number]),
        ],
    );
    let l = dump(&s);
    let nodes = objects(&l, "0x00060012");
    assert_eq!(nodes.len(), 2, "{l:#?}");
    for n in nodes {
        assert!(n.contains("0x1c1a:7"), "{n}");
        assert!(n.contains("0x1c52:7"), "{n}");
        assert!(!n.contains("0x1c0a:7"), "{n}");
    }
    let back = read_section(
        &write_section(&s, &WriteOptions::default()).unwrap().bytes,
        &NoFiles,
        &ReadOptions::default(),
    )
    .unwrap()
    .value;
    assert!(back.pages[0]
        .content
        .iter()
        .any(|c| matches!(c, PageContent::Outline(_))));
}

#[test]
fn an_attachment_always_has_an_icon_and_text() {
    let file = |x: Option<f32>| EmbeddedFile {
        name: Some("note.txt".into()),
        extension: Some(".txt".into()),
        data: Some(Arc::new(b"data".to_vec())),
        x,
        y: x,
        ..EmbeddedFile::default()
    };
    let mut s = section_with(
        "Files",
        vec![element(vec![ElementContent::File(file(None))], vec![])],
    );
    s.pages[0].content.push(PageContent::File(file(Some(2.0))));
    let l = dump(&s);
    let nodes = objects(&l, "0x00060035");
    assert_eq!(nodes.len(), 2, "{l:#?}");
    for n in &nodes {
        assert!(n.contains("0x1c3f:8"), "icon: {n}");
        assert!(
            n.contains("0x1c22:7=len18"),
            "text is the name and one more character: {n}"
        );
        assert!(n.contains("0x1d9b:8"), "{n}");
        assert!(n.contains("0x1d9c:7"), "{n}");
        assert!(n.contains("0x34cd:5") && n.contains("0x34ce:5"), "{n}");
    }
    // An icon container and a data container per file.
    assert!(l.iter().filter(|x| x.contains("jcid=0x00080039")).count() >= 2);
    // Inside an outline element the alignment properties are written, on the page not.
    assert!(nodes.iter().any(|n| n.contains("0x1c3e:5=1")));
    assert!(nodes.iter().any(|n| !n.contains("0x1c3e:5")));
}

#[test]
fn an_attachment_source_path_is_kept_or_made_from_the_name() {
    // A given path is kept as it is; a file with none gets a full path made from its name,
    // because OneNote's own files never have a bare one (docs/onenote-write.md section 25).
    let make = |name: &str, source: Option<&str>| EmbeddedFile {
        name: Some(name.into()),
        source_path: source.map(str::to_owned),
        data: Some(Arc::new(b"data".to_vec())),
        ..EmbeddedFile::default()
    };
    let s = section_with(
        "Paths",
        vec![
            element(
                vec![ElementContent::File(make("bare.txt", Some("bare.txt")))],
                vec![],
            ),
            element(vec![ElementContent::File(make("none.txt", None))], vec![]),
            element(
                vec![ElementContent::File(make(
                    "kept.txt",
                    Some("D:\\docs\\kept.txt"),
                ))],
                vec![],
            ),
            element(
                vec![ElementContent::File(make(
                    "unix.txt",
                    Some("/home/a/unix.txt"),
                ))],
                vec![],
            ),
        ],
    );
    let w = write_section(&s, &WriteOptions::default()).unwrap();
    let back = read_section(&w.bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    let mut paths = Vec::new();
    for c in &back.pages[0].content {
        if let PageContent::Outline(o) = c {
            for ch in &o.children {
                if let OutlineChild::Element(e) = ch {
                    for ec in &e.content {
                        if let ElementContent::File(f) = ec {
                            paths.push(f.source_path.clone().unwrap_or_default());
                        }
                    }
                }
            }
        }
    }
    assert_eq!(
        paths,
        vec![
            "bare.txt".to_owned(),
            "C:\\none.txt".to_owned(),
            "D:\\docs\\kept.txt".to_owned(),
            "/home/a/unix.txt".to_owned(),
        ]
    );
}

#[test]
fn a_given_icon_is_kept() {
    let f = EmbeddedFile {
        name: Some("a.bin".into()),
        data: Some(Arc::new(vec![1, 2, 3])),
        icon: Some(Arc::new(vec![9; 40])),
        ..EmbeddedFile::default()
    };
    let s = section_with("Icon", vec![element(vec![ElementContent::File(f)], vec![])]);
    let w = write_section(&s, &WriteOptions::default()).unwrap();
    let back = read_section(&w.bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    let PageContent::Outline(o) = &back.pages[0].content[0] else {
        panic!("no outline");
    };
    let OutlineChild::Element(e) = &o.children[0] else {
        panic!("no element");
    };
    let ElementContent::File(f) = &e.content[0] else {
        panic!("no file");
    };
    assert_eq!(f.icon.as_deref().map(Vec::len), Some(40));
}

fn tagged(tags: Vec<NoteTag>) -> Section {
    let mut rt = text("tagged");
    rt.tags = tags;
    section_with(
        "Tags",
        vec![element(vec![ElementContent::Text(rt)], vec![])],
    )
}

#[test]
fn a_normal_tag_has_a_full_definition_and_state() {
    let important = NoteTag {
        shape: 13,
        action_item_type: 1,
        label: Some("Important".into()),
        ..NoteTag::default()
    };
    let todo = NoteTag {
        shape: 3,
        action_item_type: 0,
        label: Some("To Do".into()),
        checkable: true,
        ..NoteTag::default()
    };
    let s = tagged(vec![important, todo]);
    let l = dump(&s);
    let defs = objects(&l, "0x00120043");
    assert_eq!(defs.len(), 2, "{l:#?}");
    for d in &defs {
        // schema version, identity, shape, status, label
        for p in ["0x3473:3", "0x3463:4", "0x3464:4", "0x3467:5", "0x3468:7"] {
            assert!(d.contains(p), "{p} in {d}");
        }
        assert!(
            d.contains("0x3467:5=15"),
            "label, colors, icon (observed: 15): {d}"
        );
    }
    let para = l
        .iter()
        .find(|x| x.contains("0x3489:16"))
        .expect("a paragraph with tag states");
    for p in ["0x3488:8", "0x346e:5", "0x346f:5", "0x3470:4"] {
        assert!(para.contains(p), "{p} in {para}");
    }
    // The first tag has no check box, so it is complete (status 1); the open check box is read back below.
    assert!(para.contains("0x3470:4=1"), "{para}");
    // Read back: the same two tags, the check box open.
    let w = write_section(&s, &WriteOptions::default()).unwrap();
    let back = read_section(&w.bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    let PageContent::Outline(o) = &back.pages[0].content[0] else {
        panic!("no outline");
    };
    let OutlineChild::Element(e) = &o.children[0] else {
        panic!("no element");
    };
    let ElementContent::Text(rt) = &e.content[0] else {
        panic!("no text");
    };
    assert_eq!(rt.tags.len(), 2);
    assert_eq!(rt.tags[0].label.as_deref(), Some("Important"));
    assert!(!rt.tags[0].checkable && rt.tags[1].checkable);
    assert!(!rt.tags[1].completed);
    assert!(rt.tags[0].created.is_some());
}

#[test]
fn a_task_tag_carries_its_definition_in_the_state() {
    let task = NoteTag {
        shape: 89,
        action_item_type: 100,
        task: true,
        checkable: true,
        ..NoteTag::default()
    };
    let l = dump(&tagged(vec![task]));
    assert!(objects(&l, "0x00120043").is_empty(), "{l:#?}");
    let para = l.iter().find(|x| x.contains("0x3489:16")).unwrap();
    assert!(para.contains("0x3463:4=100"), "{para}");
    assert!(!para.contains("0x3488:8"), "{para}");
    assert!(para.contains("0x346b:5"), "due date: {para}");
}

#[test]
fn two_tags_of_one_identity_are_written_once() {
    let a = NoteTag {
        shape: 13,
        action_item_type: 1,
        label: Some("Important".into()),
        ..NoteTag::default()
    };
    let l = dump(&tagged(vec![a.clone(), a]));
    assert_eq!(objects(&l, "0x00120043").len(), 1);
}

#[test]
fn sections_with_different_content_get_different_identifiers() {
    let a = write_section(
        &section_with(
            "First",
            vec![element(vec![ElementContent::Text(text("a"))], vec![])],
        ),
        &WriteOptions::default(),
    )
    .unwrap();
    let b = write_section(
        &section_with(
            "Second",
            vec![element(vec![ElementContent::Text(text("b"))], vec![])],
        ),
        &WriteOptions::default(),
    )
    .unwrap();
    let again = write_section(
        &section_with(
            "First",
            vec![element(vec![ElementContent::Text(text("a"))], vec![])],
        ),
        &WriteOptions::default(),
    )
    .unwrap();
    // guidFile (offset 16) and guidFileVersion (offset 212) differ; the same section is the same.
    assert_ne!(a.bytes[16..32], b.bytes[16..32]);
    assert_ne!(a.bytes[212..228], b.bytes[212..228]);
    assert_eq!(a.bytes, again.bytes);
}
