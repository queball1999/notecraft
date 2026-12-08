//! File pickers. The shell asks a [`FilePicker`] when a file command arrives without a path;
//! the desktop app supplies one backed by the OS dialogs, and tests supply a fake.
use crate::i18n::tr;

/// Asks the user for a folder or a page file. `None` means the user canceled.
pub trait FilePicker: std::fmt::Debug {
    /// A folder, for a new or existing notebook.
    fn pick_folder(&mut self, title: &str) -> Option<String>;
    /// A `.md` or `.notecraft` page file.
    fn pick_file(&mut self, title: &str) -> Option<String>;
    /// A PNG, JPEG, WebP, or SVG picture to insert.
    fn pick_picture(&mut self, _title: &str) -> Option<String> {
        None
    }
    /// Any file to attach.
    fn pick_attachment(&mut self, _title: &str) -> Option<String> {
        None
    }
    /// Where to save a PDF, named `file_name` to start with. `None` means the user canceled.
    fn save_pdf(&mut self, _title: &str, _file_name: &str) -> Option<String> {
        None
    }
    /// Where to save an HTML file, named `file_name` to start with.
    fn save_html(&mut self, _title: &str, _file_name: &str) -> Option<String> {
        None
    }
    /// Where to save a notebook zip, named `file_name` to start with.
    fn save_zip(&mut self, _title: &str, _file_name: &str) -> Option<String> {
        None
    }
    /// Where to save a OneNote section file (.one), named `file_name` to start with.
    fn save_onenote_section(&mut self, _title: &str, _file_name: &str) -> Option<String> {
        None
    }
    /// Where to save a OneNote package (.onepkg), named `file_name` to start with.
    fn save_onenote_package(&mut self, _title: &str, _file_name: &str) -> Option<String> {
        None
    }
    /// Where to save a Markdown page (.md), named `file_name` to start with.
    fn save_markdown(&mut self, _title: &str, _file_name: &str) -> Option<String> {
        None
    }
    /// A PDF file to insert as a file printout.
    fn pick_pdf(&mut self, _title: &str) -> Option<String> {
        None
    }
    /// The picture on the clipboard, saved as a temporary PNG file. The shell deletes the
    /// file after the command ran. `None` when the clipboard holds no picture.
    fn clipboard_picture(&mut self) -> Option<String> {
        None
    }
    /// Open `path` with the operating system's default app. Returns false if it could not
    /// be started.
    fn open_in_default_app(&mut self, _path: &str) -> bool {
        false
    }
}

/// The picture types the picture picker offers.
pub fn picture_filters() -> Vec<(String, &'static [&'static str])> {
    vec![(
        tr("picker-filter-pictures"),
        &["png", "jpg", "jpeg", "webp", "svg"],
    )]
}

/// A picker that always cancels, for when no dialogs are available (tests, headless runs).
#[derive(Clone, Copy, Debug, Default)]
pub struct NoPicker;

impl FilePicker for NoPicker {
    fn pick_folder(&mut self, _title: &str) -> Option<String> {
        None
    }

    fn pick_file(&mut self, _title: &str) -> Option<String> {
        None
    }
}

/// The file types the page file picker offers: a name and its extensions.
pub fn page_filters() -> Vec<(String, &'static [&'static str])> {
    vec![
        (
            tr("picker-filter-all-openable"),
            &["md", "notecraft", "one", "onetoc2", "onepkg"],
        ),
        (tr("picker-filter-pages"), &["md", "notecraft"]),
        (tr("picker-filter-onenote"), &["one", "onetoc2", "onepkg"]),
        (tr("picker-filter-markdown"), &["md"]),
        (tr("picker-filter-page"), &["notecraft"]),
    ]
}
