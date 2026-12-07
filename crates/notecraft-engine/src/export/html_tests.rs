//! Golden tests for the HTML export (PR 3.8): structure, formatting, embedded pictures, inline
//! SVG for tags, ink, and shapes, in-file page links, and the guarantee that the file loads
//! nothing from outside.

use notecraft_core::{InkColor, InkPoint, InkTexture, InkTool, Shape, ShapeKind, Stroke, Vec2};
use notecraft_markdown::{LinkIndex, LinkPage, TagSet};
use notecraft_model::{Container, ObjectKind, PlacedObject};

use super::*;

/// A tiny valid PNG (1x1, red).
const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00,
    0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E,
    0x44, 0xAE, 0x42, 0x60, 0x82,
];

struct Assets;

impl HtmlAssets for Assets {
    fn file(&self, _page_id: &str, link: &str, max: usize) -> Result<Vec<u8>, String> {
        let bytes = match link {
            "attachments/budget.xlsx" => b"hello file".to_vec(),
            "attachments/notes.txt" => b"second file!".to_vec(),
            "attachments/big.bin" => vec![7u8; 2 * 1024 * 1024],
            _ => return Err("the file is missing".to_owned()),
        };
        if bytes.len() > max {
            return Err("the file is too large to embed".to_owned());
        }
        Ok(bytes)
    }

    fn asset(&self, _page_id: &str, link: &str) -> Result<HtmlAsset, String> {
        match link {
            "missing.png" => Err("the file is missing".to_owned()),
            "big.png" => Ok(HtmlAsset {
                mime: "image/png",
                bytes: vec![0u8; 2 * 1024 * 1024],
            }),
            _ => Ok(HtmlAsset {
                mime: "image/png",
                bytes: PNG.to_vec(),
            }),
        }
    }
}

fn page(id: &str, title: &str, text: &str) -> PdfPage {
    PdfPage {
        id: id.to_owned(),
        path: format!("{id}.md"),
        title: title.to_owned(),
        text: text.to_owned(),
        ..PdfPage::default()
    }
}

fn run_with(pages: &[PdfPage], options: &HtmlOptions, links: Option<&LinkIndex>) -> HtmlOutput {
    let tags = TagSet::default();
    export_html(&HtmlInput {
        pages,
        tags: &tags,
        links,
        assets: &Assets,
        options,
        title: "Test <Title>",
    })
    .expect("export")
}

fn export(pages: &[PdfPage]) -> HtmlOutput {
    run_with(pages, &HtmlOptions::default(), None)
}

#[test]
fn a_page_is_a_complete_document_with_inline_css_and_the_page_title() {
    let mut p = page("nb/a.md", "My Page", "Hello world.\n");
    p.created = Some("2026-11-08T10:12:00+00:00".to_owned());
    let out = export(&[p]);
    let html = &out.html;
    assert!(html.starts_with("<!doctype html>"));
    assert!(html.contains("<meta charset=\"utf-8\">"));
    // The document title is escaped.
    assert!(html.contains("<title>Test &lt;Title&gt;</title>"), "{html}");
    assert!(html.contains("<style>"));
    assert!(html.contains("<h1>My Page</h1>"));
    assert!(html.contains("<span>2026-11-08</span> <span>10:12</span>"));
    assert!(html.contains("<p>Hello world.</p>"));
    assert!(html.trim_end().ends_with("</html>"));
    assert_eq!(out.pages, 1);
    assert!(!out.truncated && out.pictures_left_out == 0);
}

#[test]
fn text_formatting_headings_lists_tables_code_and_quotes() {
    let text = "# Big\n\n## Smaller\n\n**bold** *it* ~~gone~~ `code` <u>under</u> H<sub>2</sub>O ==marked==\n\n- one\n- two\n\n3. three\n4. four\n\n- [ ] todo\n- [x] done\n\n| a | b |\n|:--|--:|\n| 1 | 2 |\n\n```rust\nlet x = 1 < 2;\n```\n\n> quoted\n\n---\n";
    let out = export(&[page("nb/f.md", "F", text)]);
    let html = &out.html;
    for needle in [
        "<h2 class=\"lv1\">Big</h2>",
        "<h3 class=\"lv2\">Smaller</h3>",
        "<strong>bold</strong>",
        "<em>it</em>",
        "<s>gone</s>",
        "<code>code</code>",
        "<u>under</u>",
        "<sub>2</sub>",
        "background-color:#",
        "<ul>",
        "<li>one</li>",
        "<ol start=\"3\">",
        "<input type=\"checkbox\" disabled aria-label=\"to do\">",
        "<input type=\"checkbox\" disabled checked aria-label=\"done\">",
        "<table>",
        "<th style=\"text-align:left\">a</th>",
        "<th style=\"text-align:right\">b</th>",
        "<td style=\"text-align:right\">2</td>",
        "<pre><code class=\"language-rust\">let x = 1 &lt; 2;</code></pre>",
        "<blockquote>",
        "<hr>",
    ] {
        assert!(html.contains(needle), "missing {needle:?} in {html}");
    }
}

#[test]
fn hostile_text_is_escaped_and_no_script_can_appear() {
    let text = "<script>alert(1)</script>\n\n[x](javascript:alert(1)) and [y](\"onmouseover=\"bad) <img src=x onerror=alert(1)>\n\n<div onclick=\"bad()\">raw</div>\n";
    let out = export(&[page("nb/h.md", "<b>T</b>", text)]);
    let html = &out.html;
    assert!(!html.contains("<script"), "{html}");
    assert!(!html.contains("<img src=x"), "{html}");
    assert!(!html.contains("href=\"javascript"), "{html}");
    assert!(html.contains("&lt;script&gt;"));
    assert!(html.contains("<h1>&lt;b&gt;T&lt;/b&gt;</h1>"));
    // Raw HTML blocks are shown as text, never run.
    assert!(html.contains("&lt;div onclick=&quot;bad()&quot;&gt;raw&lt;/div&gt;"));
}

#[test]
fn the_file_loads_nothing_from_outside() {
    let text = "![ok](photo.png)\n\n![web](https://example.com/p.png)\n\n[site](https://example.com/x)\n\n$x^2$\n";
    let out = export(&[page("nb/n.md", "N", text)]);
    let html = &out.html;
    // Every src is a data URI; no stylesheet, script, frame, or font link.
    let mut rest = html.as_str();
    while let Some(at) = rest.find(" src=\"") {
        rest = &rest[at + 6..];
        assert!(
            rest.starts_with("data:"),
            "external src near {:?}",
            &rest[..40.min(rest.len())]
        );
    }
    for banned in [
        "<link", "<script", "<iframe", "<object", "<embed", "@import", "url(http", "<base",
    ] {
        assert!(!html.contains(banned), "{banned} found");
    }
    // The only address in the file is the link the user wrote.
    let hrefs: Vec<&str> = html
        .match_indices("href=\"")
        .map(|(i, _)| &html[i + 6..])
        .collect();
    for h in hrefs {
        assert!(
            h.starts_with("https://example.com/x") || h.starts_with('#'),
            "{}",
            &h[..30.min(h.len())]
        );
    }
    // The web picture is not fetched: a labeled placeholder.
    assert!(html.contains("Picture not shown: web (pictures from the web are not loaded)"));
}

#[test]
fn pictures_are_data_uris_with_their_chosen_width_and_missing_ones_are_labeled() {
    let text = "![ok](photo.png)<!-- notecraft:width=200 -->\n\n![gone](missing.png)\n";
    let out = export(&[page("nb/p.md", "P", text)]);
    let html = &out.html;
    let b64 = super::svg::base64(PNG);
    assert!(
        html.contains(&format!("src=\"data:image/png;base64,{b64}\"")),
        "{html}"
    );
    assert!(html.contains("alt=\"ok\""));
    assert!(html.contains("width=\"200\" height=\"200\""), "{html}");
    assert!(html.contains("Picture not shown: gone (the file is missing)"));
}

#[test]
fn placed_pictures_files_and_containers_sit_at_their_place() {
    let text = "Flow note.\n\n![ok](photo.png)\n\n[budget.xlsx](attachments/budget.xlsx)\n\n<!-- notecraft:container id=c1 -->\nPlaced note\n";
    let mut p = page("nb/pl.md", "Placed", text);
    p.containers = vec![Container::at("c1", Vec2::new(300.0, 400.0), 250.0)];
    p.objects = vec![
        PlacedObject {
            id: "i1".into(),
            kind: ObjectKind::Picture,
            src: "photo.png".into(),
            nth: 0,
            pos: Vec2::new(500.0, 100.0),
        },
        PlacedObject {
            id: "f1".into(),
            kind: ObjectKind::File,
            src: "attachments/budget.xlsx".into(),
            nth: 0,
            pos: Vec2::new(60.0, 700.0),
        },
    ];
    let out = export(&[p]);
    let html = &out.html;
    assert!(
        html.contains(
            "class=\"container placed\" data-id=\"c1\" style=\"left:300px;top:400px;width:250px\">"
        ),
        "{html}"
    );
    assert!(html.contains("<figure class=\"placed\" style=\"left:500px;top:100px\"><img"));
    assert!(
        html.contains("<div class=\"placed\" style=\"left:60px;top:700px\"><div class=\"file\"")
    );
    assert!(html.contains("budget.xlsx</span>"));
    // The placed ones are not also in the flow.
    assert_eq!(html.matches("<img class=\"picture\"").count(), 1);
    assert_eq!(html.matches("class=\"file\"").count(), 1);
}

#[test]
fn small_attachments_are_download_links_with_the_file_inside() {
    let text = "[budget.xlsx](attachments/budget.xlsx)\n\n[notes.txt](attachments/notes.txt)\n";
    let out = export(&[page("nb/f.md", "Files", text)]);
    let html = &out.html;
    assert_eq!(out.files_embedded, 2);
    assert_eq!(out.files_left_out, 0);
    // "hello file" in base64, as a download link with the file's name.
    assert!(
        html.contains(
            "<a class=\"file-link\" download=\"budget.xlsx\" href=\"data:application/vnd.openxmlformats-officedocument.spreadsheetml.sheet;base64,aGVsbG8gZmlsZQ==\">"
        ),
        "{html}"
    );
    assert!(html.contains("download=\"notes.txt\" href=\"data:text/plain;base64,"));
    // Icon and name stay inside the link, and the file still loads nothing from outside.
    assert!(html.contains("budget.xlsx</span></a></div>"));
    assert!(!html.contains("href=\"http"));
}

#[test]
fn attachments_over_the_caps_stay_icon_and_name_and_are_counted() {
    let text = "[big](attachments/big.bin)\n\n[gone](attachments/gone.txt)\n\n[a](attachments/budget.xlsx)\n\n[b](attachments/notes.txt)\n";
    let page = page("nb/f.md", "Files", text);
    // The default per-file cap is 1 MiB: big.bin (2 MiB) and the missing file are left out.
    let out = export(std::slice::from_ref(&page));
    assert_eq!(out.files_embedded, 2);
    assert_eq!(out.files_left_out, 2);
    assert!(!out.html.contains("download=\"big.bin\""));
    assert!(out
        .html
        .contains("<div class=\"file\" title=\"attachments/big.bin\"><svg"));
    assert!(out
        .html
        .contains("attached file(s) are shown as an icon and name only"));
    // A small total cap keeps the first file and leaves the second out.
    let tight = run_with(
        std::slice::from_ref(&page),
        &HtmlOptions {
            max_files_total: 12,
            ..HtmlOptions::default()
        },
        None,
    );
    assert_eq!(tight.files_embedded, 1);
    assert_eq!(tight.files_left_out, 3);
    assert!(tight.html.contains("download=\"budget.xlsx\""));
    assert!(!tight.html.contains("download=\"notes.txt\""));
}

#[test]
fn equations_are_inline_images_with_their_source_as_alt_text() {
    let out = export(&[page(
        "nb/m.md",
        "M",
        "Inline $x^2 + y^2$ here.\n\n$$\\frac{a}{b}$$\n",
    )]);
    let html = &out.html;
    assert!(
        html.contains("<img class=\"math\" src=\"data:image/png;base64,"),
        "{html}"
    );
    assert!(html.contains("alt=\"$x^2 + y^2$\""), "{html}");
    assert!(html.contains("<img class=\"math display\""));
    assert!(html.contains("alt=\"$$\\frac{a}{b}$$\""));
}

#[test]
fn an_equation_that_does_not_parse_stays_as_source() {
    let out = export(&[page("nb/m2.md", "M", "Broken $\\frac{$ end.\n")]);
    assert!(out.html.contains("class=\"math-source\""), "{}", out.html);
}

#[test]
fn note_tags_become_inline_svg_icons() {
    let out = export(&[page("nb/t.md", "T", "#important buy milk\n\nplain line\n")]);
    let html = &out.html;
    assert!(
        html.contains("<span class=\"tags\"><svg class=\"tag\""),
        "{html}"
    );
    assert!(html.contains("viewBox=\"0 0 16 16\""));
    // The tag text is replaced by the icon.
    assert!(html.contains("buy milk"));
    assert!(!html.contains("#important"));
}

#[test]
fn ink_and_shapes_are_one_inline_svg_in_paint_order() {
    let mut p = page("nb/i.md", "Ink", "Text.\n");
    let mut boxed = Shape::from_corners(
        "a",
        ShapeKind::Rectangle,
        Vec2::new(100.0, 200.0),
        Vec2::new(300.0, 300.0),
        InkColor([200, 0, 0, 255]),
        4.0,
    );
    boxed.fill = Some(InkColor([0, 0, 255, 128]));
    boxed.rot = 30.0;
    p.shapes = vec![boxed];
    let stroke = |id: &str, tool: InkTool, color: [u8; 4], pressure: [f32; 3]| Stroke {
        id: id.into(),
        tool,
        color: InkColor(color),
        width: 4.0,
        texture: InkTexture::Plain,
        points: vec![
            InkPoint::new(50.0, 250.0, pressure[0]),
            InkPoint::new(120.0, 270.0, pressure[1]),
            InkPoint::new(200.0, 260.0, pressure[2]),
        ],
    };
    p.strokes = vec![
        stroke("s1", InkTool::Pen, [255, 0, 255, 255], [0.5, 0.5, 0.5]),
        stroke(
            "s2",
            InkTool::Highlighter,
            [255, 235, 59, 255],
            [0.5, 0.5, 0.5],
        ),
        stroke("s3", InkTool::Pen, [0, 128, 0, 255], [0.1, 1.0, 0.1]),
    ];
    let out = export(&[p]);
    let html = &out.html;
    assert_eq!(html.matches("<svg class=\"ink\"").count(), 1, "{html}");
    let shape = html
        .find("fill=\"#0000ff\" fill-opacity=\"0.5\"")
        .expect("blue fill");
    let outline = html
        .find("stroke=\"#c80000\" stroke-width=\"4\"")
        .expect("red outline");
    let highlighter = html.find("mix-blend-mode:multiply").expect("highlighter");
    let magenta = html.find("fill=\"#ff00ff\"").expect("pen");
    let green = html.find("fill=\"#008000\"").expect("pressure pen");
    // Shapes, then the highlighter, then the pens.
    assert!(shape < outline && outline < highlighter && highlighter < magenta && magenta < green);
    // The rotated rectangle's first corner is exact (same geometry as the PDF).
    assert!(html.contains("M138.4 156.7L311.6 256.7"), "{html}");
    assert!(html.contains("opacity=\"0.5\""), "highlighter strength");
    // Every stroke is exactly one filled outline path, with no stroke attributes.
    let overlay = &html[html.find("<svg class=\"ink\"").unwrap_or(0)..];
    for color in ["#ff00ff", "#ffeb3b", "#008000"] {
        assert_eq!(
            overlay.matches(&format!("fill=\"{color}\"")).count(),
            1,
            "{color}"
        );
    }
    assert!(!overlay.contains("stroke-linecap=\"round\" stroke-linejoin=\"round\"><path"));
}

/// The points of one path's ribbon before its first arc: the left side of the stroke.
fn left_side(html: &str, color: &str) -> Vec<(f32, f32)> {
    let at = html.find(&format!("fill=\"{color}\"")).expect("the stroke");
    let start = html[..at].rfind("<path d=\"").expect("a path") + "<path d=\"".len();
    let d = &html[start..start + html[start..].find('"').expect("end of d")];
    let ribbon = &d[..d.find('A').expect("a cap")];
    ribbon
        .split(['M', 'L'])
        .filter(|part| !part.trim().is_empty())
        .map(|part| {
            let mut n = part
                .split_whitespace()
                .map(|v| v.parse::<f32>().unwrap_or(0.0));
            (n.next().unwrap_or(0.0), n.next().unwrap_or(0.0))
        })
        .collect()
}

#[test]
fn ink_pressure_is_the_width_function_of_the_pdf_in_one_outline_path() {
    // A straight stroke whose pressure goes from none to full: the half width at each end is
    // `width_at(width, pressure) / 2`, the same as the canvas mesh the PDF writes.
    let mut p = page("nb/w.md", "W", "x\n");
    p.strokes = vec![Stroke {
        id: "w".into(),
        tool: InkTool::Pen,
        color: InkColor([1, 2, 3, 255]),
        width: 20.0,
        texture: InkTexture::Plain,
        points: vec![
            InkPoint::new(50.0, 100.0, 0.0),
            InkPoint::new(150.0, 100.0, 0.5),
            InkPoint::new(250.0, 100.0, 1.0),
        ],
    }];
    let out = export(&[p]);
    let left = left_side(&out.html, "#010203");
    let (first, last) = (left.first().copied(), left.last().copied());
    let (first, last) = (first.expect("a first point"), last.expect("a last point"));
    let half = |pressure: f32| notecraft_canvas::ink::width_at(20.0, pressure) / 2.0;
    assert!((first.0 - 50.0).abs() < 0.1 && ((first.1 - 100.0).abs() - half(0.0)).abs() < 0.1);
    assert!((last.0 - 250.0).abs() < 0.1 && ((last.1 - 100.0).abs() - half(1.0)).abs() < 0.1);
    assert!(half(1.0) > half(0.0) * 1.5, "the pen really varies");
    assert_eq!(out.html.matches("fill=\"#010203\"").count(), 1);
}

#[test]
fn a_page_without_ink_or_shapes_has_no_overlay() {
    let out = export(&[page("nb/n.md", "N", "Just text.\n")]);
    assert!(!out.html.contains("<svg class=\"ink\""));
}

#[test]
fn page_style_color_and_rules_follow_the_page() {
    use crate::view::PageStyle;
    use notecraft_canvas::RuleLines;
    let mut p = page("nb/s.md", "S", "Styled.\n");
    p.style = PageStyle {
        rule_lines: RuleLines::College,
        color: Some([0x20, 0x20, 0x30, 255]),
        ..PageStyle::default()
    };
    let out = export(&[p.clone()]);
    assert!(
        out.html.contains("background-color:#202030;"),
        "{}",
        out.html
    );
    assert!(out.html.contains("linear-gradient(to bottom"));
    assert!(out.html.contains("class=\"page dark\""));
    assert!(out.html.contains("class=\"margin\""));
    // Off by option.
    let plain = run_with(
        &[p],
        &HtmlOptions {
            page_style: false,
            ..HtmlOptions::default()
        },
        None,
    );
    assert!(!plain.html.contains("background-color:#202030"));
    assert!(!plain.html.contains("class=\"margin\""));
}

#[test]
fn page_links_are_anchors_inside_a_section_export() {
    let links = LinkIndex::new(vec![
        LinkPage::new("nb/a.md", "a.md"),
        LinkPage::new("nb/b.md", "b.md"),
        LinkPage::new("nb/c.md", "c.md"),
    ]);
    let a = page("nb/a.md", "A", "To [[b]], [[c]], and [[Nowhere]].\n");
    let b = page("nb/b.md", "B", "Back to [[a|the first]].\n");
    let out = run_with(&[a, b], &HtmlOptions::default(), Some(&links));
    let html = &out.html;
    assert!(html.contains("<section class=\"page\" id=\"page-1\""));
    assert!(html.contains("<section class=\"page\" id=\"page-2\""));
    assert!(
        html.contains("<a class=\"plink\" href=\"#page-2\">b</a>"),
        "{html}"
    );
    assert!(html.contains("<a class=\"plink\" href=\"#page-1\">the first</a>"));
    // c exists but is not in this export; Nowhere does not exist: both stay plain text.
    assert!(
        html.contains("<span class=\"plink\" title=\"A page that is not in this file\">c</span>")
    );
    assert!(html.contains("<span class=\"plink missing\""));
    // A contents list links to every page.
    assert!(html.contains("<nav class=\"toc\">"));
    assert!(html.contains("<a href=\"#page-2\">B</a>"));
    assert_eq!(out.pages, 2);
}

#[test]
fn a_single_page_has_no_contents_list() {
    let out = export(&[page("nb/a.md", "A", "x\n")]);
    assert!(!out.html.contains("<nav"));
}

#[test]
fn the_size_cap_leaves_out_pictures_and_says_so() {
    let big = "![one](big.png)\n\n![two](big.png)\n\n![three](big.png)\n";
    let options = HtmlOptions {
        max_bytes: RESERVE_FOR_TESTS + 4 * 1024 * 1024,
        ..HtmlOptions::default()
    };
    let out = run_with(&[page("nb/b.md", "B", big)], &options, None);
    // 2 MiB each as base64 is about 2.8 MiB: one fits, the others do not.
    assert_eq!(out.pictures_left_out, 2, "{}", out.pictures_left_out);
    assert!(out.html.len() < options.max_bytes);
    assert!(out.html.contains("2 picture(s) were left out"));
    assert!(out
        .html
        .contains("Picture not shown: two (left out: the file would pass its size limit)"));
    assert!(!out.truncated);
}

#[test]
fn text_past_the_cap_stops_the_export_with_a_note() {
    let long = "word ".repeat(40_000);
    let pages: Vec<PdfPage> = (0..40)
        .map(|i| page(&format!("nb/{i}.md"), &format!("P{i}"), &long))
        .collect();
    let options = HtmlOptions {
        max_bytes: RESERVE_FOR_TESTS + 1_000_000,
        ..HtmlOptions::default()
    };
    let out = run_with(&pages, &options, None);
    assert!(out.truncated);
    assert!(out.pages < 40 && out.pages >= 1);
    assert!(out.html.contains("reached its size limit"));
    assert!(out.html.trim_end().ends_with("</html>"));
}

#[test]
fn no_pages_is_an_error() {
    let tags = TagSet::default();
    let options = HtmlOptions::default();
    let result = export_html(&HtmlInput {
        pages: &[],
        tags: &tags,
        links: None,
        assets: &NoAssets,
        options: &options,
        title: "",
    });
    assert_eq!(result.err(), Some(HtmlError::NoPages));
}

#[test]
fn an_empty_page_still_exports() {
    let out = export(&[page("nb/e.md", "", "")]);
    assert!(out.html.contains("Untitled page"));
}

#[test]
fn mime_types_are_found_from_the_first_bytes() {
    assert_eq!(sniff_mime(PNG), Some("image/png"));
    assert_eq!(
        sniff_mime(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0]),
        Some("image/jpeg")
    );
    assert_eq!(sniff_mime(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
    assert_eq!(
        sniff_mime(b"<?xml version=\"1.0\"?><svg width=\"4\"></svg>"),
        Some("image/svg+xml")
    );
    assert_eq!(sniff_mime(b"MZ\x90\0"), None);
    assert_eq!(sniff_mime(b""), None);
}

/// The room the writer keeps for the closing markup; tests add their own budget to it.
const RESERVE_FOR_TESTS: usize = 16 * 1024;

#[test]
fn an_empty_page_exports_no_container_box() {
    let out = export(&[page("nb/e.md", "Empty", "")]);
    assert!(out.html.contains("<h1>Empty</h1>"));
    assert!(!out.html.contains("<p>"), "{}", out.html);
}
