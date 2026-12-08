//! NoteCraft L3: markdown parse and write, page links, note tags, equations.
//!
//! Reading (PR 1.3): [`parse_blocks`] turns page text into [`Block`]s that keep their exact
//! source byte spans.
//!
//! Writing (PR 1.4): an [`Editor`] applies edits as span replacements on the original text, so
//! untouched bytes survive exactly.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![forbid(unsafe_code)]

mod block;
mod canonical;
#[cfg(test)]
mod canonical_tests;
mod container;
pub mod containers;
mod document;
mod edit;
#[cfg(test)]
mod edit_tests;
pub mod format;
pub mod frontmatter;
#[cfg(test)]
mod frontmatter_tests;
pub mod image;
#[cfg(test)]
mod image_tests;
mod link_resolve;
#[cfg(test)]
mod link_resolve_tests;
pub mod links;
#[cfg(test)]
mod links_tests;
pub mod markup;
#[cfg(test)]
mod markup_tests;
pub mod math;
#[cfg(test)]
mod math_hostile_tests;
pub mod math_linear;
#[cfg(test)]
mod math_tests;
pub mod objects;
mod parse;
#[cfg(test)]
mod parse_tests;
pub mod spell;
#[cfg(test)]
mod spell_tests;
mod style;
pub mod table;
#[cfg(test)]
mod table_tests;
mod tag_defs;
pub mod tags;
#[cfg(test)]
mod tags_tests;
pub mod url;

pub use block::{
    Align, Block, BlockKind, Cell, ListItem, ListKind, Math, Run, Script, Span, Table,
};
pub use canonical::{block_to_markdown, blocks_to_markdown, page_to_markdown, runs_to_markdown};
pub use container::{
    fix_container_ids, fresh_container_id, is_valid_id, marker_line, read_containers,
    remove_container_markers, Container, IMPLICIT_ID, MAX_CONTAINERS,
};
pub use containers::{split_containers, ContainerRun};
pub use document::{parse, Document};
pub use edit::{apply_edits, Edit, EditError, Editor};
pub use frontmatter::{parse as parse_frontmatter, Entry, Frontmatter, Value};
pub use link_resolve::{fold as fold_link_text, LinkIndex, LinkPage, Resolved, MAX_CANDIDATES};
pub use links::{find_page_links, page_links_of, PageLink, MAX_PAGE_LINKS};
pub use parse::{parse_blocks, MAX_DEPTH, MAX_PARSE_BYTES};
pub use style::{LineEnding, Style};
pub use tag_defs::{
    default_tags, MoveDir, SavedOverride, SavedTag, SavedTags, TagDef, TagError, TagIcon, TagSet,
    TagStyle, DEFAULT_COUNT, MAX_CUSTOM_TAGS, MAX_TAG_NAME_CHARS,
};
pub use url::{find_urls, NoteCraftUrl, UrlSpan};

/// Layer number, read by `cargo xtask layers`.
pub const LAYER: u8 = 3;
