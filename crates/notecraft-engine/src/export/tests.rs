//! Golden tests for the PDF export: the PDF is read back with `lopdf` (a dev-dependency only)
//! and the text, page count, cut points, and link annotations are checked. A rasterized
//! comparison is not done: there is no pure-Rust PDF rasterizer practical to add to the tests.

use lopdf::{Dictionary, Document, Object};
use notecraft_core::{InkColor, InkPoint, InkTexture, InkTool, Stroke};
use notecraft_markdown::{LinkIndex, LinkPage, TagSet};
use notecraft_model::Container;

use super::*;

fn page(id: &str, title: &str, text: &str) -> PdfPage {
    PdfPage {
        id: id.to_owned(),
        path: format!("{id}.md"),
        title: title.to_owned(),
        text: text.to_owned(),
        ..PdfPage::default()
    }
}

struct Made {
    out: PdfOutput,
    doc: Document,
}

fn export_with(pages: &[PdfPage], options: &PdfOptions, links: Option<&LinkIndex>) -> Made {
    let fonts = PdfFonts::builtin();
    let tags = TagSet::default();
    let input = PdfInput {
        pages,
        tags: &tags,
        links,
        pictures: &NoPictures,
        fonts: &fonts,
        options,
        title: "Test",
    };
    let out = export_pdf(&input).expect("export");
    let doc = Document::load_mem(&out.bytes).expect("a valid pdf");
    Made { out, doc }
}

fn export(pages: &[PdfPage]) -> Made {
    export_with(pages, &PdfOptions::default(), None)
}

impl Made {
    fn text(&self, page: u32) -> String {
        self.doc.extract_text(&[page]).unwrap_or_default()
    }

    fn all_text(&self) -> String {
        (1..=self.out.page_count as u32)
            .map(|p| self.text(p))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn annotations(&self, page: u32) -> Vec<Dictionary> {
        let pages = self.doc.get_pages();
        let Some(id) = pages.get(&page) else {
            return Vec::new();
        };
        self.doc
            .get_page_annotations(*id)
            .map(|v| v.into_iter().cloned().collect())
            .unwrap_or_default()
    }
}

fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn text_is_real_selectable_text() {
    let made = export(&[page(
        "nb/a.md",
        "Plan",
        "# Heading\n\nHello **bold** and *italic* world.\n\n- one\n- two\n",
    )]);
    assert_eq!(made.out.page_count, 1);
    let text = squash(&made.all_text());
    for needle in [
        "Plan", "Heading", "Hello", "bold", "italic", "world.", "one", "two",
    ] {
        assert!(text.contains(needle), "missing {needle:?} in {text:?}");
    }
    assert!(text.contains("Page 1 of 1"), "{text:?}");
}

#[test]
fn a_long_page_is_cut_between_lines_of_text() {
    let mut body = String::new();
    for i in 0..160 {
        body.push_str(&format!("Line number {i} of a long page\n\n"));
    }
    let made = export(&[page("nb/long.md", "Long", &body)]);
    assert!(made.out.page_count >= 3, "pages: {}", made.out.page_count);
    // Every cut falls in a gap: the tiles tile the page and each line's text appears whole on
    // exactly one PDF page.
    let tiles = &made.out.tiles;
    for pair in tiles.windows(2) {
        assert_eq!(pair[0].bottom, pair[1].top);
    }
    for i in 0..160 {
        let needle = format!("Line number {i} of a long page");
        let hits = (1..=made.out.page_count as u32)
            .filter(|p| squash(&made.text(*p)).contains(&needle))
            .count();
        assert_eq!(hits, 1, "{needle}");
    }
    // The title is on the first page only; the footer counts the pages.
    assert!(squash(&made.text(1)).contains("Long"));
    assert!(!squash(&made.text(2)).contains("Long Line"));
    let total = made.out.page_count;
    assert!(squash(&made.text(2)).contains(&format!("Page 2 of {total}")));
}

#[test]
fn urls_and_page_links_become_link_annotations() {
    let links = LinkIndex::new(vec![
        LinkPage::new("nb/a.md", "a.md"),
        LinkPage::new("nb/b.md", "b.md"),
        LinkPage::new("nb/c.md", "c.md"),
    ]);
    let a = page(
        "nb/a.md",
        "A",
        "See [the site](https://example.com/x) and [[b]] and [[c]] and [[Nowhere]].\n",
    );
    let b = page("nb/b.md", "B", "Back to [[a]].\n");
    let made = export_with(&[a, b], &PdfOptions::default(), Some(&links));
    assert_eq!(made.out.page_count, 2);
    let first = made.annotations(1);
    let uris: Vec<String> = first
        .iter()
        .filter_map(|d| d.get(b"A").ok())
        .filter_map(|a| match a {
            Object::Dictionary(d) => d
                .get(b"URI")
                .ok()
                .and_then(|u| u.as_str().ok())
                .map(|u| String::from_utf8_lossy(u).into_owned()),
            _ => None,
        })
        .collect();
    assert_eq!(uris, ["https://example.com/x"]);
    // [[b]] jumps inside the PDF (a destination); [[c]] is not in this export and [[Nowhere]]
    // does not exist, so neither is a link.
    let jumps = first.iter().filter(|d| d.has(b"Dest")).count();
    assert_eq!(jumps, 1, "annotations: {first:?}");
    assert_eq!(first.len(), 2);
    assert_eq!(
        made.annotations(2)
            .iter()
            .filter(|d| d.has(b"Dest"))
            .count(),
        1
    );
}

#[test]
fn a_page_style_picks_the_paper() {
    let mut a4 = page("nb/a.md", "A4", "Hello\n");
    a4.style.paper_size = notecraft_canvas::PaperSize::A4;
    let made = export(&[a4]);
    let pages = made.doc.get_pages();
    let id = pages.values().next().copied().expect("a page");
    let media = made
        .doc
        .get_object(id)
        .and_then(Object::as_dict)
        .and_then(|d| d.get(b"MediaBox"))
        .and_then(Object::as_array)
        .expect("media box")
        .iter()
        .filter_map(|o| o.as_float().ok())
        .collect::<Vec<_>>();
    assert!(
        (media[2] - 595.3).abs() < 0.5 && (media[3] - 841.9).abs() < 0.5,
        "{media:?}"
    );
}

#[test]
fn ink_tables_code_quotes_and_placed_containers_export() {
    let mut p = page(
        "nb/mix.md",
        "Mix",
        "| a | b |\n|---|---|\n| 1 | 2 |\n\n```\nlet x = 1;\n```\n\n> quoted text\n\n<!-- notecraft:container id=c1 -->\nPlaced note\n",
    );
    p.containers = vec![Container::at(
        "c1",
        notecraft_core::Vec2::new(300.0, 400.0),
        300.0,
    )];
    p.strokes = vec![
        Stroke {
            id: "s1".into(),
            tool: InkTool::Pen,
            color: InkColor::BLACK,
            width: 3.0,
            texture: InkTexture::Plain,
            points: vec![
                InkPoint::new(50.0, 500.0, 0.5),
                InkPoint::new(200.0, 560.0, 1.0),
            ],
        },
        Stroke {
            id: "s2".into(),
            tool: InkTool::Highlighter,
            color: InkColor([255, 235, 59, 255]),
            width: 18.0,
            texture: InkTexture::Plain,
            points: vec![
                InkPoint::new(50.0, 140.0, 0.5),
                InkPoint::new(300.0, 140.0, 0.5),
            ],
        },
    ];
    let made = export(&[p]);
    let text = squash(&made.all_text());
    for needle in ["quoted text", "Placed note", "let x = 1;"] {
        assert!(text.contains(needle), "missing {needle:?} in {text:?}");
    }
    let raw = String::from_utf8_lossy(&made.out.bytes).into_owned();
    // The highlighter is a multiply blend.
    assert!(raw.contains("/Multiply"));
}

#[test]
fn an_empty_list_of_pages_is_an_error_and_an_empty_page_still_exports() {
    let fonts = PdfFonts::builtin();
    let tags = TagSet::default();
    let options = PdfOptions::default();
    let none = PdfInput {
        pages: &[],
        tags: &tags,
        links: None,
        pictures: &NoPictures,
        fonts: &fonts,
        options: &options,
        title: "",
    };
    assert_eq!(export_pdf(&none).err(), Some(PdfError::NoPages));
    let made = export(&[page("nb/e.md", "", "")]);
    assert_eq!(made.out.page_count, 1);
}

struct Pictures;

impl PictureSource for Pictures {
    fn picture(
        &self,
        _page_id: &str,
        link: &str,
    ) -> Result<notecraft_canvas::picture::Picture, String> {
        if link == "missing.png" {
            return Err("the file is missing".to_owned());
        }
        Ok(notecraft_canvas::picture::Picture {
            width: 40,
            height: 20,
            texture_width: 4,
            texture_height: 2,
            rgba: [[200u8, 30, 30, 255]; 8].concat(),
        })
    }
}

#[test]
fn pictures_are_embedded_and_missing_ones_are_labeled_boxes() {
    let fonts = PdfFonts::builtin();
    let tags = TagSet::default();
    let options = PdfOptions::default();
    let pages = [page(
        "nb/p.md",
        "Pics",
        "![ok](photo.png)\n\n![gone](missing.png)\n\nafter\n",
    )];
    let input = PdfInput {
        pages: &pages,
        tags: &tags,
        links: None,
        pictures: &Pictures,
        fonts: &fonts,
        options: &options,
        title: "Pics",
    };
    let out = export_pdf(&input).expect("export");
    let doc = Document::load_mem(&out.bytes).expect("a valid pdf");
    let images = doc
        .objects
        .values()
        .filter(|o| match o {
            Object::Stream(s) => s
                .dict
                .get(b"Subtype")
                .and_then(Object::as_name)
                .is_ok_and(|n| n == b"Image"),
            _ => false,
        })
        .count();
    assert!(images >= 1, "no image object");
    let text = squash(&doc.extract_text(&[1]).unwrap_or_default());
    assert!(
        text.contains("Picture not shown: gone (the file is missing)"),
        "{text}"
    );
    assert!(text.contains("after"));
}

#[test]
fn a_link_to_a_later_page_jumps_to_that_pdf_page() {
    let links = LinkIndex::new(vec![
        LinkPage::new("nb/a.md", "a.md"),
        LinkPage::new("nb/b.md", "b.md"),
    ]);
    let mut long = String::new();
    for i in 0..120 {
        long.push_str(&format!("Filler line {i}\n\n"));
    }
    let a = page("nb/a.md", "A", &format!("{long}[[b]]\n"));
    let b = page("nb/b.md", "B", "Target page\n");
    let made = export_with(&[a, b], &PdfOptions::default(), Some(&links));
    let b_first = made
        .out
        .tiles
        .iter()
        .position(|t| t.page == 1)
        .expect("a tile for b") as u32
        + 1;
    let pages = made.doc.get_pages();
    let target_id = pages[&b_first];
    let mut found = false;
    for p in 1..=made.out.page_count as u32 {
        for annotation in made.annotations(p) {
            let dest = annotation.get(b"Dest").ok().and_then(|d| match d {
                Object::Reference(id) => made.doc.get_object(*id).ok(),
                other => Some(other),
            });
            if let Some(Object::Array(dest)) = dest {
                found |= dest.first().and_then(|o| o.as_reference().ok()) == Some(target_id);
            }
        }
    }
    assert!(found, "no link jumps to page {b_first}");
}

#[test]
fn bold_italic_and_code_stay_real_text_with_the_built_in_fonts() {
    let made = export(&[page(
        "nb/f.md",
        "Faces",
        "***both*** and `mono` and ~~gone~~\n",
    )]);
    let text = squash(&made.all_text());
    assert!(
        text.contains("both") && text.contains("mono") && text.contains("gone"),
        "{text}"
    );
}

#[test]
fn options_change_the_paper_and_what_is_drawn() {
    let p = page("nb/o.md", "Opts", "Body\n");
    let landscape = PdfOptions {
        orientation: Orientation::Landscape,
        include_title: false,
        footer: false,
        ..PdfOptions::default()
    };
    let made = export_with(std::slice::from_ref(&p), &landscape, None);
    let text = squash(&made.all_text());
    assert!(text.contains("Body"));
    assert!(!text.contains("Opts"), "{text}");
    assert!(!text.contains("Page 1"), "{text}");
    let pages = made.doc.get_pages();
    let id = pages.values().next().copied().expect("a page");
    let media: Vec<f32> = made
        .doc
        .get_object(id)
        .and_then(Object::as_dict)
        .and_then(|d| d.get(b"MediaBox"))
        .and_then(Object::as_array)
        .expect("media box")
        .iter()
        .filter_map(|o| o.as_float().ok())
        .collect();
    assert!(media[2] > media[3], "{media:?}");
}

#[test]
fn a_wide_page_is_shrunk_to_fit_and_actual_size_is_not() {
    let wide = PdfPage {
        containers: vec![Container::at(
            "c1",
            notecraft_core::Vec2::new(1500.0, 200.0),
            600.0,
        )],
        ..page(
            "nb/w.md",
            "Wide",
            "<!-- notecraft:container id=c1 -->\nFar right\n",
        )
    };
    let fit = export_with(std::slice::from_ref(&wide), &PdfOptions::default(), None);
    let actual = export_with(
        std::slice::from_ref(&wide),
        &PdfOptions {
            fit: Fit::Actual,
            ..PdfOptions::default()
        },
        None,
    );
    assert!(squash(&fit.all_text()).contains("Far right"));
    // At actual size the far container is off the paper but the page still exports.
    assert_eq!(actual.out.page_count, 1);
}

#[test]
fn hostile_pages_export_without_panicking() {
    let deep = format!("{}x\n", "> ".repeat(500));
    let wide = format!("{}\n", "w".repeat(20_000));
    let weird = "\u{0}\u{7}\u{202e} a \u{1F600} b \u{300}\n\n| a |\n|--|\n\n$$\\frac{$$\n\n![x](../../etc/passwd)\n";
    for text in [deep.as_str(), wide.as_str(), weird] {
        let made = export(&[page("nb/h.md", "H", text)]);
        assert!(made.out.page_count >= 1);
    }
}

#[test]
fn equations_are_drawn_as_images_and_bad_ones_fall_back_to_source() {
    let good = export(&[page(
        "a.md",
        "A",
        "Before\n\n$$x^2 + y^2$$\n\nAfter $a+b$ inline\n",
    )]);
    let raw = String::from_utf8_lossy(&good.out.bytes).into_owned();
    assert!(raw.contains("/Image"), "formulas are drawn as images");
    let text = squash(&good.all_text());
    assert!(text.contains("Before") && text.contains("After"));
    let bad = export(&[page("b.md", "B", "$$\\frac{$$\n")]);
    assert_eq!(bad.out.page_count, 1);
}

fn preview_of(pages: &[PdfPage], options: &PdfOptions, max: usize) -> Vec<PreviewSheet> {
    let fonts = PdfFonts::builtin();
    let tags = TagSet::default();
    let input = PdfInput {
        pages,
        tags: &tags,
        links: None,
        pictures: &NoPictures,
        fonts: &fonts,
        options,
        title: "Test",
    };
    preview_sheets(&input, max).expect("preview")
}

fn sheet_text(sheet: &PreviewSheet) -> String {
    sheet
        .ops
        .iter()
        .filter_map(|op| match op {
            PreviewOp::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn the_preview_has_the_sheets_and_text_of_the_pdf() {
    let body: String = (1..=120)
        .map(|n| format!("Paragraph number {n} of the long page.\n\n"))
        .collect();
    let pages = [
        page("a", "Long", &body),
        page("b", "Short", "Little page.\n"),
    ];
    let options = PdfOptions::default();
    let made = export_with(&pages, &options, None);
    assert!(made.out.page_count > 2);
    let all = preview_of(&pages, &options, 100);
    assert_eq!(all.len(), made.out.page_count);
    for (sheet, tile) in all.iter().zip(&made.out.tiles) {
        assert_eq!(sheet.page, tile.page);
        assert_eq!(sheet.total, made.out.page_count);
    }
    let first = sheet_text(&all[0]);
    assert!(first.contains("Paragraph number 1 "), "{first}");
    assert!(first.contains(&format!("Page 1 of {}", made.out.page_count)));
    let last = all.last().expect("a sheet");
    assert!(sheet_text(last).contains("Little page."));
    // Letter portrait, in points.
    assert_eq!((all[0].width_pt, all[0].height_pt), (612.0, 792.0));
    // The cap on sheets holds.
    assert_eq!(preview_of(&pages, &options, 2).len(), 2);
}

#[test]
fn the_preview_follows_the_options_and_refuses_nothing() {
    let pages = [page("a", "Title Here", "Some text.\n")];
    let landscape = PdfOptions {
        orientation: Orientation::Landscape,
        footer: false,
        include_title: false,
        ..PdfOptions::default()
    };
    let sheets = preview_of(&pages, &landscape, 5);
    assert_eq!((sheets[0].width_pt, sheets[0].height_pt), (792.0, 612.0));
    let text = sheet_text(&sheets[0]);
    assert!(!text.contains("Page 1 of"), "{text}");
    assert!(!text.contains("Title Here"), "{text}");
    assert!(text.contains("Some text."), "{text}");
    // An empty page list is an error, not a panic.
    let fonts = PdfFonts::builtin();
    let tags = TagSet::default();
    let options = PdfOptions::default();
    let none = PdfInput {
        pages: &[],
        tags: &tags,
        links: None,
        pictures: &NoPictures,
        fonts: &fonts,
        options: &options,
        title: "",
    };
    assert_eq!(preview_sheets(&none, 3).unwrap_err(), PdfError::NoPages);
}

/// The decoded content stream of PDF page `n` as text.
fn content_of(made: &Made, n: u32) -> String {
    let id = *made.doc.get_pages().get(&n).expect("page");
    String::from_utf8_lossy(&made.doc.get_page_content(id)).into_owned()
}

#[test]
fn shapes_are_vector_paths_in_paint_order_under_the_ink() {
    use notecraft_core::{Shape, ShapeKind, Vec2};
    let mut p = page("nb/shapes.md", "Shapes", "Some text.\n");
    let mut boxed = Shape::from_corners(
        "a",
        ShapeKind::Rectangle,
        Vec2::new(100.0, 200.0),
        Vec2::new(300.0, 300.0),
        InkColor([200, 0, 0, 255]),
        4.0,
    );
    boxed.fill = Some(InkColor([0, 0, 255, 255]));
    boxed.rot = 30.0;
    let arrow = Shape::from_corners(
        "b",
        ShapeKind::Arrow,
        Vec2::new(100.0, 400.0),
        Vec2::new(300.0, 450.0),
        InkColor([0, 128, 0, 255]),
        2.0,
    );
    p.shapes = vec![boxed, arrow];
    p.strokes = vec![Stroke {
        id: "s1".into(),
        tool: InkTool::Pen,
        color: InkColor([255, 0, 255, 255]),
        width: 3.0,
        texture: InkTexture::Plain,
        points: vec![
            InkPoint::new(50.0, 250.0, 0.5),
            InkPoint::new(200.0, 260.0, 1.0),
        ],
    }];
    let made = export(&[p]);
    let content = content_of(&made, 1);
    // Fill blue, then the green arrow, then the magenta ink.
    let blue = content.find("0 0 1 rg").expect("blue fill");
    let green = content.find("0.50196").expect("green arrow");
    let magenta = content.find("1 0 1 rg").expect("ink");
    assert!(blue < green && green < magenta, "{content}");
    assert!(
        content.contains("0.78431374 0 0 RG 4 w"),
        "red outline, 4 wide"
    );
    // The box (100,200)-(300,300) turned 30 degrees about (200,250): first corner is exact.
    assert!(content.contains("138.39746 156.69873 m"), "{content}");
    // The arrow head is filled and stroked (B) in the outline color.
    assert!(content.contains("\nB\n"), "{content}");
    // Without shapes the colors are absent.
    let plain = export(&[page("nb/p.md", "Plain", "Some text.\n")]);
    assert!(!content_of(&plain, 1).contains("0 0 1 rg"));
}

mod extra;
