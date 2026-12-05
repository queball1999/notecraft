#![allow(dead_code)]
use notecraft_onenote::tree::*;
use std::sync::Arc;

pub fn text(s: &str) -> RichText {
    RichText {
        text: s.into(),
        runs: vec![TextRun {
            text: s.into(),
            format: CharFormat::default(),
        }],
        ..RichText::default()
    }
}

pub fn elem(t: RichText) -> OutlineChild {
    OutlineChild::Element(Box::new(OutlineElement {
        content: vec![ElementContent::Text(t)],
        ..OutlineElement::default()
    }))
}

pub fn sample_section() -> Section {
    let bold = CharFormat {
        bold: true,
        size: Some(24),
        font: Some("Calibri".into()),
        color: Some(Rgb(1, 2, 3)),
        ..CharFormat::default()
    };
    let rich = RichText {
        text: "Hello \u{e9}world".into(),
        runs: vec![
            TextRun {
                text: "Hello ".into(),
                format: CharFormat::default(),
            },
            TextRun {
                text: "\u{e9}world".into(),
                format: bold,
            },
        ],
        style: Some("h1".into()),
        alignment: Some(1),
        ..RichText::default()
    };
    let table = Table {
        rows: 1,
        columns: 2,
        column_widths: vec![2.0, 3.5],
        borders_visible: true,
        cells: vec![vec![
            TableCell {
                shading: Some(Rgb(9, 8, 7)),
                content: vec![elem(text("a"))],
            },
            TableCell {
                shading: None,
                content: vec![elem(text("b"))],
            },
        ]],
        tags: vec![],
    };
    let img = Image {
        data: Some(Arc::new(vec![0x89, b'P', b'N', b'G', 1, 2, 3, 4, 5])),
        format: ImageFormat::Png,
        alt_text: Some("alt".into()),
        file_name: Some("p.png".into()),
        hyperlink: None,
        width: Some(2.0),
        height: Some(1.0),
        max_width: None,
        max_height: None,
        x: Some(1.0),
        y: Some(2.0),
        is_background: false,
        tags: vec![],
    };
    let file = EmbeddedFile {
        name: Some("a.txt".into()),
        source_path: None,
        extension: Some(".txt".into()),
        data: Some(Arc::new(b"data".to_vec())),
        icon: None,
        media: None,
        width: None,
        height: None,
        x: Some(0.0),
        y: Some(0.0),
        tags: vec![],
        printout_group: None,
    };
    let body = OutlineElement {
        content: vec![
            ElementContent::Text(rich),
            ElementContent::Table(table),
            ElementContent::Image(img),
            ElementContent::File(file),
        ],
        lists: vec![ListItem {
            format: "\u{2022}".into(),
            ..ListItem::default()
        }],
        created: Some(1_700_000_000),
        ..OutlineElement::default()
    };
    let page = Page {
        title: "First".into(),
        level: 1,
        created: Some(1_700_000_000),
        modified: Some(1_700_000_100),
        author: Some("Someone".into()),
        width: Some(17.0),
        height: Some(22.0),
        margins: Some([1.0, 1.0, 2.0, 2.0]),
        title_outlines: vec![Outline {
            is_title_text: true,
            children: vec![elem(text("First"))],
            ..Outline::default()
        }],
        content: vec![PageContent::Outline(Outline {
            x: Some(1.0),
            y: Some(2.0),
            width: Some(10.0),
            children: vec![OutlineChild::Element(Box::new(body))],
            ..Outline::default()
        })],
        ..Page::default()
    };
    let mut p2 = page.clone();
    p2.title = "Second".into();
    p2.level = 2;
    Section {
        display_name: Some("Sec".into()),
        created: Some(1_600_000_000),
        pages: vec![page, p2],
        ..Section::default()
    }
}
