//! The inputs and outputs of the PDF export (docs/printing.md sections 3 and 4).
//!
//! [`PdfPage`] is one page as plain data, so the same function serves File > Export, Print,
//! and the command line without a window. The session builds pages with
//! `Session::pdf_pages`; tests build them by hand.

use notecraft_canvas::picture::Picture;
use notecraft_canvas::PaperSize;
use notecraft_core::{Shape, Stroke};
use notecraft_markdown::{LinkIndex, TagSet};
use notecraft_model::{Container, PlacedObject};

use super::fonts::PdfFonts;
use crate::view::PageStyle;

/// Page orientation of the paper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Orientation {
    #[default]
    Portrait,
    Landscape,
}

/// How the canvas is scaled onto the paper.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Fit {
    /// Shrink the page so its width fits the paper; never enlarge (the default).
    #[default]
    Width,
    /// 100 percent: 96 canvas units are one inch.
    Actual,
    /// A fixed scale in percent (10 to 400).
    Percent(f32),
}

/// What the export draws and how.
#[derive(Clone, Debug)]
pub struct PdfOptions {
    /// Paper size; `None` uses each page's own style, and an automatic size is Letter.
    pub paper: Option<PaperSize>,
    pub orientation: Orientation,
    pub fit: Fit,
    /// The page title, its line, and the date (on by default).
    pub include_title: bool,
    /// The page's rule lines or grid behind the content (off by default).
    pub paper_lines: bool,
    /// The page's background color (off by default).
    pub page_color: bool,
    /// "Page n of m" in the footer (on by default).
    pub footer: bool,
}

impl Default for PdfOptions {
    fn default() -> Self {
        Self {
            paper: None,
            orientation: Orientation::Portrait,
            fit: Fit::Width,
            include_title: true,
            paper_lines: false,
            page_color: false,
            footer: true,
        }
    }
}

/// One page to export.
#[derive(Clone, Debug, Default)]
pub struct PdfPage {
    /// The page id, unique in the export.
    pub id: String,
    /// The page's path from its notebook folder, the place its links resolve from. Empty when
    /// the page has none (links then resolve from the notebook root).
    pub path: String,
    /// The title shown at the top.
    pub title: String,
    /// When the page was created, as written in its frontmatter (RFC 3339), if known.
    pub created: Option<String>,
    /// The markdown of the page without its canvas block (frontmatter included).
    pub text: String,
    /// The geometry of the containers that have a place of their own.
    pub containers: Vec<Container>,
    /// Pictures and files with a place of their own.
    pub objects: Vec<PlacedObject>,
    /// Ink, in paint order.
    pub strokes: Vec<Stroke>,
    /// Shapes, in paint order (over the text, under the ink).
    pub shapes: Vec<Shape>,
    /// The `z` list of the canvas block: the paint order across ink, shapes, pictures, files,
    /// and containers (docs/markdown.md section 3.4). Empty for the default order.
    pub z: Vec<String>,
    pub style: PageStyle,
}

/// Where the export gets pictures. A picture that cannot be had is drawn as a labeled box.
pub trait PictureSource {
    /// The decoded picture for `link` as written on page `page_id`, or a short plain reason.
    fn picture(&self, page_id: &str, link: &str) -> Result<Picture, String>;

    /// The bytes of the picture file itself, so the PDF can carry a PNG, JPEG, or WebP at its
    /// full resolution instead of the decoded copy (at most 2048 pixels a side). A source that
    /// cannot give them (or a picture over [`MAX_ORIGINAL_BYTES`]) keeps the decoded copy.
    fn original(&self, _page_id: &str, _link: &str) -> Result<Vec<u8>, String> {
        Err("the original file is not available".to_owned())
    }

    /// The bytes of an attached file, to embed in the PDF. A file over
    /// [`MAX_ATTACHMENT_BYTES`] is not embedded.
    fn file(&self, _page_id: &str, _link: &str) -> Result<Vec<u8>, String> {
        Err("the file is not available".to_owned())
    }
}

/// Largest picture file kept as is in the PDF, in bytes (16 MiB).
pub const MAX_ORIGINAL_BYTES: usize = 16 * 1024 * 1024;
/// Most picture file bytes kept as is in one PDF (128 MiB); later pictures use the decoded copy.
pub const MAX_ORIGINALS_TOTAL: usize = 128 * 1024 * 1024;
/// Largest file attachment embedded in a PDF, in bytes (16 MiB).
pub const MAX_ATTACHMENT_BYTES: usize = 16 * 1024 * 1024;
/// Most attachment bytes embedded in one PDF (64 MiB); later files are left out.
pub const MAX_ATTACHMENTS_TOTAL: usize = 64 * 1024 * 1024;

/// A picture source with no pictures: every picture is a labeled box.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoPictures;

impl PictureSource for NoPictures {
    fn picture(&self, _page_id: &str, _link: &str) -> Result<Picture, String> {
        Err("pictures are not available".to_owned())
    }
}

/// Everything an export needs.
pub struct PdfInput<'a> {
    pub pages: &'a [PdfPage],
    pub tags: &'a TagSet,
    /// The pages page links resolve against; with `None` no page link becomes an annotation.
    pub links: Option<&'a LinkIndex>,
    pub pictures: &'a dyn PictureSource,
    pub fonts: &'a PdfFonts,
    pub options: &'a PdfOptions,
    /// The document title in the PDF properties.
    pub title: &'a str,
}

/// Where a page was cut.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    /// Index into `PdfInput::pages`.
    pub page: usize,
    /// Top and bottom of this PDF page's slice of the canvas, in page units.
    pub top: f32,
    pub bottom: f32,
}

/// The finished PDF.
#[derive(Clone, Debug)]
pub struct PdfOutput {
    pub bytes: Vec<u8>,
    /// Number of PDF pages.
    pub page_count: usize,
    /// One entry per PDF page, in order.
    pub tiles: Vec<Tile>,
    /// File attachments embedded in the PDF (each distinct file once).
    pub files_embedded: usize,
    /// File attachments drawn as icon and name only, because the file is missing, over the
    /// per-file cap ([`MAX_ATTACHMENT_BYTES`]), or would pass the total cap
    /// ([`MAX_ATTACHMENTS_TOTAL`]).
    pub files_left_out: usize,
}

/// Why an export did not produce a PDF.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PdfError {
    /// There is nothing to export.
    NoPages,
    /// The fonts given cannot draw text.
    NoFont,
    /// The PDF writer failed; the text is a short reason.
    Write(String),
}

impl std::fmt::Display for PdfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoPages => f.write_str("there is no page to export"),
            Self::NoFont => f.write_str("no usable font was found for the PDF"),
            Self::Write(why) => write!(f, "the PDF could not be written: {why}"),
        }
    }
}

impl std::error::Error for PdfError {}
