# notecraft-onenote tests

Status: PR 3.16, written 2026-12-04. The maintainer's OneNote corpus is not committed yet
(docs/onenote-import.md section 7). Every test input in this folder is built byte by byte from the
published structure definitions, not exported from OneNote.

## Where the inputs come from

| Input | Built by | From |
|---|---|---|
| Revision store file (Header, file node lists and fragments, transaction log, file nodes, object groups, property sets) | `common::build_store` | [MS-ONESTORE] 2.3, 2.4, 2.5, 2.6, 2.1 |
| Section and page objects | `common::samples` | [MS-ONE] 3.1 (one section, one page, a title and a paragraph in three runs), plus the content types of docs/onenote-import.md section 5 |
| Table of contents | `common::samples::toc_spec` | [MS-ONE] 2.1.15, 2.2.14, 2.2.15 (the property ids the specifications do not give are placeholders, see below) |
| Packaged layout | `common::build_packaged` | [MS-ONESTORE] 2.7, 2.8.1, [MS-FSSHTTPB] 2.2.1 |
| Cabinet with no compression, MSZIP stored blocks, and MSZIP deflate blocks | `common::build_cab` | Cabinet Format documentation, [MS-MCI] 2 (deflate bytes of the two block case come from a standard deflate encoder, with the first block as history) |

[MS-ONESTORE] section 3 prints the values of its examples as parsed fields, not as bytes, so the
examples are used where their field values are enough: the Header example
(`hostile.rs::header_values_of_the_ms_onestore_3_1_example`) and the file node header example
(`nodelist.rs` unit tests: FileNodeID 0x008, size 0x1B, compressed stp 0x0180 and cb 0x24).

## Assertions that must be re-checked against the real corpus

When `tests/corpus/` exists, run every file through `read_section`, `read_toc`, and
`read_package`, and look at each item below. If a real file disagrees, the real file wins and the
reader changes (record it in docs/onenote-import.md "As built").

1. Packaged layout (`packaged.rs`): the Packaging Start header type (the two specifications
   disagree, docs section 0.1), the pairing of object declarations with object data in order,
   the JCID carried by partition 4 data, the mapping of cell ID arrays to object space and
   context references (2.7.8), and the FSSHTTPB stream object header forms that real servers write.
2. `.onetoc2` (`section.rs::toc_reads_entries_in_order`): the specifications give no PropertyID
   for NotebookColor, TOCEntryIndex_OidIndex, FolderChildFilename, or NotebookElementOrderingID.
   The reader finds entries by structure (an array of references to table of contents objects,
   a string property, FileIdentityGuid 0x1C001D94 from [MS-ONESTORE] 2.7.2). The test uses
   placeholder ids 0x3330, 0x3333, 0x3334. Section color and notebook color are not read.
3. Section color: NotebookColor on jcidSectionMetaData has no PropertyID in the specifications,
   so `Section.color` is always `None` for now.
4. Compact ids: `GidTable::resolve` treats compact id 0 as null, also when the table has an
   entry at index 0 (OneNote's tables start at 0, and no object is declared with n = 0;
   docs/onenote-write.md section 29). The builder starts indices at 1, or at 0 with
   `build_store_gid_from_zero`.
5. `FileDataStoreObject` padding: FileData is padded to 8 bytes, the header part is 36 bytes
   ([MS-ONESTORE] 2.6.13). Check a real `<ifndf>` file.
6. `<file>` references: the reader asks the caller for the name after the `<file>` prefix and
   treats the returned bytes as the file data itself. Check whether a `.onebin` file wraps its
   data.
7. Text: `TextExtendedAscii` is decoded as Windows-1252; the charset to code page mapping is not in
   the specifications. `RichEditTextUnicode` is read as null terminated UTF-16.
8. Page levels: `PageLevel` (2.3.74) wins; without it the first page of a page series is level 1
   and the others level 2.
9. Deleted pages: `IsDeletedGraphSpaceContent` is declared with a type 7 PropertyID in [MS-ONE]
   2.1.12 (a byte array) although 2.3.73 says Boolean. The reader accepts a Bool, a byte, or a
   byte array with any non-zero byte.
10. NoteTagStates: 2.1.12 prints PropertyID 0x04003489 (type 1) but 2.2.88 says an array of
    property sets. The reader matches the 26-bit id and expects type 0x10.
11. The unknown-property and unknown-object warnings (ink, shapes, page color, rule lines,
    merged cells, crop, rotation, printouts) are derived from what the specifications do not list.
    `section.rs::table_images_files_and_unknown_content` uses invented ids 0x3FFD, 0x3FFE, and the
    invented JCID 0x00060099. Real files show which properties these features use.
12. Hyperlink targets (`LinkTargetDropped`): where the target of a text link is stored.
13. `.onepkg` layout (`package.rs::onepkg_end_to_end`): the file names and folders inside the
    cabinet, whether LZX is used, whether the `_onefiles` folders are inside the package.
14. `.onex`: not handled (docs/onenote-import.md section 2.4); check the maintainer's file.
15. Warnings: the set of `UnknownFileNode`, `SpecMismatch`, and `NewerWriter` warnings a clean
    real file produces should be empty or explained.

## Test files

| File | What it covers |
|---|---|
| `section.rs` | Sections end to end: the [MS-ONE] 3.1 example, series and levels, deleted and encrypted pages, text runs, note tags, lists, tables, pictures, embedded files, onefiles lookup, revisions with a dependency, the transaction log limiting a list, the table of contents |
| `packaged.rs` | The packaged layout reads the same tree as the desktop layout, file data from BLOB elements, a packaged table of contents |
| `package.rs` | Cabinet reading (none, MSZIP stored, MSZIP deflate with history), unsafe and duplicate names, caps, damaged input, notebook assembly with groups and skipped sections, `.onepkg` end to end |
| `hostile.rs` | Truncation at every offset, flipped bytes, random bytes, a fragment cycle, every limit, the warning cap, newer and unknown files |
| `fuzz_props.rs` | Seeded mutation tests that run the same checks as the fuzz targets in `fuzz/` (set `NOTECRAFT_FUZZ_CASES` for a longer run) |
| `common/` | The byte builders and the sample specs |
