#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! Ink written by the writer (docs/onenote-write.md section 17): synthetic strokes round trip
//! with their pens, the file is strict clean, and every ink object lists its properties in
//! ascending id order. Synthetic data only.

use notecraft_onenote::observed::ink::Sample;
use notecraft_onenote::observed::structure::{render, structure};
use notecraft_onenote::tree::*;
use notecraft_onenote::write::emit::write_section;
use notecraft_onenote::write::strict;
use notecraft_onenote::write::WriteOptions;
use notecraft_onenote::{read_section, NoFiles, ReadOptions};

fn pts(v: &[(i32, i32, Option<i32>)]) -> Vec<Sample> {
    v.iter()
        .map(|&(x, y, pressure)| Sample { x, y, pressure })
        .collect()
}

fn stroke(v: &[(i32, i32, Option<i32>)], pen: InkPen) -> InkStroke {
    InkStroke {
        points: pts(v),
        pen,
    }
}

fn red() -> InkPen {
    InkPen {
        color: Some(Rgb(0xE7, 0x12, 0x25)),
        width: Some(25),
        height: Some(25),
        ..InkPen::default()
    }
}

fn highlighter() -> InkPen {
    InkPen {
        color: Some(Rgb(0xFF, 0xFC, 0x00)),
        width: Some(500),
        height: Some(70),
        highlighter: true,
        tip: Some(1),
        raster_op: Some(9),
        transparency: Some(0x7F),
    }
}

fn text_outline() -> PageContent {
    let rt = RichText {
        text: "Beside the ink".into(),
        runs: vec![TextRun {
            text: "Beside the ink".into(),
            format: CharFormat::default(),
        }],
        ..RichText::default()
    };
    PageContent::Outline(Outline {
        x: Some(1.0),
        y: Some(1.0),
        children: vec![OutlineChild::Element(Box::new(OutlineElement {
            content: vec![ElementContent::Text(rt)],
            child_level: Some(1),
            ..OutlineElement::default()
        }))],
        ..Outline::default()
    })
}

fn group(strokes: Vec<InkStroke>) -> PageContent {
    PageContent::Ink(InkGroup {
        strokes,
        ..InkGroup::default()
    })
}

fn section(content: Vec<PageContent>) -> Section {
    Section {
        display_name: Some("Ink".into()),
        pages: vec![Page {
            title: "Page".into(),
            level: 1,
            created: Some(1_760_000_000),
            modified: Some(1_760_003_600),
            content,
            ..Page::default()
        }],
        ..Section::default()
    }
}

fn strokes_of(s: &Section) -> Vec<InkStroke> {
    s.pages[0]
        .content
        .iter()
        .filter_map(|c| match c {
            PageContent::Ink(g) => Some(g.strokes.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

fn sample_strokes() -> Vec<InkStroke> {
    vec![
        stroke(
            &[
                (0, 0, Some(100)),
                (400, 250, Some(20000)),
                (900, 130, Some(32767)),
            ],
            InkPen::default(),
        ),
        stroke(&[(1200, 300, Some(1)), (1300, 340, Some(2))], red()),
        // A highlighter stroke has no pressure stream (observed).
        stroke(&[(50, 900, None), (3000, 905, None)], highlighter()),
        stroke(&[(7, 7, Some(500))], red()),
    ]
}

fn write_and_read(s: &Section) -> (Vec<u8>, Section) {
    let w = write_section(s, &WriteOptions::default()).unwrap();
    let problems = strict::check(&w.bytes);
    assert!(problems.is_empty(), "{problems:#?}");
    let r = read_section(&w.bytes, &NoFiles, &ReadOptions::default()).unwrap();
    assert!(
        r.value.pages[0].warnings.is_empty(),
        "{:?}",
        r.value.pages[0].warnings
    );
    (w.bytes, r.value)
}

#[test]
fn strokes_and_pens_round_trip() {
    let strokes = sample_strokes();
    let s = section(vec![group(strokes.clone())]);
    let (_, back) = write_and_read(&s);
    assert_eq!(strokes_of(&back), strokes);
    // One container per stroke, as OneNote writes them; every group has one stroke, no skips.
    let groups: Vec<&InkGroup> = back.pages[0]
        .content
        .iter()
        .filter_map(|c| match c {
            PageContent::Ink(g) => Some(g),
            _ => None,
        })
        .collect();
    assert_eq!(groups.len(), strokes.len());
    assert!(groups
        .iter()
        .all(|g| g.strokes.len() == 1 && g.skipped == 0));
}

#[test]
fn ink_next_to_text_keeps_both_and_their_order() {
    let strokes = sample_strokes();
    let s = section(vec![
        text_outline(),
        group(strokes[..2].to_vec()),
        text_outline(),
    ]);
    let (_, back) = write_and_read(&s);
    let kinds: Vec<char> = back.pages[0]
        .content
        .iter()
        .map(|c| match c {
            PageContent::Outline(_) => 'o',
            PageContent::Ink(_) => 'i',
            _ => '?',
        })
        .collect();
    assert_eq!(kinds, vec!['o', 'i', 'i', 'o']);
    assert_eq!(strokes_of(&back), strokes[..2].to_vec());
}

#[test]
fn a_stroke_with_no_points_is_reported_not_written() {
    let s = section(vec![group(vec![
        stroke(&[], InkPen::default()),
        stroke(&[(1, 2, None)], InkPen::default()),
    ])]);
    let w = write_section(&s, &WriteOptions::default()).unwrap();
    assert!(w.notes.iter().any(|n| n.detail.contains("1 ink strokes")));
    let r = read_section(&w.bytes, &NoFiles, &ReadOptions::default()).unwrap();
    assert_eq!(strokes_of(&r.value).len(), 1);
}

#[test]
fn strokes_of_one_pen_share_an_attribute_object() {
    let s = section(vec![group(vec![
        stroke(&[(0, 0, Some(1)), (5, 5, Some(2))], red()),
        stroke(&[(9, 9, Some(3)), (8, 8, Some(4))], red()),
        stroke(&[(1, 1, Some(3)), (2, 2, Some(4))], InkPen::default()),
    ])]);
    let w = write_section(&s, &WriteOptions::default()).unwrap();
    let l: Vec<String> = render(&structure(&w.bytes))
        .lines()
        .map(str::to_owned)
        .collect();
    let attrs = l
        .iter()
        .filter(|x| x.contains("object ") && x.contains("jcid=0x00120048"))
        .count();
    assert_eq!(attrs, 2, "{l:#?}");
}

#[test]
fn ink_objects_list_their_properties_in_ascending_order() {
    let s = section(vec![text_outline(), group(sample_strokes())]);
    let w = write_section(&s, &WriteOptions::default()).unwrap();
    let text = render(&structure(&w.bytes));
    let mut seen = 0;
    for line in text.lines() {
        let ink = [
            "0x00060014",
            "0x0002003b",
            "0x00020047",
            "0x00120048",
            "0x00020054",
        ]
        .iter()
        .any(|j| line.contains("object ") && line.contains(&format!("jcid={j}")));
        if !ink {
            continue;
        }
        seen += 1;
        let props = line.split_once(" [").map_or("", |(_, p)| p);
        let ids: Vec<u32> = props
            .split("0x")
            .skip(1)
            .filter_map(|w| w.split(':').next())
            .filter_map(|h| u32::from_str_radix(h, 16).ok())
            .collect();
        assert!(!ids.is_empty(), "{line}");
        assert!(ids.windows(2).all(|p| p[0] <= p[1]), "{line}");
    }
    // 4 strokes: 4 containers, 4 lists, 4 strokes, 3 attribute objects, 1 summary.
    assert_eq!(seen, 16, "{text}");
}

#[test]
fn the_page_has_the_ink_counters_and_the_summary() {
    let s = section(vec![group(sample_strokes())]);
    let w = write_section(&s, &WriteOptions::default()).unwrap();
    let text = render(&structure(&w.bytes));
    let page_node = text
        .lines()
        .find(|l| l.contains("object ") && l.contains("jcid=0x0006000b"))
        .unwrap();
    for id in ["0x1d5c:", "0x1d5d:", "0x35d7:", "0x3653:"] {
        assert!(page_node.contains(id), "{id} in {page_node}");
    }
    let summary = text
        .lines()
        .find(|l| l.contains("object ") && l.contains("jcid=0x00020054"))
        .unwrap();
    assert!(
        summary.contains("0x35d8:") && summary.contains("0x3654:"),
        "{summary}"
    );
}

#[test]
fn a_page_without_ink_has_none_of_it() {
    let s = section(vec![text_outline()]);
    let w = write_section(&s, &WriteOptions::default()).unwrap();
    let text = render(&structure(&w.bytes));
    assert!(!text.contains("jcid=0x00060014"));
    assert!(!text.contains("0x35d7:"));
}

#[test]
fn written_ink_is_deterministic() {
    let s = section(vec![group(sample_strokes())]);
    let a = write_section(&s, &WriteOptions::default()).unwrap();
    let b = write_section(&s, &WriteOptions::default()).unwrap();
    assert_eq!(a.bytes, b.bytes);
}

#[test]
fn regenerating_without_the_old_ink_writes_the_new_strokes_once() {
    use notecraft_onenote::write::carry::source_spaces;
    use notecraft_onenote::write::emit::{write_section_with, PageSource};
    let old = section(vec![text_outline(), group(sample_strokes())]);
    let (bytes, _) = write_and_read(&old);
    let spaces = source_spaces(&bytes).unwrap();
    // The new page has one stroke: the old four must not come back with it.
    let new = section(vec![
        text_outline(),
        group(vec![stroke(&[(10, 10, Some(5)), (90, 40, Some(9))], red())]),
    ]);
    let opts = WriteOptions {
        seed: 99,
        ..WriteOptions::default()
    };
    // Keeping the old ink (the plain regenerate) draws all of it again.
    let keep =
        write_section_with(&new, &[PageSource::Regenerate(spaces[0].clone())], &opts).unwrap();
    let kept = read_section(&keep.bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    assert_eq!(strokes_of(&kept).len(), 5);
    // The no-ink variant leaves them behind.
    let drop = write_section_with(
        &new,
        &[PageSource::RegenerateNoInk(spaces[0].clone())],
        &opts,
    )
    .unwrap();
    assert!(strict::check(&drop.bytes).is_empty());
    let dropped = read_section(&drop.bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    assert_eq!(strokes_of(&dropped), strokes_of(&new));
}
