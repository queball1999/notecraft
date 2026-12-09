//! Errors, warnings, and limits (docs/onenote-import.md sections 4.4 and 4.5).
//!
//! Every failure is a value with the byte offset where the check failed. Nothing panics.

use std::fmt;

/// Which limit a `LimitExceeded` error hit (docs/onenote-import.md section 4.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    InputSize,
    Fragments,
    FileNodes,
    Objects,
    ObjectSpaces,
    Revisions,
    PropertySetSize,
    Properties,
    Depth,
    TotalObjects,
    StringLength,
    ArrayLength,
    Blob,
    FileDataStore,
    Entries,
    EntrySize,
    PackageSize,
    CompressionRatio,
}

/// What went wrong. The kinds are stable and machine readable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadErrorKind {
    /// A read went past the end of the input or of a bounded range.
    Eof,
    BadMagic,
    BadGuid,
    UnsupportedVersion,
    /// The section is password protected (ObjectDataEncryptionKeyV2FNDX, [MS-ONESTORE] 2.5.19).
    Encrypted,
    NotARevisionStore,
    UnknownFileType,
    BadReference,
    Cycle,
    LimitExceeded(Limit),
    BadProperty,
    BadCab,
    UnsafePath,
    Utf16,
    Unsupported,
    /// The section lists a page whose object space holds no revision of the page content in
    /// the default context, only other contexts such as its version history (observed,
    /// docs/onenote-write.md section 30): the file does not hold the page's content.
    ContentMissing,
}

/// A read failure: what, where (absolute byte offset in the input), and in which structure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadError {
    pub kind: ReadErrorKind,
    /// Byte offset in the input where the check failed. Never more than the input length.
    pub offset: u64,
    /// The structure being read, for example "Header" or "FileNodeListFragment".
    pub context: &'static str,
    /// A short hint for the person reading the message, for example about OneNote 2007 files.
    pub hint: Option<&'static str>,
}

impl ReadError {
    pub fn new(kind: ReadErrorKind, offset: u64, context: &'static str) -> Self {
        Self {
            kind,
            offset,
            context,
            hint: None,
        }
    }

    pub fn with_hint(mut self, hint: &'static str) -> Self {
        self.hint = Some(hint);
        self
    }

    /// Clamp the offset to the input length so every error carries a valid offset.
    pub fn clamp_to(mut self, len: usize) -> Self {
        let len = len as u64;
        if self.offset > len {
            self.offset = len;
        }
        self
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?} in {} at byte {}",
            self.kind, self.context, self.offset
        )?;
        if let Some(h) = self.hint {
            write!(f, " ({h})")?;
        }
        Ok(())
    }
}

impl std::error::Error for ReadError {}

pub type Result<T> = std::result::Result<T, ReadError>;

/// Kinds of lenient-reading warnings. Stable, so the import report can count them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WarnKind {
    UnknownFileNode,
    UnknownProperty,
    /// A JCID the specification does not list (for example ink, shapes, or printouts).
    UnknownObject,
    TruncatedFile,
    DanglingObjectReference,
    SkippedRecycleBin,
    /// A string was cut at the length cap.
    LimitedString,
    UnsafePath,
    SkippedSection,
    NewerWriter,
    /// A header or structure field differed from what the specification requires.
    SpecMismatch,
    /// File data that could not be found (a missing `.onebin` file, a bad data store reference).
    MissingFileData,
    /// Invalid UTF-16 or extended ASCII text, replaced with U+FFFD or Windows-1252 guesses.
    BadText,
    /// An object the format records but the specifications do not describe, so it is not read
    /// (ink and other objects with a JCID the specification does not list). Unknown
    /// properties are not this kind: real files carry them everywhere.
    NotReadable,
    /// A hyperlink whose target the specifications do not describe.
    LinkTargetDropped,
    /// A page marked deleted (skipped by the import).
    DeletedPage,
    /// A conflict page.
    ConflictPage,
    /// An object space (page) that could not be read.
    UnreadablePage,
    /// A password protected object space.
    EncryptedSpace,
    /// A limit was hit and the unit was cut short.
    LimitReached,
    /// More warnings than the cap; the rest are counted, not stored.
    TooManyWarnings,
    /// Anything else lenient reading skipped.
    Other,
}

/// A thing the reader skipped or repaired. The import report lists these.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadWarning {
    pub kind: WarnKind,
    pub offset: u64,
    pub detail: String,
}

impl ReadWarning {
    pub fn new(kind: WarnKind, offset: u64, detail: impl Into<String>) -> Self {
        Self {
            kind,
            offset,
            detail: detail.into(),
        }
    }
}

/// A value plus the warnings produced while reading it.
#[derive(Debug, Clone, PartialEq)]
pub struct Read<T> {
    pub value: T,
    pub warnings: Vec<ReadWarning>,
}

/// Hard caps. The defaults are the proposed values of docs/onenote-import.md section 4.5,
/// with the package caps of decision 5 of section 9.
#[derive(Debug, Clone)]
pub struct Limits {
    /// Input size per revision store file.
    pub max_input: usize,
    /// Input size per package.
    pub max_package: usize,
    pub max_fragments_per_list: usize,
    pub max_nodes_per_space: usize,
    pub max_objects_per_revision: usize,
    pub max_object_spaces: usize,
    pub max_revisions_per_space: usize,
    pub max_propset_bytes: usize,
    pub max_properties: usize,
    pub max_depth: usize,
    pub max_total_objects: usize,
    pub max_string_chars: usize,
    pub max_array_len: usize,
    pub max_blob: usize,
    pub max_file_data_total: usize,
    pub max_warnings: usize,
    /// Package entries.
    pub max_entries: usize,
    /// Uncompressed bytes per package entry (decision 5: 512 MiB per file).
    pub max_entry_size: usize,
    /// Uncompressed bytes per package (decision 5: 1 GiB).
    pub max_package_total: usize,
    /// Largest accepted uncompressed to compressed ratio per package entry.
    pub max_ratio: usize,
}

impl Default for Limits {
    fn default() -> Self {
        const MIB: usize = 1024 * 1024;
        Self {
            max_input: 512 * MIB,
            max_package: 1024 * MIB,
            max_fragments_per_list: 100_000,
            max_nodes_per_space: 2_000_000,
            max_objects_per_revision: 1_000_000,
            max_object_spaces: 100_000,
            max_revisions_per_space: 10_000,
            max_propset_bytes: 16 * MIB,
            max_properties: 4096,
            max_depth: 256,
            max_total_objects: 5_000_000,
            max_string_chars: MIB,
            max_array_len: 1_000_000,
            max_blob: 256 * MIB,
            max_file_data_total: 2048 * MIB,
            max_warnings: 10_000,
            max_entries: 10_000,
            max_entry_size: 512 * MIB,
            max_package_total: 1024 * MIB,
            max_ratio: 200,
        }
    }
}

/// Options for every entry point.
#[derive(Debug, Clone, Default)]
pub struct ReadOptions {
    pub limits: Limits,
}

/// Warning sink with a cap, so a hostile file cannot make the warning list unbounded.
#[derive(Debug, Default)]
pub struct Warnings {
    list: Vec<ReadWarning>,
    cap: usize,
    suppressed: usize,
}

impl Warnings {
    pub fn new(cap: usize) -> Self {
        Self {
            list: Vec::new(),
            cap,
            suppressed: 0,
        }
    }

    pub fn push(&mut self, kind: WarnKind, offset: u64, detail: impl Into<String>) {
        if self.list.len() < self.cap {
            self.list.push(ReadWarning::new(kind, offset, detail));
        } else {
            self.suppressed = self.suppressed.saturating_add(1);
        }
    }

    pub fn push_warning(&mut self, w: ReadWarning) {
        self.push(w.kind, w.offset, w.detail);
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Take everything pushed since `mark` (used to attach warnings to one page).
    pub fn split_off(&mut self, mark: usize) -> Vec<ReadWarning> {
        if mark >= self.list.len() {
            return Vec::new();
        }
        self.list.split_off(mark)
    }

    pub fn extend(&mut self, ws: Vec<ReadWarning>) {
        for w in ws {
            self.push_warning(w);
        }
    }

    pub fn finish(mut self) -> Vec<ReadWarning> {
        if self.suppressed > 0 {
            let n = self.suppressed;
            self.list.push(ReadWarning::new(
                WarnKind::TooManyWarnings,
                0,
                format!("{n} more warnings were not stored"),
            ));
        }
        self.list
    }
}
