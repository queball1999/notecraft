//! PDF export (docs/printing.md, build_plan/05 PR 3.6): pages and sections to PDF bytes with no
//! window and no UI crate.
//!
//! [`export_pdf`] is a plain function from pages ([`PdfPage`]) and options to bytes. File >
//! Export (`file.export_pdf`) calls it, and so will printing and `notecraft-cli render`.
//!
//! ```text
//! PdfPage  -> layout (display list in page units) -> paginate (tiles) -> write (krilla) -> bytes
//! ```
//!
//! The writer is [`krilla`](https://crates.io/crates/krilla) (MIT OR Apache-2.0, pure Rust,
//! builds for wasm32); docs/architecture.md section 13 records the evaluation. Text is real
//! text in embedded font subsets, ink is variable-width filled paths, the highlighter uses the
//! multiply blend mode, and page links and URLs are link annotations.

mod display;
mod fonts;
mod html;
mod ink;
mod layout;
mod model;
mod notebook_zip;
mod order;
mod paginate;
mod preview;
mod shapes;
mod svg;
mod tags;
mod text;
mod write;

use std::collections::HashSet;
use std::panic::{catch_unwind, AssertUnwindSafe};

pub use fonts::{FontSource, PdfFonts};
pub use html::{
    export_html, sniff_mime, HtmlAsset, HtmlAssets, HtmlError, HtmlInput, HtmlOptions, HtmlOutput,
    NoAssets, MAX_HTML_BYTES, MAX_HTML_FILES_TOTAL, MAX_HTML_FILE_BYTES, MAX_PICTURE_BYTES,
};
pub use model::{
    Fit, NoPictures, Orientation, PdfError, PdfInput, PdfOptions, PdfOutput, PdfPage,
    PictureSource, Tile, MAX_ATTACHMENTS_TOTAL, MAX_ATTACHMENT_BYTES, MAX_ORIGINALS_TOTAL,
    MAX_ORIGINAL_BYTES,
};
pub use notebook_zip::{
    is_excluded as zip_excludes, zip_notebook, ZipError, ZipReport, MAX_ZIP_BYTES, MAX_ZIP_ENTRIES,
};
pub use paginate::{cut as cut_points, POINTS_PER_UNIT};
pub use preview::{PreviewOp, PreviewSheet, MAX_PREVIEW_SHEETS};

/// Write `input.pages` to one PDF, each page cut into as many PDF pages as it needs.
///
/// Never panics: a failure inside the writer comes back as [`PdfError::Write`].
pub fn export_pdf(input: &PdfInput<'_>) -> Result<PdfOutput, PdfError> {
    if input.pages.is_empty() {
        return Err(PdfError::NoPages);
    }
    catch_unwind(AssertUnwindSafe(|| build(input))).unwrap_or_else(|_| {
        Err(PdfError::Write(
            "an internal error stopped the export".to_owned(),
        ))
    })
}

/// The first `max` sheets of the job as drawing operations, for the print preview. Same plan as
/// [`export_pdf`]. Never panics.
pub fn preview_sheets(input: &PdfInput<'_>, max: usize) -> Result<Vec<PreviewSheet>, PdfError> {
    catch_unwind(AssertUnwindSafe(|| preview::build(input, max))).unwrap_or_else(|_| {
        Err(PdfError::Write(
            "an internal error stopped the preview".to_owned(),
        ))
    })
}

/// Lay out and cut every page: the plan both the PDF writer and the preview draw from.
fn plan(
    full_quality: bool,
    input: &PdfInput<'_>,
) -> Result<(Vec<write::Planned>, Vec<Tile>, fonts::FaceSet), PdfError> {
    let mut faces = fonts::FaceSet::new(input.fonts).ok_or(PdfError::NoFont)?;
    let export_pages: HashSet<String> = input.pages.iter().map(|p| p.id.clone()).collect();
    let env = layout::Env {
        tags: input.tags,
        links: input.links,
        pictures: input.pictures,
        export_pages: &export_pages,
        options: input.options,
        full_quality,
        original_budget: std::cell::Cell::new(if full_quality {
            model::MAX_ORIGINALS_TOTAL
        } else {
            0
        }),
    };
    let mut planned = Vec::with_capacity(input.pages.len());
    let mut tiles = Vec::new();
    let mut first = 0usize;
    for (index, page) in input.pages.iter().enumerate() {
        let laid = layout::lay_page(&env, &mut faces, page);
        let paper = layout::paper_for(input.options, page);
        let bounds = paginate::bounds(&laid);
        let geometry = paginate::geometry(bounds, paper, input.options);
        let cuts = paginate::cut(
            bounds.y0,
            bounds.y1,
            geometry.tile_height(),
            &laid.text_bands,
        );
        for (top, bottom) in &cuts {
            tiles.push(Tile {
                page: index,
                top: *top,
                bottom: *bottom,
            });
        }
        let count = cuts.len();
        planned.push(write::Planned {
            id: page.id.clone(),
            laid,
            geometry,
            tiles: cuts,
            style: page.style,
            first,
        });
        first += count;
    }
    Ok((planned, tiles, faces))
}

fn build(input: &PdfInput<'_>) -> Result<PdfOutput, PdfError> {
    let (planned, tiles, mut faces) = plan(true, input)?;
    let written = write::write_document(
        &planned,
        &mut faces,
        input.options,
        input.title,
        input.pictures,
    )?;
    Ok(PdfOutput {
        bytes: written.bytes,
        page_count: written.pages,
        tiles,
        files_embedded: written.files_embedded,
        files_left_out: written.files_left_out,
    })
}

#[cfg(test)]
mod empty_tests;
#[cfg(test)]
mod fonts_tests;
#[cfg(test)]
mod html_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod zorder_tests;
