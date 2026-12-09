//! NoteCraft L4: map a OneNote tree into NoteCraft pages.
//!
//! The reader (`notecraft-onenote`, L2) returns a tree of OneNote content with no NoteCraft
//! types. This crate maps it: section groups, sections, pages with levels and dates, outlines
//! with positions, formatted text, headings, lists, tables, pictures, attached files, note
//! tags, equations, and links between pages. It also writes the import report page that says
//! what was left out and why (docs/onenote-import.md sections 5, 9, and 11).
//!
//! The result ([`Imported`]) is folders, file names, and page text in memory. There is no file
//! I/O here, so the crate builds for wasm32; the engine writes the folder through the normal
//! save path. It sits at L4 rather than L3 (the layer decision 10 named) because it uses the
//! markdown writer of `notecraft-markdown` (L3), and a layer may only depend on lower ones.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
#![forbid(unsafe_code)]

mod body;
mod ctx;
mod links;
mod math;
mod native;
mod notebook;
mod output;
mod page;
mod report;
mod tags;
mod text;
mod util;

pub use notebook::{import_notebook, import_section, ImportOptions, REPORT_NAME};
pub use output::{
    replace_tokens, Attachment, ImportGroup, ImportNode, ImportPage, ImportSection, Imported,
    Summary, Unread, TOKEN_PREFIX,
};

/// Layer number, read by `cargo xtask layers`.
pub const LAYER: u8 = 4;
