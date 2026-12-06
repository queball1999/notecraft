//! Structures worked out from the bytes of the maintainer's own sample files (docs/onenote-import.md
//! section 0 exception, section 13). Every fact here is marked (observed) in the docs.
//!
//! - `dump`: the developer dump behind `cargo xtask onenote-dump`.

pub mod dump;
pub mod ids;
pub mod ink;
pub mod links;
pub mod shape;
pub mod structure;
