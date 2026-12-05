//! NoteCraft L2: read OneNote files from bytes.
//!
//! Reads the revision store file layouts of `.one` sections and `.onetoc2` notebook tables of
//! contents ([MS-ONESTORE], both the desktop layout and the packaged layout of [MS-FSSHTTPB]
//! data elements), the OneNote object model on top of it ([MS-ONE]), and `.onepkg` packages
//! (Cabinet files with MSZIP or LZX). Everything works on byte slices: there is no file I/O, so the
//! crate builds for wasm32. The caller passes in sibling files it can reach (the
//! `<name>_onefiles` folder) through the [`Files`] trait.
//!
//! The reader is lenient and bounded (docs/onenote-import.md sections 4.5 and 6): every failure
//! is a [`ReadError`] with a byte offset, nothing panics, and anything the reader skips is a
//! [`ReadWarning`].
//!
//! Clean-room: written only from Microsoft's published open specifications. Code comments name
//! the specification section they implement.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![forbid(unsafe_code)]

pub mod cab;
pub mod cursor;
pub mod error;
pub mod fsshttpb;
pub mod guid;
pub mod header;
pub mod inflate;
pub mod lzx;
pub mod model;
pub mod nodelist;
pub mod notebook;
pub mod observed;
pub mod pid;
pub mod propset;
pub mod read;
pub mod store;
pub mod tree;
pub mod txlog;
pub mod write;

pub use error::{
    Limit, Limits, Read, ReadError, ReadErrorKind, ReadOptions, ReadWarning, WarnKind,
};
pub use guid::{ExGuid, Guid};
pub use header::{sniff, FileKind};
pub use model::{Files, NoFiles};
pub use notebook::{read_notebook, read_package, read_toc, Folder};
pub use read::read_section;
pub use tree::{Notebook, Page, Section, Toc};

/// Layer number, read by `cargo xtask layers`.
pub const LAYER: u8 = 2;
