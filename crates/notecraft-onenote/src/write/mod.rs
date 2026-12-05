//! Writing OneNote files: sections (`.one`), tables of contents (`.onetoc2`), and packages
//! (`.onepkg`), all from bytes to bytes (docs/onenote-write.md).
//!
//! The writer takes the same tree the reader produces ([`crate::tree`]), so reading what was
//! written gives the tree back (the round trip property of docs/onenote-write.md section 6).
//! Output is deterministic: identifiers come from a seeded source and nothing reads a clock.
//! Clean-room: written from the published specifications and from structure observed in files
//! OneNote itself wrote; code comments name the specification section.

pub mod cabw;
pub mod carry;
pub mod crc;
pub mod deflate;
pub mod emit;
pub mod icon;
pub mod ids;
pub mod layout;
pub mod md5;
pub mod notebook;
pub mod strict;
pub mod toc;

use std::fmt;

/// Why a write failed. The writer never panics; input beyond a bound is an error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteError {
    /// A size bound of the writer or of the format was exceeded.
    TooLarge(&'static str),
    /// The input cannot be written as given.
    Invalid(String),
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WriteError::TooLarge(what) => write!(f, "{what} is too large to write"),
            WriteError::Invalid(why) => write!(f, "cannot write: {why}"),
        }
    }
}

impl std::error::Error for WriteError {}

pub type WriteResult<T> = Result<T, WriteError>;

/// Options of every write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteOptions {
    /// Seed of the identifier source: the same input and seed give the same bytes.
    pub seed: u64,
    /// How much of the page node OneNote itself writes is written (section 14 of
    /// docs/onenote-write.md). Only the hand check files use anything but the default.
    pub page_detail: PageDetail,
}

impl Default for WriteOptions {
    fn default() -> Self {
        Self {
            seed: 0x4E6F_7465_4372_6166,
            page_detail: PageDetail::Full,
        }
    }
}

/// The properties of the page node (jcidPageNode) the writer writes. OneNote's own pages have
/// the entity identifier of the page on the node itself (observed), distinct from the one of
/// the page metadata (docs/onenote-write.md section 14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageDetail {
    /// What batches 1 to 3 wrote: no entity identifier on the page node.
    Basic,
    /// Basic plus the entity identifier of the page node.
    Identity,
    /// Identity plus the observed author, margin origin, and text direction properties.
    Full,
}

/// What the writer could not express (the export report of docs/onenote-write.md section 1.10
/// is built from these by the mapping crate).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NoteKind {
    /// The text link target: the specifications do not say where OneNote stores it.
    LinkTarget,
    /// A picture or file without bytes.
    MissingData,
    /// A value outside what the format can hold, clamped.
    Clamped,
    /// Something the tree holds that the writer does not write (read warnings, unknown parts).
    Dropped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteNote {
    pub kind: NoteKind,
    /// Page title or other location, empty for the section.
    pub where_: String,
    pub detail: String,
}

/// One written file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub bytes: Vec<u8>,
    pub notes: Vec<WriteNote>,
}
