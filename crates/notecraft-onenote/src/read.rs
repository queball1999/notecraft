//! The entry point `read_section` and the shared file opener (docs/onenote-import.md
//! section 4.1). Tables of contents, notebooks, and packages are in `notebook`.

use crate::error::{Read, ReadError, ReadErrorKind, ReadOptions, Result, Warnings};
use crate::fsshttpb::read_packaged;
use crate::header::{sniff, FileKind};
use crate::model::{read_section_from_store, Files};
use crate::store::{read_store, Store};
use crate::tree::Section;

/// Parse either layout of a revision store into a `Store`.
pub(crate) fn open_store<'a>(
    bytes: &'a [u8],
    want_toc: bool,
    opts: &ReadOptions,
    warnings: &mut Warnings,
) -> Result<Store<'a>> {
    let kind = sniff(bytes);
    let ok = matches!(
        (kind, want_toc),
        (FileKind::Section | FileKind::PackagedSection, false)
            | (
                FileKind::TableOfContents | FileKind::PackagedTableOfContents,
                true
            )
    );
    if !ok {
        let err = match kind {
            FileKind::Unknown => ReadError::new(
                ReadErrorKind::NotARevisionStore,
                0,
                "file",
            )
            .with_hint(
                "this may be a file from an older OneNote version or another kind of file; open it in OneNote and save it in the current format",
            ),
            FileKind::Cab => ReadError::new(
                ReadErrorKind::UnknownFileType,
                0,
                "file is a Cabinet package, not a revision store",
            ),
            _ => ReadError::new(
                ReadErrorKind::UnknownFileType,
                0,
                if want_toc {
                    "file is a section, not a table of contents"
                } else {
                    "file is a table of contents, not a section"
                },
            ),
        };
        return Err(err.clamp_to(bytes.len()));
    }
    match kind {
        FileKind::Section | FileKind::TableOfContents => read_store(bytes, &opts.limits, warnings),
        _ => read_packaged(bytes, &opts.limits, warnings),
    }
}

/// Read a `.one` section (either layout) into the OneNote tree. `files` supplies the
/// `<name>_onefiles` folder: it is asked for names like `{GUID}.onebin`.
pub fn read_section(bytes: &[u8], files: &dyn Files, opts: &ReadOptions) -> Result<Read<Section>> {
    let mut warnings = Warnings::new(opts.limits.max_warnings);
    let store = open_store(bytes, false, opts, &mut warnings)?;
    let section = read_section_from_store(&store, files, &opts.limits, &mut warnings)
        .map_err(|e| e.clamp_to(bytes.len()))?;
    Ok(Read {
        value: section,
        warnings: warnings.finish(),
    })
}
