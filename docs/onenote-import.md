# OneNote import: design for the file reader (PR 3.16) and the import (PR 3.17)

> Stage: pre-alpha (Phase 2 closed; v0.0.3 next). Last reviewed: 2026-11-07. Last updated: 2026-11-07. Change: first draft of the design doc for PR 3.16 (branch docs/onenote-import-design), awaiting maintainer review before any crate code.

This doc is the design review step of PR 3.16 (build_plan/05-phase-3-polish-parity.md). It fixes the scope, the spec sections the reader implements, the reader architecture, the mapping table PR 3.17 implements, the test corpus the maintainer builds in OneNote, and the testing plan. No crate code exists yet. The maintainer reviews this doc first.

## 0. Clean-room rule and the state of the spec references

NoteCraft implements these formats only from Microsoft's published open specifications:

- [MS-ONESTORE] OneNote Revision Store File Format.
- [MS-ONE] OneNote File Format.
- [MS-FSSHTTPB] Binary Requests for File Synchronization via SOAP (data elements, for the packaged layout).
- [MS-CAB] / the Cabinet file format documentation (for `.onepkg`).

No other implementation's source code or reverse-engineering notes are read, searched, or described, and none is cited here. Code comments cite spec sections.

Verification status of the references below: this doc was drafted in a session whose network could not reach learn.microsoft.com or msopenspecs.microsoft.com. Only search-result excerpts of the specs were visible. So:

- A reference marked (V) was seen in a spec excerpt during drafting.
- A reference with no mark names the structure or property set the way the spec names it (to the best of the draft), but its section number was not checked. The first task after approval of this doc is to open the specs, fill every unchecked section number, and fix any wrong name. Nothing in the reader is built from this doc alone; the spec text is the source.
- Hex constants not marked (V) (GUIDs, magic numbers, property ids) are deliberately not written here. They are copied from the spec into code with a comment naming the section, and unit tests pin them.

## 1. Goals and scope

Goals:

- PR 3.16 (reader): a new crate `notecraft-onenote` that reads every OneNote file type OneNote opens or exports for notes (`.one`, `.onex`, `.onetoc2`, `.onepkg`) from bytes into an in-memory OneNote tree, with errors that carry byte offsets and warnings for anything it skipped.
- PR 3.17 (import): maps that tree to `notecraft-model` and the folder format (docs/markdown.md) so that everything NoteCraft can show survives, writes the notebook through the normal save path, and produces an import report page. Entry points: File > Open, drag and drop, command `file.import_onenote`, and the same command from the command line.
- Rows: FM-09 and FM-10 (reading in 3.16, finished by 3.17). This doc changes no parity row.

Out of scope:

- OneNote 2007 sections. They use an older format ([MS-ONESTORE] covers the 2010 and later revision store only). The reader detects them and returns a typed error `OneNote2007`; the import report says OneNote itself asks to upgrade those.
- Password-protected sections. Detected and reported as `Encrypted`; decryption is PR 4.3.
- Writing OneNote files (no export to `.one`). Not in the plan.
- Recycle bin contents are read only to the extent needed to skip them (see 4.6).
- Anything OneNote has that NoteCraft lacks goes to docs/post-parity.md, not here.

## 2. File types

### 2.1 Overview

| Type | What it is | Described by |
|---|---|---|
| `.one` | A section: a revision store file holding one section and its pages | [MS-ONESTORE] file structure (section 2 and the worked examples in 3), [MS-ONE] for the objects inside |
| `.onetoc2` | The notebook table of contents: a revision store file holding the section order, section groups (as folders), and section colors | Same as `.one`, with the table of contents structure of [MS-ONE] |
| `.onepkg` | A notebook package: a Cabinet (CAB) archive holding the notebook folder (`.onetoc2` plus sections, in subfolders) | Cabinet format documentation / [MS-CAB]; the contents are `.one` and `.onetoc2` |
| `.onex` | Open question, see 2.4 | Not known to be covered |
| Packaged layout | Not a file extension. The same logical revision store, serialized as FSSHTTPB data elements. A `.one` downloaded from OneDrive can have this layout. | [MS-ONESTORE] 2.8.1 Packaging Structure (V), 3.5 Reading a File Encoded Using the File Synchronization via SOAP Over HTTP Protocol (V), and [MS-FSSHTTPB] 2.2.1.12 (V) |

### 2.2 `.one` and `.onetoc2`: identification

Both are revision store files with a common header ([MS-ONESTORE] Header structure, which MUST be at the start of the file; the worked example is section 3.1 File Header (V)). The reader reads the first 1024 bytes and checks, in this order:

1. `guidFileType` selects the kind: one value for `.one`, another for `.onetoc2` (the Header's guidFileType table). Secondary documentation of the format lists `{7B5C52E4-D88C-4DA7-AEB1-5378D02996D3}` for `.one`, which matches the spec's section 3.1 example (V), and a value starting `{43FF2FA1-EFD9-4C76-9EE2-` for `.onetoc2`; copy the exact values from the spec. An unknown `guidFileType` is `UnknownFileType` with offset 0, never a crash.
2. `guidFileFormat` MUST be `{109ADD3F-911B-49F5-A5D0-1791EDC8AED8}` (V, Header). If not, `NotARevisionStore`.
3. Version fields: `guidLegacyFileVersion`, `guidFile`, `guidAncestor` (ties a `.one` to the table of contents above it), `ffvLastCodeThatWroteToThisFile`, `ffvOldestCodeThatHasWrittenToThisFile`, `ffvNewestCodeThatHasWrittenToThisFile`, `ffvOldestCodeThatMayReadThisFile`. A file whose `ffvOldestCodeThatMayReadThisFile` is higher than the newest version the reader supports is `UnsupportedVersion`; a newer writer than the newest tested is a warning only.
4. `fcrTransactionLog`, `fcrHashedChunkList`, `fcrFileNodeListRoot`, `fcrFreeChunkList`, `cbExpectedFileLength`, `grfDebugLogFlags` (MUST be zero, V): read and bounds checked against the real input length. `cbExpectedFileLength` differing from the input length is a warning (probably truncated) and reading continues with what is there.

OneNote 2007 sections: a file that fails check 2 and carries the older format's signature is reported `OneNote2007`, anything else `NotARevisionStore`. The 2007 signature is only used if a Microsoft spec gives one; if none does, both cases report `NotARevisionStore` with a hint (open question 3). The reader never guesses a signature from other sources.

### 2.3 Packaged layout (OneDrive copies, and anything written by the packaged writer)

Per [MS-ONESTORE] 2.8.1 (V): the Packaging Structure is at the beginning of the file, with a Storage Index Extended GUID followed by a Data Element Package ([MS-FSSHTTPB] 2.2.1.12 (V)). So the first bytes are not the revision store header. The reader tries the revision store header first; if it does not match, it tries the packaging structure; if neither matches, `NotARevisionStore`. Section 4.2 says how the packaged layout is read.

### 2.4 `.onex`: the open question

The plan says to identify `.onex` from real files. This doc does not guess. The corpus checklist (section 7.2) asks the maintainer to export `.onex` and record exactly:

1. The OneNote version and the exact steps or menu wording that produced the `.onex`, and what OneNote does when asked to open one.
2. Size, and the first 64 bytes in hex of each file (the reader author interprets them; the maintainer need not).
3. Whether it starts with `PK` (a ZIP style package), `MSCF` (a CAB), a revision store header (matches 2.2 check 2), a packaging structure (matches 2.3), or something else.

Decision table, applied once the files exist:

| Observed | Action |
|---|---|
| Revision store header (2.2) with a known `guidFileType` | Same reader as `.one`; record the `guidFileType` here |
| Packaging structure (2.3) | Same reader as the packaged layout |
| CAB (`MSCF`) | Same unpacking as `.onepkg` (4.3) |
| Anything else (ZIP package, custom container, encrypted) | Stop. Do not reverse-engineer. Ask the maintainer whether to drop `.onex` from PR 3.16 and 3.17 scope or to find a Microsoft spec for it. Record the outcome here. |

Until the corpus exists, the reader recognizes files by content, never by extension, and File > Open lists `.onex` only if the table lands on one of the first three rows.

### 2.5 Sniffing order for any input

Extensions are hints only. `sniff(&[u8]) -> FileKind` looks at the first 1024 bytes: `MSCF` (CAB, `.onepkg`); revision store header (kind from `guidFileType`); packaging structure; otherwise unknown. Truncated or malformed input yields an error with the offset where the check failed.

## 3. Spec map used by the reader

| Layer | Spec section | Content |
|---|---|---|
| File header | [MS-ONESTORE] Header; 3.1 (V) | Section 2.2 above |
| Chunk references | [MS-ONESTORE] FileChunkReference32/64, FileNodeChunkReference | Offset and size pairs; widths vary by node; the reader checks every reference against the input length and against already visited ranges |
| File node lists | [MS-ONESTORE] 2.4.1 FileNodeListFragment (V), 2.4.2 FileNodeListHeader (V) | Fragments with a magic header, `FileNodeListID`, fragment sequence number, and an 8-byte footer 0x8BC215C38233BA4B (V); a next-fragment reference continues the list |
| File nodes | [MS-ONESTORE] FileNode and the FileNodeID table | Node ids drive everything below: ObjectSpaceManifestRoot, ObjectSpaceManifestListReference, RevisionManifestListStart, RevisionManifestStart, ObjectGroupListReference, ObjectDeclaration2RefCount, ObjectRevisionWithRefCount, RootObjectReference, ObjectInfoDependencyOverrides, FileDataStoreListReference, FileDataStoreObjectReference, ObjectDeclarationFileData3, and the end nodes. Id values are copied from the spec |
| Root file node list | [MS-ONESTORE] 2.1.14 Root File Node List (V) | Lists the object spaces; a section has a root object space plus one per page |
| Object space | [MS-ONESTORE] object space manifest list; 3.3 Root Object Space (V) | Object space manifest list, revision manifest lists, object group lists |
| Revisions | [MS-ONESTORE] revision manifest list, revision role | Roles distinguish default revisions from older ones (page versions); dependency overrides patch objects |
| Objects | [MS-ONESTORE] ObjectSpaceObjectPropSet, PropertySet, PropertyID, PrtFourBytesOfLengthFollowedByData, ArrayOfPropertyValues, the object id streams, CompactID, ExtendedGUID | Property sets with typed values (bool, 1/2/4/8 byte, array, sub property set, object id references) |
| File data store | [MS-ONESTORE] file data store list, FileDataStoreObject | Binary blobs (pictures, embedded files) referenced from properties |
| Packaged layout | [MS-ONESTORE] 2.8.1 (V), 3.5 (V); [MS-FSSHTTPB] 2.2.1.12 Data Element Package (V), 2.2.1.12.2 Storage Index (V), and the Object Group, Object Data BLOB, Cell Manifest, and Revision Manifest data elements | See 4.2 |
| Object model | [MS-ONE] structures (section, page series, page, title, outline, outline element, rich text, table, image, ink, embedded file, number list, note tag definitions, page and section metadata), the property id table, and the table of contents file structure | See section 5 |
| `.onepkg` | Cabinet format / [MS-CAB]: CFHEADER, CFFOLDER, CFFILE, CFDATA, compression types | See 4.3 |

Section numbers without (V) fall under the verification step in section 0.

## 4. Reader architecture: crate `notecraft-onenote`

### 4.1 Crate facts

- Layer L2. Depends on `notecraft-core` and `notecraft-model` only, plus the pure-Rust crates in 4.3. No file I/O: every entry point takes bytes, or a caller supplied lookup for sibling files. Builds for wasm32 (`cargo xtask wasm`). No `unsafe`, no `unwrap`, `expect`, or `panic!` outside tests.
- Entry points:
  - `sniff(bytes) -> FileKind`.
  - `read_section(bytes, opts) -> Result<Read<Section>, ReadError>` where `Read<T> { value, warnings }`.
  - `read_toc(bytes, opts) -> Result<Read<Toc>, ReadError>` (section order, groups, colors, section file names).
  - `read_notebook(toc_bytes, lookup, opts)`: the caller (engine, which does file I/O) supplies a lookup from a relative path to bytes for the sibling `.one` files.
  - `read_package(bytes, opts) -> Result<Read<Notebook>, ReadError>`: unpack the CAB in memory, read the `.onetoc2`, read each section. A section that fails becomes a warning plus a `Skipped` entry, so one bad section does not lose the notebook.
- Output: an in-memory OneNote tree (`Notebook`, `SectionGroup`, `Section`, `Page`, `Outline`, `OutlineElement`, `RichText`, `Table`, `Image`, `Ink`, `EmbeddedFile`, and so on) that follows [MS-ONE] and does not use NoteCraft content types. `notecraft-model` supplies shared small types (colors, ids, dates, geometry). Mapping to NoteCraft content is PR 3.17.

### 4.2 Layers

1. Bytes and cursor: a bounds checked reader with an absolute offset; every read returns `Err(ReadError { kind: Eof, offset, .. })` on overrun.
2. Header (2.2) and sniff.
3. File node lists: follow `FileNodeListFragment` chains from a reference. Guards: fragment count cap, a visited set of offsets to stop cycles, magic and footer checks, `cb` must fit in the input.
4. File nodes: decode node id, size, and base type (inline data, reference to a list, reference to data). Unknown node ids are skipped by size with warning `UnknownFileNode`.
5. Object spaces: root list to object space manifests to revision manifest lists to revisions (with roles) to object group lists to object declarations. Build per revision a map from `ExtendedGuid` to object declaration. The "latest default revision" view feeds the object model; older revisions are kept as a list for page versions.
6. Object properties: parse `ObjectSpaceObjectPropSet` into a typed property list in file order. Unknown property ids are kept as `Unknown` and warned about (deduplicated by id).
7. Object model: walk from the root object of each object space with typed accessors per [MS-ONE] property, resolving object references through CompactID and the global id table. The walk uses an explicit stack or a depth limit, never unbounded recursion.

Packaged layout (per [MS-ONESTORE] 2.8.1 and 3.5): parse the Data Element Package into data elements, each with a type, Extended GUID, and serial number ([MS-FSSHTTPB] 2.2.1.12). As 3.5 describes: read the Storage Index data element (2.2.1.12.2) to find the Storage Index Cell Mapping for the Cell ID and the Storage Index Revision Mapping, then the Cell Manifest and Revision Manifest elements, then the Object Group elements (object declarations with property sets) and Object Data BLOB elements. The output is the same object space, revision, and object structures as the desktop layout, so layers 6 and 7 are shared; only the container parsing (3 to 5) differs. FSSHTTPB compact integers and stream objects follow the common types of [MS-FSSHTTPB]; every variable length value is capped by 4.5.

### 4.3 `.onepkg` (Cabinet)

`read_package(bytes)`: parse CFHEADER (check the `MSCF` signature and the reserved fields), enumerate CFFOLDER and CFFILE entries, decompress CFDATA blocks (compression type none or MSZIP; others only if the corpus shows them), produce `(sanitized path, Vec<u8>)` in memory.

Candidate pure-Rust crates (licenses and wasm builds to be confirmed with `cargo deny` and a wasm build at implementation):

| Crate | License (to confirm) | Notes |
|---|---|---|
| `cab` | MIT | Reads Cabinet files over `Read + Seek`; supports uncompressed, MSZIP, and LZX through pure-Rust dependencies. First choice. Check that its dependencies are permissive and wasm-clean and that it exposes uncompressed sizes before extraction (needed for the budgets below). |
| own reader over `flate2` (pure-Rust `miniz_oxide` backend) | MIT OR Apache-2.0 | Fallback: a small CFHEADER/CFFOLDER/CFFILE/CFDATA reader written from [MS-CAB], MSZIP only. Choose it if `cab` fails the budget or license checks. |

Safety:

- Entry count at most 10 000; per entry uncompressed at most 256 MiB; total uncompressed at most 1 GiB; compression ratio at most 200:1 per entry. The declared size from CFFILE is checked first and the bytes actually produced are counted too, so a lying header cannot exceed the caps.
- Path checks on every CFFILE name: convert `\` to `/`; reject (skip with warning `UnsafePath`) names that are absolute, have a drive letter, contain a `..` component, contain NUL or control characters, or normalize to empty; collapse repeated separators; reject duplicates after case folding. The package is unpacked in memory, but the caller may write sections out, so only the sanitized name is exposed.
- Only `.one` and `.onetoc2` entries are read; other entries are listed in the report as skipped.
- A multi-cabinet set (prev/next cabinet flags) is `Unsupported`; a `.onepkg` is one cabinet.

### 4.4 Errors and warnings

```
ReadError { kind: ReadErrorKind, offset: u64, context: &'static str }
ReadErrorKind: Eof, BadMagic, BadGuid, UnsupportedVersion, OneNote2007, Encrypted,
  NotARevisionStore, UnknownFileType, BadReference, Cycle, LimitExceeded(Limit),
  BadProperty, BadCab, UnsafePath, Utf16, Unsupported
```

Warnings are `ReadWarning { kind, offset, detail }`: UnknownFileNode, UnknownProperty, TruncatedFile, DanglingObjectReference, SkippedRecycleBin, LimitedString (string cut at the cap), UnsafePath, SkippedSection, NewerWriter, and anything else lenient reading skipped. Kinds are stable and machine readable, so the PR 3.17 import report lists them with counts and the first offset. An error ends only the smallest enclosing unit where possible (object, page, section, package entry): a page that fails becomes `Page::Unreadable { error }` plus a warning, and the section's other pages still import.

### 4.5 Limits (proposed; tune with the corpus and fuzzing)

| Limit | Proposed value | Why |
|---|---|---|
| Input size per file | 512 MiB (`.onepkg`: 1 GiB) | Notebooks with media reach hundreds of MiB; bound memory |
| Fragments per file node list | 100 000 | Cycle and size guard |
| File nodes per object space | 2 000 000 | Bound work |
| Objects per revision | 1 000 000 | Bound the object table |
| Object spaces per section | 100 000 | Pages per section |
| Revisions per object space | 10 000 | Page versions |
| Property set size | 16 MiB; 4096 properties per object | |
| Reference depth (object tree walk) | 256 | Outline nesting is shallow |
| Total objects visited per section | 5 000 000 | |
| String length | 1 MiB per string, cut with warning `LimitedString` | UTF-16 text runs |
| Array length in property values | 1 000 000 elements | |
| Embedded blob (picture, file, ink) | 256 MiB each; file data store total 2 GiB | |
| Visited chunk set | one entry per distinct (offset, size) | Overlap and cycle detection |
| CAB | see 4.3 | |

Exceeding a limit is `LimitExceeded` at the smallest unit, with a byte offset.

### 4.6 What is not read

OneNote 2007 sections, encrypted sections (reported `Encrypted`), and objects behind an unknown required property. Deleted pages and the recycle bin are read as normal pages but marked `deleted`; the import skips them and the report counts them (open question 5).

## 5. Mapping table for PR 3.17

Names are [MS-ONE] structure and property names as the draft knows them; they and the section numbers are fixed in the verification step (section 0). "Test" names the golden file in `crates/notecraft-onenote/tests/corpus/` (section 7) that PR 3.17 imports and compares. The final column says what is lossy.

| OneNote content | [MS-ONE] object and properties | NoteCraft target | Lossy | Test |
|---|---|---|---|---|
| Notebook, section group | Table of contents structure of the `.onetoc2`: ordered entries with names, folder names, colors | Notebook folder; a group is a folder with order files (markdown.md 2.1, 2.2) | Group colors have no home: dropped with a report line (verify in corpus) | `nb-groups` |
| Section | Section node, section display name, section color | Section folder (markdown.md 2.2), name and color in the section settings | Folder name is the display name sanitized by markdown.md 2.3 | `sec-basic` |
| Page | Page series (order and levels), Page node, page metadata (page level, cached title, creation time, last modified time) | Page file in the section; subpage level as indent in the section order file (markdown.md 2.3); dates in frontmatter `created` and `modified` (markdown.md 3.1) | OneNote times are stored as UTC | `page-basic` |
| Page title | Title node and its outline text, cached title string | First heading or frontmatter `title` (markdown.md 3.1) | Title formatting beyond text dropped | `page-basic` |
| Page paper | Page color, rule lines, page width and height (paper size) | `notecraft:` page style keys (markdown.md 2.5) | Rule line color and spacing approximated to NoteCraft presets, reported | `page-style` |
| Outline | Outline node: offset from parent (horizontal, vertical), layout max width, minimum outline width | Note container with x, y, width in the canvas block (markdown.md 3.3, 3.4) | Auto growth rules differ; sizes taken as stored | `outline-layout` |
| Outline element tree | Outline element node, child nodes, indent | Nested lists and paragraphs inside the container (markdown.md 3.2) | Indent without a list becomes an extra indent, reported if used | `outline-nesting` |
| Rich text | Rich text node: text (UTF-16 or extended ASCII), run index, run formatting, paragraph style, spacing, alignment, bold, italic, underline, strikethrough, superscript, subscript, font, font size, font color, highlight, language id | Markdown text with the markers of markdown.md 3.2 (bold, italic, underline, strike, sub and superscript, highlight colors) | Per run fonts, sizes, colors that markdown.md 3.2 has no form for are dropped with counts | `text-format` |
| Styles | Paragraph style object; style names (paragraph, Heading 1 to 6, Code, Quote, Citation) | Heading levels, code, quote blocks (markdown.md 3.2) | Redefined styles are baked into run formatting | `text-styles` |
| Bullet and number lists | Number list format, list font, list restart, list nesting through outline element indent | Markdown lists (markdown.md 3.2) | Custom bullet glyphs and restart values approximated, reported | `lists` |
| Hyperlinks | Hyperlink run property and its URL | `[text](url)` (markdown.md 3.2) | None for normal URLs | `links` |
| `onenote:` links | Hyperlink URL of the `onenote:` form with section and page ids | `[[Page]]` when the target is in the imported notebook (markdown.md 5), else the URL kept and listed in the report | Links outside the notebook stay URLs | `links-onenote` |
| Note tags | Note tag state on text and outline elements (shape, created, completed, definition reference) and the note tag definitions (label, icon shape, colors) | Note tags (markdown.md 4): default gallery slugs where definitions match, custom tags carried with name, icon, colors | Shapes with no NoteCraft icon map to the nearest, reported | `tags-default`, `tags-custom` |
| To Do state | To Do note tag with completed time | Task checked or unchecked (markdown.md 3.2, 4) | None | `tags-default` |
| Tables | Table node: row count, column count, column widths, borders visible; row node; cell node with shading | Table block (PR 3.4) with column widths, shading, hidden borders | Merged cells (if any) reported | `tables` |
| Equations | Not known to be a separate object type in the specs read so far; the corpus decides (a marked text run, a property, or ink) | Equation form of markdown.md 3.2 (PR 2.7) if represented, else the formula as plain text | Unknown until the corpus is read | `equations` |
| Ink on the canvas | Ink container node with ink data (Ink Serialized Format, see open question 1) and stroke properties (dimensions, bias, width, height, color, pen tip, highlighter, transparency) | Ink strokes in the canvas block (markdown.md 3.4): color, width, pressure, pen tip, highlighter | Pressure and tip may be approximated | `ink-canvas` |
| Ink in containers | Ink container as a child of an outline element | Ink anchored in the container (markdown.md 3.4) | Anchor offsets approximate | `ink-inline` |
| Shapes | Shape recognized ink; whether the file keeps a shape hint is verified in the corpus | PR 3.1 shapes if hints exist, else ink | Possibly all ink | `shapes` |
| Pictures | Image node with picture container (file data reference), width, height, alignment, alt text, offset, file name | Attachment file in the page attachments folder (markdown.md 2.4) and an `images` entry with position, size, alt text (markdown.md 3.4) | Crop and rotation kept only if NoteCraft supports them, reported | `pictures` |
| Background picture | Image node flagged as page background | Page background picture if supported, else an image behind containers | Reported if dropped | `pictures-bg` |
| Embedded files | Embedded file node: container, file name, source path, file data reference | Attachment (markdown.md 2.4) and a `files` entry in the canvas block | Only the icon form survives, not thumbnail view | `attachments` |
| File printouts | Embedded file plus the rendered page pictures | PR 3.8 printout model, else attachment plus images | Rendered images kept as pictures | `printouts` |
| Page metadata | Creation time, last modified time, original author, most recent author, last modified by | Frontmatter `created` and `modified`; authors into history (PR 3.5) | Authors have no frontmatter key | `page-basic` |
| Versions and authors | Older revisions in the page's revision manifest list, with roles and per revision modified-by and time | Page history entries (markdown.md 10, PR 3.5) | Only the revisions the file still holds | `versions` |
| Deleted pages, recycle bin | Deleted marker on pages and sections | Skipped, counted in the report | By design | `recycle` |
| Unknown content | Unknown object type or property | Skipped with a warning | Listed in the import report page | all |

Every row is a test; PR 3.17 adds a report line for any content type it drops.

## 6. Reading rules (lenient and bounded)

- Never trust a size, offset, count, or id: check it against the input length and a limit before use.
- Text decoding: UTF-16LE for the Unicode text property, a Windows code page for the extended ASCII property as [MS-ONE] says (Windows-1252 unless the spec ties it to the language id); invalid sequences become U+FFFD with a warning.
- Prefer partial results: an object whose property set fails to parse is a warning and the parent continues without it.
- Deterministic output: the same bytes give the same tree and the same warning order (needed for golden tests).
- No global state; result types are `Send + Sync` so the engine can run a read in a background task.

## 7. Test corpus plan (the maintainer builds this in OneNote)

Commit location: `crates/notecraft-onenote/tests/corpus/`, with a `README.md` saying who made each file, in which OneNote version (name and build) on which OS, the export steps used, the date, and that the contents are original and may be redistributed under the repo licenses (MIT OR Apache-2.0). Keep files small (aim under 1 MiB each, 30 MiB total), no personal data, nothing copyrighted.

### 7.1 Notebook to build

One notebook named `NCCorpus` with these sections (one `.one` each). Keep content tiny and obvious so golden files are readable.

| Section | Pages and content |
|---|---|
| `Basic` | Page "Hello": a title and two lines of plain text. Page "Levels": a page, a subpage, a sub-subpage. Page "Empty": title only. |
| `Text` | Page "Format": bold, italic, underline, strikethrough, superscript, subscript, highlight, font color, one non default font, one large size, each in its own word. Page "Styles": Heading 1 to 6, Code, Quote, Citation. Page "Align": left, center, right paragraphs. |
| `Lists` | Page "Lists": a bullet list, a numbered list, a nested list three levels deep, a lettered list, a list with a custom bullet. |
| `Links` | Page "Web": a URL link and a link with different text. Page "Internal": a link to a page in the same section, a link to a page in another section (Copy Link to Page), a link to a section. Page "External": a link to a page in a second notebook that is not part of the corpus. |
| `Tables` | Page "Table": a 3x3 table with shaded cells, changed column widths, hidden borders. A second page with a one row table and, if OneNote allows, merged cells. |
| `Tags` | Page "Defaults": one of each default tag (To Do checked and unchecked, Important, Question, and so on). Page "Custom": two custom tags (names, icons, colors). |
| `Ink` | Page "Ink": strokes in three pens (pen, highlighter, pencil) with different widths and colors, pressure variation if you have a pen, a drawn shape, ink inside a text container (a circle around a word), an erased stroke. |
| `Media` | Page "Pictures": a PNG, a JPEG, a picture with alt text, a resized, a cropped, and a rotated picture. Page "Background": a picture set as page background. Page "Files": a PDF attached as a file, a text file attached, a Word file inserted as a file printout. |
| `Equations` | Page "Math": two equations from Insert > Equation, one inline in a sentence. |
| `Layout` | Page "Containers": four containers at different positions and widths on a page with a custom page color, rule lines on, and a custom paper size. |
| `Versions` | Page "History": edit it three times, with a save between each (note the edits); keep page versions. Include author names if you have more than one profile. |
| `Meta` | Page "Dates": any content; write down the time you created it (for the golden date check). |
| `Recycle` | Delete one page of `Basic` before exporting, so the recycle bin holds a page. |

Also a section group `Group A` containing a section `Inner` (one page), and one section with a custom section color, so the table of contents has groups and colors. Name the colors in the README.

### 7.2 Exports

| Artifact | How | Feeds |
|---|---|---|
| `.one` per section | File > Export > Section > OneNote Section; for comparison also copy the section files out of the local notebook folder | section and mapping tests, fuzz seeds |
| Notebook folder | Copy the whole local notebook folder (the `.onetoc2`, section `.one` files, group subfolders). Note the recycle bin separately. | `nb-groups`, `read_notebook` test |
| `.onepkg` | File > Export > Notebook > OneNote Package | `read_package` test, CAB limit tests |
| `.onex` | Every export or save choice OneNote offers that produces `.onex`; if none, say so in the README and say how else you obtained one. Note OneNote's wording. | Section 2.4 decision |
| Packaged layout | Create `NCCorpus` in OneDrive, let it sync, then download sections from OneNote on the web or the OneDrive web page (say which route). At least `Basic`, `Ink`, `Media`. | Packaged layout tests |
| Damaged files | Made by hand (hex tool or script) from the above: a file truncated at half, a file with 16 zeroed bytes in the header, a `.onepkg` truncated mid CAB. Keep tiny. | Error and offset tests |
| OneNote 2007 and protected | If you can: a section saved in the OneNote 2007 format and a password protected section (password recorded in the README), one page each | `OneNote2007` and `Encrypted` detection tests |
| `OBSERVED.md` | Per file: size, first 64 bytes in hex, and what OneNote showed when opened | Section 2.4 decisions, header tests |

### 7.3 Tests the corpus feeds

- PR 3.16: `sniff` on every file; header parse and `.one` versus `.onetoc2` classification; a read of every section without errors and with a stable warning list (snapshot per file); tree shape assertions per section (page titles, levels, text, formatting flags, list structure, table sizes, tag names, picture counts and sizes, ink stroke counts, file names); version counts for `Versions`; `.onepkg` entry list and path checks; the damaged files return the expected error kind and offset; packaged layout files read to the same tree shape (page titles and text) as their desktop twin.
- PR 3.17: golden imports (expected output folders checked in) per the Test column of section 5.
- Fuzz seeds: all corpus files, minimized.

## 8. Fuzzing and testing plan

Fuzz targets (the PR 1.14 setup under `fuzz/`), one per entry point: `fuzz_sniff`, `fuzz_header`, `fuzz_file_node_list`, `fuzz_object_space` (desktop layout), `fuzz_packaged` (FSSHTTPB data elements), `fuzz_section` (full `read_section`), `fuzz_toc`, `fuzz_cab` (CAB to entries), `fuzz_package` (CAB then everything). Seeds come from the corpus. Properties checked: no panic, no abort, no unbounded memory (2 GiB RSS limit, 20 s per input), and every `Err` carries an offset at most the input length. A short corpus smoke run of each target in CI, as for the PR 1.14 targets.

Other tests:

- Unit tests per primitive (cursor, compact ids, extended GUID, property value decoders, FSSHTTPB integers) using the byte examples of [MS-ONESTORE] section 3 (3.1 File Header (V), 3.3 Root Object Space (V)).
- Truncation and bit flip tests: cutting a corpus file at every offset, or flipping one byte, gives an error or a partial result, never a panic.
- Limit tests: constructed inputs hit each limit of 4.5 and return `LimitExceeded` of the right kind.
- CAB tests: traversal names, absolute names, drive letters, duplicate names, a high ratio entry, many entries.
- Determinism: reading twice gives equal trees and equal warning lists.
- `cargo xtask wasm` builds the crate.

### 8.1 Estimate check

PR 3.16 plan estimate: 140-240 hours. Bottom-up, by layer:

| Piece | Hours |
|---|---|
| Spec verification pass, section numbers, corpus README, design fixes | 8-14 |
| Cursor, errors, limits, header, sniff | 10-16 |
| File node lists and file nodes, chunk references, cycle guards | 18-30 |
| Object spaces, revisions, roles, dependency overrides, file data store | 22-38 |
| Property sets and typed values | 12-20 |
| Packaged layout (data elements, storage index, cell and revision mapping) | 22-40 |
| Object model walk and OneNote tree types for the content types of section 5 | 24-42 |
| `.onetoc2` and notebook assembly | 6-10 |
| `.onepkg` (CAB wrapper, bounds, path checks, tests) | 8-14 |
| Fuzz targets, truncation tests, corpus tests, CI wiring | 10-18 |
| Review rounds, progress docs | 6-10 |
| Total | 146-252 |

That sits inside the plan's range at the low and middle and runs about 5 percent over at the top. What pushes it to the top: the packaged layout (least documented by worked examples), and the `.onex` outcome. Ink decoding is not in the table: if [MS-ISF] is allowed (open question 1) it is a separate 20-40 hours. Recommendation: keep 140-240 for PR 3.16 without ISF and decide where ISF goes.

PR 3.17 plan estimate: 120-200 hours. The mapping table has about 25 rows at roughly 3 to 7 hours each (mapping, golden file, report line), plus the entry points (File > Open, drag and drop, `file.import_onenote`, CLI) at 16-28 hours and the report page at 8-12 hours: about 125-215 hours in total, so also inside the plan with a small risk at the top. If the ISF decoder lands in 3.17, it goes over 200.

## 9. Open questions for the maintainer

1. Ink: [MS-ONE] ink data uses the Ink Serialized Format, which is its own Microsoft open specification, [MS-ISF]. It is not in the plan's list of allowed specs. May the reader use [MS-ISF]? If not, ink imports as pictures or is skipped. Cost 20-40 hours; in PR 3.16 or 3.17?
2. Corpus size: this doc asks for about 13 sections, OneDrive downloads, and a 2007 and a protected section. Priority if time is short: Basic, Text, Lists, Tables, Tags, Ink, Media, plus the exports (`.one`, `.onepkg`, folder, OneDrive copy).
3. OneNote 2007 detection: if the specs give no signature for it, is a generic "not a revision store" message with a hint acceptable?
4. `.onex`: confirm that if the corpus shows a layout no Microsoft spec describes, `.onex` is dropped from scope (and from the File > Open filter) with a note in docs/gaps.md, not reverse engineered.
5. Recycle bin and deleted pages: skip (proposed), or import into the NoteCraft trash (markdown.md 10)?
6. Limits in 4.5 and 4.3 (512 MiB per file, 1 GiB per package, 10 000 entries): acceptable defaults?
7. CAB: try the `cab` crate first (license and wasm check), fall back to our own MSZIP reader on `flate2`?
8. Equations: if OneNote stores them in a way the specs do not describe, is plain text of the formula acceptable?
9. Where the OneNote-to-model mapping lives: a module in `notecraft-onenote` or a separate L3 crate (proposal: separate, so the reader stays free of NoteCraft content types). Decide before PR 3.17.
10. Spec access: this draft could not reach learn.microsoft.com or msopenspecs.microsoft.com. Confirm that the first task after approval is the verification pass of section 0 (from a session with network access), or provide the spec documents locally (not committed; check their license terms).

## Revision history

| Date | Phase | Change |
|---|---|---|
| 2026-11-07 | 3 | Created: design for PR 3.16 and PR 3.17 (scope, file types, reader architecture, mapping table, corpus plan, test plan, estimate check, open questions). |
