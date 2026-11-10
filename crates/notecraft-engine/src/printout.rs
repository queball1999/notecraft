//! Rasterizing a PDF for Insert > File Printout (build_plan/05 PR 3.8, parity row AT-06).
//!
//! The rasterizer is `hayro` (Apache-2.0 OR MIT, pure Rust, no unsafe, CPU only); the choice
//! is recorded in docs/architecture.md section 15. Each page becomes a PNG whose size on the
//! canvas is the page's size in points scaled to 96 units per inch. Everything is bounded: the
//! file size, the page count, and the pixels of a page. A PDF that cannot be read, or is
//! password protected, is an error with a plain reason; a panic inside the rasterizer comes
//! back as an error too.

use std::panic::{catch_unwind, AssertUnwindSafe};

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{render, PixmapSettings, RenderCache, RenderSettings};

/// Largest PDF file taken, in bytes.
pub const MAX_PDF_BYTES: usize = 64 * 1024 * 1024;
/// Most pages one printout inserts; later pages are left out.
pub const MAX_PRINTOUT_PAGES: usize = 50;
/// Longest side of a page image, in pixels.
const MAX_SIDE_PX: f32 = 2000.0;
/// Pixels per PDF point: 2 is 144 dots per inch.
const BASE_SCALE: f32 = 2.0;
/// Widest a page is shown on the canvas, in page units (the rest is scaled down).
pub const MAX_SHOWN_WIDTH: f32 = 760.0;

/// One rasterized page.
#[derive(Clone, Debug)]
pub struct PrintoutPage {
    /// PNG bytes.
    pub png: Vec<u8>,
    /// Size of the image in pixels.
    pub pixel_width: u32,
    pub pixel_height: u32,
    /// Size to show on the canvas, in page units (96 per inch, at most
    /// [`MAX_SHOWN_WIDTH`] wide).
    pub width: f32,
    pub height: f32,
}

/// The pages of a printout.
#[derive(Clone, Debug)]
pub struct Printout {
    pub pages: Vec<PrintoutPage>,
    /// Pages of the PDF in all; more than `pages.len()` when the cap cut it short.
    pub total_pages: usize,
}

/// Rasterize the first [`MAX_PRINTOUT_PAGES`] pages of the PDF in `bytes`.
pub fn rasterize_pdf(bytes: &[u8]) -> Result<Printout, String> {
    if bytes.len() > MAX_PDF_BYTES {
        return Err("the PDF is too large (over 64 MB)".to_owned());
    }
    let data = bytes.to_vec();
    catch_unwind(AssertUnwindSafe(|| rasterize(data)))
        .unwrap_or_else(|_| Err("the PDF could not be drawn".to_owned()))
}

fn rasterize(data: Vec<u8>) -> Result<Printout, String> {
    let pdf = Pdf::new(data).map_err(|_| {
        "that file is not a PDF NoteCraft can read (it may be damaged or password protected)"
            .to_owned()
    })?;
    let pages = pdf.pages();
    let total = pages.len();
    if total == 0 {
        return Err("the PDF has no pages".to_owned());
    }
    let cache = RenderCache::new();
    let interpreter = InterpreterSettings::default();
    let settings = RenderSettings::default();
    let mut out = Vec::new();
    for page in pages.iter().take(MAX_PRINTOUT_PAGES) {
        let (w_pt, h_pt) = page.render_dimensions();
        if !(w_pt.is_finite() && h_pt.is_finite()) || w_pt < 1.0 || h_pt < 1.0 {
            continue;
        }
        let scale = BASE_SCALE.min(MAX_SIDE_PX / w_pt.max(h_pt));
        let pixmap = render(
            page,
            &cache,
            &interpreter,
            &settings,
            &PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: WHITE,
            },
        );
        let (pixel_width, pixel_height) = (u32::from(pixmap.width()), u32::from(pixmap.height()));
        let png = pixmap
            .into_png()
            .map_err(|_| "a page of the PDF could not be turned into a picture".to_owned())?;
        let units = 96.0 / 72.0;
        let shrink = (MAX_SHOWN_WIDTH / (w_pt * units)).min(1.0);
        out.push(PrintoutPage {
            png,
            pixel_width,
            pixel_height,
            width: (w_pt * units * shrink).max(1.0),
            height: (h_pt * units * shrink).max(1.0),
        });
    }
    if out.is_empty() {
        return Err("the PDF has no pages that can be drawn".to_owned());
    }
    Ok(Printout {
        pages: out,
        total_pages: total,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::cmd::Registry;
    use crate::export::{export_pdf, NoPictures, PdfFonts, PdfInput, PdfOptions, PdfPage};
    use crate::session::Session;

    /// A PDF of `pages` pages made by the PDF export itself.
    fn make_pdf(pages: usize) -> Vec<u8> {
        let list: Vec<PdfPage> = (0..pages)
            .map(|i| PdfPage {
                id: format!("nb/{i}.md"),
                path: format!("{i}.md"),
                title: format!("Printout page {i}"),
                text: "Some black words on the page.\n".to_owned(),
                ..PdfPage::default()
            })
            .collect();
        let fonts = PdfFonts::builtin();
        let tags = notecraft_markdown::TagSet::default();
        let options = PdfOptions::default();
        export_pdf(&PdfInput {
            pages: &list,
            tags: &tags,
            links: None,
            pictures: &NoPictures,
            fonts: &fonts,
            options: &options,
            title: "T",
        })
        .expect("pdf")
        .bytes
    }

    fn session(dir: &std::path::Path) -> Session {
        std::fs::create_dir_all(dir.join("Sec")).expect("section");
        std::fs::write(dir.join("Sec/One.md"), "# One\n\nBody.\n").expect("page");
        let mut session = Session::new();
        Registry::builtin()
            .run(
                &mut session,
                "file.open_notebook",
                json!({ "path": dir.to_string_lossy() }),
            )
            .expect("open");
        session
    }

    #[test]
    fn a_pdf_page_becomes_a_white_png_with_dark_text() {
        let out = rasterize_pdf(&make_pdf(2)).expect("rasterized");
        assert_eq!(out.total_pages, 2);
        assert_eq!(out.pages.len(), 2);
        let first = &out.pages[0];
        // Letter at 2 pixels per point.
        assert_eq!((first.pixel_width, first.pixel_height), (1224, 1584));
        assert!((first.width - 760.0).abs() < 1.0, "{}", first.width);
        let img = image::load_from_memory(&first.png).expect("png").to_rgba8();
        let dark = img
            .pixels()
            .filter(|p| p.0[0] < 100 && p.0[3] > 200)
            .count();
        let white = img.pixels().filter(|p| p.0[0] > 250).count();
        assert!(dark > 200, "text was drawn: {dark}");
        assert!(white > img.pixels().len() / 2, "paper is white");
    }

    #[test]
    fn files_that_are_not_pdfs_are_refused() {
        assert!(rasterize_pdf(b"not a pdf").is_err());
        assert!(rasterize_pdf(b"").is_err());
        assert!(rasterize_pdf(b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\n").is_err());
    }

    #[test]
    fn a_printout_attaches_the_pdf_and_places_each_page_below_it() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let mut session = session(&dir.path().join("nb"));
        let pdf = dir.path().join("report.pdf");
        std::fs::write(&pdf, make_pdf(2)).expect("pdf file");
        let registry = Registry::builtin();
        let out = registry
            .run(
                &mut session,
                "insert.file_printout",
                json!({ "path": pdf.to_string_lossy(), "x": 100.0, "y": 200.0 }),
            )
            .expect("printout")
            .value;
        assert_eq!(out["pages"], json!(2));
        let links: Vec<String> = out["links"]
            .as_array()
            .expect("links")
            .iter()
            .filter_map(|l| l.as_str().map(str::to_owned))
            .collect();
        let pdf_link = out["pdf"].as_str().expect("pdf link").to_owned();
        let section = dir.path().join("nb/Sec");
        // The PDF and both page images are stored beside the page.
        assert!(section.join(&pdf_link).is_file(), "{pdf_link}");
        for link in &links {
            assert!(
                section
                    .join(notecraft_storage::attachments::decode_link_path(link))
                    .is_file(),
                "{link}"
            );
        }
        let page = session.current_page().map(|p| p.id.clone()).expect("page");
        let text = session.page_text(&page).expect("text").to_owned();
        assert!(
            text.contains(&format!("[report.pdf]({pdf_link})")),
            "{text}"
        );
        assert!(
            text.contains(&format!("![report page 1]({})", links[0])),
            "{text}"
        );
        assert!(text.contains(&format!("![report page 2]({})", links[1])));
        // Each piece has a place: the icon at the point, the pages stacked below it.
        let placed = session.page_objects(&page).to_vec();
        assert_eq!(placed.len(), 3);
        assert_eq!((placed[0].pos.x, placed[0].pos.y), (100.0, 200.0));
        assert_eq!(placed[0].src, pdf_link);
        assert_eq!(placed[1].src, links[0]);
        assert_eq!(placed[1].pos.y, 200.0 + 44.0 + 12.0);
        let page_height = 792.0 * 96.0 / 72.0 * (760.0 / (612.0 * 96.0 / 72.0f32)).min(1.0);
        assert!((placed[2].pos.y - (placed[1].pos.y + page_height + 12.0)).abs() < 1.5);
        // One undo step takes it all back out (the files stay in attachments/).
        registry
            .run(&mut session, "edit.undo", json!({}))
            .expect("undo");
        let text = session.page_text(&page).expect("text").to_owned();
        assert!(!text.contains("report"), "{text}");
        assert!(session.page_objects(&page).is_empty());
    }

    #[test]
    fn a_printout_without_a_point_flows_with_the_text_and_bad_files_change_nothing() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let mut session = session(&dir.path().join("nb"));
        let registry = Registry::builtin();
        let bad = dir.path().join("fake.pdf");
        std::fs::write(&bad, b"hello").expect("file");
        for path in [bad.clone(), dir.path().join("missing.pdf")] {
            assert!(registry
                .run(
                    &mut session,
                    "insert.file_printout",
                    json!({ "path": path.to_string_lossy() })
                )
                .is_err());
        }
        let page = session.current_page().map(|p| p.id.clone()).expect("page");
        assert!(!session.page_text(&page).expect("text").contains("fake"));
        let good = dir.path().join("one.pdf");
        std::fs::write(&good, make_pdf(1)).expect("pdf");
        registry
            .run(
                &mut session,
                "insert.file_printout",
                json!({ "path": good.to_string_lossy() }),
            )
            .expect("printout");
        assert!(session.page_objects(&page).is_empty());
        let text = session.page_text(&page).expect("text").to_owned();
        assert!(
            text.contains("[one.pdf](") && text.contains("![one page 1]("),
            "{text}"
        );
    }
}
