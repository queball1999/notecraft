//! NoteCraft L1: notebook folders, page files, index, auto-save, attachments.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![forbid(unsafe_code)]

/// Layer number, read by `cargo xtask layers`.
pub const LAYER: u8 = 1;

pub mod attachments;
pub mod canvas_block;
#[cfg(not(target_arch = "wasm32"))]
pub mod index;
pub mod meta;
pub mod notebook_dir;
pub mod notebook_toml;
pub mod page_file;
pub mod page_kind;
pub mod paths;
#[cfg(not(target_arch = "wasm32"))]
pub mod reader;
pub mod recovery;
pub mod section_toml;
pub mod sidecar;
pub mod storage_kind;
pub mod structure;
pub mod trash;
pub mod versions;
#[cfg(not(target_arch = "wasm32"))]
pub mod watch;

pub use canvas_block::{
    can_repair, find_canvas_block, normalized, normalized_container, normalized_object,
    normalized_shape, read_canvas, repair_canvas, strip_canvas_block, write_canvas,
    write_canvas_all, write_canvas_full, write_canvas_ordered, write_ink, CanvasBlock,
    CanvasContainer, CanvasObject, CanvasProblem, CanvasRead, WriteInkError,
};
pub use notebook_dir::{
    index_path, read_notebook_header, scan_notebook, scan_notebook_with, GroupEntry,
    NotebookHeader, NotebookTree, PageEntry, PageKind, ScanError, ScanLimits, ScanWarning,
    SectionEntry, TreeNode, WarningKind,
};
pub use notebook_toml::{NotebookConfig, ReadOutcome};
pub use page_file::{
    decode_page_bytes, keep_original_bytes, not_utf8_notice, read_page_bytes, read_page_file,
    read_page_file_with, write_page_text, PageEncoding, PageReadError, PageText, WriteOutcome,
    MAX_PAGE_BYTES,
};
pub use page_kind::{change_page_kind, keep_snapshot_before_convert, keep_unreadable_copy};
pub use recovery::{Journal, RecoveryEntry};
pub use section_toml::{PageListing, SectionConfig, SectionKind};
pub use storage_kind::{read_storage_kind, write_storage_kind, StorageKind};
