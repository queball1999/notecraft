//! Building a PDF export from the session (PR 3.6): the page shown, or every page of the section
//! shown, as [`PdfPage`] values for [`crate::export::export_pdf`].
//!
//! A page the session has open is exported as it is now, unsaved text and ink included. A page
//! it has not read yet is read from its file, the way opening it would. Pages with no file
//! (the sample notebooks) export their text alone.

use notecraft_i18n::{t as tr, t_args as tr_args};
use std::collections::BTreeMap;
use std::path::PathBuf;

use notecraft_canvas::picture::{load_picture, Picture};
use notecraft_core::Vec2;
use notecraft_markdown::{parse_frontmatter, LinkIndex};
use notecraft_model::{Container, PageRef};
use notecraft_storage::{find_canvas_block, read_canvas, read_page_file};

use super::attach::attachment_path_in;
use super::page_style::style_from_text;
use super::Session;
use crate::export::{
    export_html, export_pdf, preview_sheets, sniff_mime, HtmlAsset, HtmlAssets, HtmlError,
    HtmlInput, HtmlOptions, HtmlOutput, PdfError, PdfFonts, PdfInput, PdfOptions, PdfOutput,
    PdfPage, PictureSource, PreviewSheet, MAX_ATTACHMENT_BYTES, MAX_ORIGINAL_BYTES,
    MAX_PICTURE_BYTES,
};
use crate::view::PageStyle;

/// Most pages one section export takes.
pub const MAX_EXPORT_PAGES: usize = 2_000;

/// What an export covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfScope {
    /// The page shown now.
    Page,
    /// Every page of the section shown now, in page list order.
    Section,
}

impl PdfScope {
    /// The `scope` argument value of `file.export_pdf`.
    pub fn id(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Section => "section",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "page" => Some(Self::Page),
            "section" => Some(Self::Section),
            _ => None,
        }
    }
}

/// The pages of one export with what they need besides their text: where their pictures live
/// and the pages their links can reach.
pub struct PdfJob {
    pub pages: Vec<PdfPage>,
    /// The pages of the whole notebook, for resolving page links.
    pub links: LinkIndex,
    /// The folder of each page (page id to folder), where its relative links start.
    folders: BTreeMap<String, PathBuf>,
    /// The name for the PDF's properties: the page or section name.
    pub title: String,
}

impl PdfJob {
    /// A file name to suggest for the PDF, without the extension.
    pub fn file_stem(&self) -> String {
        stem_of(&self.title)
    }

    /// Write the job to PDF bytes.
    pub fn export(
        &self,
        tags: &notecraft_markdown::TagSet,
        fonts: &PdfFonts,
        options: &PdfOptions,
    ) -> Result<PdfOutput, PdfError> {
        export_pdf(&PdfInput {
            pages: &self.pages,
            tags,
            links: Some(&self.links),
            pictures: self,
            fonts,
            options,
            title: &self.title,
        })
    }
}

impl PdfJob {
    /// The first `max` sheets as drawing operations, for the print preview. The same layout and
    /// cuts as [`PdfJob::export`].
    pub fn preview(
        &self,
        tags: &notecraft_markdown::TagSet,
        fonts: &PdfFonts,
        options: &PdfOptions,
        max: usize,
    ) -> Result<Vec<PreviewSheet>, PdfError> {
        preview_sheets(
            &PdfInput {
                pages: &self.pages,
                tags,
                links: Some(&self.links),
                pictures: self,
                fonts,
                options,
                title: &self.title,
            },
            max,
        )
    }

    /// Write the job to one self-contained HTML string (File > Export > HTML).
    pub fn export_html(
        &self,
        tags: &notecraft_markdown::TagSet,
        options: &HtmlOptions,
    ) -> Result<HtmlOutput, HtmlError> {
        export_html(&HtmlInput {
            pages: &self.pages,
            tags,
            links: Some(&self.links),
            assets: self,
            options,
            title: &self.title,
        })
    }
}

impl HtmlAssets for PdfJob {
    fn asset(&self, page_id: &str, link: &str) -> Result<HtmlAsset, String> {
        let folder = self.folders.get(page_id).map(PathBuf::as_path);
        let path = attachment_path_in(folder, link)
            .ok_or_else(|| "not a picture file in this notebook".to_owned())?;
        let meta = std::fs::metadata(&path).map_err(|_| "the file is missing".to_owned())?;
        if !meta.is_file() {
            return Err("the file is missing".to_owned());
        }
        if meta.len() > MAX_PICTURE_BYTES as u64 {
            return Err("the picture is too large to embed".to_owned());
        }
        let bytes = std::fs::read(&path).map_err(|_| "the file could not be read".to_owned())?;
        let mime =
            sniff_mime(&bytes).ok_or_else(|| "not a PNG, JPEG, WebP, or SVG picture".to_owned())?;
        Ok(HtmlAsset { mime, bytes })
    }

    fn file(&self, page_id: &str, link: &str, max: usize) -> Result<Vec<u8>, String> {
        self.read_file(page_id, link, max)
    }
}

impl PdfJob {
    /// The bytes of the local file `link` names on page `page_id`, if it is at most `max` bytes.
    fn read_file(&self, page_id: &str, link: &str, max: usize) -> Result<Vec<u8>, String> {
        let folder = self.folders.get(page_id).map(PathBuf::as_path);
        let path = attachment_path_in(folder, link)
            .ok_or_else(|| "not a file in this notebook".to_owned())?;
        let meta = std::fs::metadata(&path).map_err(|_| "the file is missing".to_owned())?;
        if !meta.is_file() {
            return Err("the file is missing".to_owned());
        }
        if meta.len() > max as u64 {
            return Err("the file is too large to embed".to_owned());
        }
        std::fs::read(&path).map_err(|_| "the file could not be read".to_owned())
    }
}

impl PictureSource for PdfJob {
    fn picture(&self, page_id: &str, link: &str) -> Result<Picture, String> {
        let folder = self.folders.get(page_id).map(PathBuf::as_path);
        let path = attachment_path_in(folder, link)
            .ok_or_else(|| "not a picture file in this notebook".to_owned())?;
        load_picture(&path).map_err(|err| err.to_string())
    }

    fn original(&self, page_id: &str, link: &str) -> Result<Vec<u8>, String> {
        self.read_file(page_id, link, MAX_ORIGINAL_BYTES)
    }

    fn file(&self, page_id: &str, link: &str) -> Result<Vec<u8>, String> {
        self.read_file(page_id, link, MAX_ATTACHMENT_BYTES)
    }
}

/// The pages named by a print range such as `1-3, 5` as sorted 0-based positions in a section of
/// `count` pages. Numbers count from 1; `-3` and `3-` mean "up to 3" and "from 3 on". Every
/// number must be in 1 to `count`. An error is a short plain reason.
pub fn parse_page_range(text: &str, count: usize) -> Result<Vec<usize>, String> {
    if text.len() > 200 {
        return Err(tr("range-too-long"));
    }
    let number = |part: &str| -> Result<usize, String> {
        let n: usize = part
            .trim()
            .parse()
            .map_err(|_| tr_args("range-not-a-number", &[("part", part.trim().into())]))?;
        if n == 0 || n > count {
            return Err(tr_args(
                "range-out-of-section",
                &[("page", n.into()), ("count", count.into())],
            ));
        }
        Ok(n)
    };
    let mut picked = std::collections::BTreeSet::new();
    for piece in text.split(',') {
        let piece = piece.trim();
        if piece.is_empty() {
            continue;
        }
        let (first, last) = match piece.split_once('-') {
            None => {
                let n = number(piece)?;
                (n, n)
            }
            Some((a, b)) => {
                let first = if a.trim().is_empty() { 1 } else { number(a)? };
                let last = if b.trim().is_empty() {
                    count
                } else {
                    number(b)?
                };
                if first > last {
                    return Err(tr_args("range-backwards", &[("piece", piece.into())]));
                }
                (first, last)
            }
        };
        picked.extend((first..=last).map(|n| n - 1));
    }
    if picked.is_empty() {
        return Err(tr("range-empty"));
    }
    Ok(picked.into_iter().collect())
}

/// A file name (without extension) for a PDF of `title`: plain characters only.
fn stem_of(title: &str) -> String {
    let clean: String = title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let clean = clean.trim().trim_matches('.').to_owned();
    if clean.is_empty() {
        "NoteCraft".to_owned()
    } else {
        clean.chars().take(80).collect()
    }
}

impl Session {
    /// The file name (without extension) the save dialog starts with for `scope`: the page
    /// title or the section name.
    pub fn pdf_file_stem(&self, scope: PdfScope) -> String {
        let title = match scope {
            PdfScope::Page => self.current_page().map(|p| p.display_title().to_owned()),
            PdfScope::Section => self.current_section().map(|s| s.name.clone()),
        };
        stem_of(&title.unwrap_or_default())
    }

    /// The file name (without extension) the save dialog starts with for a notebook zip: the
    /// notebook name.
    pub fn notebook_file_stem(&self) -> String {
        stem_of(
            &self
                .current_notebook()
                .map(|n| n.name.clone())
                .unwrap_or_default(),
        )
    }

    /// The pages `scope` covers, ready for [`PdfJob::export`]. An error is a short plain
    /// reason, for example that no page is shown.
    pub fn pdf_job(&self, scope: PdfScope) -> Result<PdfJob, String> {
        self.pdf_job_pages(scope, None)
    }

    /// How many pages the section shown has, for choosing a page range to print.
    pub fn section_page_count(&self) -> usize {
        self.current_section().map_or(0, |s| s.pages.len())
    }

    /// [`Session::pdf_job`] for some pages of a section: `pages` holds 0-based positions in the
    /// section's page list (see [`parse_page_range`]) and is only read for [`PdfScope::Section`].
    pub fn pdf_job_pages(
        &self,
        scope: PdfScope,
        pages: Option<&[usize]>,
    ) -> Result<PdfJob, String> {
        let notebook = self
            .current_notebook()
            .ok_or_else(|| tr("export-no-notebook"))?;
        let section = self.current_section();
        let refs: Vec<&PageRef> = match scope {
            PdfScope::Page => self.current_page().into_iter().collect(),
            PdfScope::Section => section.map_or_else(Vec::new, |s| match pages {
                Some(picked) => picked.iter().filter_map(|i| s.pages.get(*i)).collect(),
                None => s.pages.iter().collect(),
            }),
        };
        if refs.is_empty() {
            return Err(match scope {
                PdfScope::Page => tr("export-no-page"),
                PdfScope::Section => tr("export-no-pages-in-section"),
            });
        }
        let title = match scope {
            PdfScope::Page => refs.first().map(|p| p.display_title().to_owned()),
            PdfScope::Section => section.map(|s| s.name.clone()),
        }
        .unwrap_or_default();
        let mut pages = Vec::new();
        let mut folders = BTreeMap::new();
        for page in refs.into_iter().take(MAX_EXPORT_PAGES) {
            if let Some(folder) = self
                .page_file_path(&page.id)
                .and_then(|file| file.parent().map(PathBuf::from))
            {
                folders.insert(page.id.clone(), folder);
            }
            pages.push(self.pdf_page(&notebook.id, page));
        }
        Ok(PdfJob {
            pages,
            links: self.link_index(),
            folders,
            title,
        })
    }

    /// A page's `created` time shown in the clock's zone: the file records an exact instant
    /// (with its zone offset, or `Z` for UTC), and the header under the title reads the wall
    /// time where the reader is. A time that names no zone, or is not RFC 3339, is shown as
    /// written.
    fn local_created(&self, created: String) -> String {
        let to = self.clock.offset_minutes();
        match crate::stamp::Stamp::parse_rfc3339(&created) {
            Some((stamp, Some(from))) => stamp
                .in_zone(from, to)
                .map_or(created, |local| local.rfc3339(to)),
            _ => created,
        }
    }

    /// The date and time shown under the title of page `page`: when it was created, as
    /// `Wednesday, October 14, 2026` and `3:27 PM`, read in the clock's zone (the engine clock
    /// is local time). `None` when the page is not loaded or its text has no readable
    /// `created` time and no file (a plain markdown page shows when its file was made).
    pub fn page_created_display(&self, page: &str) -> Option<(String, String)> {
        let offset = self.clock.offset_minutes();
        let from_text = self
            .page_text(page)
            .and_then(|text| created_of(text).or_else(|| frontmatter_time(text, "modified")))
            .map(|c| self.local_created(c))
            .and_then(|c| crate::stamp::Stamp::parse_rfc3339(&c))
            .map(|(stamp, _)| stamp);
        // A page without a stamp (a plain markdown page) shows when its file was made.
        let stamp = from_text.or_else(|| {
            let meta = std::fs::metadata(self.page_file_path(page)?).ok()?;
            let at = meta.created().or_else(|_| meta.modified()).ok()?;
            let secs = at.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
            crate::stamp::Stamp::from_unix(i64::try_from(secs).ok()? + i64::from(offset) * 60)
        })?;
        Some((stamp.long_date(), stamp.time()))
    }

    fn pdf_page(&self, notebook: &str, page: &PageRef) -> PdfPage {
        let path = crate::links::page_path(notebook, &page.id)
            .unwrap_or_default()
            .to_owned();
        let mut out = PdfPage {
            id: page.id.clone(),
            path,
            title: page.display_title().to_owned(),
            ..PdfPage::default()
        };
        if let Some(text) = self.page_text(&page.id) {
            // Open in the session: its own state is the newest.
            out.created = created_of(text).map(|c| self.local_created(c));
            out.text = visible(text);
            out.containers = self.page_containers(&page.id);
            out.objects = self.page_objects(&page.id).to_vec();
            out.z = self.page_z(&page.id).to_vec();
            out.strokes = self
                .ink
                .layer(&page.id)
                .map(|layer| layer.strokes().to_vec())
                .unwrap_or_default();
            out.shapes = self
                .page_shapes(&page.id)
                .map(|layer| layer.shapes().to_vec())
                .unwrap_or_default();
            out.style = self.page_styles.get(&page.id).copied().unwrap_or_default();
            return out;
        }
        let read = self
            .page_file_path(&page.id)
            .and_then(|file| read_page_file(&file).ok());
        if let Some(read) = read {
            let canvas = read_canvas(&read.text);
            out.created = created_of(&read.text).map(|c| self.local_created(c));
            out.text = visible(&read.text);
            out.containers = canvas
                .containers
                .iter()
                .map(|c| {
                    let width = c.w.unwrap_or(notecraft_model::container::DEFAULT_WIDTH);
                    Container::at(&c.id, Vec2::new(c.x, c.y), width)
                })
                .collect();
            out.objects = canvas
                .objects
                .iter()
                .map(|o| {
                    notecraft_model::PlacedObject {
                        id: o.id.clone(),
                        kind: if o.file {
                            notecraft_model::ObjectKind::File
                        } else {
                            notecraft_model::ObjectKind::Picture
                        },
                        src: o.src.clone(),
                        nth: o.nth,
                        pos: Vec2::new(o.x, o.y),
                    }
                    .clamped()
                })
                .collect();
            out.strokes = canvas.strokes;
            out.shapes = canvas.shapes;
            out.z = canvas.z;
            out.style = if read.truncated {
                PageStyle::default()
            } else {
                style_from_text(&read.text)
            };
        }
        out
    }
}

/// The page text without its canvas block (which holds positions and ink, never text).
fn visible(text: &str) -> String {
    match find_canvas_block(text) {
        Some(block) => text.get(..block.block.start).unwrap_or(text).to_owned(),
        None => text.to_owned(),
    }
}

/// The `created` time in the frontmatter, if there is one.
fn created_of(text: &str) -> Option<String> {
    frontmatter_time(text, "created")
}

/// The scalar frontmatter value `key` of `text`. The header falls back to `modified` when a
/// page has no `created` time, so OneNote pages without one still show a date, as OneNote does.
fn frontmatter_time(text: &str, key: &str) -> Option<String> {
    let fm = parse_frontmatter(text)?;
    match &fm.get(key)?.value {
        notecraft_markdown::Value::Scalar(value) => Some(value.clone()),
        _ => None,
    }
}

#[cfg(test)]
mod local_created_tests {
    #[test]
    fn the_header_shows_the_created_time_of_the_page() {
        use crate::stamp::Stamp;
        let stamp = Stamp::new(2026, 10, 14, 15, 27).expect("a valid stamp");
        assert_eq!(stamp.long_date(), "Wednesday, October 14, 2026");
        assert_eq!(stamp.time(), "3:27 PM");
        let mut session = Session::new();
        session.set_clock(Clock::zoned(|| Some(0), || -420));
        session.load_onenote_page(
            "nb/S/A.notecraft",
            "---\ncreated: 2026-11-05T22:15:42Z\n---\nbody\n".to_owned(),
        );
        assert_eq!(
            session.page_created_display("nb/S/A.notecraft"),
            Some((
                "Thursday, November 5, 2026".to_owned(),
                "3:15 PM".to_owned()
            ))
        );
        session.load_onenote_page("nb/S/B.notecraft", "no frontmatter\n".to_owned());
        assert_eq!(session.page_created_display("nb/S/B.notecraft"), None);
        // No created time: the modified time is shown instead of nothing.
        session.load_onenote_page(
            "nb/S/C.notecraft",
            "---\nmodified: 2026-11-05T22:15:42Z\n---\nbody\n".to_owned(),
        );
        assert_eq!(
            session.page_created_display("nb/S/C.notecraft"),
            Some((
                "Thursday, November 5, 2026".to_owned(),
                "3:15 PM".to_owned()
            ))
        );
        assert_eq!(session.page_created_display("nb/S/none.notecraft"), None);
    }

    use crate::session::Session;
    use crate::stamp::Clock;

    #[test]
    fn the_header_time_is_shown_in_the_clock_zone() {
        let mut session = Session::new();
        session.set_clock(Clock::zoned(|| Some(0), || -420));
        // 22:15 UTC is 3:15 PM in US Mountain time, on the same date.
        assert_eq!(
            session.local_created("2026-11-05T22:15:42Z".to_owned()),
            "2026-11-05T15:15:00-07:00"
        );
        // A time with its own offset moves to the clock's zone; the date can change.
        assert_eq!(
            session.local_created("2026-11-06T02:30:00+05:30".to_owned()),
            "2026-11-05T14:00:00-07:00"
        );
        // No zone, or not a time: shown as written.
        assert_eq!(
            session.local_created("2026-11-05T09:30".to_owned()),
            "2026-11-05T09:30"
        );
        assert_eq!(session.local_created("yesterday".to_owned()), "yesterday");
    }
}
