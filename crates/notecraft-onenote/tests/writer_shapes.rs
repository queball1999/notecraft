#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! Shapes, page color, and rule lines written by the writer (docs/onenote-write.md section 18):
//! each shape kind round trips with its box, outline, and pen; a shape container lists the
//! properties the samples show, in ascending order; the page color and the three observed rule
//! presets round trip. Synthetic data only.

use notecraft_onenote::observed::shape::{InkShape, InkShapeKind};
use notecraft_onenote::observed::structure::{render, structure};
use notecraft_onenote::tree::*;
use notecraft_onenote::write::emit::write_section;
use notecraft_onenote::write::strict;
use notecraft_onenote::write::WriteOptions;
use notecraft_onenote::{read_section, NoFiles, ReadOptions};

const KINDS: [InkShapeKind; 7] = [
    InkShapeKind::Line,
    InkShapeKind::Arrow,
    InkShapeKind::Rectangle,
    InkShapeKind::Oval,
    InkShapeKind::Triangle,
    InkShapeKind::Diamond,
    InkShapeKind::Axes,
];

fn shape(kind: InkShapeKind, x: i32) -> InkShape {
    InkShape {
        kind,
        x,
        y: 4_000,
        w: 6_350,
        h: 3_810,
    }
}

fn group(kind: InkShapeKind, x: i32, pen: InkPen) -> PageContent {
    let s = shape(kind, x);
    let strokes = notecraft_onenote::observed::shape::outline(&s)
        .into_iter()
        .map(|points| InkStroke { points, pen })
        .collect();
    PageContent::Ink(InkGroup {
        strokes,
        shape: Some(s),
        ..InkGroup::default()
    })
}

fn page(content: Vec<PageContent>) -> Page {
    Page {
        title: "Shapes".into(),
        level: 1,
        created: Some(1_760_000_000),
        modified: Some(1_760_003_600),
        content,
        ..Page::default()
    }
}

fn section(p: Page) -> Section {
    Section {
        display_name: Some("Shapes".into()),
        pages: vec![p],
        ..Section::default()
    }
}

fn write_and_read(p: Page) -> (Vec<u8>, Section) {
    let w = write_section(&section(p), &WriteOptions::default()).unwrap();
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

fn groups(s: &Section) -> Vec<&InkGroup> {
    s.pages[0]
        .content
        .iter()
        .filter_map(|c| match c {
            PageContent::Ink(g) => Some(g),
            _ => None,
        })
        .collect()
}

fn blue() -> InkPen {
    InkPen {
        color: Some(Rgb(0x00, 0x4F, 0x8B)),
        width: Some(350),
        height: Some(350),
        ..InkPen::default()
    }
}

#[test]
fn every_shape_kind_round_trips_with_its_box_outline_and_pen() {
    let content: Vec<PageContent> = KINDS
        .iter()
        .enumerate()
        .map(|(i, k)| group(*k, 1_000 + 7_000 * i as i32, blue()))
        .collect();
    let (_, back) = write_and_read(page(content));
    let gs = groups(&back);
    assert_eq!(gs.len(), KINDS.len());
    for (g, kind) in gs.iter().zip(KINDS) {
        let got = g.shape.unwrap_or_else(|| panic!("{kind:?} lost its shape"));
        assert_eq!(got.kind, kind);
        // The geometry is written as floats of half inches, so a unit may be off by one.
        let want = shape(kind, got.x);
        for (a, b) in [(got.y, want.y), (got.w, want.w), (got.h, want.h)] {
            assert!((a - b).abs() <= 1, "{kind:?}: {got:?}");
        }
        let expected_strokes = if kind == InkShapeKind::Arrow { 2 } else { 1 };
        assert_eq!(g.strokes.len(), expected_strokes, "{kind:?}");
        assert!(g.strokes.iter().all(|s| s.pen == blue()), "{kind:?}");
        assert_eq!(g.skipped, 0);
    }
}

#[test]
fn a_shape_with_no_strokes_gets_its_outline() {
    let content = PageContent::Ink(InkGroup {
        shape: Some(shape(InkShapeKind::Oval, 2_000)),
        ..InkGroup::default()
    });
    let (_, back) = write_and_read(page(vec![content]));
    let g = groups(&back)[0];
    assert_eq!(g.shape.unwrap().kind, InkShapeKind::Oval);
    assert_eq!(g.strokes[0].points.len(), 51);
}

#[test]
fn shape_objects_list_their_properties_in_ascending_order_as_observed() {
    let content: Vec<PageContent> = KINDS
        .iter()
        .map(|k| group(*k, 2_000, InkPen::default()))
        .collect();
    let w = write_section(&section(page(content)), &WriteOptions::default()).unwrap();
    let text = render(&structure(&w.bytes));
    let mut containers = 0;
    for line in text.lines() {
        if !line.contains("object ") {
            continue;
        }
        let ink = [
            "0x00060014",
            "0x0002003b",
            "0x00020047",
            "0x00120048",
            "0x00020054",
        ]
        .iter()
        .any(|j| line.contains(&format!("jcid={j}")));
        if !ink {
            continue;
        }
        let props = line.split_once(" [").map_or("", |(_, p)| p);
        let ids: Vec<u32> = props
            .split("0x")
            .skip(1)
            .filter_map(|w| w.split(':').next())
            .filter_map(|h| u32::from_str_radix(h, 16).ok())
            .collect();
        assert!(ids.windows(2).all(|p| p[0] <= p[1]), "{line}");
        if line.contains("jcid=0x00060014") {
            containers += 1;
            // The container of every shape has its kind byte and one geometry array.
            assert!(ids.contains(&0x1d4f), "{line}");
            assert!(ids.contains(&0x1dac) != ids.contains(&0x1daa), "{line}");
            assert_eq!(ids.contains(&0x3630), ids.contains(&0x1dac), "{line}");
        }
    }
    assert_eq!(containers, KINDS.len());
}

#[test]
fn the_page_counters_count_every_stroke_of_the_shapes() {
    // A line (1 stroke) and an arrow (2 strokes): the summary counts 3.
    let (bytes, _) = write_and_read(page(vec![
        group(InkShapeKind::Line, 1_000, InkPen::default()),
        group(InkShapeKind::Arrow, 9_000, InkPen::default()),
    ]));
    let text = render(&structure(&bytes));
    let summary = text
        .lines()
        .find(|l| l.contains("object ") && l.contains("jcid=0x00020054"))
        .unwrap();
    assert!(summary.contains("0x3654:"), "{summary}");
}

#[test]
fn the_page_color_and_the_observed_rule_presets_round_trip() {
    for preset in [1u8, 2, 7] {
        let mut p = page(Vec::new());
        p.color = Some(Rgb(0xFF, 0xC8, 0xC8));
        let line = [0x11, 0x22, 0x33, 0xFF];
        let margin = if preset == 7 {
            line
        } else {
            [0xFF, 0x50, 0x50, 0xFF]
        };
        p.rules = Some(PageRules {
            preset,
            sets: vec![
                RuleSet {
                    angle: Some(0.0),
                    spacing: None,
                    color: Some(line),
                },
                RuleSet {
                    angle: Some(90.0),
                    spacing: None,
                    color: Some(margin),
                },
            ],
        });
        let (bytes, back) = write_and_read(p);
        let got = &back.pages[0];
        assert_eq!(got.color, Some(Rgb(0xFF, 0xC8, 0xC8)));
        let rules = got.rules.as_ref().unwrap();
        assert_eq!(rules.preset, preset);
        assert_eq!(rules.sets.len(), 2);
        assert_eq!(rules.sets[0].angle, Some(0.0));
        assert_eq!(rules.sets[1].angle, Some(90.0));
        assert_eq!(rules.sets[0].color, Some(line));
        assert_eq!(rules.sets[1].color, Some(margin));
        assert!(rules.sets[0].spacing.unwrap() > 0.0);
        let text = render(&structure(&bytes));
        let page_node = text
            .lines()
            .find(|l| l.contains("object ") && l.contains("jcid=0x0006000b"))
            .unwrap();
        for id in ["0x1d2a:", "0x352c:", "0x352d:", "0x1cd5:", "0x1cd8:"] {
            assert!(page_node.contains(id), "{id} in {page_node}");
        }
    }
}

#[test]
fn a_page_without_a_look_has_none_of_its_properties() {
    let (bytes, back) = write_and_read(page(Vec::new()));
    assert!(back.pages[0].color.is_none() && back.pages[0].rules.is_none());
    let text = render(&structure(&bytes));
    for id in ["0x1d2a:", "0x352c:", "0x1cd5:"] {
        assert!(!text.contains(id), "{id}");
    }
}

#[test]
fn an_unobserved_preset_keeps_its_id_and_says_so() {
    let mut p = page(Vec::new());
    p.rules = Some(PageRules {
        preset: 5,
        sets: vec![RuleSet {
            angle: Some(0.0),
            spacing: Some(0.05),
            color: None,
        }],
    });
    let w = write_section(&section(p), &WriteOptions::default()).unwrap();
    assert!(w.notes.iter().any(|n| n.detail.contains("preset 5")));
    let r = read_section(&w.bytes, &NoFiles, &ReadOptions::default()).unwrap();
    assert_eq!(r.value.pages[0].rules.as_ref().unwrap().preset, 5);
}
