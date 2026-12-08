//! NoteCraft L5: session, command registry, undo and redo, clipboard, export.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![forbid(unsafe_code)]

pub mod cmd;
pub mod convert_files;
pub mod convert_report;
pub mod export;
pub mod find;
pub mod ink;
#[cfg(not(target_arch = "wasm32"))]
pub mod io;
#[cfg(not(target_arch = "wasm32"))]
pub mod link_index;
pub mod link_rename;
pub mod links;
pub mod mock;
pub mod onenote_export;
pub mod onenote_import;
pub mod onenote_meta;
pub mod onenote_ops;
#[cfg(not(target_arch = "wasm32"))]
pub mod onenote_search;
pub mod onenote_store;
pub mod onenote_view;
pub mod open;
pub mod panes;
pub mod printout;
pub mod quick_access;
pub mod recent;
pub mod replay;
pub mod search;
pub mod selection;
pub mod session;
pub mod stamp;
pub mod tag_prefs;
pub mod tag_summary;
#[cfg(not(target_arch = "wasm32"))]
pub mod tags_index;
pub mod templates;
pub mod undo;
pub mod view;
pub mod whats_new;
pub mod zorder;

pub use find::{FindState, Match as FindMatch};
pub use ink::{
    default_pen_tools, DrawTool, EraserMode, EraserSize, InkState, PenStyle, PenTool, ShapeStyle,
    ToolKind, MAX_PEN_POINTS, MAX_PEN_TOOLS, MIN_PEN_POINTS,
};
pub use notecraft_core::InkTexture;
pub use notecraft_storage::{not_utf8_notice, PageEncoding, RecoveryEntry};
pub use panes::{Pane, RecycleState, TemplatesState, VersionsState};
pub use quick_access::QuickAccess;
pub use search::{
    AttachmentInfo, HitKind, SearchContext, SearchHit, SearchResults, SearchRoot, SearchScope,
    SearchSort, SearchState,
};
pub use session::{
    AttachKind, Attached, ConvertOutcome, ExtraWindow, InsertError, LinkFixOffer, LinkUpdateReport,
    PageNotice, PageSource, PageView, ReadPurpose, ReadRequest, RecoveryItem, Restored,
    SaveOutcome, SaveState, Selection, Session, SpellHit, TextCursor, UrlPasteOffer, Utf8Outcome,
};
pub use tag_summary::{
    ItemGroup, SummaryGroup, SummaryItem, SummaryLink, TagSummary, TagSummaryState,
};
pub use view::PageStyle;

/// Layer number, read by `cargo xtask layers`.
pub const LAYER: u8 = 5;
