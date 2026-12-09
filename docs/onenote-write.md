# OneNote write: design for saving and exporting in OneNote's own format (PR 3.18 to 3.20)

> Stage: pre-alpha (Phase 2 closed; v0.0.3 next). Last reviewed: 2026-12-04. Last updated: 2026-12-09. Change: section 30 (new, fix/onenote-saved-page-reference): the hand check on 4abe5d7 (checks 1, 2, 4, 5, 6 pass; check 3 fails), a page OneNote lists whose object space holds only its version history is named as content missing, no length note for zeros after cbExpectedFileLength, unread pages named and exit 7 on import; section 8 rows; earlier: section 32 (new, fix/onenote-save-conflict): hand check B on 4abe5d7 failed (Keep my version looped, the sync reported nothing, the "moved or deleted" line on a rewritten file); the re-read says gone, unreadable, or page missing, Keep my version takes the outside file as the base and the save writes into it, `file.sync_onenote` names every page not written with the reason, OneNote wording, the loss question order, the caret offset and the leading space; 3.5 points to it; earlier: section 29 (new, fix/handcheck-a6-tables): the hand check on 662690f (A.1 to A.5, D, and B pass; A.6 and the table header fail), one Conversion report section both ways, a table header read back from the bold first row, CompactID 0 read as null (the dangling reference), the tag completed state as OneNote writes it; section 8 rows; earlier: section 27 (new, fix/onenote-reload-after-onenote-edit): the hand check of 6.6 items 6 and 7, a notebook OneNote opened and edited read again (stale header, transactions after the header count, repeated table of contents entries, renamed section files), section 8 rows, 9.3 item 2 corrected; earlier: section 28 (new, fix/handcheck-minor): the minor items of the maintainer's hand check fixed (a To Do without a bullet, the doubled picture prefix, a plain `.md` page export, the empty table row of 26.5, named report items, the report file rule); earlier: 25.6 (new): batch 14 results, all clean; earlier: section 26 (new): Export to Markdown and Save As Markdown (feat/markdown-export-saveas); earlier: section 25 (new, fix/onenote-attachment-sync): batches 11 to 13 recorded, the file attachment sync mark traced to the bare source path and fixed, batch 14; earlier: section 24 (new, feat/onenote-links-files): page links, section links, and file attachments are written as OneNote objects and read back, and a rename rewrites the links in every section; earlier: section 23 (new, feat/onenote-native-gaps-2): templates and the section default template, undo and redo of structure changes, note tags, attachments, and page links in the search index, the stale tree merge, and the real created time in the page header, all in a notebook stored in OneNote format; earlier: section 22 (new, feat/onenote-native-gaps-1): constructs OneNote has no form for are written as looks, equations as objects, the command line and MCP server work on a OneNote format notebook, batch 12; earlier: section 21 (new, fix/onenote-sidecar-outside): a notebook in OneNote format keeps no `.notecraft` folder, only the marker `notecraft.toml`, and NoteCraft's data lives in the per-user data folder; 20.5 (new): batch 10 results; earlier: update notes for the maintainer decision of 2026-12-07 (OneNote format becomes the native format, markdown becomes import and export, PR 3.21); earlier: section 20 (new, test/onenote-structure-batch10): batch 10 asks OneNote to open a notebook changed by structure commands, a new section is placed before the groups so the table of contents and a reopen agree, the acceptance record gains the package and notebook folder rows and the pending checks; earlier: Phase 3 close, docs part (PR 3.13): update notes added to the as-built text that batches 6 to 9 made stale (links written, ink and shapes written, drawing no longer blocked); earlier: 19.8 (new): batch 9 results, drawing in OneNote format and custom tags confirmed; earlier: section 19 (new): drawing unblocked in a notebook stored in OneNote format (maintainer decision of 2026-12-07), canvas strokes and shapes written on save without doubling, the shape warning, custom tag icons and colors from the session gallery, batch 9 (feat/onenote-drawing-tags); earlier: 18.9 (new): batch 8 results, shapes, page color, rule lines, and alignment confirmed in OneNote; earlier: section 18 (new): shapes, page color, rule lines written, NoteCraft shapes exported, the ink alignment checked and fixed, batch 8 (feat/onenote-write-shapes); earlier: 17.8 (new): batch 7 results, ink writing confirmed in OneNote; earlier: section 17 (new): ink is written (pen look decoded, one container per stroke, NoteCraft strokes exported), shapes are not, batch 7 (feat/onenote-write-ink); earlier: section 16 (new): batch 5 shows the refused pages come from non-ASCII text without its null terminator; fixed; batch 6; earlier: section 15 (new): the fourth hand check (batch 4): nesting fixed, the page node detail confirmed as the sync mark cause, R6 probably a collision, links still flagged, the link code review, and the batch 5 files (fix/onenote-writer-batch4); earlier: section 14 (new): the third hand check (batch 3): the link layout, nested bullets, and the red mark traced to the page sync (fix/onenote-writer-batch3); earlier: section 13 (new): structure changes, search, and the Recycle Bin in a notebook stored in OneNote format (feat/onenote-format-ops); earlier: section 12 (new): the second OneNote hand check (batch 2) and the fixes for the two rejected files, the warning marks, and the lost note tags (fix/onenote-writer-batch2); earlier: section 10.2 updated: the Notebook Properties dialog, the conversion journal, the Conversion report page, and the backup fallback are built (feat/notebook-properties); earlier: section 11 (new): the OneNote acceptance fix (fix/onenote-writer-accept), section 8 records the first rejection; earlier: section 10 (new): PR 3.20 as built (feat/onenote-export); earlier: PR 3.20 step 1: section 3 rewritten for option (a2) (edit the `.one` files directly, no working copy), PR 3.20 re-estimated to 190-320 hours; earlier: PR 3.19 built (feat/onenote-writer): section 9 (new) says what landed, the spec corrections (CRC variants, node formats, header offsets, observed table of contents ids), and the hand check of the nine files; earlier: section 7.2a (new): maintainer decisions (edit `.one` directly, Microsoft 365 first, drawing blocked until ink is observed, hybrid preservation); earlier: created, the design for decision 15 of docs/onenote-import.md section 9b (branch docs/onenote-write-design), awaiting maintainer review before any crate code.

This doc is the design review step of PR 3.18 to 3.20 (build_plan/05-phase-3-polish-parity.md). It answers decision 15 ("NoteCraft writes `.one` sections and `.onepkg` packages (File > Export, Save As), and a notebook can be stored in OneNote format. Markdown stays the default; the user can switch a notebook's format at any time. The maintainer confirms each writer output opens in OneNote."). PR 3.19 built the writer and the reverse mapping (section 9); the engine side (PR 3.20) is not built. Read docs/onenote-import.md sections 0, 9, 9b, 10, and 11 first: this doc uses their names (the reader `notecraft-onenote`, the mapping crate `notecraft-onenote-import`, "observed", the import report) without repeating them.

## 0. Scope and clean-room rule

- Same rule as docs/onenote-import.md section 0: the writer is built only from Microsoft's published specifications ([MS-ONESTORE], [MS-ONE], [MS-FSSHTTPB] only if the packaged layout is ever written, the Cabinet Format documentation, and [MS-MCI] for MSZIP), plus (observed) facts from the maintainer's own files. No other program's code, notes, or output descriptions are read. Code comments cite spec sections.
- Everything here that is a spec rule is written from the spec as read during the verification pass of docs/onenote-import.md 0.1 and from what the reader (PR 3.16) already parses. Section numbers are given where known. PR 3.19 step 1 re-reads each cited section and fills the "Writer rules" table of section 1.4 with exact field sizes before any byte is written; this doc does not replace the spec text.
- The maintainer's real files stay private (decision 16). Committed tests use files the writer builds from the specs and from observed structures. Golden bytes are produced by our own writer and reviewed by hand; nothing in the repo is a copy of a OneNote-made file.
- Nothing here adds a feature OneNote lacks: saving and exporting in OneNote's format is what the maintainer decided (decision 15), and "switch format" is a OneNote Notebook Properties idea (section 4.3).

## 1. The writer

### 1.1 Which layout

| Output | Layout | Why |
|---|---|---|
| `.one` section | Desktop revision store layout ([MS-ONESTORE] 2.1 to 2.6, header `guidFileFormat` `{109ADD3F-911B-49F5-A5D0-1791EDC8AED8}`) | It is what OneNote desktop opens from a local folder, and the reader already reads it; one layout to test |
| `.onetoc2` | Same layout, `guidFileType` of a table of contents, `ffv` 0x1B | A notebook folder needs it (section 1.6) |
| `.onepkg` | A Cabinet file holding the notebook folder: one `.onetoc2` and the `.one` files (section 1.7) | What File > Export > Notebook makes in OneNote |
| Packaged layout ([MS-ONESTORE] 2.8, [MS-FSSHTTPB] data elements) | Not written | It is the server and OneDrive form; it is read only. Writing it adds a second serializer with no user who needs it. Revisit only if OneNote for the web refuses a desktop layout file (section 7, question 9) |

The writer always produces a whole new file with one committed transaction. It never appends a transaction to an existing file and never edits a file in place (section 3.4 says what "saving into an existing section" means). A new file needs no free chunk list, no hashed chunk list, and no defragmentation: those exist for files that are changed many times.

### 1.2 What a valid desktop `.one` is made of

In file order, as the writer lays it out:

| Part | What the writer puts there | Spec |
|---|---|---|
| Header, 1024 bytes | `guidFileType` (the `.one` value), a fresh `guidFile`, `guidLegacyFileVersion` zero, `guidFileFormat`, `ffvLastCodeThatWroteToThisFile`, `ffvOldestCodeThatHasWrittenToThisFile`, `ffvNewestCodeThatHasWrittenToThisFile`, `ffvOldestCodeThatMayReadThisFile` (all 0x2A for `.one`, 0x1B for `.onetoc2`, the constants in `header.rs`), the legacy chunk references (zero or nil as the reader checks them), `cTransactionsInLog` = 1, `guidAncestor`, `crcName`, `fcrHashedChunkList`, `fcrTransactionLog`, `fcrFileNodeListRoot`, `fcrFreeChunkList`, `cbExpectedFileLength` (the final file size), reserved bytes zero | 2.3.1, 1.6 |
| Transaction log | One `TransactionLogFragment`: one entry per file node list (`srcID` = FileNodeListID, `TransactionEntrySwitch` = the number of nodes in that list) and then the sentinel entry (`srcID` 0x00000001) that commits the transaction, then the next-fragment reference (nil). A list that is absent from the log is read to its end, so the writer lists every list it wrote | 2.3.3, 2.3.3.1, 2.3.3.2 |
| Root file node list | `ObjectSpaceManifestRootFND` (the root object space id), then one `ObjectSpaceManifestListReferenceFND` per object space (the section object space and one per page), then `ChunkTerminatorFND` | 2.1.14, 2.5.1, 2.5.2 |
| One object space manifest list per object space | `ObjectSpaceManifestListStartFND` (the space id), one `RevisionManifestListReferenceFND` | 2.1.6, 2.5.3, 2.5.4 |
| One revision manifest list per object space | `RevisionManifestListStartFND`, then one revision: `RevisionManifestStart7FND` (revision id, dependent revision id zero, revision role 1, default context), the global identification table (`GlobalIdTableStart2FND`, `GlobalIdTableEntryFNDX` entries, `GlobalIdTableEndFNDX`), `ObjectGroupListReferenceFND` for the object group, the root object references (`RootObjectReference3FND`, role 1 for the default content root, role 2 for the metadata root, role 4 for the version metadata root where one exists), `RevisionManifestEndFND` | 2.1.7 to 2.1.12, 2.5.5 to 2.5.18 |
| Object group list | `ObjectGroupStartFND`, then one declaration node per object (`ObjectDeclaration2RefCountFND`, 0x0A4, or the Large form, 0x0A5, when the reference count needs it; file data objects use 0x072 and 0x073) with its `ObjectSpaceObjectPropSet` chunk, then `ObjectGroupEndFND`. Object ids in the declarations are CompactIDs into the revision's global id table | 2.1.13, 2.5.13, 2.5.14, 2.5.23 to 2.5.32, 2.6.15, 2.6.16, 2.2.2 |
| Property sets | `ObjectSpaceObjectPropSet`: the object id stream, the object space id stream and context id stream (only when a property needs them), then the `PropertySet`: property count, PropertyIDs in the order [MS-ONE] 2.1.12 lists them, values by type, then the data stream of arrays and nested sets, padded to the spec's alignment | 2.6.1 to 2.6.9 |
| File data store | One `FileDataStoreObject` per picture and attached file (header GUID, byte count, bytes, footer GUID, padding), listed by one `FileDataStoreListReferenceFND` and referenced by the objects as `<ifndf>` | 2.5.21, 2.5.22, 2.5.27, 2.5.28, 2.6.13 |
| Padding and terminators | Every file node list fragment ends in its footer (0x8BC215C38233BA4B), starts with its magic (0xA4567AB1F5F7F4C4), carries its list id and sequence number, and a next-fragment reference | 2.4.1, 2.4.2, `nodelist.rs` |

Checksums and counts the writer must get right, because OneNote may check them even where the reader of PR 3.16 does not: `cbExpectedFileLength`, the sentinel entry's value of each transaction ([MS-ONESTORE] 2.3.3.2), `crcName` (2.3.1), the file node list fragment sizes and `nFragmentSequence`, every FileNodeChunkReference (offset and size, in the compressed forms of 2.2.4.2 where chosen), and the file data store object guard GUIDs. A `Writer` self-check (section 6.1) reads the file back with the reader's strict mode, which turns the reader's `SpecMismatch` and `TruncatedFile` warnings into errors.

### 1.3 Object spaces and objects the writer must create for [MS-ONE]

A section (`.one`) is, per [MS-ONE] 2.1.14 and 2.1.10:

- The section object space: default root `jcidSectionNode` (JCID 0x00060007) with `ElementChildNodesOfSection` listing the page series, metadata root `jcidSectionMetaData` (JCID 0x00020031) with `SectionDisplayName` and `NotebookColor` (the spec says the latter MUST be set), and the TopologyCreationTimeStamp.
- One `jcidPageSeriesNode` (JCID 0x00060008) per top level page, whose `ChildGraphSpaceElementNodes` lists the page object space ids: the page itself and then its subpages (page level 1 is first in a series, later ones are subpages: docs/onenote-import.md section 5, Page row).
- One page object space per page: default root `jcidPageManifestNode` (JCID 0x00060037), metadata root `jcidPageMetaData` (JCID 0x00020030) with `PageLevel`, `CachedTitleString`, `TopologyCreationTimeStamp`, `NotebookManagementEntityGuid` where links need it; content in `jcidPageNode` (JCID 0x0006000B) with the title (`jcidTitleNode`), outlines (`jcidOutlineNode`), outline elements, rich text, lists, tables, images, embedded files, and note tag state, all as the mapping table of docs/onenote-import.md section 5 names them.
- The author object (`jcidReadOnlyPersistablePropertyContainerForAuthor`, JCID 0x00120001) the page objects point to, and the shared note tag definition containers (`jcidNoteTagSharedDefinitionContainer`, JCID 0x00120043) the tag states point to.

A `.onetoc2` is one object space whose root is `jcidPersistablePropertyContainerForTOC` (JCID 0x00020001) with one `jcidPersistablePropertyContainerForTOCSection` (0x00020001, told apart by the referencing property: docs/onenote-import.md 0.1) per section: `FileIdentityGuid` (equals the section's header `guidFile`), `FolderChildFilename`, `NotebookElementOrderingID`, `NotebookColor`. The PropertyIDs of these four are not in the published specs (docs/onenote-import.md 10.4, item 3), so the table of contents writer depends on the observed structures of PR 3.18 (section 1.9) and is the last part of the writer to land.

### 1.4 Writer rules that matter (MUST and SHOULD), checked by tests

Each row is a rule the spec states for a writer or that follows from a reader rule. The "Check" column is how the writer proves it.

| Rule | Spec | Check |
|---|---|---|
| Property sets with unknown JCIDs and unknown properties MUST be rewritten as read | [MS-ONE] 2.1.13, 2.1.12 | Preservation test (section 2.2): an untouched unknown object survives byte for byte |
| `NotebookColor` in `jcidSectionMetaData` MUST be set | [MS-ONE] 2.2.31 | Writer builds it always (the section color, else the default) |
| Property values are limited as the spec's simple types say (font size 12 to 288 half points, labels 1 to 199 characters, at most 9 note tag states per object, colors as COLORREF or Color, Time32 from 1980, FILETIME) | [MS-ONE] 2.3.x, 2.2.x | Model values are clamped on write and each clamp is a line in the export report |
| Property ids inside a property set follow the order the spec requires | [MS-ONESTORE] 2.6.7, 2.6.8 | A unit test per type; the reader's strict mode checks the order |
| Every object id used is declared in the revision's global id table; the table is a monotonic list of GUIDs | 2.1.3, 2.5.9 to 2.5.12 | Strict read-back |
| Reference counts of declarations equal the number of references to the object | 2.5.23 to 2.5.32 | A test counts references while writing |
| Each page object space is listed by exactly one page series and the page series by the section | [MS-ONE] 2.1.2, 2.2.65 | Strict read-back builds the tree and compares |
| A file node list fragment is at least the spec's minimum size and ends with its footer; `nFragmentSequence` counts from zero | 2.4.1, 2.4.2 | `nodelist.rs` strict mode |
| The transaction log lists every file node list with its final node count, and `cTransactionsInLog` equals the number of sentinels | 2.3.3 | `txlog.rs` strict mode |
| `cbExpectedFileLength` is the file size | 2.3.1 | Self-check |
| Writer versions: `ffvLastCodeThatWroteToThisFile` and the oldest and newest written values name this writer; `ffvOldestCodeThatMayReadThisFile` is not higher than the reader of the current OneNote accepts | 2.3.1, 1.6 | Header constants in `header.rs`; open question 3 |
| File data for pictures and files is stored once per distinct content | 2.5.21, 2.5.22 | Test: two pictures with the same bytes make one file data object |
| Encryption: never written (no `ObjectDataEncryptionKeyV2FNDX`) | 2.5.19 | Password protected notebooks are out of scope (decision 11) |

### 1.5 What the specs leave unclear, so only OneNote can confirm

These are the places where a spec made file can be valid by the text and still be refused or silently repaired by OneNote. Each is a line of the maintainer's hand check (section 6.5) and a risk in section 7.

1. Whether OneNote accepts a file with a single transaction, no free chunk list, and the legacy header fields at their documented constants.
2. The exact CRC variants: `crcName` (what name, in what encoding) and the sentinel entry's value (which bytes, which polynomial the text means). The reader ignores both, so only a real open proves them.
3. Alignment and padding rules where the text says "MUST be a multiple" without a worked example (property set data streams, file data store object padding, fragment padding).
4. Which `ffv` values OneNote 2016, 2019, 2021, and Microsoft 365 accept, and whether a file that claims our own writer version (versus the numbers a OneNote version writes) draws a "newer version" or "repair" prompt.
5. What the minimum a page needs is: which of the many optional page properties (page size, margins, author, `NotebookManagementEntityGuid`, the title's date and time outlines, `LastModifiedTime`) OneNote requires to show the page normally.
6. Style ids ("Normal", "h1" to "h6", "code" and the rest): the spec says only that the id is a string (docs/onenote-import.md 5, Styles row). The strings OneNote itself uses are needed to make a heading look like a heading (observed, section 1.9, sample S17).
7. Object GUID and object space id conventions (fresh random GUIDs are valid by the text), and whether OneNote requires `LastModifiedTime` and `CreationTimeStamp` to be consistent with the header.
8. Whether OneNote opens a notebook folder that contains a `.notecraft` folder (section 3.7). Answered: it opens, but shows `.notecraft` as a section group (section 21).
9. Whether file data embedded in the `.one` (`<ifndf>`) is accepted for all sizes, or OneNote expects large files in the `_onefiles` folder (`<file>` references, 2.5.27).
10. Whether OneNote for the web, and OneNote on OneDrive, accept a desktop layout section uploaded by the user (section 7, question 9).

### 1.6 `.onetoc2` and the notebook folder

A notebook folder written for OneNote is `Open Notebook.onetoc2` (the name is observed from the maintainer's folder, PR 3.18), one `.one` per section, and one subfolder per section group with its own `.onetoc2` (docs/onenote-import.md section 5, Section group row: the nested table of contents has `guidAncestor` equal to the parent's `guidFile`). The writer needs section order (the entry array order and `NotebookElementOrderingID`), section colors (`NotebookColor`), and the group rules. Section group names are folder names; the section file name is the sanitized section name (Windows reserved names and characters are replaced and the change is a line in the export report), made unique within its folder.

### 1.7 `.onepkg` (Cabinet writing)

A `.onepkg` is a Cabinet ([the Cabinet Format documentation], read for PR 3.16). The writer produces: `CFHEADER` (signature `MSCF`, one folder, the file count, flags zero, the set id and cabinet index zero), one `CFFOLDER` with compression type none (0) or MSZIP, `CFFILE` entries (name, size, offset in the uncompressed stream, date and time, attributes with the UTF-8 name flag), and `CFDATA` blocks of at most 32,768 uncompressed bytes. "No compression" is a valid, simple choice and is the default; MSZIP is optional and needs only a deflate writer whose blocks restart the history window as [MS-MCI] 2 says. Real OneNote packages use LZX (decision 17); the reader reads LZX (PR 3.18 or a follow-up per decision 17), the writer does not write it: OneNote opens a Cabinet by its folder compression field, so an uncompressed one is expected to work, which the maintainer confirms (question 4). The checksum fields are written (`CSUMCompute` is already implemented for the reader) so that a strict Cabinet reader accepts the file.

Entry names inside the package (the notebook folder name as the first path part, the `.onetoc2` name, section file names, group folders) are observed from the maintainer's own package in PR 3.18 sample S13; until then the writer uses `<Notebook name>/<file>` with forward-slash separators and the reader's path rules (no `..`, no absolute paths, no duplicates). The Cabinet writer lives beside the reader in `notecraft-onenote` and is bounded the same way (10,000 entries, 1 GiB, 512 MiB per file: decision 5).

### 1.8 Reverse mapping: NoteCraft model to OneNote objects

The mapping is the inverse of docs/onenote-import.md section 5, row by row. "Cannot be expressed" means the object has no counterpart; the export report (section 1.10) names every such case with the page. Rows marked "observed" wait for PR 3.18.

| NoteCraft content | OneNote object written | Cannot be expressed or is approximated | Report line |
|---|---|---|---|
| Notebook name, color, section order | `.onetoc2` entries, nested `.onetoc2` per group (needs observed property ids) | A notebook name has no field in `.onetoc2`: it is the folder name | none (named in the summary) |
| Section group | Subfolder with its own `.onetoc2` | Group color has no field the reader found | Yes if a color was set |
| Section name, color | `SectionDisplayName`, `NotebookColor` of `jcidSectionMetaData`; file name from the name | Colors outside OneNote's palette are written as the nearest palette color (the property takes any COLORREF, but the tab picker is a palette; question 8) | "Section color approximated" |
| Page title, order, subpage level | `jcidTitleNode` outline, `CachedTitleString`, `PageLevel`, page series | Three levels exist in OneNote (page, subpage, sub-subpage): deeper NoteCraft levels do not exist in the model either (docs/onenote-import.md 11.2) | none |
| Page created and modified | `TopologyCreationTimeStamp` (FILETIME), `LastModifiedTime` (Time32) | Dates before 1980 clamp (Time32) | Yes if clamped |
| Page size, paper, margins, orientation | `jcidPageNode` PageWidth, PageHeight, PageSize, PortraitPage, margins | NoteCraft "automatic" paper maps to PageSize 0 | none |
| Page color and rule lines | observed (PR 3.18 sample S9) | Until observed: not written, reported | "Page color and rule lines not written" |
| Containers (position, width) | `jcidOutlineNode` with `OffsetFromParentHoriz`, `OffsetFromParentVert`, `LayoutMaxWidth`, `LayoutMinimumOutlineWidth`, `IsLayoutSizeSetByUser` | NoteCraft pixels to half inches. Flow layout `.md` pages (no canvas) get one outline at the default position | none |
| Paragraphs and runs | `jcidRichTextOENode` with `RichEditTextUnicode`, `TextRunIndex`, `TextRunFormatting` (one `jcidParagraphStyleObjectForText` per run) | Markdown constructs with no OneNote form: footnotes (superscript numbers and a Notes list), definition lists (bold term, indented definition), thematic breaks (a gray line of underscores) and simple HTML are written as content (section 22); other HTML blocks are written as text; reference-style links are written inline | "Markdown construct written as plain text" with counts |
| Bold, italic, underline, strike, super and subscript, highlight, font, size, color | Run properties Bold, Italic, Underline, Strikethrough, Superscript, Subscript, Highlight, Font, FontSize, FontColor | Highlight colors outside what the property takes: clamped to the nearest | Yes if clamped |
| Headings, code, quote, citation | Paragraph style id ("h1" to "h6" or the observed ids) plus the style's own formatting | Style ids are observed (section 1.5, item 6); until then a heading is bold text at the heading size | "Heading written as formatted text" until S17 |
| Lists | `jcidNumberListNode` (`NumberListFormat`: bullet, or numbering character plus format character), levels by `OutlineElementChildLevel` | NoteCraft list markers beyond bullet and the numbering formats of [MS-OSHARED] MSONFC: written as the nearest format | Yes if approximated |
| Tables | `jcidTableNode`, `jcidTableRowNode`, `jcidTableCellNode` with `CellShadingColor`, `TableColumnWidths`, `TableBordersVisible` | GFM alignment (left, center, right per column) has no cell property in the spec; merged cells (observed, S11); a header row is the first row, bold (OneNote shows it as a header row; the import reads a bold first row back as the header, 29.3) | "Table alignment not written" |
| Tasks and note tags | `NoteTagStates` with `NoteTagState` and shared definitions (`jcidNoteTagSharedDefinitionContainer`): label, `NoteTagShape`, `ActionItemType`, colors, created and completed times | Custom tag icons that are not one of the spec's shapes map to the nearest shape (dot when unknown). More than 9 tags on one object: extras dropped. Tag due dates (task tags 100 to 105) written for tags NoteCraft knows as follow-ups | Yes for icon fallback and drops |
| Pictures | `jcidImageNode` with `PictureContainer` (`jcidPictureContainer14`, PNG, JPEG, TIFF and the other formats the spec lists), width, height, offsets, `ImageAltText`, `ImageFilename`, `IsBackground` | WebP and SVG pictures: converted to PNG at the picture's pixel size (the image decoder and the SVG rasterizer exist for PDF export) and noted; crop and rotation (observed, S12) | Yes for converted pictures |
| File attachments | `jcidEmbeddedFileNode` with `EmbeddedFileContainer`, `EmbeddedFileName`, `SourceFilepath`, icon `PictureContainer`, size | Linked files over the attachment size cap (`store_attachment_bytes` limit) are not embedded: a text note with the path | Yes |
| Audio and video | `jcidEmbeddedFileNode` with `AudioRecordingGuid`, `IRecordMedia` | Only as attachments NoteCraft knows are media | none |
| Equations | A run with `MathFormatting` whose text is the linear form (observed, S14), else plain text | The storage of structure (fractions, matrices) is observed only | "Equation written as text" until S14 |
| Page links `[[Page]]` | A hyperlink to a page of the same notebook (observed, S10; written since section 24), else the source text `[[Page]]` | A link to a page that does not exist stays source text (24.3) | "Link target not written" for a missing page |
| Web links | Hyperlink run (property `Hyperlink`, target observed, S10) | Until observed: link text with the URL in parentheses | "Link target written as text" |
| Ink strokes | One ink container per stroke with its stroke list, stroke object, and shared pen attribute object (observed, section 17) | Pen tip codes other than round and flat, textures (written as the plain color) | "Ink textures written as plain pens" with the count |
| Shapes | observed only (S6, S7) | Not written until observed | "Shapes not written" |
| File printouts | observed only (S8); until then a file attachment plus pictures | Printout grouping | "Printout written as attachment" |
| Page templates, trash, version history of NoteCraft | none | NoteCraft's own history and trash do not go into the file; OneNote's version pages in a section the file came from are carried (section 2.2) | Summary line |
| Spell check state, view state, settings | none | Not content | none |

Anything written approximately, and everything not written, is counted by kind and listed by page in an export report page (section 1.10), so an export is never lossy in silence.

### 1.9 Observed-only content (PR 3.18)

Ink, shapes, file printouts, page color and rule lines, text hyperlink targets, `onenote:` link targets, merged cells, picture crop and rotation, section and notebook color property ids, the table of contents property ids, style ids, and equation storage are not in the specs. Decision 14 lets us work them out from the maintainer's own small controlled files; PR 3.18 does that for the reader first (so imports improve at once), and the writer writes a structure only when three conditions hold:

1. The reader decodes it from at least two independent samples (different content, same structure).
2. A round trip test passes: build the structure from the model, write it, read it back, same model.
3. The maintainer's hand check shows OneNote opens a file that has it and shows the content (section 6.5).

Until all three hold, the writer reports the content as not written and PR 3.20's UI says so on the Export page. Marking: each such fact is "(observed)" in this doc or in docs/onenote-import.md once found, with the sample (by number) it came from, described structurally.

The samples the maintainer makes for PR 3.18 are listed in build_plan/05-phase-3-polish-parity.md, PR 3.18. They are made with OneNote desktop, kept private, and named with the numbers used here (S1 to S19).

### 1.10 The export report

Every write returns a `WriteReport` (a list of `{ kind, page, detail, count }` plus totals) in the same shape as the import report. The engine shows it as a toast with a Details button on export, as a status bar note on the first sync of a session, and, for the format switch, as a "Conversion report" page at the top of the notebook (like the import report). Nothing is dropped silently, and a clamp or approximation is a line, not a log message.

## 2. Round trip and preservation

### 2.1 What "same content" means and the property test

Definitions:

- The expressible subset E: the NoteCraft content that section 1.8 writes without a "cannot be expressed" line (for example pen ink is out until PR 3.18).
- The canonical form of a notebook: the folder tree as the mapping crate outputs it (`Imported`): section and page names, levels, page text as the markdown writer prints it after a parse and print, canvas blocks printed canonically, attachments by content hash, dates in whole seconds, colors as 24-bit values.

Property (a): for every notebook N in E, `canonical(import(write(N))) == canonical(N)`. The generator (in `notecraft-onenote-import` tests, proptest or the seeded mutation style the repo already uses for its fuzz twins) builds notebooks from the same grammar as the page parser tests: sections and groups with names from a small alphabet plus the awkward ones (reserved Windows names, long names, non-ASCII), pages with levels, formatted runs, headings, nested lists, tables, tags, pictures, attachments, containers at positions. It shrinks by dropping pages and runs.

Property (b): writing is deterministic given a fixed clock and GUID source (like `stamp::Clock` and `stamp::IdSource`): `write(N)` twice gives the same bytes. This is what makes golden byte tests possible (section 6.2).

Property (c): for every reader fixture F that the reader reads without errors: `read(write(from_tree(read(F)))) == read(F)` on the parts of the tree the writer maps, and the warnings list may only shrink.

Normalization rules the tests share and the doc fixes here (so a failing property is a bug, not a disagreement): a heading level 7 or deeper is written as level 6 (impossible in markdown anyway); two adjacent runs with equal formatting merge; empty paragraphs at the end of a container are trimmed; the page title is the first heading or the frontmatter title exactly as markdown.md 3.1 decides; times are compared in whole seconds.

### 2.2 Preserving unknown objects of an imported file

Problem: the reader's tree (`notecraft-onenote::tree`) and the NoteCraft model keep only what NoteCraft understands. A OneNote section imported and written back would lose everything the mapping drops (ink until PR 3.18, unrecognized objects, unknown properties, OneNote version history pages, unreferenced file data).

Options:

| Option | Idea | Cost | Risk |
|---|---|---|---|
| A. Regenerate everything | Write only what the model holds | Smallest | Data loss on every round trip, the very thing the MUST rule of [MS-ONE] 2.1.13 forbids for a writer that rewrites unknown property sets |
| B. Keep the original file and patch it | Edit the original bytes: replace only the objects that changed | Large: a patcher for a log-structured store, with allocation, free chunk handling, and transactions appended | Corruption risk is highest here; one bug damages the user's only copy |
| C. Hybrid at page granularity (recommended) | An untouched page is copied from the source file as its whole object space (declarations, property sets, file data) into the new file; a touched page is regenerated, and the unknown objects found in the source page that hang directly from the page node are re-attached to the regenerated page unchanged; the section object space and page series are regenerated; unknown objects deeper inside a touched page that cannot be re-attached are dropped and reported | Medium: needs a "carry" API on the reader's `Store` (object space bytes by id) and a retargeting step for object ids | A touched page can lose deeper unknown objects: bounded and reported, never silent |

Recommendation: C, with these rules.

1. Where the source file lives: in OneNote format storage (section 3) the section file on disk is the base for the next write, so no sidecar is needed. For Export and Save As of a notebook that was imported earlier, the base is not available (the import wrote markdown); the export is a regeneration (option A) and the report says "the original OneNote file is not consulted". An export can offer "Include the original sections' extra content" only for a notebook in OneNote format.
2. "Untouched" is decided by a per page content hash recorded by the sync layer when the page is last read from or written to the section (the hash of the work copy page file, section 3.3). A page whose hash is unchanged is copied; the copy keeps the page's object space GUID, its revision ids, its version pages, and its author objects.
3. A regenerated page keeps its object space GUID (so OneNote's links to the page by `NotebookManagementEntityGuid` keep working) by remembering it per page in the work copy (frontmatter `onenote.page` on `.md` and `.notecraft` pages of the work copy, which is a cache and not user content).
4. OneNote's own page version spaces (docs/onenote-import.md 5, Versions row) are carried with the page as foreign object spaces; a regenerated page keeps them attached and does not add a version of its own. NoteCraft's own page history (`.notecraft/history`) lives in the work copy, not in the file.
5. Dropped objects are counted: the sync layer shows "N objects on page X were not kept" once, in the bar of section 3.3, before the first overwrite of a section whose pages would lose any, and the user can cancel the conversion or edit.

What preservation does not promise: byte identity of regenerated pages, GUID stability of objects inside a regenerated page (only the page and section GUIDs are kept), and identical OneNote revision history.

## 3. Storage format switch: a notebook stored in OneNote format (option a2)

Maintainer decision (2026-12-04, section 7.2a, item 1): a notebook stored in OneNote format is edited directly in its `.one` files. There is no working copy of the pages in the settings folder. This section replaces the earlier design (option (a): a working copy plus a sync layer), which is kept only as the table row it was in section 3.2.

Update (2026-12-07, maintainer decision): OneNote format is now the native format and markdown is an import, export, and interchange format (SCRD.md 4.9, docs/architecture.md section 25, build_plan/05 PR 3.21). Where this section and its tables say that markdown is the default or that `.notecraft/` sits inside the notebook folder, the target is now: new notebooks are created in OneNote format, opening a markdown notebook asks once and converts it with a backup (3.8, run on open), and NoteCraft's own data for a OneNote-format notebook (index, history, media cache, trash, conversion staging) lives in the per-user app data dir, with only a small root marker file left in the folder (branch `fix/onenote-sidecar-outside`). The default flips only after the gaps of PR 3.21 steps b to d are closed. Nothing else in this doc changes.

### 3.1 The problem

The engine opens a notebook folder of markdown pages through `notecraft-storage`. `Session::save_page` writes one page file with an atomic write after a hash check; auto-save, the recovery journal, the folder watcher, the page reader thread, the SQLite index, page ids, history, trash, attachments, and link fixing all assume that a page is a file the engine can read and write by path (docs/architecture.md 3.1 to 3.6). A `.one` section is one file for many pages in a log-structured binary format. The question is where the engine keeps that difference.

### 3.2 Options and the decision

| | Description | Verdict |
|---|---|---|
| (a) Working copy and sync layer | The engine edits a rebuildable markdown copy in the settings folder; a sync layer writes `.one` files after saves | Overruled by the maintainer: two copies on disk and a layer that can diverge |
| (a2) Edit the `.one` files directly | The `.one` files are the only copy. The engine reads each section into memory through the reader and the import mapping, edits pages in memory like any page, and writes the section back through the writer on every save | Decided. The markdown path is left as it is; OneNote format is a second implementation of a narrow set of storage operations |
| (b) Sidecar export, (c) convert and forget | Rejected in the first design (section 3.2 of the first review) | Unchanged |

What (a2) costs: every place that reads or writes a page by path must ask "which store?". The count is bounded (section 3.3 lists them); the markdown store keeps its code unchanged, and the new store is one module with a small surface.

### 3.3 The storage seam

Update 2026-12-07 (section 21): for a notebook in OneNote format the marker is `notecraft.toml` at the root and NoteCraft's data is outside the notebook folder; the `.notecraft` paths in this section describe the layout before that change. A notebook has a `storage` kind, `markdown` (default) or `onenote`, read from `.notecraft/notebook.toml` of its root (`storage = "onenote"`, and `format = 2` so an older NoteCraft opens it read-only with the existing "newer format" message, markdown.md 11). The session asks the kind at these points only:

| Storage operation | Markdown store (unchanged) | OneNote store (new, `onenote_store` in the engine) |
|---|---|---|
| Open and list | `scan_notebook`, index sidebar | Read `Open Notebook.onetoc2` and each `.one` (bounded, lenient reader), map through the import mapping to sections, groups, pages (markdown text, level, title, color); ids in the table below |
| Read a page | Page reader thread, `read_page_file` | The text is already in memory from the open (the whole notebook is read at open, with the reader's limits; a notebook over the limits opens section by section on first use) |
| Save a page | `write_page_text` with a hash check | Build the section's tree, write bytes, atomic replace (section 3.4) |
| Outside change | Folder watcher on `.md`/`.notecraft`, hash check | Folder watcher on `.one`/`.onetoc2`, hash check of the section file (section 3.5) |
| Journal | Unsaved text keyed by page path | Keyed by `<section file>#<page guid>`; restoring applies the text to the page and marks it dirty |
| Structure (new, rename, move, delete page and section) | Folder operations plan (`structure.rs`) | Edits of the in-memory section list, then a write of the changed `.one` files and the `.onetoc2` (section 3.6) |
| Attachments | Files in `attachments/` beside the pages | Pictures and files live in the `.one` file data store; a media cache (not pages) extracts them for display (section 3.7) |
| Search index | `<root>/.notecraft/index.sqlite` | Built in the settings folder (`<settings>/index/<notebook id>.sqlite`), a rebuildable cache that holds no page the file lacks, never inside the OneNote folder |
| History and trash | `.notecraft/history`, `.notecraft/trash` | A page version is a copy of the previous section bytes in `.notecraft/history/sections/` (newest 5 per section); a deleted page is removed from the file (OneNote's own recycle bin is not used) |

Page ids in a OneNote store: `<notebook id>/<section path>/<page guid>.md`, where the GUID is the page's OneNote object space GUID. It is stable across reloads and across edits made in OneNote, so recents, links, and the journal keep working. The `.md` suffix only keeps the id shape the rest of the engine expects; no such file exists.

Layout on disk of a notebook in OneNote format:

```text
My Notebook/                       <- the notebook root (maybe in OneDrive or a share)
|-- Open Notebook.onetoc2          <- written by NoteCraft (observed name)
|-- Work.one                       <- one file per section
|-- Projects/                      <- section group
|   |-- Open Notebook.onetoc2
|   `-- Alpha.one
`-- .notecraft/
    |-- notebook.toml              <- format = 2, id, name, storage = "onenote"
    |-- convert.journal            <- only while a format switch runs
    `-- history/sections/          <- copies of sections replaced or deleted
```

### 3.4 Saving a page: what a save does

1. The session marks the page dirty; the existing auto-save timer fires (1.5 s after the last edit, at most 30 s while typing, on focus loss, page change, quit). `save_page` sees the OneNote store and calls `OneNoteStore::save_section`.
2. Conflict check first (section 3.5). If the section file on disk is not the one last read or written, nothing is written.
3. Build the section tree: pages in order and level; a page whose text hash equals the hash at load or last write is carried unchanged (`PageSource::Copy`, the page keeps its object space, revisions, version pages, and author objects); a touched page is regenerated from its text through the export mapping (`PageSource::Regenerate`), which keeps its page GUID and re-attaches the foreign top level objects (section 2.2). A regenerated page keeps the ink OneNote has when its ink was not touched, and writes the page's own strokes and shapes when it was (section 19.1); shapes that OneNote cannot keep as shapes are a loss (below, section 19.2).
4. Write the bytes in memory (bounded), run `write::strict::check` (always in debug builds and tests; in release builds it checks that the reader reads the page count back), write to a temp file next to the target and replace it through craft-atomic. A crash leaves the old section intact.
5. Record the new file hash, size, and modified time; clear the dirty flag; the watcher echo of this write is ignored through the same `own_writes` list as markdown saves.
6. A failed write (sharing violation because OneNote has the file open, no space, a read-only share) keeps the page dirty and raises the existing save failure toast and status line: "Cannot save to OneNote format: <reason>. Close the notebook in OneNote or switch to Markdown."

Hybrid preservation with confirmation (decision 6): before a page is regenerated for the first time, the store computes what the regeneration would not keep (foreign objects that cannot be re-attached, ink strokes, unknown properties, OneNote version pages that cannot be carried, Markdown constructs with no OneNote form). If there is any, the page is not saved yet and a question bar appears on the page: "Saving this page in OneNote format will not keep: <list>. Save anyway, Switch to Markdown, or Keep editing." Save anyway is remembered for the page for the session; the bar sits after the existing bars in the stacking order (recovery, conflict, not UTF-8, canvas unreadable, then this one). A page that loses nothing never asks.

### 3.5 Outside edits: OneNote (or a file sync service) changes a `.one` file

The watcher (the existing `FolderWatcher`, 300 ms debounce, polling on the kqueue systems) reports `.one` and `.onetoc2` files. A change is our own echo when the file hash equals the hash of the last write. Otherwise the store re-reads the section and compares each page text with the page in memory:

- a page that is clean in the session is reloaded in place and the status bar says "Work.one was changed in OneNote and reloaded";
- a page that has unsaved edits raises the existing conflict bar for that page ("This page changed outside NoteCraft": Keep my version, Use the other version) with the outside page text as the other version. Keep my version means the next save replaces the section file, after the outside file is copied to `.notecraft/history/sections/` (a section file NoteCraft did not write is always copied aside first); Use the other version takes the outside text and drops the unsaved edit (it stays in the recovery journal);
- pages added or deleted outside appear or go (deleted ones that have unsaved text stay as the "page gone" case the markdown store already has);
- a section file that cannot be read any more (OneNote is rewriting it) is retried on the next event; a section that stays unreadable is shown read-only with a notice.

The conflict check also runs right before every write (the file hash on disk against the recorded hash), so a change that the watcher missed (a sync service finishing late, a polling gap) is still caught and never overwritten silently. Existing bar order is unchanged because the conflict bar is the existing one.

Update (section 32, fix/onenote-save-conflict): as built, Keep my version takes the section file as it is now as the base, and the next save writes only that page into it (every other page is copied from OneNote's file); a save that finds only other pages changed merges without asking; "moved or deleted" is said only when the section file is gone; the bar names OneNote in a notebook stored in OneNote format; `file.sync_onenote` lists every page it did not write with the reason.

### 3.6 Structure changes

New page, subpage, rename, move, reorder, delete, and the same for sections and groups are commands that edit the store's in-memory section list. After each, the store writes the files that changed: the section file for page changes, a new `.one` and an updated `.onetoc2` for a new, renamed, moved, or reordered section, a deleted section's file moves to `.notecraft/history/sections/`. A page move between sections writes both files; the write order (target first, then source) means a crash can only duplicate a page, never lose it. Section and group names are file names (sanitized and made unique as the writer already does, with a line in the report when changed).

### 3.7 Attachments, page links, and the search index

- Attachments: a picture or file is stored once in the `.one` file data store. For display, the store extracts each attachment of an opened section to a media cache folder (`<settings>/onenote-media/<notebook id>/<section path>/attachments/<name>`, content named, deleted when the notebook closes, rebuilt on open). The page text links to it as `attachments/<name>`, exactly as an imported markdown notebook does, so the picture and file code is not changed. The cache is never the truth: saving a section embeds the bytes the page links to, read back from the cache, and a new attachment is first written to the cache and then embedded by the next save.
- Page links `[[Page]]` resolve against page titles of the notebook (the link index is built from the in-memory pages). Written to the file they are plain text until a page link structure is written (docs/onenote-import.md 13.4 shows the `onenote:` form; the writer writes web links now, page links later). Update (2026-12-07): text link targets, including page links, are written as HYPERLINK field codes and confirmed in OneNote (sections 15 and 16).
- Search: the index is built from the in-memory pages in the settings folder (not inside the OneNote folder, which may be synced); it is rebuilt when a section is read.

### 3.8 Switching format at any time

The setting is per notebook: `storage = "markdown"` (default) or `"onenote"`. Where it is changed: the Notebook Properties dialog (section 4.3), the `notebook.convert` command, and `notecraft-cli convert`. Both directions keep the notebook `id` (recents, links, and search scopes hold).

Markdown to OneNote (`notebook.convert { to: "onenote" }`):

1. Preflight with no change on disk: write every section to memory with the export mapping and the writer, run the strict check, and build the conversion report (what is approximated, what is not written, which pages lose ink). If any section cannot be written, stop and say which.
2. Show the report in a question dialog with Convert and Cancel. The CLI prints it and needs `--yes`.
3. Backup: the notebook folder is zipped with the notebook zip export to `<parent>/<name> (markdown backup <date>).zip`; when the parent is not writable, to `.notecraft/history/convert/`. The conversion refuses to continue when the backup cannot be written and verified (the zip is read back and its file count checked).
4. Write the `.one` and `.onetoc2` files at the root (new files beside the markdown section folders), check them with the strict check and the reader, then in this order: write `convert.journal` (stage "files written"), set `storage = "onenote"` and `format = 2` in `notebook.toml` through craft-atomic, remove the markdown section folders and the index, delete the journal. Every crash point is recoverable: before the `notebook.toml` write the notebook is still Markdown (the next open sees the journal, removes the new files, and says so); after it the notebook is OneNote format and the next open finishes removing the markdown folders.
5. The notebook is reopened in the new storage; the conversion report is shown as a page-less report dialog and saved as `Conversion report.txt` in `.notecraft/history/convert/` (a report page inside the notebook would be written into the `.one`, which the maintainer did not ask for).

OneNote to Markdown (`notebook.convert { to: "markdown" }`):

1. Unsaved edits are saved first; the open store reads every section once more.
2. Backup: the `.one` and `.onetoc2` files are copied to `.notecraft/history/convert/onenote-<date>/` (and the folder is also zipped next to the notebook when the parent is writable).
3. The in-memory pages are written as the markdown notebook the import writes (the same `import_to_folder` writer functions), attachments from the media cache; `notebook.toml` is switched last (`storage = "markdown"`, `format = 1`), then the `.one` and `.onetoc2` files are removed (they are in the backup). The same journal rule applies.
4. The report lists what a markdown notebook cannot carry that the `.one` files had: OneNote version pages, unknown objects the import never mapped, ink in OneNote's own form (imported as strokes where the reader decodes it), and the observed structures NoteCraft shows as text.

Switching back and forth is lossless for NoteCraft content in E (section 2.1) and lossy only for the listed items. Page ids (`notecraft.id`) of a notebook that was Markdown are kept in the pages' frontmatter at conversion to OneNote only as far as the export mapping carries them (it does not), so link rename tracking restarts after conversion (reported).

### 3.9 What is off or different in OneNote format, and how the UI says it

| Feature | In OneNote format | How the UI says it |
|---|---|---|
| Drawing (the Draw tab: pens, highlighters, shapes, eraser, lasso as drawing tools, ink to shape and text) | Works since 2026-12-07 (decision 5 changed, section 19): strokes and shapes are written on save; turned, filled, and gallery-less shapes become ink outlines | The confirmation of section 3.4 names those shapes before the first save that changes them (19.2). Before 2026-12-07 the tools were disabled with a tooltip |
| Editing page text in another editor | Not possible: pages are not files | Notebook Properties and File > Info say "Stored in OneNote format" |
| Page frontmatter, unknown keys, HTML and other markdown constructs with no OneNote form | Not kept in the `.one` (written as text or dropped, section 1.8) | The confirmation of section 3.4 before the first overwrite of a page that would lose content; status bar item tooltip |
| Page links | Written as link field codes (since PR 3.20, confirmed in OneNote, section 16); not in the search index | Status bar item tooltip |
| Search | Works (index in the settings folder) | none |
| Attachments | Embedded in the `.one` | none |
| Page versions | NoteCraft's page history keeps section copies; OneNote's own version pages are carried in the file | History note: "Versions made in OneNote are kept in the file" |
| Trash | A deleted page is removed from the file; the section copy in history is the way back | none |
| Notebook Properties, Print, Export | Same commands; Export zip packs the OneNote files | none |
| Password protected sections | Not supported (decision 11) | Listed as skipped at open |

The status bar shows an item "OneNote format" for such a notebook (hidden for Markdown) with the state Saved, Saving, or "Cannot save: <reason>", and a tooltip listing what is off.

### 3.10 Where the format marker lives, and the acceptance question

Update 2026-12-07: the hand check showed OneNote lists `.notecraft` as a section group, so the marker for a notebook in OneNote format is `<root>/notecraft.toml`, and the data is in the per-user data folder (section 21). Original text: marker `<root>/.notecraft/notebook.toml` (as every NoteCraft notebook has it; markdown.md 2.1). Fallback if the maintainer's hand check shows OneNote refuses or complains about a `.notecraft` folder inside a notebook folder: the marker moves to the settings folder, keyed by the guid of the root `.onetoc2`, and a folder with a `.onetoc2` and no marker opens as a "OneNote folder" with a prompt to import it (the PR 3.17 flow) or to open it in OneNote format.

### 3.11 Recommendation and the cost of (a2)

Adopt (a2) as decided. The risk is in the number of call sites that the markdown store owns (section 3.3 lists them) and in structure commands, which must be written twice. The first release of the OneNote store therefore covers the whole open, edit, save, outside change, journal, and conversion path for pages, and covers page and section structure commands in the order of section 3.6; whatever is not covered when PR 3.20 lands is listed in section 10 and in docs/gaps.md, and the command reports "not available in OneNote format yet" instead of acting on a path that does not exist.

## 4. UI and commands

### 4.1 Command ids (stable, in `crates/notecraft-engine/src/cmd/onenote.rs` and `export.rs`)

| Id | Arguments | What it does |
|---|---|---|
| `file.export_onenote_section` | `path`, `section?` (default the current section), `report?` | Write one `.one` of the section to `path`; returns the export report |
| `file.export_onenote_package` | `path`, `report?` | Write a `.onepkg` of the whole notebook (all sections and groups, their `.onetoc2`) |
| `file.export_onenote_notebook` | `path` (a folder), `report?` | Write a notebook folder (`.onetoc2` and `.one` files) for opening in OneNote; not used by the Export page in the first release if it duplicates the package, but the CLI needs it |
| `file.save_as` | `path`, `format` (`markdown` or `onenote-section` or `onenote-package` or `onenote-notebook`) | Save a copy (the current notebook and open page stay as they are); the app asks with the format list of the file dialog |
| `notebook.convert` | `to` (`markdown` or `onenote`), `yes?`, `backup?` | The format switch of section 3.5 |
| `notebook.format` | none | Read only: returns the storage format, sections written, sections dirty, last sync times (for the Info page and tests) |
| `file.sync_onenote` | `section?` | Write the dirty pages of a OneNote format notebook now (a flush: the same as the auto-save, without waiting) |
| `notebook.onenote_confirm_save`, `notebook.onenote_cancel_save` | `page?` | Answers of the hybrid preservation bar (section 3.4); the outside change conflict uses the existing `page.resolve_conflict` commands |

All are registered in `ids.rs` and `builtin.rs` like the existing ones, with argument checks, and are reachable from the control channel and tests. Command specs mark them `Ready` only as each PR lands them (before that, the registry's Coming Soon mechanism covers the ribbon entries).

### 4.2 File backstage

- File > Export gains two items next to PDF, HTML, and Notebook as Zip: "Export Section as OneNote Section (.one)" and "Export Notebook as OneNote Package (.onepkg)", with a one line description on the page and, once the writer reports "not written" kinds (ink until observed), a note "Ink and shapes are not included yet". Update (2026-12-07): ink and shapes are written (sections 17 to 19), so this note is not shown. They call the two export commands with a file picker.
- File > Save As (new backstage page; OneNote has Save As in the backstage and Export for formats): a list of formats: "NoteCraft notebook (folder)", "OneNote section (.one)", "OneNote package (.onepkg)", "Markdown page (.md)" (for the current page, the existing text). It calls `file.save_as`.
- After an export or Save As the toast shows pages written and a Details button that opens the export report.

### 4.3 Notebook Properties and the format switch

`file.notebook_properties` is Coming Soon today (builtin.rs). PR 3.20 builds its dialog (name, color, folder, path shown; OneNote's dialog has the same fields) and adds a "Storage format" row: "Markdown folder (default)" or "OneNote format", with a Convert button that runs `notebook.convert` (preflight, report, backup, as section 3.5). OneNote's own Notebook Properties dialog has a convert-to-another-file-format button; the maintainer confirms the wording to match (question 10). The status bar shows a small "OneNote format" item for such a notebook with the sync state (Saved, Syncing, Not written: N).

### 4.4 Command line

- `notecraft-cli export <notebook> --format onenote-section|onenote-package|onenote-notebook [--section <path>] [--out <path>]` (extends PR 3.14's `export`, which already takes `--format zip|html|pdf`; no new subcommand name needed for the three). `export-onenote` is kept as an alias that sets the format, for the documented symmetry with `import-onenote`.
- `notecraft-cli convert <notebook> --to markdown|onenote [--yes] [--no-backup]` runs `notebook.convert`; without `--yes` it prints the preflight report and exits 3 (a distinct code: "needs confirmation"), changing nothing.
- `info` shows the storage format; `check` (page links) works on both storage formats.

### 4.5 MCP guard

`apps/notecraft-cli/src/mcp/guard.rs`: `file.export_*` already counts as "writes a path" (`writes_path` matches `file.export`): the new export ids are covered and the path is resolved and must be inside the notebook (and an existing target counts as destructive). Add `notebook.convert` and `file.save_as` to BLOCKED (they change what the notebook is or write outside it; an agent never runs them even with `--allow-destructive`), and `notebook.onenote_confirm_save` and `file.sync_onenote` to DESTRUCTIVE (they overwrite a user file). Read only `notebook.format` is allowed.

## 5. Layering, crates, wasm

| Piece | Where | Layer | wasm32 |
|---|---|---|---|
| Revision store writer, property set writer, file node list and transaction log writer, CRCs, file data store writer, Cabinet writer, strict self-check mode of the reader | `notecraft-onenote` (new `write` module tree beside the reader) | L2 | Yes. No file I/O, bytes in and out, no dependency (CRC32 and the MSZIP deflate writer are our own code, like the reader's inflate) |
| Reverse mapping: model and canvas content to a OneNote tree for the writer (`WriteTree`) | New crate `notecraft-onenote-export` | L4 | Yes |
| Preservation (the carry API over the reader's `Store`) | `notecraft-onenote` | L2 | Yes |
| The OneNote store (`OneNoteStore`: sections read into memory, page to section save, outside change handling, media cache, conversion journal), commands, bars | `crates/notecraft-engine/src/onenote_store/` and `cmd/onenote.rs` | L5 | The disk side is native only (like the index); the in-memory parts build for wasm32 |
| Export page, Save As page, properties dialog, section bar | `notecraft-ui-egui` | L6 | n/a |
| CLI subcommands, MCP guard | `apps/notecraft-cli` | L7 | n/a |

Why two crates and not one: the writer of bytes (L2) knows OneNote and nothing about NoteCraft, like the reader (docs/onenote-import.md 10.1: it has no dependencies at all). The reverse mapping uses the NoteCraft model, markdown parser and canvas (L2 to L4), so it must sit above them, in a crate like the import mapping crate. The two reverse and forward mapping crates share the OneNote style, tag, and color tables: those move into `notecraft-onenote` (a `vocab` module) so the two mappings cannot drift, which also makes the property test of section 2.1 meaningful. `cargo xtask layers` checks the rule; `cargo xtask wasm` checks L2 to L5 on wasm32.

Dependencies: none new is the goal. If an image conversion for WebP and SVG needs one, it reuses `image` and the SVG path already used by PDF export (section 1.8); any addition is named in the PR report with its license.

## 6. Testing

### 6.1 Writer and reader against each other

- Round trip property tests of section 2.1 (a, b, c) over generated notebooks and over the reader's spec made fixtures (`crates/notecraft-onenote/tests/common/` builders), with the seeded mutation style the repo uses for fuzz twins so they run in `cargo test`.
- A strict read mode in the reader (`ReadOptions::strict`): every warning of kind `SpecMismatch`, `TruncatedFile`, `UnknownFileNode`, and `NewerWriter` becomes an error. The writer's own output must read clean in strict mode. This is the spec compliance net until OneNote itself is available.
- Differential check between layouts: the packaged layout reader and the desktop layout reader already compare trees; a test also builds the packaged layout from the writer's object model (test only, the data element builders already exist in `tests/common`) and checks the two trees match, which pins the writer's object ids and revisions.

### 6.2 Golden bytes

Small sections are written with a fixed clock and fixed GUIDs and compared to checked-in golden files in `crates/notecraft-onenote/tests/golden/`: an empty section, a section with one empty page, one page with one paragraph, a list, a table, a picture (a 1 by 1 PNG made in the test), a file attachment, a note tag, and a section group notebook with `.onetoc2`; and a Cabinet with two files (uncompressed and MSZIP). Goldens are produced by our writer and committed after the maintainer or lead reviews them as hex dumps against the spec (there is a small `cargo xtask onenote-dump` developer command that prints a file's header, transaction log, file nodes, and object property sets as text; it uses only the reader). Updating a golden is an explicit step (`UPDATE_GOLDEN=1`).

### 6.3 Fuzzing

- Reader fuzz targets (`onenote_section`, `onenote_toc`, `onenote_package`) get a new corpus seeded by writer output, so the mutator starts from valid files.
- New target `onenote_roundtrip`: the fuzz input is bytes for a structured generator of a small notebook; the target writes it, reads it in strict mode, and asserts the property (a). Panics and strict failures are bugs.
- Writer bounds: huge strings, deep nesting, thousands of pages, a 100 MiB picture: all produce an error value or a report line (`LimitReached`), never a panic or an unbounded allocation. The caps mirror the reader's (docs/onenote-import.md 4.5).

### 6.4 Engine and UI tests

Engine: the sync layer with a temp folder: save a page then see the `.one` updated (atomic, hash recorded); outside change reloads a clean section; outside change with unsynced work raises the bar, and each answer behaves; convert both ways with the backup present and the report; crash points of the conversion journal (kill between stages by injecting a failure); a sharing violation error becomes the save failure toast; the watcher echo of our own write changes nothing. UI: egui_kittest for the Export page items, Save As, the Notebook Properties dialog and its convert question, and the section conflict bar's stacking order.

### 6.5 Opt-in private files test

Like decision 16: a test (`#[ignore]` by default, run with `NOTECRAFT_ONENOTE_SAMPLES=<folder> cargo test -p notecraft-onenote -- --ignored`) reads every `.one`, `.onetoc2`, and `.onepkg` in the folder and checks: the reader reads it; the writer writes it back (from_tree to bytes) in strict mode; reading that again gives the same mapped tree (Property (c) on real files); the preserved page bytes of an untouched page equal the source object space. The files never leave the maintainer's machine. CI never sets the variable.

### 6.6 The maintainer's hand check list (no OneNote in CI)

For each build that changes the writer, with files made by `cargo run -p notecraft-cli -- export ... --format onenote-section` and the app:

1. Windows, OneNote desktop (the Microsoft 365 build, and 2016 or 2019 if available): File > Open (or double click) the `.one`. Expected: opens with no "repair", "corrupt", or "newer version" prompt; the page list and subpage levels are right; titles right.
2. The same page: text, bold, italic, underline, strike, sub and superscript, highlight, font and size, color, headings (look like headings; the Styles gallery shows them), nested bullet and number lists, a table with shading and widths, a picture with alt text (open Alt Text), an attached file (double click opens it), note tags and a checked To Do, a checked and unchecked task, a link (once observed), page color and rule lines (once observed), ink and shapes (once observed).
3. Edit in OneNote (type a word), close OneNote, open the file in NoteCraft: the edit is there, nothing else changed (the round trip back through the reader).
4. `.onepkg`: in OneNote, File > Open the package (or double click); it asks where to unpack; the sections appear in order with colors and groups.
5. Notebook folder: open `Open Notebook.onetoc2` from OneNote (File > Open > Open Notebook, pick the folder): sections, section colors, groups.
6. Format switch: a small notebook, convert to OneNote format, open in OneNote, edit there, then back in NoteCraft see the outside edit reload; convert back to Markdown and check the report and the backup.
7. Also: with the section open in OneNote, save in NoteCraft: the failure message is clear and nothing is corrupted (the file in OneNote opens afterwards).
8. OneNote for the web, if the maintainer can: upload the `.one` to OneDrive and open; record the result. This is informational, not a gate (question 9).
9. Record for each item the OneNote version, the file, and the exact wording of any prompt. The record goes into this doc (section 8) and decides the open acceptance questions of section 1.5.

Status after batch 10 results: items 1, 2, 4, and 5 are confirmed (section 8), and batch 10 is confirmed (20.5). Item 6 is partly confirmed: a notebook made in NoteCraft, converted to OneNote format, and opened in OneNote worked, apart from the `.notecraft` section group that section 21 removes; the edit made in OneNote and the reopen in NoteCraft failed in the hand check of 2026-12-08 and are fixed in section 27, which lists the re-check; batch 11 (21.9) is confirmed (section 8). Item 7 passes (section 27.1).

A writer PR is not done until items 1, 2, and 4 pass for the structures it adds. The maintainer says "passes" or sends the prompt text; the agent fixes and rebuilds the file.

## 7. Risks, open questions, estimate

### 7.1 Risks

| Risk | Impact | Mitigation |
|---|---|---|
| OneNote refuses a spec valid file (section 1.5) | The headline feature fails in the hand check | Build the smallest files first (empty section, one page of text) and get the maintainer's yes or no on each step before adding structures; the strict reader and goldens prevent regressions, only OneNote proves acceptance. Budget two acceptance iterations per writer PR (in the estimate) |
| Data loss on write | A user's notebook is damaged | Whole file atomic rewrite, never in place; a copy of any file NoteCraft did not write before replacing it; backup before conversion; strict self-check before the rename |
| Writing while OneNote has the notebook open | OneNote errors or the user's OneNote edits are lost | Sharing violation handling; conflict bar; documented advice in the dialog; `Keep my version` only after an explicit click |
| Observed structures need real files the maintainer must make | Schedule: PR 3.18 blocks the ink, shape, and link rows of the writer | PR 3.18's sample list is precise and small; the writer ships with "not written" lines for what is missing and the rows are marked P |
| The OneNote store is a second implementation of the storage seam | Behavior differs between formats; structure commands must be written twice | One direction of truth (the files), the seam table of section 3.3 as the checklist, tests that run the same page edit scenario on both stores, and an explicit "not available in OneNote format yet" for what is not covered |
| Scope growth into a general OneNote editor | Phase 3 grows | The writer writes what NoteCraft has; nothing OneNote has that NoteCraft lacks is added (parity-only rule) |

### 7.2 Open questions for the maintainer, each with a recommended answer

1. Working copy design. Is a notebook in OneNote format allowed to keep a rebuildable working copy in the settings folder (section 3.2, option (a)), instead of making the engine read and write `.one` files directly (option a2)? Recommended: yes, option (a); a2 only if the cache proves a problem after the beta.
2. (Answered by section 21: a marker file at the notebook root, data in the per-user data folder.) Where is the format marker kept: `<root>/.notecraft/notebook.toml` (recommended) or only in the settings folder? Decided by the hand check whether OneNote tolerates a `.notecraft` folder in the notebook folder (section 3.7). Recommended: try the folder first; fall back to the settings folder marker if OneNote complains.
3. Which OneNote versions must open the files: only the current Microsoft 365 desktop build, or also 2016 and 2019? Recommended: Microsoft 365 desktop first (what the maintainer has), 2016 and 2019 as best effort and recorded.
4. Is an uncompressed `.onepkg` (Cabinet compression type none) acceptable if OneNote opens it, or must the package use the compression OneNote itself writes (LZX, which we would then have to write)? Recommended: uncompressed or MSZIP is acceptable if OneNote opens it; do not write LZX.
5. Ink and shapes in a OneNote format notebook before they are observed: block drawing, allow it with a bar, or allow silently? Recommended: allow with a one time bar ("Ink is kept in NoteCraft only and is not saved in OneNote format yet") and an offer to switch to Markdown; write ink as soon as PR 3.18 observes it.
6. Preservation: is the hybrid of section 2.2 (copy untouched pages, regenerate touched pages and keep their top level unknown objects, report deeper drops) acceptable, or should any page with an unknown object that cannot be kept stay read-only in OneNote format? Recommended: the hybrid with a confirmation before the first overwrite of such a page; read-only is the fallback if the hand check shows drops are common.
7. Format switch backup location: the markdown backup zip next to the notebook (recommended, visible and easy to find) or inside `.notecraft/history/convert/`? Recommended: next to the notebook, inside `.notecraft` as the fallback.
8. Section colors outside OneNote's palette: write the nearest palette color (recommended) or the exact color if OneNote accepts it? Decide from the hand check; recommended nearest, with the exact color kept in the working copy.
9. OneNote for the web: is acceptance of a desktop layout `.one` uploaded to OneDrive a requirement, or informational? Recommended: informational for Phase 3; the packaged layout writer is only built if the web refuses desktop files and the maintainer wants that.
10. Notebook Properties: should the dialog copy OneNote's wording for the format conversion button? Recommended: yes; the maintainer pastes the wording and button names from their OneNote 365 dialog.
11. Round trip scope for content that markdown allows and OneNote does not (HTML blocks, footnotes, reference links): written as plain text with a report line (recommended), or blocked from export?
12. Should "Save As" in a OneNote format notebook copy the `.one` files as they are (fast, exact) or regenerate? Recommended: copy the files when the notebook is in sync and clean; regenerate otherwise.
13. Name of the CLI: extend `export` with `--format onenote-*` and keep `export-onenote` as an alias (recommended), or only a separate `export-onenote` subcommand?
14. Should the maintainer's real sample files be added to a shared private location for the agents' opt-in test (section 6.5), such as a folder on the build machine and the environment variable? Recommended: yes, a local folder, never committed.

### 7.2a Maintainer decisions (2026-12-04)

| # | Decision |
|---:|---|
| 1 | Edit `.one` files directly: option (a2), no working copy in the settings folder. Section 3.2's recommendation of option (a) is overruled; PR 3.20 step 1 rewrites section 3 for (a2) (the engine loads pages from the OneNote tree and saves each change back to the `.one` file through the writer, with craft-atomic, the crash journal, and outside edit detection), and re-estimates PR 3.20. |
| 3 | Current Microsoft 365 desktop must open every file; OneNote 2016 and 2019 are best effort, results recorded in section 8. |
| 5 | Superseded on 2026-12-07 (see the note below the table): drawing is available in a notebook stored in OneNote format. It was: blocked until PR 3.18 observes ink and the writer writes it, with the Draw tab tools disabled and a tooltip. |
| 6 | Preservation: the hybrid of section 2.2, with a confirmation before the first overwrite of a page that loses content. |
| 2, 4, 7 to 14 | Not answered individually; the recommended answers in 7.2 apply until the maintainer says otherwise. |

Change of 2026-12-07: the maintainer changed decision 5. Drawing is no longer blocked in a notebook stored in OneNote format: the Draw tab tools are enabled and the drawing commands run. Ink and shapes are written to the `.one` file on save (section 19). The reasons for the block (ink and shapes were not written) no longer hold after batches 7 and 8.

### 7.3 Estimates per PR

| PR | Hours | Includes |
|---|---|---|
| 3.18 observed structures (reader and import side) | 60-110 | Samples S1 to S19, decoders for ink, shapes, printouts, page color and rule lines, link targets, merged cells, crop and rotation, table of contents and color ids, style ids, equation storage; mapping them into the import (strokes, shapes, page style, links); LZX reader (decision 17); tests from private samples and spec made structure builders; docs |
| 3.19 OneNote writer | 160-280 | Revision store writer (header, transaction log, node lists, global id tables, property sets, file data store, CRCs), Cabinet writer, strict reader mode, reverse mapping crate, preservation API, property and golden tests, fuzz, `onenote-dump`, two acceptance iterations with the maintainer |
| 3.20 export, Save As, and notebook format switch | 190-320 (was 100-170 with a working copy) | Export commands and pages, Save As, Notebook Properties dialog, the OneNote store (open, edit, save through the writer, outside change, journal, media cache, structure commands), the drawing block, hybrid preservation bar, conversion with backup and journal, CLI `export` formats and `convert`, MCP guard, tests, docs, one acceptance iteration. Option (a2) adds about 90-150 hours: the seam table of section 3.3 is the work list |
| Total | 410-710 | Phase 3 total 1,074-1,836 hours (984-1,686 with a working copy; 664-1,126 before decision 15) |

Order: 3.18 can start as soon as the maintainer has made the first samples (S15, S1, S10); 3.19 starts with the file shape (S15) and lands in steps (empty section, text, lists, tables, media, tags, `.onetoc2`, Cabinet), each step with a hand check; 3.20 follows 3.19 and lands before PR 3.13 (decision 15: before the beta).

## 8. Acceptance record

Empty until the first hand check. Each entry: date, OneNote version, file, result, exact prompt text if any.

| Date | OneNote | File | Result |
|---|---|---|---|
| 2026-12-05 | Microsoft 365 desktop, Windows | First `.onepkg` the writer made | Rejected: "OneNote cannot open the requested package file. The file may be corrupted or may contain no OneNote sections" |
| 2026-12-05 | Microsoft 365 desktop, Windows | First `.one` files, by double click and File > Open | Rejected with the same kind of "cannot open / corrupted" error (exact text not recorded) |

| 2026-12-05 | Microsoft 365 desktop, Windows | Batch 2: A1, A2, B1, C01, C03, C04, C08, D1-S17 | Open cleanly |
| 2026-12-05 | Microsoft 365 desktop, Windows | Batch 2: B2, C06, C07 | Open; a red exclamation mark beside the section in the list, no dialog |
| 2026-12-05 | Microsoft 365 desktop, Windows | Batch 2: C02 (formatting and lists), C05 (attachment and picture on a page) | Error on open |
| 2026-12-05 | Microsoft 365 desktop, Windows | Batch 2: D1-S16 (tags round trip) | Opens; every note tag icon is replaced by the text of the tag name with a number sign |
| 2026-12-05 | Microsoft 365 desktop, Windows | Batch 3: B1, C01, C02a to C02d, C02f, C02g, C03, C05a to C05c, T01, T02, D1-S17 | Open cleanly; tags work |
| 2026-12-05 | Microsoft 365 desktop, Windows | Batch 3: C02e (nested bullets) | Opens; the bullets show at one level |
| 2026-12-05 | Microsoft 365 desktop, Windows | Batch 3: C02h (link), C02 | Error, will not open |
| 2026-12-05 | Microsoft 365 desktop, Windows | Batch 3: B2a, B2b, C04, C05, C06, C07, C08, D1-S16 | Red mark on the section tab; View Sync Status: incomplete sync, "OneNote can't sync this page", error code 0xE000020C, one entry per page |
| 2026-12-05 | Microsoft 365 desktop, Windows | Batch 4: F3, F4 (nested bullets) | Three levels visible: nesting fixed |
| 2026-12-05 | Microsoft 365 desktop, Windows | Batch 4: K1, K2, K3, R1, R4, R7, R8 | Open cleanly (R1, R4, R7 with the full page node detail; R8 basic is clean as well) |
| 2026-12-05 | Microsoft 365 desktop, Windows | Batch 4: R2, R3, R5 (basic or identity only page node) | Red mark, "OneNote can't sync this page", error code 0xE000020C: the full page node detail is required, the identifier alone is not enough. Confirmed fixed by the default |
| 2026-12-05 | Microsoft 365 desktop, Windows | Batch 4: R6 (the real section regenerated, full) | Red mark; open together with K1 (same page identifiers), so probably a collision, unconfirmed |
| 2026-12-05 | Microsoft 365 desktop, Windows | Batch 4: F1-link, F2 | Open, but OneNote flags the pages (content warning); batch 5 isolates it (section 15) |
| 2026-12-05 | Microsoft 365 desktop, Windows | Batch 2: C08 as a `.onepkg` | Opens; OneNote offers to unpack; sections in order |
| 2026-12-05 | Microsoft 365 desktop, Windows | Batches 2 to 4: C07 and C08 as `.onepkg` (MSZIP and stored), K3 (the styles package) | All open and unpack; C07 (batches 2 and 3) and C08 (batch 3) showed the page sync mark of sections 12 and 14, caused by the page node detail inside the sections, not by the package; K3 (batch 4) opens with no mark |
| 2026-12-07 | Microsoft 365 desktop, Windows | Batch 9: E1, E2, E3 as notebook folders (File > Open Notebook on the `.onetoc2`) | Open cleanly; sections, colors, and pages as written |
| 2026-12-07 | Microsoft 365 desktop, Windows | 6.6 item 6, first part: a notebook made in NoteCraft, converted to OneNote format with `notebook.convert`, opened in OneNote | Works, apart from a ".notecraft" section group (fixed in section 21) |
| 2026-12-08 | Microsoft 365 desktop, Windows | 6.6 item 6, second part (A.1 to A.5 of section 27.1): a notebook converted with `notebook.convert`, opened in OneNote, a line typed, a page added, the section Beta renamed Gamma, then reopened in NoteCraft | A.1 and A.2 pass. A.3 and A.4 fail: none of the edits show, the section is still Beta, every page is listed twice (also after only opening the notebook in OneNote), `notecraft-cli run --page` says "matches more than one page", and importing the renamed file warns `TruncatedFile: cbExpectedFileLength is 287248, the input has 421696 bytes`. A.5 passes, but the duplicate sections came along into Markdown as "Alpha 2" and "Conversion report 2". Cause and fix in 27.2 and 27.3; re-check pending (27.6) |
| 2026-12-08 | Microsoft 365 desktop, Windows | 6.6 item 7 (B of section 27.1): saving in NoteCraft while the section is open in OneNote | Pass: the save went through with no message, and OneNote reloaded the section and showed the new line |
| 2026-12-07 | Microsoft 365 desktop, Windows | Batch 10: B10-before-notebook and B10-structure-notebook (section 20) | Open with all pages and the expected structure; working |
| 2026-12-08 | Microsoft 365 desktop, Windows | Batch 11: B11-converted-notebook, B11-migrated-notebook, B11-old-layout-control (section 21.9) | All three folders work. The converted and the migrated notebooks have no `.notecraft` folder and show no extra group; the old-layout control still shows the `.notecraft` group, as expected. Section 21 confirmed |
| 2026-12-08 | Microsoft 365 desktop, Windows | Batch 12: all eight files (section 22.9) | All open. E1 (observed equation kinds) shows built-up math that edits as an equation. E2 (unobserved kinds, linear form) and E3 (inline) open; how they look was not reported |
| 2026-12-08 | Microsoft 365 desktop, Windows | Batch 13: B13-L1-links, B13-L2-missing, B13-C1-control (section 24.8) | Work. Every link in L1 is followed correctly: the relative `onenote:` form with no base-path is accepted, and the section id is the section file GUID. L2 (missing-page links) and C1 work |
| 2026-12-08 | Microsoft 365 desktop, Windows | Batch 13: B13-A1-files | The attachments open from OneNote, but the section shows a sync error (red mark). Not known whether it is the per-page 0xE000020C message, or which page. Section 25 |
| 2026-12-08 | maintainer, manual | Batch 14: the fixed A1 notebook and the variants (section 25.5) | Pass: all eleven items open with no sync mark, V8 (bare source path) included (25.7) |
| 2026-12-08 | Microsoft 365 desktop, Windows (edits through OneNote's COM interface) | Hand check on 662690f: A.1 to A.5 of 27.1, with OneNote open and closed (section 29) | Pass: `run --page` finds all 5 pages, `check` reports 0 problems |
| 2026-12-08 | Microsoft 365 desktop, Windows (COM) | Hand check on 662690f: A.6, convert to OneNote format, edit in OneNote, convert back to a Markdown folder | Fail: the report went into a new `Conversion report 2/` with no `.section.toml` (3 to 4 sections). Fixed in 29.2 |
| 2026-12-08 | Microsoft 365 desktop, Windows (COM) | Hand check on 662690f: D items (bare `--tag`, named dry run items, a To Do with no bullet, the picture name) | Pass |
| 2026-12-08 | Microsoft 365 desktop, Windows (COM) | Hand check on 662690f: a markdown table with a header, markdown to OneNote to markdown | Fail: an empty header and the header as a bold body row; OneNote reports `hasHeaderRow="true"`. Fixed in 29.3 |
| 2026-12-08 | Microsoft 365 desktop, Windows (COM) | Hand check on 662690f: B, saving while OneNote had the section open | Pass: `"outcome":"saved"` with no message, and OneNote showed the edit |
| 2026-12-08 | Microsoft 365 desktop 16.0.20625.20174, Windows (CLI) | Hand check on 4abe5d7: checks 1, 2, 4, 5, 6 (convert twice, table header, search snippets, exit 3, `run` without `--page`) | Pass (section 30) |
| 2026-12-08 | Microsoft 365 desktop 16.0.20625.20174, Windows (CLI) | Hand check on 4abe5d7, check 3: `import-onenote` on a section OneNote edited and saved twice, OneNote closed | Fail: one page skipped as "BadReference ... no active revision", the text typed in OneNote lost, exit 0. Cause: the file holds no content for that page (only its version history) and none of the later edits (zeros after `cbExpectedFileLength`). Fixed reporting in 30.3: the page is named, the cause said, exit 7 |

OneNote rejected the first files. Section 11 lists the structural differences found against OneNote's own files and fixed; the cause is not yet known, so the bisect files in section 11.4 narrow it down.

## 9. As built (PR 3.19)

This section says what landed, where it differs from sections 0 to 7 (which stay as the design), and corrects the design where the specification text, read again in step 1, says something else. Facts that came from the maintainer's own files are marked "(observed)" and are described by structure only.

### 9.1 What exists

| Piece | Where | Notes |
|---|---|---|
| Section writer | `notecraft-onenote/src/write/` (`layout.rs`, `emit.rs`) | Header, one transaction, file node lists, object spaces, revisions, global id tables, object groups, property sets, file data store, CRCs. One object group per object space |
| `.onetoc2` writer | `write/toc.rs` | Same layout, one object space, one entry object per section |
| Cabinet writer | `write/cabw.rs`, `write/deflate.rs` | `Pack::None` or `Pack::Mszip`. The deflate writer is our own fixed-Huffman greedy coder, one block per 32 KiB. No LZX |
| Notebook and package writer | `write/notebook.rs` | Unique, sanitized file names; one table of contents per folder; `Open Notebook.onetoc2` |
| Preservation | `write/carry.rs` | `source_spaces` (decoded page spaces of a file, all properties, same object ids, file data), `reattach_foreign` |
| Strict check | `write/strict.rs` | `check(bytes)` returns the reader warnings, errors, the length check, and the sentinel CRC check. It replaces the `ReadOptions::strict` idea of section 6.1: the reader was not changed |
| Reverse mapping | `notecraft-onenote-export` (L4, new) | `export_section`, `export_notebook`, `export_package`, `ExportReport`. Depends on `notecraft-onenote` and `notecraft-markdown` only; no file I/O; builds for wasm32 |
| Tests | `tests/writer_roundtrip.rs`, `writer_preserve.rs`, `writer_golden.rs`, `fuzz_props.rs`, `fuzz/fuzz_targets/onenote_roundtrip.rs` | Round trip to the canonical form, determinism, golden bytes (`tests/golden/`, `NOTECRAFT_BLESS=1` rewrites them), strict read-back, bounds, the fuzz twin, and the opt-in private files test (`NOTECRAFT_ONENOTE_SAMPLES`) |
| Maintainer files | `onenote_write_out.rs` in `notecraft-engine/tests` (ignored; `NOTECRAFT_WRITER_OUT=<folder>`) | Writes the nine files of section 9.5 |

The input of the writer is the reader's own tree (`tree::Section`, `tree::Toc`). The design's separate `WriteTree` type was not needed. `WriteOptions { seed }` replaces the fixed clock and GUID source of section 2.1: all identifiers come from a SplitMix64 stream, so the same tree and seed give the same bytes. Dates come from the tree.

### 9.2 Differences from the design

- Section 1.2 lists a "global identification table" per revision. As built (and as the reader needs) there is one per object group, and the revision lists only its object group, dependency overrides, and root references.
- `ReadOptions::strict` (section 6.1) was not added. `write::strict::check` does the same job outside the reader, so the reader stays as reviewed in PR 3.16.
- `vocab` (section 5) was not moved: the export crate carries its own small style, tag, and color tables. Moving them is a follow-up when the import mapping is next touched.
- Packaged layout and the differential check of section 6.1: not built (the packaged layout is not written).
- `cargo xtask onenote-dump` (section 6.2): not built. The scratch tools used to read hex dumps stayed outside the repository.
- Hyperlinks: the reader reports a run that has the hyperlink flag but no target as `LinkTargetDropped`. The export mapping therefore does not set the flag and reports `LinkTargetNotWritten`. Web links and page links stay text with the address in the report. Update (2026-12-07): superseded; links are written (section 15).
- The hashed chunk list is written since the acceptance fix (section 11); contexts, and the OneNote internal properties and objects that NoteCraft has no use for, are not written either. Our files are leaner than OneNote's. Whether OneNote accepts that is exactly what the hand check of section 9.5 decides.

### 9.3 Spec corrections (found when re-reading the specifications for step 1)

1. Two CRC-32 variants are in use. `.one` uses the zlib CRC-32 (reflected, polynomial 0xEDB88320, initial and final xor 0xFFFFFFFF). `.onetoc2` uses the MSO CRC (`MsoCrc32Compute`: most significant bit first, polynomial 0xAF, initial value 0, no final xor). Section 1.5, item 2 asked which one: both, per file type.
2. The transaction sentinel entry (srcID 1) carries the CRC of the transaction entries that come before it (for one transaction: the `(listID, nodeCount)` entries, as little-endian u32 pairs). It is not a CRC of file content. Corrected in 27.2: for a later transaction the CRC covers every log byte before its sentinel, the earlier transactions and their sentinels included, not only its own entries.
3. The `ObjectInfoDependencyOverrides` node (0x084) is written with a nil reference, an inline `c8Bit` and `c32Bit` count (both u32) and a CRC (u32) of all object reference counts (`cRef`, as u32 values) of the group. `.one` uses the zlib CRC and `.onetoc2` the MSO CRC (observed to match the files OneNote writes, three objects with `cRef` 1 give 0x9466EDFB and 0xD9103979).
4. File node header: id in 10 bits, size in 13 bits (shift 10), stpFormat 2 bits (shift 23), cbFormat 2 bits (shift 25), baseType 4 bits (shift 27) and the top bit reserved and set. Compressed forms: stpFormat 0 is a u64, 1 a u32, 2 a u16 times 8, 3 a u32 times 8; cbFormat 0 is a u32, 1 a u64, 2 a u8 times 8, 3 a u16 times 8. A nil reference is stp format 0 (all ones) with cb format 2.
5. Header field offsets used by the writer: 0 type guid, 16 `guidFile`, 32 legacy version (zero), 48 format guid, 64 to 76 the four ffv values (0x2A for `.one`, 0x1B for `.onetoc2`), 88 legacy transaction log (nil), 96 `cTransactionsInLog`, 112 legacy root (nil), 128 ancestor, 144 `crcName`, 148 hashed chunk list (zero), 160 transaction log, 172 root file node list, 184 free chunk list (nil), 196 `cbExpectedFileLength`, 204 free space, 212 `guidFileVersion`, 228 generation, 236 `guidDenyReadFileVersion`, 280 to 292 the four build numbers (observed: all four hold the same constant).
6. A file node list fragment is: magic, list id, sequence, the nodes, zero padding so that the fragment is a multiple of 8 bytes, the next fragment reference (nil for the last), and the footer. The transaction log fragment is the entries followed by 12 zero bytes.
7. A file data store object is a 36 byte header, the data, padding so that the whole object is a multiple of 8, and a footer. A file data object declaration (0x072) carries the object id, JCID, reference count, the string `<ifndf>{GUID}` and the file extension string.
8. Property set encoding: the object id stream (count with bit 30 for the extended form and bit 31 for "no object space ids"), then the optional object space id and context streams, then the property set: u16 count, the property ids (id, type in bits 26 to 30, the boolean value in bit 31), the values, the data streams of arrays (property type 0x11 for arrays), padded to 8 bytes. A CompactID is `guidIndex << 8 | n` with n in the low 8 bits. The writer allocates 255 numbers per global id table entry.
9. Text: text that is all ASCII goes to `TextExtendedAscii` (0x3498, no terminator); all other text to `RichEditTextUnicode` (UTF-16 with one U+0000 terminator, WzInAtom, [MS-ONE] 2.2.9; the terminator is outside the run index; section 16). `TextRunIndex` holds N-1 character positions for N runs, `TextRunFormatting` holds N object ids.
10. Page object space roots: role 1 `jcidPageManifestNode`, role 2 `jcidPageMetaData`, role 4 the revision metadata. The section space has role 1 `jcidSectionNode` and role 2 `jcidSectionMetaData`. The page series node repeats the page metadata under `MetaDataObjectsAboveGraphSpace`. The root file node list holds the section space first, then `ObjectSpaceManifestRootFND`, then the other spaces, then the file data store list reference.
11. `.onetoc2` is a different shape of revision: `RevisionManifestStart4FND` (revision id, dependency id, time stamp as u64, role, and the object declaration count), a global id table at revision level (`GlobalIdTableStartFNDX` with one reserved byte), then `ObjectDeclarationWithRefCountFNDX` (0x2D: object id, a 16 bit JCID index, flags, three zero bytes, `cRef` as u8), the dependency overrides node, `RootObjectReference2FNDX` (object id and role), and the revision end.
12. TOC property ids (observed, not in the published specs): 0x1CB9 entry order, 0x1D6B file or folder name (a wide string), 0x1CBE color (COLORREF), 0x1CF6 the list of entries on the root; `FileIdentityGuid` is 0x1D94 as published. The reader does not read section or notebook colors yet (known gap); the writer writes them.
13. Cabinet (observed: the maintainer's own `.onepkg` uses LZX, one folder, and a backslash as the path separator in names). The writer writes `Pack::None` or `Pack::Mszip` with the same names and a correct checksum (`csum_compute(header, csum_compute(body, 0))`).
14. A section group folder shows up in the reader as a skipped section entry of its parent; tests filter the `Section` entries.

### 9.4 Preservation as built

`carry::source_spaces` decodes every page object space of a file with all properties (also unknown ones), the same object ids, and its file data. `PageSource::Copy` writes such a space as it was (the page is not regenerated); `PageSource::Regenerate` writes the page from the tree and then `reattach_foreign` re-attaches the top level children of the page node whose JCID is not an outline, picture, or embedded file, together with everything they reference. Objects deeper inside a regenerated page that cannot be re-attached are not kept; the number kept is returned. The private samples test copies every page of 15 samples and reads the result back.

### 9.5 The hand check of this PR

The files are made with `NOTECRAFT_WRITER_OUT=<folder> cargo test -p notecraft-engine --test onenote_write_out -- --ignored`. Open each in OneNote (Microsoft 365 desktop first) and record the result in section 8.

| File | Expected in OneNote |
|---|---|
| `01-one-page-text.one` | Opens with no prompt; one page "Hello" with the line "This is one line of plain text." |
| `02-formatting-lists.one` | Two headings, one paragraph with bold, italic, underline, strike, and code runs, bullet list with a nested bullet, numbered list 1 and 2, an open and a done task, a quote line, a code line, and the link text (no clickable link yet) |
| `03-table-picture.one` | A table of three rows and two columns (header row bold) and a gradient picture with the alt text "gradient" |
| `04-subpages.one` | Four pages: "Top page", subpage "Subpage", sub-subpage "Sub-subpage", and "Second top page" |
| `05-attachment-page-picture.one` | One page with text, a file attachment "note.txt" (double click opens it), and a picture placed on the page |
| `06-hybrid.one` | The same pages as file 04, the second titled "Subpage (rewritten)"; the other pages unchanged |
| `07-notebook-mszip.onepkg`, `08-notebook-stored.onepkg` | OneNote offers to unpack; sections "First section", "Second section", and the group "A group" with "Grouped section" appear in order. The two packages are the same content with and without MSZIP |
| `09-export-report.txt` | Text only: what the export approximated or did not write |

If OneNote shows a prompt (repair, corrupt, newer version), copy its exact words into section 8 together with the file number. The most likely causes are named in section 9.2 (leaner files than OneNote writes) and section 1.5.

### 9.6 Not done

- Acceptance in OneNote is unverified (section 8 is empty).
- The strict check and goldens prove the spec rules we know, not OneNote's own checks.
- Hyperlink targets, ink, shapes, page color, rule lines, merged cells, crop, rotation, and equation structure are not written (observed only, PR 3.18). Update: links are written (section 15), ink is written since section 17, and shapes, page color, and rule lines since section 18 (all confirmed in OneNote).
- Contexts and OneNote internal properties are not written (the hashed chunk list is, since section 11).
- LZX is not written (question 4: not needed if OneNote opens MSZIP or stored packages).
- Everything of PR 3.20: commands, Export and Save As pages, the format switch, the sync layer.

## 10. As built (PR 3.20)

### 10.1 What exists

- Export: `file.export_onenote_section { path, section?, report? }`, `file.export_onenote_package { path, compress?, report? }`, `file.export_onenote_notebook { path, report? }` (engine `onenote_export.rs` and `cmd/onenote_export.rs`). The result has `path`, `scope`, `sections`, `pages`, `bytes`, `findings`, `report` (lines), and `report_path`. The pages are read from disk, so the app saves what is open first. A notebook already in OneNote format is refused (Save As copies it).
- Save As: `file.save_as { path, format?, section?, report? }` with `markdown`, `onenote-section`, `onenote-package`, `onenote-notebook`. From a notebook in OneNote format the section and the folder are file copies and Markdown goes through the import mapping; a package is not built from OneNote files.
- The store: `storage_kind.rs` (`notecraft-storage`), `onenote_store.rs` and `session/onenote.rs` (`notecraft-engine`). Opening reads the table of contents and the sections through the import mapping, so the pages are markdown text in the session; the media is cached in `.notecraft/media` (section 3.7 said the settings folder; the notebook folder keeps it with the notebook and `notebook_roots` points there). A save rewrites the section file: pages the session changed are regenerated, the others are copied, and foreign objects (ink) are re-attached. The write checks the file hash first, goes through craft-atomic, and a copy of the replaced file goes to `.notecraft/history/sections` (five copies).
- Outside edits: `io.rs` watches the folder; a `.one` change that differs from the hash the session last read or wrote reloads a clean page or raises the existing conflict bar (Keep my version or Use outside version). The bar order is unchanged; the new loss question comes after the existing bars.
- Loss question: when a page would lose content (an export report item for that page, or an unknown object), the save stops with `NeedsConfirm` and the bar offers `notebook.onenote_confirm_save` (Save anyway) or `notebook.onenote_cancel_save` (Keep editing). Ink alone does not trigger it: it is kept.
- Drawing: the registry refuses the pen, highlighter, eraser, lasso, ink, shape, and ruler commands while the notebook shown is stored in OneNote format; the Draw tab is disabled with a tooltip that says why. Update (2026-12-07): superseded; the block is gone and drawing works there (section 19).
- Conversion: `notebook.convert { to, yes?, backup? }`. Without `yes` it returns the preflight (`needs_confirmation`, counts, report lines). With `yes`: save everything, write the backup zip next to the notebook (stop if it fails), write the new files to `.notecraft/convert-staging`, move the old files into `.notecraft/history/convert/<kind>-<time>/`, move the new files in, write the storage kind last, reopen the notebook. A failure before the kind is written puts the old files back.
- `notebook.format` reports the storage kind; `file.sync_onenote` saves every unsaved page at once.
- UI: File > Export (three items), File > Save As (a page with the format list), File > Info (Storage format row, Convert with the question dialog), the export report dialog, the status bar item, the loss bar, and the Draw tab block. CLI: `export --format onenote-*`, `export-onenote`, `convert`, `info`; MCP guard: `notebook.convert` and `file.save_as` blocked, `notebook.onenote_confirm_save` and `file.sync_onenote` destructive.
- Writer follow-up: text link targets are written as HYPERLINK field codes; ink is reported as not written on export (and kept by re-attach inside a notebook stored in OneNote format; superseded: ink is written since section 17); the exporter skips NoteCraft's container layout comments.

### 10.2 Differences from the design

- Built in the follow-up (feat/notebook-properties), see 10.6: the `convert.journal`, the Notebook Properties dialog, the "Conversion report" page (a section of the notebook, so section 3.8 step 5's page-less report and `Conversion report.txt` are replaced by it), and the backup fallback folder.

### 10.3 Tests

Engine: `tests/onenote_format.rs` (export commands, convert both ways with the backup, edit and re-read in OneNote format, outside edit conflict, drawing block, Save As, crash recovery of a OneNote page), `io/onenote_tests.rs` (the watcher reloads a clean page and flags an unsaved one), storage and exporter unit tests. CLI: `tests/onenote_export.rs`. UI (egui_kittest): `onenote_export_tests.rs` (Export page, Save As, Info switch with Cancel and Convert, status item, Draw tab disabled, the loss bar).

### 10.4 Not done

- Add, rename, move, and delete of sections and pages, search, and the trash now work in a notebook stored in OneNote format (section 13). Left: page versions and templates (13.5, 13.7).
- The watcher uses the file hash only; a program that rewrites the file with the same bytes is not noticed (nor needs to be).
- The maintainer's check in OneNote (section 9.5) now also covers a notebook edited in NoteCraft and opened in OneNote.

### 10.6 Follow-up: properties dialog, journal, report page, backup fallback

- Dialog: `file.notebook_properties { id? }` returns `notebook`, `name`, `color`, `path`, `folder_exists`, `storage` (`markdown`, `onenote`, or `none` for a sample notebook), `sections`, and `pages`. The dialog (`notebook_props.rs`) edits the name and color (OK sends `notebook.rename` and `notebook.set_color`), shows the folder with Open Folder (`file.notebook_open_folder`), and has the storage format row with Convert (it sends `notebook.convert` without `yes`, so the question comes first). It opens from File > Info and the notebook's right-click Properties. The Storage format row stays on File > Info too.
- Journal (`convert_files.rs`): `.notecraft/convert.journal` is written (atomic JSON: from, to, aside folder, backup, old and new top-level entries) before the staging folder is made, and again with the entry lists before the first move. The storage kind written last in `notebook.toml` is the point of no return. On the next open (`open_folder_for_navigation`, so the app, `file.open_notebook`, and the CLI), `recover` rolls back when the kind is still the old one (new entries removed, old entries moved back from the aside folder, staging removed) or finishes when the kind is already new (rest of staging moved in, staging and the old format's media cache removed). The message is the first open warning. A journal that cannot be read or names a path outside the notebook is renamed `convert.journal.bad` and nothing else is touched. Tests (`convert_files_tests.rs`) crash after the journal, after staging, after the plan, in the middle of each move, after each move, and after the kind, both directions.
- Conversion report page: after a conversion the notebook has a section "Conversion report" (numbered when the name is taken) with one page that lists what changed or was lost, where the old files are kept, and the backup. For OneNote format it is added to the export in memory (the markdown notebook is not touched); for Markdown it is written into the staged folder. `notebook.convert { report_page: false }` and `notecraft-cli convert --no-report-page` leave it out. The report dialog after the conversion is titled "Conversion Report" and names the backup.
- Backup: the zip goes to `<parent>/<name>-before-convert-<time>.zip`; when that cannot be written, to `.notecraft/history/convert/<same name>`, and the result (`backup_in_notebook`, `backup_note`), the dialog, and the CLI say so. The conversion stops only when neither place works.

### 10.5 Hand check for the maintainer

1. File > Export > Export Section as OneNote Section, open the file in OneNote.
2. File > Export > Export Notebook as OneNote Package and open it.
3. File > Save As > Markdown Notebook Folder, open the copy.
4. File > Info > Storage format > Convert to OneNote Format: read the report, Convert; check the backup zip beside the notebook and the status bar item.
5. Edit a page, wait for Saved, open the `.one` in OneNote and see the edit; edit in OneNote and see the page reload (or the conflict bar when you have unsaved text).
6. Type an HTML block into a page: the bar asks before saving.
7. Draw tab: tools disabled with a tooltip.
8. Convert back to Markdown and check `.notecraft/history/convert/`.
9. `notecraft-cli convert <folder> --to onenote` (exit 3), then with `--yes`.

## 11. As built (OneNote acceptance fix)

OneNote rejected every file the writer made (section 8). Nothing can be tested without OneNote, so this step removes every known structural difference from the maintainer's own files and the specification, and adds a tool to compare. Rules read from the [MS-ONESTORE] text are stated as such; the rest are marked "(observed)".

### 11.1 The structure diff tool

`cargo xtask onenote-dump --structure <file>` prints a raw structural dump (header fields, transaction log, file node lists with fragment sizes and node bit fields, object chunks with property ids and types, the hashed chunk list, file data objects, and a layout map of regions and gaps). It does not depend on the reader's leniency. `cargo xtask onenote-dump --compare <a> <b>` diffs two dumps and prints the lines only in A, only in B, and a count. Code: `crates/notecraft-onenote/src/observed/structure.rs`. It also returns rule problems, which `write::strict::check` now includes.

### 11.2 Found and fixed

Specification:
- Read-only objects (JCID flag 0x0010_0000) must be declared with `ObjectDeclarationFileData3...`-style read-only nodes 0x0C4 and 0x0C5 with a 16 byte MD5, and listed in the hashed chunk list (`HashedChunkDescriptor2FND`, 0x0C2). The writer declared them as ordinary objects and wrote no list.
- `SchemaRevisionInOrderToWrite` (0x348B) must be written, with 0x28, next to `SchemaRevisionInOrderToRead`. It was missing.
- The header `fcrHashedChunkList` is nil (all ones, zero size) when absent, not zero.

Layout (observed):
- Header 1024 bytes; root list at 1024 (1024 byte fragment); transaction log at 2048, at least 2408 bytes; manifest lists preallocated at 288 bytes; hashed list 1024 bytes. Lists that outgrow their first fragment end with a chunk terminator and a next-fragment reference to 1024 byte continuation fragments.
- Nodes without a reference use StpFormat 1 (not 0), except the chunk terminator.
- The page series node has a creation time stamp; the title node carries the layout properties OneNote writes; the table of contents revision creation time is a real FILETIME; the table of contents has a nil hashed list.
- Package entries keep post-order (sections, group folders, then the folder's own table of contents last).

### 11.3 Still different from OneNote's files

- One transaction (generation 1) versus many.
- One revision per space; OneNote writes an empty first revision in the section space and a second revision with a context in the page space.
- Fewer optional properties on page, outline, and outline element objects (author references, indent distances, more modified times, the version history context nodes).
- The declaration MD5 of read-only objects: the real value is not the MD5 of the object blob (observed; the hashed list value is). The writer writes the MD5 of the blob in both places.
- `crcName` is zero in the samples and in our files although the text says a CRC of the file name.
- Cabinet compression: the real package uses LZX; the writer writes stored or MSZIP. Header, folder, file, and checksum fields match.

### 11.4 Bisect files

Produced by `crates/notecraft-onenote/tests/write_diag.rs` and the engine crate's `onenote_write_out` test (both opt-in): A1 and A2 are a real notebook's contents repacked by our Cabinet writer (stored, MSZIP); B1 is a real section with the pages copied, so only the store layer is ours; B2 is the same section regenerated; C01 to C08 are the regular files; D1 are two import then export round trips. The first failing row names the layer: A the Cabinet, B1 the store, B2 the page content, C the exporter mapping.

### 11.5 Tests

`crates/notecraft-onenote/tests/writer_structure.rs` (synthetic expectations only, no sample bytes): regions and placement, preallocated lists, StpFormat for no-reference nodes, read-only declarations and the hashed list, the misdeclared object caught by the rule check, the write schema revision, continuation fragments for a long root list, a transaction log growing past its minimum, table of contents checks, the compare tool, and the MD5 vector.

## 12. Second hand check (batch 2) and the fix (fix/onenote-writer-batch2)

Batch 2 (section 11.4) showed that the Cabinet container and the store layer are accepted by Microsoft 365 desktop: A1, A2, B1, C01, C03, C04, C08, and D1-S17 opened cleanly. What failed is page content and file identity. Facts from the maintainer's own files are marked "(observed)" and are structure only; nothing from them is committed.

### 12.1 Results and causes

| File | Result | Cause found | Confidence |
|---|---|---|---|
| C02 formatting and lists | Error on open | A list item (jcidNumberListNode) was written without a font. [MS-ONE] 2.2.25: ListFont MUST be set for a bulleted item, and exactly one of ListFont and Font is set. Also the note tags (the To Do check boxes of the page) lacked what 2.2.41, 2.2.42, 2.3.87, 2.3.89, and 2.3.90 say MUST be set: the definition had no NoteTagPropertyStatus and no ActionItemSchemaVersion, and the state had no NoteTagCreated and no NoteTagCompleted | Spec violations that are certain; which one OneNote refuses is not known. The one-feature files C02a to C02h isolate it |
| C05 attachment and picture | Error on open | An embedded file node (jcidEmbeddedFileNode) was written without an icon and without text. [MS-ONE] 2.2.32: PictureContainer MUST be set, RichEditTextUnicode MUST be set, LanguageID MUST be set. Every embedded file of the maintainer's samples has the icon (observed) and a text equal to the file name plus one NUL character (observed) | Certain for the spec rule. The page level picture (C05c) and page level attachment (C05b) are separate files in case there is a second cause |
| B2, C06, C07 | Red exclamation mark, no dialog | Hypothesis: identifiers shared between files. Every file written with the default seed got the same section file GUID, and the same GUIDs for its object spaces (C01 to C06 shared them). B2 repeated the GUID of B1 (and of the real section), C06 repeated C04's section and page GUIDs, and C07 and C08 were the same notebook (same table of contents and section GUIDs). B1, a byte copy with our store layer, has no mark. Files that differ only by content opened cleanly | Plausible, not proven: C01, C03, C04 also shared a GUID and have no mark, so the mark may need the files to be open together, or another cause. B2a and B2b isolate it |
| D1-S16 | Tags lost | The export mapping knew only the check box of a task list item. A paragraph the import had written as `#slug text` came back as the literal text `#slug text` with no note tag (the import turns each note tag into `#slug ` in front of the paragraph) | Certain (reproduced with synthetic data and with the sample) |

### 12.2 What changed

Writer (`notecraft-onenote`):
- List items: ListFont is always written (the item's font, else Arial for a bullet and Calibri for a number).
- Embedded files: the icon container is always written (a given icon, else a 32 by 32 drawn PNG from `write/icon.rs`, an original drawing), plus RichEditTextUnicode (name and one NUL character, observed), LanguageID (1033), LastModifiedTime, and the layout alignments for a file inside an outline element (observed: both 1). Icon size defaults to a third of an inch (observed value 0.6667 half inches). The property set of an attachment now equals the observed one, plus LanguageID.
- Pictures: LastModifiedTime and LanguageID (MUST when the picture is complete, 2.2.24).
- Note tags, written as the specification says. Normal tag: the shared definition has ActionItemSchemaVersion, ActionItemType, NoteTagShape, NoteTagPropertyStatus, and the label; the state has NoteTagDefinitionOid, NoteTagCreated, NoteTagCompleted, and ActionItemStatus. A tag without a check box is complete (status bit 0, completion time equal to creation time); an open check box has completion time zero (both observed). Property status is 15 for the default tags (identities below 30) and only the bits that apply for a custom tag (observed: a custom tag with a label and no icon has status 1). Task tags (100 to 105) carry their identity, shape, status bits, schema version, and due date in the state and have no definition (2.2.41 says a definition MUST NOT be used for a task tag). One identity is written once per paragraph. Times default to the page's modified time.
- Identifiers: the seed is mixed with a fingerprint of the content (section and page names, levels, first texts; for a notebook, its names and structure), so two different sections or notebooks written with the same seed no longer share file, page, or object space GUIDs. The same input still gives the same bytes. Explicit GUIDs (a section read from a file, then written again) are kept, because that is the same file.
- Rule check: `observed::structure::object_rules` (and so `write::strict::check`) reports a list item without exactly one font, an embedded file without icon or text, a tag definition without status, schema version, identity, or shape, and a tag state without created, completed, or status, or with both or neither of a definition and a task identity.

Export (`notecraft-onenote-export`):
- `#name` in the text of a paragraph (the grammar of docs/markdown.md section 4: not in code, links, or words such as `C#`, `#12`) becomes a note tag on the paragraph, and the text is taken out of the runs. The tag comes from the gallery (`ExportSection::tags`, default: the built-in gallery); its shape comes from the icon, and its identity is the place in the default gallery (observed: To Do 0 with shape 3, Important 1 with shape 13, Question 2 with shape 15) or 30 and up for a custom tag. A name the gallery does not know becomes a tag named after the slug, so the import makes a custom tag with the same slug again. At most nine tags per paragraph (2.2.88); more stay text.
- The check box of a task list item is the gallery's To Do tag, open or done.

### 12.3 Tests

`crates/notecraft-onenote/tests/writer_rules.rs` (synthetic): list font, attachment icon and text, a given icon kept, normal and task tag properties, one identity once, different content gives different identifiers and the same content the same bytes. `crates/notecraft-engine/tests/onenote_tags_roundtrip.rs` (the engine layer sees both the export and the import): markdown to OneNote and back through the import for a gallery tag, the check box, text that only looks like a tag, an unknown tag, a custom gallery with colors, and the limit of nine. The canonical form of the round trip tests ignores the defaults the writer adds (list font, file icon and name text, tag times). The golden file was blessed because identifiers now depend on the content.

### 12.4 Not changed, and what the hand check decides

- Optional page properties are still fewer than OneNote's. A comparison of the regenerated sample section with the sample itself (property ids per object type) shows what OneNote writes on every object and the writer does not: on the page node an entity GUID, both authors, two time stamps and a set of margin and origin values; on outlines an indent distance array and alignments; on outline elements the creation time and both authors; on text objects a modified time and one flag (0x34DD, always true). B1 and C01 show that OneNote accepts files without them, so they are not added blind.
- One transaction and one revision per object space (section 11.3) are unchanged.
- The tag gallery of a session was not handed to the export by the engine (`ExportSection::tags` was `None`), so custom tags were written with a plain dot icon and no colors. Fixed in section 19.3.

### 12.5 Batch 3 (the hand check of this fix)

Written by `NOTECRAFT_WRITER_OUT=<folder> NOTECRAFT_ONENOTE_SAMPLES=<samples> cargo test -p notecraft-engine --test onenote_write_out -- --ignored`. Open the files one after the other, closing each section before the next, and then open B2a and B2b together (and B1 with them) to see whether the mark depends on a duplicate identity.

| File | Tests | Pass | Fail names |
|---|---|---|---|
| B1 | Control (byte copy, our store layer) | Clean | The store layer regressed |
| B2a | Real section regenerated with new section and page GUIDs | Clean | Page content of a regenerated real section |
| B2b | The same, with the GUIDs of the source (as batch 2) | Mark here and none on B2a (open with B1 open) confirms the duplicate identity cause | No mark on B2b either: the mark is not about identity; mark on B2a too: page content of a regenerated real section |
| C01, C03, C04 | Controls | Clean | Regression |
| C02 | Formatting, lists, tasks, quote, code, link in one page | Clean, all content as listed | See C02a to C02h |
| C02a to C02h | One feature each: characters, headings, bullets, numbers, nested bullets, check boxes, quote and code, link | Clean | The first failing file names the feature |
| C05 | Attachment and picture on the page | Clean, attachment opens | See C05a to C05c |
| C05a, C05b, C05c | Attachment in an outline, attachment on the page, picture on the page | Clean | The failing one names the object and its place |
| C06 | Hybrid (copied pages and a regenerated page) with its own identifiers | Clean | Hybrid identity or copy |
| C07, C08 | Two different notebooks (MSZIP, stored) | Clean, unpack, sections in order | Package identity |
| T01, T02 | Note tags from markdown: one tag; Important, Question, Idea, Highlight, a custom tag, check boxes, a tag inside a line | Real tags with their icons, no number signs in the text | Tag objects |
| D1-S16, D2-S16 | The real tags section imported and exported again (package, section) | The tags are back as OneNote tags | Import or export mapping |
| D1-S17 | Styles round trip | Clean (it was clean) | Regression |

## 13. As built: structure changes, search, and the Recycle Bin in OneNote format (feat/onenote-format-ops)

This closes the first bullet of 10.4. Every change below is an existing command (`page.new`, `page.rename`, `page.delete`, `page.move`, `page.set_level`, `page.make_subpage`, `page.promote_subpage`, `page.collapse_subpages`, `section.new`, `section.group_new`, `section.rename`, `section.move`, `section.delete`, `section.set_color`, `notebook.rename`, `notebook.set_color`, `history.recycle.*`, `search.*`); the session methods branch to the OneNote store when the notebook is stored in OneNote format (`session/structure/onenote_ops.rs`, with the file work in `onenote_ops.rs` and the section writer in `onenote_store.rs`). The "not available in a notebook stored in OneNote format yet" refusal is gone for these. No change was needed in the writer or exporter crates: the engine uses their public API only.

### 13.1 Structure changes

- Pages: add (a section write; the new page is written from its text, so it has a GUID at once), rename (the page is saved with the new title, so the same loss question as any save applies), delete (to the Recycle Bin, 13.3), move (inside the section, or to another: the target file is written first, then the source; the moved page is a byte copy of its object space, `PageSource::Copy`), indent and outdent (`page.set_level`, the make and promote commands).
- Sections and groups: add, rename (the file is renamed and the table of contents entry follows; a taken name gets a number, so no file is overwritten), color (the `.onetoc2` entry), move (the file or the whole group folder moves, and the table of contents of both folders is written), delete (to the Recycle Bin).
- Notebook name and color: `notebook.toml` only. The OneNote files hold neither.
- Untouched pages and sections stay byte for byte: a section file is rewritten only when a page of it changes, and a page nobody edited is a `PageSource::Copy` of its object space. A section that was not part of the change is not read or written. A test asserts this for the other section's file.
- Page level: the reader takes the level from the page's own metadata object, not from the section's page list, so a copied page that changes level gets the `PageLevel` property of its own metadata object changed too (`with_level` in `onenote_store.rs`). Without it the level reads back as the old one.
- Table of contents entries the model does not show (a section the reader skipped, an entry of a program NoteCraft does not know) are kept when the table is written, unless the change dropped them. The table is read back after it is written.
- Page ids are `<notebook>/<section path>/<name>`. A page rename keeps its id. A section rename or move changes the ids below it; the session re-keys the open pages, the selection, and the unsaved text, and the media cache folder is renamed (best effort; a failure only means the pictures are cached again).
- Collapsed subpages are session state. OneNote's files have no property for it that NoteCraft has observed, so a restart shows every page expanded.
- Undo steps since section 23: `edit.undo` and `edit.redo` reverse every one of these changes (23.2). The first version did not; a delete was recoverable from the Recycle Bin only.
- All changes are computed on copies of the tree and the store state, the files are written, and only then does the session take the result, so a failed write leaves the tree as it was.

### 13.2 Crash safety: a deviation from the convert journal

The design (3.6) said to use the conversion journal pattern. The ops do not write a journal. The order of the writes was chosen so that a crash at any point leaves a notebook that opens with every page, and every write goes through craft-atomic (a file is its old content or its new content, never half):

- A file is written before the table of contents names it.
- A copy is written before the original is removed (a page move writes the target section, then the source; a crash between them shows the page twice, never zero times).
- The reader adds a `.one` file the table of contents does not list at the end of the notebook, and turns a table of contents entry whose file is missing into a skipped entry with a warning. So a crash between a file write and the table write loses nothing.
- A delete keeps the item in the Recycle Bin folder before it changes the section file or the table.

The case a journal would cover and this does not is a crash between the two table of contents writes of a move across folders: both tables are consistent on their own, and the section shows in both or neither of two places; the next structure change on either folder repairs it. The conversion keeps its journal because it moves a whole notebook.

### 13.3 Recycle Bin: NoteCraft's own store

OneNote has a recycle bin of its own, but no observed file shows how it is laid out and the writer does not write it, so this PR does not invent it. The NoteCraft Recycle Bin is used (`.notecraft/trash/<time>-<n>/` with `origin.toml` and one item; the pane, restore, delete, empty, and the 60 day purge are unchanged):

- A deleted page is a one page `.one` file (`<title>.one`), made from the page's object space by copy, so nothing is lost on the way to the bin or back. A page without a GUID (not saved yet) is refused with a message: save it first.
- A deleted section is its folder `<name>/<name>.one` with its `_onefiles` folder. A deleted group is its folder, moved whole.
- Restore puts a page back in its old section at its old place (the section shown when that section is gone), a section or group in its old group (the top level when that is gone), through the same writes as a move; the bin entry goes when the write is done.

Cost: OneNote itself will not show these items in its own bin, and a page deleted in OneNote is not in the NoteCraft bin. If a later sample shows OneNote's bin, the store can write it and the commands stay as they are.

### 13.4 Search

The folder scan cannot see pages that are not files, so `notecraft_engine::onenote_search::sync_index` builds the index from the tree in memory: the section and group rows, and for each page its title, level, and plain text (`page_search_text`, the same one the folder index uses). The rows are the ones a folder refresh writes (`sections`, `pages`, `fts_pages`), in `<notebook folder>/.notecraft/index.sqlite`, so `search::search` and every scope, sort, and snippet work unchanged. A hash per page text keeps the full-text row of a page that did not change; a fingerprint of the whole tree makes a search with nothing changed cost no database write. The `search.*` commands sync the OneNote notebooks first. The command line `index` and `search` call `index_notebook`, which for a notebook stored in OneNote format opens it through the store and builds the same index.

The first version did not index attachments, page links, and note tags, so search by tag and the backlinks pane were empty; section 23.3 indexes all three. The search index stores no modified time for these pages, so sorting by modified keeps the tree order.

### 13.5 Page versions

Not built. OneNote keeps page versions as further revisions of the page's object space (and, in some files, as version pages the section marks). The reader decodes the current revision only and does not expose older ones, and the writer writes one revision. Showing versions read-only needs the reader to expose them first, from a file that has some; none of the files used so far is known to. NoteCraft's own page versions (`.notecraft/history/<page id>/`) are kept by the markdown save path, which a OneNote save does not take, so History > Page Versions shows an empty list for a page of a notebook stored in OneNote format. Nothing was invented.

### 13.6 Tests

`crates/notecraft-engine/tests/onenote_structure.rs`: pages added, renamed, indented, moved, deleted, and restored, with the tree read back from the files after each step; the untouched section file is byte equal; sections and groups added, renamed, colored, moved, deleted, and restored; a taken name; a deleted page keeps its text; search in the session and through the command line index. Unit tests: `index/virtual_tree.rs` in storage (the virtual index is searched like a folder index; an unchanged page keeps its text and a removed page loses it).

### 13.7 Not done

- Page versions (13.5) and OneNote's own Recycle Bin (13.3).
- Collapsed subpages across restarts (13.1).
- Attachments, links, and tags in the search index, undo of structure changes, and templates were here and are done in section 23.
- The maintainer's hand check: a notebook changed in NoteCraft (a section moved into a group, a page moved, a section renamed) opened in OneNote (add it to the list in 9.5).

## 14. Third hand check (batch 3) and the fix (fix/onenote-writer-batch3)

Batch 3 (section 12.5) was opened in Microsoft 365 desktop. The attachment fix worked, note tags work, and the one-feature files named the remaining problems. Facts from the maintainer's own files are marked "(observed)" and are structure only; nothing from them is committed.

### 14.1 Results

| File | Result |
|---|---|
| B1, C01, C02a to C02d, C02f, C02g, C03, C05a to C05c, T01, T02, D1-S17 | Open cleanly. Tags in T01 and T02 work. The attachment fix (12.2) worked |
| C02e (nested bullets) | Opens, but every bullet shows at one level: the nesting is lost |
| C02h (link), C02 (contains the link) | Error, will not open |
| B2a, B2b, C04, C05, C06, C07 (first section), C08 (alpha section), D1-S16 | Red exclamation mark on the section tab, content displays. File > Info > View Sync Status says "Incomplete sync", with one entry per affected page: "OneNote can't sync this page. To prevent data loss, please copy your notes to a new page, and then delete the current page" (error code 0xE000020C) |

Two facts from the marks. B2a (new identifiers) and B2b (identifiers of the source) both have the mark, so shared identifiers between files (12.1) are not the cause. And the error is per page, raised when OneNote syncs or loads the page; it is not a parse error of the file. C04 and C08 had no mark in batch 2.

### 14.2 Causes

| Problem | Evidence | Cause | Confidence |
|---|---|---|---|
| Link refused | The sample with links shows the layout (observed): the field code (U+FDDF, `HYPERLINK`, a space, the target in double quotes, closing quote included) is a run of its own, with Hidden, Hyperlink, and HyperlinkProtected. The display text follows in runs with Hyperlink and HyperlinkProtected and no Hidden. A pasted address with no field code has Hyperlink alone. The writer put the field code and the display text in one run, with Hyperlink only | The run layout. A visible field code with a link flag and no hidden run is a layout OneNote's own files never have | The observed layout is certain; that this is what OneNote refuses is probable (the batch 4 files F1 and F2 check it) |
| Nested bullets flat | In the only sample with nesting, every outline element has OutlineElementChildLevel 1 (423 of 425 values; the two others are on outlines of list items), whatever its depth. The writer wrote the depth (0 for a top level paragraph, 1, 2, 3 for list levels), and nothing on the outline, which MUST have it ([MS-ONE] 2.2.20, 2.3.8: the relative indentation of the children, at least 1). Also (observed) no list item has child elements: of 64 elements with a list node, none has children; 46 elements with children are text paragraphs | Missing and wrong child levels. Which of the two, or whether the list item with children is the problem, is not known | Plausible. F3 (levels fixed) and F4 (list items as leaves, nested ones under an element of their own) separate the two |
| Red mark | See 14.3 | A page node without an entity identifier of its own: probable, not proven | See 14.3 |

### 14.3 The red mark

What was compared:

- C04 of batch 2 and of batch 3 differ in one object only (the section name, which batch 3 renamed) and in the identifiers. The page objects have the same properties, so nothing the batch 2 fix added to page content (LastModifiedTime, LanguageID, tag properties, list fonts, the attachment properties) can explain a mark that appeared on C04 between the batches.
- B1 (pages copied byte for byte, our store layer) has no mark; B2a (the same section regenerated) has. So the store layer, the section metadata, the page series, and the table of contents are not the cause, and the page spaces are. B1 and B2a have the same root space property by property (page metadata, page series, section node).
- Property by property, a copied real page and a regenerated page differ in the page node (jcidPageNode) and the content. The page node of every real page has (observed) NotebookManagementEntityGuid (0x1C30), a value different from the one of the page metadata object; both authors (AuthorOriginal, AuthorMostRecent, as object references); the text direction (EditRootRTL, false); and the margin origin (1.0 and 0.4 in the observed pages). The writer wrote none of these (12.4 listed them as not added blind).
- The marks sit on files with more than one regenerated page (B2a, B2b, C04, C06, C07 and C08 first sections, D1-S16) and on C05, a single page. Files with one regenerated page (C01, C02a to C02g, C03, C05a to C05c, T01, T02) have none. B1, which copies the real pages, has none.

Hypothesis, the most likely one: OneNote identifies a page for sync by the entity identifier of the page node. Our pages had none, so every page we wrote had the same (empty) identity, and a section with two or more such pages, or a page that OneNote already knows from a file it opened earlier, makes the sync refuse the page. This explains why copied real pages are clean (they have the value), why B2a with new section and page identifiers has the mark (the identifiers it changed are the ones of the page metadata, not of the page node), and why the batch 2 files that were clean could turn into marked ones in batch 3 without a change of their pages (OneNote remembers the empty identity of the pages it saw before). It does not explain C01 with certainty: C01 is also a page with an empty identity and has no mark. C05 is single and marked; its mark may have another cause (14.6, R7 and R8).

This is not proven. The batch 4 files isolate it in pairs (14.6): the same pages with and without the page node values.

### 14.4 What changed

Writer (`notecraft-onenote`):
- `WriteOptions::page_detail` (`PageDetail`): `Basic` (what batches 1 to 3 wrote), `Identity` (adds NotebookManagementEntityGuid to the page node), and `Full` (the default; adds both authors as references to the page's author object, EditRootRTL false, and the margin origin 1.0 and 0.4). The node's identifier is derived from the identifier of the page metadata object (a hash of it), so a page written again keeps it and two pages never share it.
- Links: the field code is a run of its own (Hidden, Hyperlink, HyperlinkProtected) that ends with the closing quote; the display text follows in runs with Hyperlink and HyperlinkProtected. The reader drops the field code run when it stood alone (it is not text), so reading a written link gives the display run with the target on it.
- Child levels: every outline is written with OutlineElementChildLevel (`Outline::child_level`, `None` means 1, the reader maps 1 to `None`), and the export writes 1 on every element instead of the depth.

Export (`notecraft-onenote-export`): the element child level is 1 everywhere. The nesting of a markdown list is the tree (a list item with its nested items as children), as before.

### 14.5 Tests

`crates/notecraft-engine/tests/onenote_links_nesting.rs` (synthetic): a link writes a hidden field code run and a display run with the observed flags, the field code ends with the closing quote and the display text follows it in the bytes, the run count and run ends are right, reading gives the display run with the target, and the import writes the markdown link again; a nested list has child level 1 on the outline and on every element, reads back as nested elements with their list items, and imports as indentation (three levels); every page node has its own identifier, both authors, and the text direction at `Full`, only the identifier at `Identity`, none at `Basic`, and the identifiers of pages are different. The reader unit test in `observed/links.rs` still covers the field code split. The golden file `tests/golden/tiny.one` and the `writer_golden` test were blessed because the page node and the outline gained properties.

### 14.6 Not changed, and batch 4

- A page node context (the page manifest of a real page has a context reference, and its revision manifest declares the context) is not written. B1 has the reference and no declaration and is clean, so it is not needed to open or to sync a copied page; if the page node values do not remove the mark, it is the next suspect.
- Other page node values of the real pages (four unlisted margin values of 0.5 and 0.25, the author's initials) are not written; they are not described by the specification.
- One revision per page space (section 11.3) is unchanged. The real section files the maintainer checked have more than one revision in some page spaces; B1 shows OneNote accepts one.

Batch 4 (`NOTECRAFT_WRITER_OUT=<folder> NOTECRAFT_ONENOTE_SAMPLES=<samples> cargo test -p notecraft-engine --test onenote_write_out -- --ignored`) has 15 files, each in one of three groups.

| File | What it isolates | Pass | Reading |
|---|---|---|---|
| F1 | The link layout: two lines with web links | Opens, the words are links | Error: the layout is not what OneNote refuses, look at the field code text |
| F2 | The old C02 (formatting, lists, tasks, quote, link) | Opens | Error with F1 clean: a combination |
| F3 | Nested bullets with the child levels fixed, three levels | Three levels visible | Flat: see F4 |
| F4 | The same text with list items as leaves and the nested ones in an element of their own | Three levels visible | Flat as well: the levels are not the cause |
| R1, R2, R3 | Four pages with subpages: full page node values, old way, identifier only | R1 clean | R1 clean and R2 marked: the page node values. R3 clean: the identifier alone |
| R4, R5 | Two plain pages: full, old way | R4 clean | R4 clean and R5 marked: more than one page, not subpages |
| R6 | The real tags section regenerated with the full page node | Clean | Marked: content of real pages |
| R7, R8 | A page with text, an attachment, and a picture on the page: full, old way | R7 clean | R7 marked, R8 marked: a second cause in the combination (the one-object files C05a to C05c were clean) |
| K1, K2, K3 | Controls: copied real pages, one page, the styles package | Clean | Regression |

Open each group after closing the previous section, and read File > Info > View Sync Status for each file: it names the page that cannot sync.

## 15. Fourth hand check (batch 4) and the link review (fix/onenote-writer-batch4)

Batch 4 (section 14.6) was opened in Microsoft 365 desktop. The page node detail is confirmed as the cause of the sync mark, nesting is fixed, and links are still flagged. No file or content of the maintainer's samples is recorded here.

### 15.1 Results

| File | Result |
|---|---|
| F3, F4 (nested bullets) | Three levels visible: nesting fixed (the relative child level on every outline and element, 14.4) |
| K1, K2, K3 (controls) | Clean |
| R1 (subpages, full), R4 (two pages, full), R7, R8 (attachment and picture, full and basic) | Clean |
| R2 (basic), R3 (identity only), R5 (two pages, basic) | Red mark, "OneNote can't sync this page" (error code 0xE000020C) |
| R6 (the real tags section regenerated, full) | Red mark, probably a duplicate page collision, see 15.2 |
| F1-link (two links), F2 (formatting, lists, and a link) | The pages open, but OneNote flags them (a content warning) |

### 15.2 Causes

- Sync mark: confirmed. The full page node detail (14.4) is needed, and the entity identifier alone (R3) is not enough. R1 and R4 (Full) are clean and R2, R3, R5 (Basic or Identity) are marked, so some of the observed properties beyond the identifier (the authors, the text direction, the margin origin) are required by the sync. `Full` is the default, so the app writes it. The files R7 and R8 are clean in both modes: the second cause suspected in 14.6 for the attachment page does not exist.
- R6: the real section regenerated with the full page node was marked. It was open at the same time as K1, a copy of the same section with the same page identifiers, so it is most probably a collision of two sections that have the same pages, not a writer fault. Unconfirmed: open R6 alone, with K1 closed and never opened, to settle it.
- Links: the pages open but OneNote flags them. Every other feature of F2 passed alone in batch 3 (C02a to C02g), so the link is the trigger. Section 15.3 is the review.

### 15.3 The link review

What was checked against [MS-ONE] and the structure recorded in docs/onenote-import.md 13.4:

| Item | Finding |
|---|---|
| Property ids and types | Hyperlink 0x1E14, Hidden 0x1E16, HyperlinkProtected 0x1E19 are bool properties; TextRunIndex 0x1E12 is length-prefixed data (an array of 4 byte values); TextRunFormatting 0x1E13 is an array of object ids. The writer emits each with the type the table of [MS-ONE] 2.1.12 gives (the type is in bits 26 to 30 of the id, a bool carries its value in bit 31). Correct |
| Run ends | N runs write N-1 ends and N formatting objects. An end is the count of UTF-16 code units before the run's end, summed over the runs, so a character outside the basic plane counts 2 and U+FDDF counts 1. The text goes in RichEditTextUnicode as UTF-16 whenever the paragraph holds the field mark (it is not ASCII). The ends are never past the text length, and the last run runs to the end of the text. Correct; the existing test checks the byte length (3 ends, 12 bytes, 4 formatting objects) |
| Field code string | U+FDDF, `HYPERLINK`, one space, a double quote, the target, a double quote. The closing quote ends the run; no terminating character is recorded in the observed layout (13.4), and none is written. A target holding a double quote or a control character has those removed (the quote would end the target). Correct as recorded |
| Required properties | The run flags Hidden, Hyperlink, and HyperlinkProtected are set on the field code run and Hyperlink and HyperlinkProtected on the display runs, as observed. Nothing in the specification marks another property as required for a run. The page node detail is Full. No missing property found |
| Property order | The character formatting writer listed Hidden (0x1E16) before Hyperlink (0x1E14), and, for the rarely used flags, MathFormatting (0x3401) and TextRunIsEmbeddedObject (0x1E22) before LanguageID (0x1C3B) and Charset (0x1D01). The properties of the formatting that passed alone in batch 3 (bold, italic, underline, strikethrough, super and subscript, font, size, colors, language) were written in ascending id order; a link is the first ordinary feature that put two out of order. The specification text that was read does not say the order is required, so this is a difference from the order of the files that opened clean, not a proven rule. It is the one verifiable difference in the formatting objects of a link |

The review therefore found one candidate. It is not shown to be the cause: the layout (13.4) is observed, and the arithmetic is right. Batch 5 (15.4) tests it against the old order and takes each flag away in turn.

### 15.4 What changed

Writer (`notecraft-onenote`): `WriteOptions::link_layout` (`LinkLayout`): `Observed` (the default), `Legacy` (the batch 3 and 4 property order), `NoProtected` (no HyperlinkProtected), and `NoHidden` (the field code run without Hidden). The character formatting properties (`char_props`) are now written in ascending id order except under `Legacy`. The golden file did not change. The variants other than `Observed` exist for the hand check files only.

Tests (`crates/notecraft-engine/tests/onenote_links_nesting.rs`): the default is `Observed` and `Full`; the link formatting lists Hyperlink, Hidden, HyperlinkProtected in that order; `Legacy` keeps Hidden first; `NoProtected` and `NoHidden` take one flag away.

### 15.5 Batch 5

`NOTECRAFT_WRITER_OUT=<folder> cargo test -p notecraft-engine --test onenote_write_out write_batch5 -- --ignored` writes 11 synthetic files (no samples folder is needed), one page each, each with its own section name and page title. The maintainer's checklist is written next to them.

| File | Layout | What it isolates |
|---|---|---|
| L1 | Legacy order, link alone | Is the old layout flagged when the paragraph is only the link |
| L5 | Legacy order, link mid-paragraph | Text around the link (L1 against L5) |
| L6 | Legacy order, two links in two paragraphs | A second link (L5 against L6) |
| L8 | Fixed order, link alone | The fix; pair of L1 |
| L7 | Fixed order, link mid-paragraph | The fix, what the app writes; pair of L5 |
| L3 | Fixed order, no HyperlinkProtected | Whether HyperlinkProtected is what OneNote objects to |
| L4 | Fixed order, field code run without Hidden | Whether Hidden is |
| L2 | A pasted address, Hyperlink only, no field code | Whether the field code form itself is refused |
| C1, C2 | Plain page, the nested bullets of F3 | Controls: must be clean |
| U1 | Accented and Chinese text and a dash, no link | Whether the UTF-16 text path is the trigger and not the link |

Reading: L1, L5, L6 flagged and L7, L8 clean confirms the order. L7 and L8 flagged: L3 clean means HyperlinkProtected, L4 clean means Hidden, L2 clean means the field code form. U1 flagged means the text property (a null terminator after UTF-16 text is the next thing to try; the specification describes the text as null-terminated and the writer writes none).

## 16. Fifth hand check (batch 5): the cause is non-ASCII text, not the link

### 16.1 Results

- Open: C1 (plain page), C2 (nested bullets), L2 (a pasted address, Hyperlink only, all ASCII).
- "OneNote cannot open this page because there is a problem with the contents": L1, L3, L4, L5, L6, L7, L8 (every link with a field code, in every property order and flag variant) and U1 (accented and Chinese text, no link).
- No sync marks on any file. The page node detail of section 15 holds.

### 16.2 Cause

U1 fails with no link, and L2 opens with a link, so the link layout is not the trigger. What every failing file shares is text that is not all ASCII: the field code starts with U+FDDF, so every field-code link is written to `RichEditTextUnicode`, and so is U1. The writer wrote that value without a terminator. [MS-ONE] 2.2.9 defines it as a WzInAtom, a null-terminated UTF-16 string, and every `RichEditTextUnicode` value in the maintainer's samples (observed) ends with one U+0000 outside the run index. The attachment text of 12.2 already carried one terminator and opened.

### 16.3 What changed

- `RichEditTextUnicode` is written with one U+0000 terminator (write/emit.rs). The run index still counts only the text. The reader already stops at the first U+0000.
- New test `unicode_text_is_null_terminated` in `crates/notecraft-engine/tests/onenote_links_nesting.rs`: the value ends with the terminator, and the text reads back without it.
- The property order fix of 15.3 stays: it is harmless and matches the observed files.

### 16.4 Batch 6

Six files from the batch 5 generator with the fix, prefixed `B6-`: U1 (must open now), L8, L7, L6 (links), L2 and C1 (controls). Pass: all open with no error and no mark, and links are clickable. Kept out of the repo like the earlier batches.

### 16.5 Batch 6 results

All six files open in OneNote with no error and no sync mark: U1 (non-ASCII text), L8, L7, L6 (links alone, mid-paragraph, two links; clickable), L2 and C1. The null terminator was the cause; links and non-ASCII text are confirmed.

## 17. Ink (feat/onenote-write-ink)

This section says what the writer now writes for ink, what the pen look decoding rests on, and what the seventh hand check (batch 7) asks of OneNote. Everything marked (observed) is structure from the maintainer's own pen and ink samples; no text, names, paths, or identifiers of those files are recorded. Nothing here has been opened in OneNote yet: the objects below follow what OneNote itself wrote, and batch 7 is the proof.

### 17.1 The pen look (observed)

The earlier reading (docs/onenote-import.md 13.2) found no pen properties because it read the active revision of every page. The pen sample's red, green, and blue pen strokes (and its highlighter stroke) are only in the older revisions of its first page; the active revision of that page keeps default pen strokes only. Reading every revision of every page (`cargo xtask onenote-dump <file> --all-bytes --revision N`) and comparing the attribute objects (JCID 0x00120048) gave the differential:

| Pen in the sample | 0x340C width | 0x340D height | 0x340F color (COLORREF) | 0x3411 | 0x3412 | 0x3413 | 0x3414 | Streams |
|---|---|---|---|---|---|---|---|---|
| Default (every ink sample) | 100 | 100 | absent | absent | absent | absent | absent | 3 (x, y, pressure) |
| Red, thin | 25 | 25 | 0x002512E7 | absent | absent | absent | absent | 3 |
| Blue, medium | 50 | 50 | 0x008B4F00 | absent | absent | absent | absent | 3 |
| Green, thick | 350 | 350 | 0x003A8C00 | absent | absent | absent | absent | 3 |
| Yellow highlighter | 500 | 70 | 0x0000FCFF | true | 1 | 9 | 0x7F | 2 (x, y) |

- Width and height are floats in hundredths of a millimeter (the unit of the point values); OneNote stores a few low bits of noise (100 as 100.00002). The red, blue, and green rows match the maintainer's description of the pens (red thin, blue medium, green thick), which is what ties the colors to the properties.
- The color is a COLORREF (red in the low byte): 0x002512E7 is red 231, green 18, blue 37.
- The four highlighter-only properties are, by their values, the highlighter flag, the pen tip (1 is a rectangle), the raster operation (9, the mask pen operation of [MS-ISF]), and the transparency (0 opaque to 255 clear, here half). The ids 0x3411 to 0x3414 and their names are NoteCraft's reading of those values; one pen of each kind was seen, so a pencil, an eraser, or a textured pen is not covered.
- The stroke objects of all pens carry the same property set; the pen is only in the attribute object. Strokes with equal attribute values share one object.
- Only one transparency value (on the highlighter) and no pen with a color and transparency together was seen.
- Not found: any property for pen texture. The Draw tab of the sample had none to pick.

The reader now fills `InkStroke::pen` (`tree::InkPen`: color, width, height, highlighter, tip, raster operation, transparency; width and height of exactly 100 read as absent, which is the default pen). The import maps color, width (1 mm is 3.78 page units), and the highlighter (alpha is 255 minus the transparency) into the canvas block.

### 17.2 What is written

`write_section` writes `PageContent::Ink` from the reader's tree, and `notecraft-onenote-export` writes NoteCraft's own strokes (`ExportPage::ink`, built by the engine from the canvas block). The object shape follows the pen and ink samples exactly (the property sets are the same sets, listed by id):

| Object | JCID | Properties |
|---|---|---|
| Ink container, one per stroke, a child of the page node in drawing order | 0x00060014 | 0x1C14, 0x1C15 (offsets, zero), 0x1D4E (1), 0x1D7A (modified time), 0x3415 (object id of the stroke list) |
| Stroke list | 0x0002003B | 0x3416 (the stroke id) |
| Stroke | 0x00020047 | 0x3409 (attribute object), 0x340B (point blob), 0x3419 (number on the page, from 1), 0x341A (GUID), 0x341B (0x0409), 0x341C (0), 0x341D (8 bytes, FILETIME), 0x3610 (0) |
| Pen attributes, one per distinct pen and stream layout | 0x00120048 | 0x340A (descriptors of the value streams), 0x340C, 0x340D, then 0x340F for a colored pen, and for a highlighter 0x3411, 0x3412, 0x3413, 0x3414 |
| Ink summary, one per page with ink | 0x00020054 | 0x35D8 (20 zero bytes), 0x3654 (stroke count) |
| Page node (jcidPageNode), added when the page has ink | | 0x1D5C and 0x3653 (stroke count), 0x1D5D (one zero byte), 0x35D7 (the summary object) |

- Properties of every ink object are written in ascending id order (the lesson of the earlier hand checks). OneNote's own files list some of them in another order (the pen color before the width); the reader does not care, and the order of the files that opened cleanly is not a rule we know.
- The point blob and the 32 byte descriptors are the observed layout: a count (twice the number of values), then one stream per value kind, the first value absolute and the rest deltas, sign in the lowest bit, all as LEB128; the descriptors carry the ISF packet property GUIDs for x, y, and pressure ([MS-ISF]). A stroke with any pressure gets the pressure stream (a point without pressure is written at the maximum); a stroke with none has two streams, as the highlighter has.
- A group of several strokes is written as one container per stroke (as OneNote does), so reading the file gives groups of one stroke. The container carries no bounding box floats (the plain ink containers of the default pen in the samples have none; the colored pen containers have eight: 0x349E to 0x34A5, a box and the same box grown by a constant margin). If OneNote shows ink without a box wrongly, adding them is the next step.
- A stroke with no points, or more than 20,000 strokes on a page, is not written and is a `Dropped` line of the write report ("N ink strokes could not be written").
- A regenerated page of a hybrid write that still has the old ink objects (`reattach_foreign`) now also carries the page counters and the summary object with them.

NoteCraft strokes: the engine converts the strokes of a page's canvas block (page units, 1/96 inch) to hundredths of a millimeter (2540 per 96), pressure 0 to 1 to 0 to 32767, the stroke width to the pen width and height (100 is the default and is written without them), the color to the pen color (NoteCraft's default black is the default pen), a highlighter to the highlighter pen (no pressure stream; a color alpha becomes the transparency), and a textured pen (pencil, rainbow, and the like) to its plain color, counted in the report as "Ink textures written as plain pens". Positions are written as they are, with no offset: the import mapping uses no offset either.

### 17.3 The ink OneNote converted to shapes: not written


Update: shapes are now decoded and written, see section 18. The paragraph above is the state before feat/onenote-write-shapes.
Shapes (lines, rectangles, ovals, triangles, diamonds) are ink containers with a kind (0x1D4F, 11 or 12), a float array of geometry (0x1DAC or 0x1DAA, 16 to 88 bytes whose layout is not known), and a container variant (0x1D4E, 2 to 4). The shape color, line weight, fill, and rotation were not found (the attribute object of a shape stroke has only the default pen size). Without the geometry and the style the writer cannot make a shape OneNote would draw or edit as one, so it does not write shape objects. A shape the reader meets is read as its outline stroke (a closed polyline for a rectangle, about 50 points for an oval), and the writer writes that as plain ink; NoteCraft's own shapes (the `shapes` list of the canvas block) are not exported yet and are not reported either (a gap for the next sample with the geometry). The reverse mapping row of section 1.8 for shapes stands.

### 17.4 Drawing in a notebook stored in OneNote format

The block of 7.2a (item 5) stays: the Draw tab tools stay disabled there and nothing here changes that. Could it be unblocked once batch 7 passes? Mostly yes. What remains:

1. The store layer (`onenote_store.rs`) writes a changed page through `export_page` with no ink and relies on `reattach_foreign` to keep the ink OneNote already has. To let the user draw, it must pass the canvas strokes as `ExportPage::ink` (the engine function exists) and tell the hybrid write not to re-attach the old ink containers, or every old stroke would be written twice. That is one new option on `reattach_foreign` and a flag on `PageSource::Regenerate`.
2. Erasing: a stroke the user erases must be absent from the new page. With the ink in the tree and no re-attaching, that is automatic; the batch 7 files do not check the erase of a stroke OneNote drew, only that OneNote can erase ours.
3. The `0x1D5C` counters of a page that was drawn on in OneNote and then edited in NoteCraft are written again from the strokes, which matches the pages the samples show before any erase.
4. Round trip of a page drawn in OneNote: the strokes read back equal (private samples test), so nothing OneNote drew is lost except the shape objects of 17.3, which would become plain strokes the first time the page is saved. That needs a warning on the first save of such a page, like the other lossy cases of 3.9.

It should be unblocked only after the hand check says I1, I3, I5, I7, and I8 pass, and I4 (a page OneNote drew, read and written again) does too.

### 17.5 Tests

- `crates/notecraft-onenote/tests/writer_ink.rs`: synthetic strokes (default, red, a highlighter without pressure, a one-point stroke) round trip with their pens; ink beside text keeps the content order; a stroke with no points is a note and not written; strokes of one pen share an attribute object; every ink object lists its properties in ascending id order; the page has the counters and the summary, and a page without ink has none of them; determinism; strict check clean (no reader warning of any kind).
- `observed/ink.rs`: `encode` is the inverse of `decode`.
- `crates/notecraft-engine/src/onenote_export.rs`: a page with a pen, a highlighter, and a default stroke exports, reads back in the expected units and pens.
- `crates/notecraft-onenote-import/tests/map.rs`: pen color, width, and the highlighter reach the canvas block.
- `crates/notecraft-engine/tests/onenote_write_out.rs`: the synthetic files of batch 7 are strict clean and read back with their strokes (in every run); the same generator writes the hand check files.
- Opt-in: the private samples test now compares the strokes of every ink sample before and after a rewrite (16 samples pass).

### 17.6 Batch 7

`NOTECRAFT_WRITER_OUT=<folder> [NOTECRAFT_ONENOTE_SAMPLES=<samples>] cargo test -p notecraft-engine --test onenote_write_out write_batch7 -- --ignored` writes ten files and a checklist; I4 and I4b need the samples folder. Each file has its own section name and page titles, so the identifiers differ from every earlier batch. Close batches 5 and 6 first.

| File | What it isolates | Pass | Reading |
|---|---|---|---|
| I9 | A plain text page | Opens as in batch 6 | The setup is wrong: close the earlier batches |
| I1 | One straight default-pen stroke, nothing else | The stroke shows, can be selected, erased, moved | Fails: the stroke objects or the page counters are wrong (everything else builds on this) |
| I2 | Five curved strokes with pressure | The width swells along each stroke | I1 passes and this fails: the pressure stream or many strokes on one page |
| I3 | Ink beside and below two paragraphs of text | Text and ink both there, in place | Fails alone: ink next to an outline (child order of the page node) |
| I5 | Red, green, blue strokes of the same width | The three colors | Fails with I1 passing: the pen color property |
| I6 | Black strokes of 0.25, 0.5, 1, and 3.5 mm | Four widths | Fails with I5 passing: the pen width and height |
| I7 | Yellow highlighter across a line of text | Translucent, flat, wide, text readable through it | Fails alone: the highlighter properties (flag, tip, raster operation, transparency) |
| I8 | Two pages with ink and a third without | Each page has its own ink | Fails alone: page counters or summary per page |
| I4 | A real ink page read and written again (identifiers new) | The strokes as in the original, same pens | Fails with I1 passing: something in real files that synthetic strokes lack (a stroke OneNote edited, converted, or erased) |
| I4b | A real page with ink over text and in a table, written again | Ink and the other content | Fails with I4 passing: ink among other content of a real page |

### 17.7 Not done

- Shapes (written since section 18) and the bounding box floats of colored pen containers (17.2).
- Ink in a notebook stored in OneNote format (17.4).
- Acceptance in OneNote is unverified until the batch 7 results are recorded here.
- Pen tip codes other than 1, pen textures (if OneNote has any), and the eraser are not decoded.

### 17.8 Batch 7 results

All ten files open in OneNote with no error and no sync mark: I1 to I9 including the two regenerated real ink pages (I4, I4b), pen colors (I5), pen widths (I6), the highlighter (I7), and ink on several pages (I8). Ink writing is confirmed. The I7 highlighter renders yellow and translucent but sits below the line of text: the test placed the stroke at a fixed height, not at the text's position. The scale is right (the 85 mm stroke renders at about 320 px at 100% zoom). Whether NoteCraft's own ink and text positions line up after export is a separate check (gaps.md).

## 18. Shapes, page color, rule lines, and ink alignment (feat/onenote-write-shapes)

Sources: the shapes sample, the ink-to-shape sample, the page color and rule lines sample, and the two ink samples (all the maintainer's own, private; structure only, marked (observed)). The decoding is in docs/onenote-import.md 13.3 and 13.5.

### 18.1 Shapes as written

- The reader returns a shape model (`InkShape`: kind, box in hundredths of a millimeter) on the ink group of a shape container. Kinds: line, arrow, rectangle, oval, triangle, diamond, axes.
- The writer writes one container per shape with the properties in ascending id order: 0x1C14, 0x1C15 (zero), the variant 0x1D4E, the kind 0x1D4F, 0x1D7A, the geometry array (0x1DAC for lines, 0x1DAA for closed kinds), 0x3415, and the arrow flag 0x3630 for lines. It then writes the stroke list and the strokes with the observed property sets. A shape with no strokes gets its outline from the model (line 2 points, arrow 2 plus a 3 point head, rectangle 5, triangle 4, diamond 5, oval 51, axes 3). Each stroke counts toward the page ink counters and the summary.
- Pages OneNote drew are re-attached whole (`reattach_foreign`), so shape containers read from a file are written back as read.
- Pen: color and weight come from the pen of the outline strokes. The samples hold only the default pen, so whether OneNote draws a colored shape from the outline pen is the point of SH4.

### 18.2 NoteCraft shapes exported

- Line, arrow, rectangle, ellipse (as oval), triangle, diamond, and the graph axes are gallery kinds and are written as shapes.
- Every other kind (pentagon, stars, and so on) and every turned shape is written as an ink outline (plain strokes in the shape's color and width) and reported ("approximated"). The fill is dropped and reported, because no fill property was found.
- The shape is placed at its page position (page units times half inches per page unit, plus the page origin used for ink).

### 18.3 Page color and rule lines

- Page color (0x1D2A) is written from `notecraft.color` as a COLORREF. That byte order is the one the rest of the format uses, but no sample proves it against a known color; PC1 tests it with pink and light blue.
- Rule lines: the page layout floats, the preset id (0x352D), the line sets (0x352C) with angle, spacing, and per-line entries with color (ARGB), and the count and spacing properties, with exactly the sets of presets 1, 2, and 7 seen in the sample. The page node writes them before the orientation property, in ascending order. A page without color or rules has none of these properties.
- A preset not seen in a sample keeps its id and the tree sets with zeroed extras, and is reported as dropped.
- Export mapping from the page frontmatter: lined with narrow spacing is preset 1; lined with college or default spacing is preset 2; lined with standard or wide spacing is preset 2 (approximate, reported); grid is preset 7 (approximate unless the spacing is large, reported); dotted has no preset (none written, reported). The rule color becomes the line color.

### 18.4 Ink alignment (checked, a mismatch found and fixed)

Test: export a page with a text block and an ink stroke over the first line, then compare the stroke's OneNote coordinates with the text outline's OneNote position, using the same conversions (ink points are hundredths of a millimeter, 2540 per 96 page units; positions are half inches, 48 page units each; the flow origin of the page is (48, 124) page units).

Found: the exporter placed the text outline at a fixed default, and a page with placed containers ignored the container position, so a stroke over the text landed about 0.4 half inches off for flowing text (the outline y was 3.0 half inches where the flow origin gives 2.583) and further off for a placed container.

Fix: `ExportPage::text_origin` is set by the engine (`text_origin`): the canvas position of the first container run when the page has one, else the flow origin (`FLOW_ORIGIN`). The mapper places the text outline there. Tests (`ink_over_flowing_text_lands_on_the_text_outline`, `ink_over_a_placed_container_lands_on_the_text_outline`) check that a stroke drawn over the text lands on the outline origin within rounding. What is not known: whether OneNote insets the text inside its outline. AL1 measures that.

### 18.5 Tests

- `crates/notecraft-onenote/tests/writer_shapes.rs` (7): every kind round trips (box, outline, pen), outline made when the strokes are missing, property order, page counters, page color and presets 1, 2, 7 round trip, no look means none of the properties, an unseen preset keeps its id and is reported.
- `observed/shape.rs` unit tests: encode and decode round trip, rotated, unknown, and negative scale refused, the converted rectangle, outline point counts.
- Opt-in private tests (`NOTECRAFT_ONENOTE_SAMPLES`): the shapes sample decodes all seven kinds with the box on the outline; the ink-to-shape sample yields rectangles only.
- Import: `shapes_become_shape_objects_with_the_pen_of_their_outline`. Engine: the two alignment tests and `shapes_and_the_page_look_are_exported`.
- Batch 8 synthetic files read back strict (`batch8_synthetic_files_are_strict_and_read_back`).

### 18.6 Batch 8

Ten files, each its own section (`write_batch8_for_the_maintainer`, ignored test; the samples variable gives SH5 and SH6).

| File | Isolates |
|---|---|
| SH1 line and arrow | the open shape kind and the arrow flag |
| SH2 closed shapes | rectangle, oval, triangle, diamond geometry |
| SH3 graph | the axes shape |
| SH4 colored shapes | pen color and weight of the outline on a shape |
| SH5 shapes sample regen | real shapes read and written again |
| SH6 ink-to-shape regen | converted rectangles read and written again |
| PC1 page colors | the page color byte order (pink, light blue) |
| RL1 rule lines | presets 1, 2, 7, and preset 2 on a page color |
| AL1 highlighter on text | the offset between the text and the highlighter, flowing text and placed block |
| C1 control | the setup |

Reading the results: SH1 alone fails, the line container; SH2 alone, the closed geometry; SH4 shows no color or weight, the outline pen is not what OneNote uses; SH5 or SH6 fail with SH1 to SH4 passing, something real shapes have and ours lack; PC1 swapped, the bytes are in the wrong order; RL1 without lines, the property set of that preset; AL1 off the same in both pages, the inset of text inside its outline.

### 18.7 Drawing in a notebook stored in OneNote format

Was blocked when this section was written; unblocked on 2026-12-07 (section 19), after batches 7 and 8 confirmed ink and shapes in OneNote. What remains: the hand check of batch 8 (shapes, alignment); the store layer passing canvas strokes and shapes and telling `reattach_foreign` not to keep the old containers (17.4 item 1); the first-save warning for shapes OneNote drew that are not decoded (rotated shapes read as plain strokes); shape color, weight, and fill unobserved in a real OneNote shape.

### 18.8 Not done

- Shape fill, rotation, double headed arrows, and the properties 0x1C46 and 0x1C47 are not written (not observed).
- Preset ids other than 1, 2, and 7 have no observed sets.
- Dotted paper has no preset.

### 18.9 Batch 8 results

All ten files open in OneNote with no error and no sync mark, and the maintainer reports them working: the line and arrow (SH1), the closed shapes (SH2), the axes (SH3), colored and weighted shapes (SH4), the shapes sample and the ink-to-shape sample regenerated (SH5, SH6), page colors (PC1, so 0x1D2A is a COLORREF as read), rule line presets (RL1), the highlighter over a text line (AL1), and the control. Shapes, page color, rule lines, and the ink and text alignment are confirmed.

## 19. Drawing in a notebook stored in OneNote format, and custom tags (feat/onenote-drawing-tags)

The maintainer unblocked drawing in a notebook stored in OneNote format on 2026-12-07, after batches 7 and 8 confirmed ink, shapes, page color, rule lines, and alignment in OneNote. This section says what changed and what batch 9 asks of OneNote. Structure facts from the maintainer's own tags sample are marked (observed); nothing from the sample is recorded beyond ids and sets.

### 19.1 What a save does with ink

- The Draw tab and the drawing commands work in a OneNote-format notebook; the gate (`drawing_blocked` in the command registry, the disabled Draw tab, its tooltip, and `DRAWING_BLOCKED`) is gone.
- The strokes and shapes of a page's canvas block are what the page shows. The store keeps, for each page, the strokes and shapes it had when it was read from its section file or last written (`OneNoteBook::ink_base`, `InkSnapshot`); a page moved in from another section gets its baseline from a re-read of the file.
- On a save of a page, the page's strokes and shapes are compared with that baseline.
  - Equal (ink untouched, for example a text edit): the page is written as before (`PageSource::Regenerate`), so the ink containers OneNote has stay as they are, with every property, also the ones NoteCraft does not know. No ink is passed to the writer.
  - Different (a stroke drawn, erased, or moved, or a shape added, moved, or removed): the page is written with `PageSource::RegenerateNoInk`. The export passes the canvas strokes and shapes (`ExportPage::ink`, `ExportPage::shapes`, section 17.2 and 18.2), and `reattach_foreign_with(old, new, drop_ink = true)` leaves the old ink and shape containers, and the counters and summary that go with them, behind. Other foreign objects (printouts) are still attached. A page erased down to no ink gets none.
  - A page that is not saved at all, or a page of the section that was not edited, stays `PageSource::Copy` (the object space is copied as read, byte for byte after decoding).
- `reattach_foreign` keeps its signature (it calls `reattach_foreign_with(old, new, false)`). `PageSource` has the new variant `RegenerateNoInk`.
- After a successful write the page's baseline is the strokes it now has; an outside change to the section file, or a page reloaded from it, clears the baseline.
- The text outline is placed at the position of the page's first container (`text_origin`, section 18.4) when the page has a canvas block, as the export does.

### 19.2 The warning

A page whose ink is rewritten can contain shapes OneNote cannot keep as shapes: a turned shape, a shape with a fill, and a shape of a kind OneNote's gallery does not have (pentagon, stars, and so on). They are written as ink outlines (a fill is dropped). This is the existing hybrid confirmation (decision 6, section 3.4): the page is not saved yet and the question bar appears; Save anyway is `notebook.onenote_confirm_save`, Keep editing is `notebook.onenote_cancel_save` (stable ids since PR 3.20, no new command). The line the bar shows for these shapes:

> Shapes that OneNote cannot keep as shapes (turned, filled, or of a kind OneNote does not have) will be saved as plain ink outlines or without their fill, and cannot be edited as shapes afterwards (N): <first example, for example "rectangle turned 30 degrees: written as ink">

Ink textures (pencil, rainbow, and the like, which OneNote has no pen for) raise the existing line "Ink textures written as plain pens (N)" the same way. A page whose ink is untouched never asks about ink: its objects are kept. A shape OneNote drew is read back with its kind and box, so it is a shape again on the next save, with no warning.

### 19.3 Custom tags

- The engine passes the session's tag gallery to the export (`collect_with`, `section_export`, `package_export`, `folder_export`, and `WritePlan::tags` for a save), where it was `None` (the built-in gallery) before, so custom tags are no longer written as a plain dot with no colors.
- A custom tag is written as a shared definition (JCID 0x00120043) with the observed set: ActionItemSchemaVersion (0x3473, 0), ActionItemType (0x3463; 30 and up for a custom tag, the place in the default gallery for a default one), NoteTagShape (0x3464), NoteTagPropertyStatus (0x3467), and the label (0x3468) (observed in the tags sample: the default tags have status 15 and a shape, a custom tag with a label and no icon has shape 0 and status 1). The text color (0x3466) and the highlight color (0x3465) are written as COLORREF when the tag has them, with status bits 1 (label), 2 (text color), 4 (highlight), 8 (icon) as the specification says; the sample has no custom tag with colors or an icon, so those two properties and the icon bit are written from the specification and confirmed only by batch 9 (T1, T2).
- Session side: when a notebook is opened from OneNote files, its custom tags join the session's gallery with their icon and colors, so a page written again names them as they were.
- Import side: a custom tag's shape now maps back to a gallery icon (the inverse of the table below); before, every custom tag came back as a dot.

NoteTagShape per gallery icon (the shape numbers of [MS-ONE] 2.3.86). Observed in a real file (the tags sample): To Do 3, Important 13, Question 15, no icon 0.

| Gallery icon | Shape | Gallery icon | Shape |
|---|---:|---|---:|
| checkbox | 3 (observed) | person | 18 |
| star | 13 (observed) | pin | 22 |
| question | 15 (observed) | phone | 109 |
| marker | 0 with a highlight, else 13 | globe | 124 |
| bulb | 21 | key | 27 |
| alert | 17 | flag | 14 |
| film | 122 | book | 132 |
| note | 121 | quote | 123 |
| pencil | 136 | chat | 24 |
| mail | 106 | calendar | 19 |
| callback | 110 | briefcase | 118 |
| heart | 142 | dot | 36 |

Not mapped, or not exact:
- The icon color of a gallery tag (`TagDef::icon_color`): OneNote's definition has no property for it (it draws each icon itself), so it is not written.
- The marker icon has no shape of its own: it is written as shape 0 (no icon) when the tag has a highlight color, which the import reads back as a marker, and as the star (13) otherwise, which the import reads back as a star.
- Every shape other than 0, 3, 13, and 15 is taken from the published list and is not yet seen in a real file; batch 9 T1 shows the icon of each, and a wrong picture is fixed by changing one table entry.
- A OneNote shape with no gallery icon reads back as a dot (reported as an approximated icon).
- The default tags that have two entries in OneNote's own list (the To Do priority tags, the project tags) keep their special shapes; they are default tags and never custom.

### 19.4 Tests

- `crates/notecraft-engine/tests/onenote_drawing.rs`: drawing commands are not refused; strokes and a shape drawn through the commands survive a save and a re-open; an erase and a second save leave one stroke and the shape and fewer ink containers than before (nothing is written twice), and a text-only save keeps the same ink object ids; the untouched second page keeps its object space; a turned rectangle and a star ask before the save with the warning above and are strokes after Save anyway; a custom tag with icon and colors written by the engine is learned by a fresh session, and written again after a text edit.
- `crates/notecraft-onenote/tests/writer_ink.rs`: `regenerating_without_the_old_ink_writes_the_new_strokes_once` (the plain regenerate draws old and new, the no-ink variant only the new).
- `crates/notecraft-engine/tests/onenote_tags_roundtrip.rs`: `every_icon_survives_the_trip_into_an_empty_gallery` (22 icons, with colors, through the writer and the import); the import unit test for a pin.
- `crates/notecraft-engine/tests/onenote_format.rs` and the UI test `the_draw_tab_works_in_onenote_format` replace the two tests that checked the block.
- `crates/notecraft-engine/tests/onenote_write_out9.rs`: the synthetic items of batch 9 are strict clean and read back with the strokes, shapes, and distinct tag shapes.

### 19.5 Decision 7.2a, item 5

Changed by the maintainer on 2026-12-07: see the dated note under 7.2a. Section 3.9's drawing row and section 3.4 step 3 are updated; sections 17.4 and 18.7 keep their text as the record of what was open.

### 19.6 Batch 9

`NOTECRAFT_WRITER_OUT=<folder> [NOTECRAFT_ONENOTE_SAMPLES=<samples>] cargo test -p notecraft-engine --test onenote_write_out9 write_batch9 -- --ignored` writes seven items and a checklist. Close batches 5 to 8 first.

| Item | What it isolates |
|---|---|
| B9-E1 engine drawn notebook (folder) | A markdown notebook converted to OneNote format, then drawn on through the commands: red, blue, and green strokes, a rectangle, a thick red ellipse, an arrow, the green stroke erased, saved twice (page 1); an untouched page (page 2); a turned rectangle and a star saved as ink after the warning (page 3). Ink after a draw and an erase; shapes after a rewrite; no doubled strokes |
| B9-E2 real ink edited (folder, samples) | A real pen page opened in NoteCraft: a stroke and an ellipse added, one old stroke erased. Ink OneNote drew, rewritten by NoteCraft |
| B9-E3 real ink text edit (folder, samples) | A real page with ink in text, a line of text added. Ink kept as it is when untouched |
| B9-T1 custom tag icons | Twenty-two custom tags, one icon each (checkbox and marker left out), each in a font color |
| B9-T2 custom tag colors | Text color only, highlight only, both, neither, and a dot with a text color |
| B9-T3 real tags regenerated (samples) | The real tags sample imported with its gallery and exported again |
| B9-C1 control | One plain text page |

Reading the results: E1 page 1 fails with page 2 passing, the ink objects written after a draw and an erase; a doubled stroke, the old containers were kept; E2 or E3 fail with E1 passing, something real pages have that synthetic ones lack; T1 icons missing, the shape table of 19.3; T2 colors missing, the status bits or the two color properties; T3 alone, something in real tags.

### 19.7 Not done

- Shape fill and rotation as OneNote shapes (no property observed), so a turned or filled shape stays an ink outline.
- A pen eraser or lasso over shapes OneNote drew is the same as over NoteCraft shapes; nothing OneNote-specific was added.
- Custom tag icons other than 3, 13, 15, and 0 are unverified until batch 9 is checked.
- Tags in the search index of a OneNote-format notebook (13.4) are still missing.

### 19.8 Batch 9 results

Every item opens in OneNote with no error and no sync mark, and the maintainer reports all of them working: the notebook drawn and erased through the engine (E1, including its conversion report section), the real pen page edited (E2), the real ink-in-text page with a text edit (E3), the 22 custom tag icons (T1), the tag colors (T2), the real tags sample regenerated (T3), and the control. Drawing in a notebook stored in OneNote format and custom tags are confirmed.

## 20. Batch 10: structure changes opened in OneNote (test/onenote-structure-batch10)

Section 13 built the structure changes (move, rename, indent, add, delete, color) for a notebook stored in OneNote format, and 13.7 listed the hand check as open: a notebook changed in NoteCraft, opened in OneNote. Batch 10 is that check. It does not touch the writer.

### 20.1 What it checks

A notebook "B10 Structure" is made in Markdown with synthetic pages, converted with the real `notebook.convert` command, and then changed with the real commands, by stable id:

| Step | Command | Arguments |
|---|---|---|
| Convert | `notebook.convert` | `to = onenote`, then again with `yes` |
| Move section Beta into Group One | `section.move` | `id`, `parent` |
| Move page "Alpha Parent" (with its subpage) to Gamma | `page.move` | `id`, `section` |
| Rename Gamma | `section.rename` | `id`, `name = Gamma Renamed` |
| Rename a page | `page.rename` | `id`, `name` |
| Indent a page to subpage level | `page.set_level` | `id`, `level = 1` |
| Add section Epsilon and a page | `section.new`, `page.new` | `name`; `section`, `title` |
| Delete a page (to the NoteCraft Recycle Bin) | `page.delete` | `id` |
| Change a section color | `section.set_color` | `id`, `color` |

Before the conversion, the page "Alpha Ink" gets two strokes and a rectangle through `ink.add_stroke` and `shape.insert`, so a page with ink goes through every step. The generator asserts after steps 1 and 5 to 7 that a notebook reopened from the files shows what the session shows, and at the end that the tree is the expected one.

The copies written for OneNote hold the `.one` files, the `Open Notebook.onetoc2` files, and the group folder. The `.notecraft` folder (index, Recycle Bin) and `notebook.toml` are left out: OneNote ignores them. `B10-before-notebook` is the notebook right after the conversion; `B10-structure-notebook` is the result. `CHECKLIST.txt` lists the expected structure (section order, group membership, page order and levels, titles, colors) and asks for red marks, missing or duplicated items, and wrong order.

Expected result, top level in order: Alpha (purple, "Alpha Plain" and the subpage "Alpha Ink"), Gamma Renamed ("Alpha Parent" and its subpage "Alpha Child"), Conversion report, Epsilon ("Untitled Page" and "Epsilon One"), then the group Group One with Delta ("Delta One") and Beta ("Beta One", "Beta Two Renamed"). "Gamma One" is in the Recycle Bin.

### 20.2 Generator command

`NOTECRAFT_WRITER_OUT=<folder> cargo test -p notecraft-engine --test onenote_write_out10 -- --ignored` (the test is `#[ignore]` and does nothing without the variable). It writes `B10-before-notebook` and `B10-structure-notebook` into the folder. It needs no samples. The maintainer's `CHECKLIST.txt` is written by hand next to them and the folder is zipped as `writer-batch10.zip`.

### 20.3 Found while making it

- A section made at the top level of a notebook that has a section group was appended after the group in memory and in the table of contents, but the reader lists a folder's sections before its groups (it keeps the two lists apart), so a reopen showed the new section before the group. Fixed in `onenote_create_node`: a new section is inserted before the first group, so memory, the table of contents, and a reopen agree. Test: `a_new_section_goes_before_the_groups_so_a_reopen_agrees` in `onenote_structure.rs`.
- The conversion puts the "Conversion report" section before the groups for the same reason, so a group listed last in `notebook.toml` is last, and sections and groups cannot be interleaved in a notebook stored in OneNote format. Not changed.
- A new section starts with one "Untitled Page" (as in OneNote), so "Epsilon" has two pages after `page.new`.
- No other command failed on a notebook in OneNote format.

### 20.4 Pending, "maintainer, manual"

- The format switch with an edit made in OneNote (6.6 item 6).
- Saving in NoteCraft while the section is open in OneNote (6.6 item 7).
- The OneNote result for batch 10 (this section).

### 20.5 Batch 10 results

Both batch 10 notebooks open in OneNote desktop with all pages, and the maintainer reports them working: `B10-before-notebook` (the notebook right after the conversion) and `B10-structure-notebook` (after the structure commands). Structure changes in a notebook stored in OneNote format are confirmed.

The maintainer also made a notebook in NoteCraft, converted it to OneNote format with `notebook.convert`, and opened it in OneNote. It worked, apart from one thing: OneNote showed a ".notecraft" section group (section 21). That counts as the first part of the format switch check (6.6 item 6). Editing the notebook in OneNote and reopening it in NoteCraft is still pending.

## 21. NoteCraft's data outside the notebook folder (fix/onenote-sidecar-outside)

Decision of the maintainer, 2026-12-07. The question 7.2 item 2 and the open question 8 of 1.5 ("does OneNote open a notebook folder that contains a `.notecraft` folder") are answered, and the answer is no.

### 21.1 The bug

A notebook stored in OneNote format kept NoteCraft's `.notecraft/` folder inside the notebook folder: `notebook.toml`, `index.sqlite`, `history/` (page copies, and `history/convert/markdown-<n>/`, the Markdown files kept aside by the conversion), `media/`, `trash/`, and the conversion journal. Confirmed in OneNote desktop:

- OneNote treats `.notecraft` as a section group: the root `Open Notebook.onetoc2` listed ".notecraft".
- OneNote wrote an `Open Notebook.onetoc2` into `.notecraft` and into every subfolder of it.
- The person saw a ".notecraft" section group in OneNote.

Section 3.10 had named this as the fallback to build if the hand check showed a complaint. It did.

### 21.2 The decision

For a notebook stored in OneNote format, NoteCraft's own data lives outside the notebook folder, in NoteCraft's per-user data folder, keyed by a stable notebook id. One small file stays in the notebook folder, because OneNote ignores loose files that are not `.one`. A notebook stored in Markdown format keeps `.notecraft/` as before (docs/markdown.md section 2).

| | Markdown format | OneNote format |
|---|---|---|
| In the notebook folder | `.notecraft/` (settings, index, history, trash) | `notecraft.toml` only |
| Format marker | `.notecraft/notebook.toml` | `notecraft.toml` at the notebook root |
| NoteCraft's data | in `.notecraft/` | `<data>/onenote-notebooks/<uuid>/` |

The marker, `notecraft.toml`, is a loose file at the notebook root:

```
storage = "onenote"
format = 2
uuid = "<lowercase hyphenated uuid>"
```

Its uuid names the data folder (the "sidecar"). The name is not a folder, not a dot name, and not `.one` or `.onetoc2`, so OneNote does not show it. `format = 2` keeps the rule that an older NoteCraft must not open a notebook in a newer format as if it were empty. A marker whose uuid is not a lowercase hyphenated uuid is ignored, so a damaged or hostile marker cannot point outside the data folder.

`<data>` is the platform data folder from craft-settings (`paths::data_dir("notecraft")`, which uses the `dirs` crate the shared library already depends on; no new crate):

| OS | Data folder |
|---|---|
| Linux | `~/.local/share/notecraft/onenote-notebooks/<uuid>/` (`$XDG_DATA_HOME` when set) |
| macOS | `~/Library/Application Support/notecraft/onenote-notebooks/<uuid>/` |
| Windows | `%LOCALAPPDATA%\notecraft\onenote-notebooks\<uuid>\` |

The environment variable `NOTECRAFT_DATA_DIR` replaces `<data>` (used by the tests and by `cargo xtask ci`). With no data folder at all (no home folder), the system temp folder is used, so NoteCraft's data still stays out of the notebook.

The sidecar holds: `notebook.toml` (name, color, id; format and storage keys), `location.toml` (the notebook folder it belongs to), `index.sqlite` (search, rebuildable), `history/` (`history/sections/` section file copies, `history/<key>/` page versions, `history/convert/` the kept-aside files of a conversion), `media/` (the media cache), `trash/` (the NoteCraft Recycle Bin of section 13.3), and anything else `.notecraft` held for such a notebook.

### 21.3 One resolver

Storage is in L1 (`notecraft-storage`, module `meta`), so engine crates and the command line share it, and nothing in it touches egui. `meta_dir(root)` is the one place that knows the storage kind: the sidecar folder when `root` has a valid marker, else `<root>/.notecraft`. These go through it: `index_path`, `trash_dir`, `history_dir` and the page version folders, the notebook settings file (`notebook_toml_path`, used by `scan_notebook`, `read_notebook_header`, and the OneNote notebook settings), the media cache and section history of the OneNote store (`media_dir`, `history_sections_dir`), and the trash slot in the OneNote Recycle Bin code. `read_storage_kind` reads the marker first and falls back to the `storage` key of `.notecraft/notebook.toml`, so a notebook of the older layout is still recognized until it is moved.

The conversion working files are the exception: the journal, the staging folder, and the kept-aside files are always in `<root>/.notecraft` while a conversion runs (section 21.5), because that is the one place both formats can find after a crash.

### 21.4 Moving an older notebook (migration)

`notecraft_storage::sidecar::prepare` runs when a notebook is opened (`open_folder_for_navigation`, through `onenote_meta::prepare`). It does nothing for a Markdown notebook, and nothing while a conversion journal exists (the conversion recovery runs first). For a notebook of the older layout (`.notecraft/notebook.toml` says OneNote, no marker):

1. A new uuid and its data folder are made, and the folder is recorded in `location.toml`.
2. Everything in `.notecraft` is copied to it, each file through a `.part` file and verified by size. The `Open Notebook.onetoc2` files OneNote wrote inside `.notecraft` and its subfolders are not copied, nor is a stale `convert-staging` folder.
3. The marker is written with craft-atomic.
4. Only then is the inner `.notecraft` deleted, with the stray table of contents files in it.
5. The `.notecraft` entry is removed from the root `.onetoc2` through the existing writer (`write_folder_toc` with the entry dropped; the other entries keep their GUIDs, colors, and order). If that fails, the reader ignores an entry with a dot name, and OneNote drops it itself.
6. The open reports it once, in the warnings the open already returns (the bar the conversion recovery message uses): "NoteCraft moved its own data for this notebook (the .notecraft folder) out of the notebook folder, so OneNote no longer shows a .notecraft section group."

A failure before step 3 deletes the new data folder and leaves the old layout whole; the notebook keeps working and the message says the move failed. A crash after step 3 leaves the marker and a leftover `.notecraft`; the next open merges what the data folder lacks (the data folder wins) and removes the leftover. A crash before step 3 leaves a stray empty-ish data folder with a uuid nothing names; it is harmless.

### 21.5 Conversion

- Markdown to OneNote: the journal, staging, and the kept-aside Markdown files are in `.notecraft` while it runs. The point of no return is `write_storage_kind(OneNote)`, which writes the data folder's `notebook.toml` and `location.toml` and then, last, the marker. The finish step removes the old Markdown index, removes the journal, and runs `prepare`, which moves what is left in `.notecraft` (the kept-aside `history/convert/markdown-<n>`, history, trash) to the data folder and deletes `.notecraft`. A crash before the marker rolls back; a crash after it finishes. The recovery reads the format from the marker, so the rule "still the old kind means roll back" is unchanged. The marker is never moved aside by the conversion.
- OneNote to Markdown: `write_storage_kind(Markdown)` copies the data folder back into `.notecraft` (leaving out the index and the sidecar's own files), writes `.notecraft/notebook.toml`, removes the marker last, then deletes the data folder. `.notecraft/history/convert/onenote-<n>` holds the OneNote files kept aside, as before.
- The result and the report page name where the kept-aside files are ("history/convert/markdown-<n> in NoteCraft's data folder for this notebook" for a notebook now in OneNote format). The backup zip beside the notebook is unchanged; when it cannot be written there, it goes into the data folder.
- Save a copy as OneNote notebook: the marker is not copied; the copy gets its own marker, uuid, and settings (`onenote_meta::adopt_copy`).

### 21.6 Moved and copied notebooks

The sidecar records its notebook folder in `location.toml`. On open:

- The marker's uuid has no data folder (the notebook came from another computer, or the data folder was cleared): a fresh one is made, the index is rebuilt on demand, the history is empty, and there is no error. One message.
- The recorded folder is this one: nothing to do.
- The recorded folder is another folder that still exists and has a marker with the same uuid (a copy on this computer): this folder gets a new uuid, a fresh data folder, and a rewritten marker; the first notebook keeps its data. One message.
- The recorded folder is gone or has no such marker (the notebook was moved or renamed): the data folder follows it; `location.toml` is rewritten.

### 21.7 The reader

The OneNote folder scan (`DiskFolder`, the section file scan of the store, and the notebook reader in `notecraft-onenote`) skips every folder whose name starts with a dot, and `OneNote_RecycleBin`. A table of contents entry with such a name is ignored too, instead of becoming a "skipped section". So an older `.notecraft`, or a folder OneNote itself made, can never show as a section group in NoteCraft.

### 21.8 Tests

- `crates/notecraft-storage/src/meta.rs`, `sidecar.rs`, `storage_kind.rs`: uuid shape and validation, the marker round trip and bad markers, the resolver, the older layout moved (with stray `.onetoc2` files in `.notecraft` and in its subfolders), a leftover after the marker merged, a Markdown notebook left alone, a conversion in progress not disturbed, a notebook from another computer getting a fresh data folder, duplicate uuid detection (a copy on the same computer), and a moved notebook keeping its data.
- `crates/notecraft-engine/src/convert_files_tests.rs`: the crash matrix still rolls back and finishes, now with the marker as the commit and no `.notecraft` left after a conversion to OneNote format.
- `crates/notecraft-engine/tests/onenote_sidecar.rs`: a conversion through `notebook.convert` makes no `.notecraft` and one marker file; search, history, and the Recycle Bin work from the data folder; converting back restores `.notecraft`; an older layout (built from a converted notebook, with stray `.onetoc2` files and the `.notecraft` entry in the root table of contents) is moved when opened and the group never shows; a copy from another computer; a copy on the same computer; a hostile marker; dot folders and `OneNote_RecycleBin` never show as groups.
- `crates/notecraft-onenote/tests/package.rs`: the reader skips dot folders, the recycle bin, and a table of contents entry named `.notecraft`.
- Tests inject their own data folder (`meta::override_data_dir`); `cargo xtask ci` sets `NOTECRAFT_DATA_DIR` to a temporary folder for the test step, so the real user folder is not written.

### 21.9 Batch 11

`NOTECRAFT_WRITER_OUT=<folder> cargo test -p notecraft-engine --test onenote_write_out11 -- --ignored` writes the files for the hand check from synthetic text, with the data folder in a temporary folder:

| Folder | What it is | Expected in OneNote |
|---|---|---|
| `B11-converted-notebook` | A notebook converted through the engine (`notebook.convert`), copied as it is | Sections Alpha, Beta, Conversion report, and the group Group One with Delta; no ".notecraft" group; `notecraft.toml` is the only extra file |
| `B11-migrated-notebook` | An older-layout notebook after NoteCraft opened it (migrated) | The same, no ".notecraft" group |
| `B11-old-layout-control` | The older layout before the move: `.notecraft` with `Open Notebook.onetoc2` files, listed in the root table of contents | The control: OneNote shows the ".notecraft" group, as the maintainer saw it |

`CHECKLIST.txt` is written by hand next to them, and the folder is zipped as `writer-batch11.zip`.

### 21.10 Not done

- A notebook of the older layout opened only by the command line (`notecraft-cli info`) is read where it is; the move happens when the app opens it.
- The sidecar of a notebook that is deleted is not removed (NoteCraft cannot tell it was deleted). It can be deleted by hand from the data folder.
- Zip export of a OneNote-format notebook packs the notebook folder only (no history, no Recycle Bin).
- Whether OneNote ever drops the leftover `.notecraft` entry on its own is not needed: the move removes it.
## 22. Constructs OneNote has no form for, equations, and the command line (feat/onenote-native-gaps-1)

Markdown has a few constructs that OneNote has no object for, and equations were written as plain text. This section says what the export writes for each, what the import reads back, and what is lossy. It also records how the command line and the MCP server work on a notebook stored in OneNote format. Every choice below is a look a OneNote user would make by hand; none depends on an unobserved structure.

### 22.1 Footnotes

OneNote has no footnote object. The export keeps the reader's view of the page: each `[^label]` reference becomes a superscript number (numbered in the order the page first uses the labels), and the definitions become a "Notes" heading at the end of the page with the definitions as a numbered list in that order. A definition no text refers to is listed last. The definitions are taken out of the text before it is parsed, because the markdown parser has no footnotes and would read `[^1]: text` as a link definition. Definitions inside code fences and the frontmatter are left alone.

The import folds it back: a "Notes" heading that is followed by a numbered list as the last block of an outline, when the text above holds superscript numbers inside the list's range, becomes `[^n]` references and `[^n]: text` definitions. Round trip: stable in meaning (labels become numbers, so `[^a]` returns as `[^1]`); a "Notes" heading and list a person typed in OneNote with superscript numbers is read as footnotes, which is what it looks like. Lossy: the label names, and a definition of more than one paragraph (the import leaves such a list as a list). Report line: "emulated".

### 22.2 Definition lists

OneNote has no definition list. A term line followed by `: definition` lines is written as the term in bold and each definition as its own paragraph one indent level below it. Continuation lines of a definition join it. The import does not recognise this shape (a bold paragraph with indented children is ordinary content), so a definition list comes back as a bold paragraph and an indented paragraph. Lossy on the way back, by design: the page looks the same in both programs, and guessing a definition list from bold text would turn real bold text into one.

### 22.3 Thematic break

Choice: a paragraph of 60 underscores in gray, with no report line. The alternatives were a drawn line shape and a table row border. A shape sits at a fixed place on the page, not in the flow of the text, so it would not stay between two paragraphs when the text above it grows; a border belongs to a table. A line of underscores is what a OneNote user types, it flows with the text, and the import turns a paragraph made only of ten or more underscores or hyphens back into `---`. The break round trips; a typed line of ten underscores becomes a break, which is what it is.

### 22.4 HTML blocks and reference links

A small HTML reader (`notecraft-onenote-export::html`) turns simple HTML into markdown, which then goes through the ordinary export: `b`, `strong`, `i`, `em`, `u`, `br`, `p`, `a`, `img`, and `table` with `tr`, `th`, `td`, plus a few entities. The reader is bounded (input size, depth, tag count). A block with any other tag, or one it cannot read, is kept as before: written as plain text and reported as "construct written as text". The import writes formatting as markdown, so a round trip returns the markdown form, not the HTML. Reference-style links are resolved by the markdown parser before the export, so they are written as ordinary inline links (confirmed by a test); the reference definition is not kept.

### 22.5 Equations

Studied: S14 (all revisions of the equations sample, display equations only). Findings are in docs/onenote-import.md 13.9; the writer rules, as observed:

- The equation is the text of one paragraph. Markers U+FDD0 (object start), U+FDEE (argument end) and U+FDEF (object end) are in the text; letters are math italic letters; function names are plain.
- Property 0x3499 holds one entry per run (the reader only uses it when its length equals the run count). An entry is a kind (0x344F, u32), an argument count on the run that starts an object or the argument number on an argument run (0x3450, u32), and up to two characters (0x3453, 0x3454, u16: the operator character, and the closing character of a delimiter). Plain text between objects has kind 0x90000000.
- Kinds written: fraction 0x10, superscript 0x1F, subscript 0x1D, sum with limits 0x15, delimiters 0x0D, stack 0x1B (a stack in delimiters is a binomial), function 0x11. The runs are in the math font with the math flag, the embedded object flag, and the invariant language. The writer reproduces the first equation of S14 run for run (a test).
- Not observed, so not written as objects: square roots and nth roots, integrals and products, matrices, accents (hat, bar), limits written under an operator, other delimiters than round brackets. These are written as linear UnicodeMath text in math runs inside the equation, for example the radical sign followed by the argument in parentheses. OneNote converts linear text to a built-up form when a person edits it, and the text is readable either way. Batch 12 (25.1): the observed kinds show built up and edit as equations; the linear and inline files open, and how they look was not reported.
- An equation inside a line of text (inline `$..$`) has no sample at all. It is written as linear UnicodeMath in math runs among the ordinary runs, and the report says "inline equation as linear text".

The LaTeX to UnicodeMath conversion lives in `notecraft-markdown::math_linear` (`parse_latex`, `to_unicodemath`, `parse_unicodemath`, `to_latex`), with a table test in both directions: fractions `(a)/(b)`, radicals, superscripts and subscripts, Greek letters, sums and integrals with limits and a body (the body follows the block character U+2592), binomials, matrices (U+25A0 followed by `(a&b@c&d)`), function names followed by U+2061, accents as combining characters. Input and depth are bounded (4096 bytes, depth 24, 2000 nodes); what is not understood is not guessed and the equation stays LaTeX text with a report line.

The import converts back: an equation with markers uses the observed decoder; text without markers that looks like linear UnicodeMath and has no backslash is converted with `unicodemath_to_latex`, so what the export wrote for an unobserved kind returns as LaTeX.

Samples the maintainer should create (OneNote desktop, Insert > Equation, one page, each equation on its own line, then the same inside a sentence): a/b typed as a fraction, a square root, a cube root, a 2x2 matrix, an integral with lower and upper limits, a product, a limit with its variable under the word "lim", a hat accent over x, x^2 as a superscript, and one equation in the middle of a sentence of ordinary text. S14 shows only display equations of the seven observed kinds, so these are the constructs the data cannot support.

### 22.6 Report

A new report kind, "emulated", lists what was written as a look (footnotes, definition lists, HTML turned into content). Thematic breaks are not reported any more: the look is the native one.

### 22.7 The command line and the MCP server on a OneNote format notebook

Before, every subcommand but `info`, `convert` and `export` refused such a notebook. Now `notebook::open` opens the folder through the engine (`onenote_view`, which runs `file.open_notebook` in a headless session) and lists the sections and pages as a folder scan would. Page paths shown are `<section>/<title>.md` (a name for lookup, not a file); page ids are the session's own, so every engine command works on them.

| Works | How |
|---|---|
| `info`, `text <page>`, `check` | the page text the store read |
| `search <query>`, `search --tag`, `search` with an empty query, `index` | the OneNote index (`onenote_search`); page ids and paths as above; the tag, link, and attachment rows since 23.3 |
| `render`, `export` (zip, html, pdf, OneNote files) | a session on the notebook |
| `run --page <page> --cmd ...` | any engine command: `text.insert`, `page.new`, `page.rename`, `page.move`, `page.delete`, `section.*`, `tag.apply` and so on, then the save through the OneNote store |
| MCP `list_pages`, `read_page`, `create_note`, `edit_note`, `search_notes`, `get_links`, `get_backlinks`, `execute_command`, and with `--allow-destructive` the delete tools | the same session |

| Does not work | Why |
|---|---|
| Saving a page that loses something in OneNote format | `run --page` stops with "needs confirmation"; run `notebook.onenote_confirm_save` with the page first |
| `draw_ink`, `embed_attachment` | follow the engine commands; not tested on this format |

### 22.8 Tests

- `crates/notecraft-markdown/src/math_linear_tests.rs`: the LaTeX to UnicodeMath table, the way back, a fixed point, bounds, no guessing, italic letters, linear detection.
- `crates/notecraft-onenote-export`: footnote extraction, definition lists, the HTML reader (including hostile input), the equation builder (the S14 first equation, run for run), the rich page.
- `crates/notecraft-onenote-import/src/native.rs`: rules and footnote folding.
- `crates/notecraft-engine/tests/onenote_write_out12.rs`: a round trip (write, strict check, read, import) for footnotes, a definition list, a thematic break, an HTML block, reference links, a display equation and an inline equation.
- `apps/notecraft-cli/tests/onenote_notebook.rs`: CLI read commands, `run --page` write commands, and an MCP session on a notebook made with `convert`.

### 22.9 Batch 12

`NOTECRAFT_WRITER_OUT=<folder> cargo test -p notecraft-engine --test onenote_write_out12 -- --ignored` writes eight files and CHECKLIST.txt: B12-F1-footnotes, B12-D1-definition-list, B12-R1-thematic-break, B12-H1-html-block, B12-E1-equations-observed (fraction, superscript, subscript, sum, binomial, function), B12-E2-equations-unobserved (roots, integral, matrix, accent, Greek), B12-E3-equation-inline, and B12-C1-control. The questions for OneNote: do the equations show built up and stay editable; how do the linear forms show; does the inline equation show as an equation or as text.

### 22.10 Not done

Definition lists are not recognised on import. Footnote labels are numbered. Equation objects for the unobserved kinds wait for the samples of 22.5. (Tag search and backlinks on a OneNote format notebook were listed here; they work since 23.3.)

## 23. Templates, undo, search facts, and the stale tree (feat/onenote-native-gaps-2)

Four things a notebook stored in OneNote format could not do while markdown was the native format, so none of them is lost when the default flips (build_plan/05 PR 3.21 step c), and a flaw check. Every item below keeps the command ids it had.

### 23.1 Templates

`insert.page_template` (a built-in template or `user:<name>`), `insert.page_template_save`, `insert.page_template_default`, `insert.page_template_delete`, and `insert.page_template_close` work in a notebook stored in OneNote format.

- A page made from a template goes through the same store call as New Page (`onenote_create_page`): the template text is the first text of the page, the page style in its frontmatter (page color, rule lines, rule color, paper size) becomes the page color and rule lines the writer already writes (section 18), and the section file is written at once, so one undo step covers it (23.2).
- Save as template reads the page as the session holds it (unsaved changes included). The pictures and files the text links are copied from the media cache of the section (`<media>/<section path>/attachments`), not from a section folder.
- The default template of a section cannot live in the section file (OneNote has no property for it). It is a line in the file `section_templates.txt` in NoteCraft's data folder for the notebook (`meta::meta_path`, section 21): `<key><TAB><template id>`, keyed by the section's GUID in the file header (`guid:...`; `dir:<section path>` for a file without one), so a rename or move of the section keeps it. New Page without a title in that section starts from it; with `blank` or no template the line is removed.
- Setting the default is an undo step (`Action::DefaultTemplate`, 23.2).
- Checked by test: a page with a page color and `college` rule lines saved and made again in another section has the same text, color, and rules, also after a reopen from the files. A small grid reads back as a large grid; that is the page style mapping of section 18, not new, and the test uses `college`.

### 23.2 Undo and redo of structure changes

The structure changes of 13.1 are undo steps in the existing stack (`Scope::Notebook`, the same one the markdown store uses). The markdown store plans a list of file operations it can reverse. Here a change rewrites binary files, so a step is a pair of data-only actions, `Op::OneNote { run, back }` (`undo/onenote.rs`): what redo does and what undo does. Both are done by the engine calls the change itself used (`onenote_*` in `session/structure/onenote_ops.rs`), so an undo rewrites the `.one` and `.onetoc2` files exactly the way the change did, and a failed or impossible action drops the step like any other that no longer fits.

| Change | Redo | Undo |
|---|---|---|
| New page, new section, new group | restore the item from the Recycle Bin | delete the item (to the Recycle Bin) |
| Delete page (and folded subpages), section, group | delete | restore the newest matching item from the Recycle Bin |
| Rename page or section or group | rename | rename back (the id follows) |
| Move page, section, group | move | move back to the old place and level |
| Indent, outdent (`page.set_level`) | levels of the section after | levels of the section before (all pages of the section, so followers that were pulled down come back) |
| Section color | color and file bytes after | color and file bytes before |
| Default template | set | set the old one |
| Restore from the Recycle Bin (`history.recycle.restore`) | restore | delete again |

- Bin items are found by what they were (kind and original path, newest first), not by slot name, so a redo of a create finds the item the undo made. A step whose item was emptied from the bin is dropped and the notebook is left as it was.
- Ids: a name that is taken when a step runs gives a different id from the recorded one (a restored page gets a numbered file name). The step follows the new id and so does the rest of the history (`follow_onenote_id`; `Session::step` rewrites the step it just ran).
- Section color keeps the section file's bytes (up to 8 MiB) in the step, because a rewrite of the color is not byte for byte the same file. A larger file falls back to writing the color.
- The tab color of a section that went through the bin is kept in the step: the bin keeps the file, and the color lives in the table of contents.
- Byte level: the tests (23.7) hash every `.one` and `.onetoc2` after each change and after each undo and redo. Undo of New Section, Rename, Move section, Color, Group, Delete section, Delete group, indent, and Rename page gives the same bytes. A page that comes back from the Recycle Bin or moves to another section is written into its section again with the same text, order, level, and GUID but new internal object ids, so those section files differ in bytes (not in content). The first table of contents write of a notebook gives a table 16 bytes different from the converter's, so the byte comparison starts after that first write.
- Crash: every step is the same sequence of craft-atomic writes as the change (13.2), so a stop between two writes leaves a notebook that opens (the tests reopen the notebook from the files after every undo and redo).

### 23.3 Search facts

`onenote_search::sync_index` now also writes what a folder refresh writes besides the text:

- Note tags (`tags_index::rows_for_text` on the page text), so Find Tags, `search --tag`, and `tag.find` give the same items as for a markdown notebook.
- Page links (`link_index::page_link_facts`) and which page each points to (`resolve_stored_links`), so backlinks and the CLI and MCP `get_backlinks` work.
- Attachments: the files in `<media cache>/<section path>/attachments` as attachment rows (name, size, type), and which page links them, so `type:pdf` and search by file name work.
- Per page, each of the three is built again only when the page text hash changed (`tags_hash`, `links_hash`; schema v8 already had the columns); the fingerprint includes the attachment files, so a search with nothing changed still writes nothing. `Find Tags` and `search` sync the OneNote notebooks first (`roots_of`). Search `path` of a OneNote page is the path from the notebook folder.
- The CLI `search --tag`, the empty query, and MCP `get_backlinks` no longer refuse or return empty. CLI paths in results are `<section>/<title>.md` as in 22.7.
- Checked by test against one fixture opened as a markdown folder and as a converted notebook: the same Find Tags items, `type:pdf` hits, name search, and backlinks.

### 23.4 Does the stale tree flaw exist in OneNote format? (fix/hands-on-report-1)

The flaw of the markdown store (a page order or a section list written from a tree that was behind the folder, so a page or section another session or program had added was dropped) was checked for both files.

- Table of contents (`.onetoc2`): not affected. `write_folder_toc` reads the table on disk and keeps every entry the model does not show unless the change dropped it (13.1), and a `.one` file no table lists is read back at the end of the notebook. Tests: another session adds a section, then this one adds a section, a group, moves, renames, and colors; and a file no table lists is dropped into the folder first. Nothing is lost. A section another session deleted is not brought back.
- Section file (`.one`): not affected in the sense of losing data (the write refuses when the file hash is not the one this session last read or wrote, `SaveError::Conflict`), but the session could not recover. It said "changed outside NoteCraft, let NoteCraft reload it", and nothing reloaded it: the watcher updates page text, not the tree, so every page change in that section failed until the notebook was closed. Repro (test `a_page_added_by_another_session_is_kept_when_this_one_adds_a_page`): two sessions on one notebook; the second adds a page to Work, then the first adds one. Before: the first got that error. Same with a section file OneNote saved while the notebook was open.
- Fix: `onenote_sync_section` runs before every page change that writes a section (new, delete, move, indent, rename). When the file hash differs from the one the session holds, the section is read again and its page list is merged: the file is the truth for which pages exist, in what order, at what level, with what title (every change made here was written at once, so the file lacks only the text of a page being edited); a page the session knows by its OneNote GUID keeps its id and its text; a page only in the file is added with a free name; a page only in the session is left out (deleted elsewhere). If a page being edited was also changed in the file, nothing is merged and the write is refused as before, so neither edit is lost silently. The hash is taken as current, and the file is treated as foreign, so the store keeps its copy of it first.
- Not done: the tree of sections and groups is not merged in memory (the other session's new section shows after a reopen, though the table of contents never loses it); a page that two programs edited at the same time is the conflict bar's job, as before.

### 23.5 The page header

The header under the page title showed a sample date from the mock data. It now shows the real created time, in local time, for both storage kinds: `created` in the page frontmatter (a new page is stamped with it, also in OneNote format, so it shows before the first read back), else the file's creation time, else its modified time, shifted by the clock zone (`Session::page_created_display`, `Stamp::long_date`).

### 23.6 What a NoteCraft written page link or file attachment becomes in a OneNote file (closed by section 24)

Found while building the search fixture: the exporter wrote `[[Page]]` as plain text (`ReportKind::PageLinkAsText`) and a link to a file that is not a picture as plain text (`LinkTargetNotWritten`), so a page link or a file attachment typed in NoteCraft in a OneNote format notebook did not survive a save and reopen. Section 24 closes it: the root causes and the fix are there. The search facts of 23.3 index what the session holds, so they were right for the session and for links read from OneNote files, and stay right.

### 23.7 Tests

- `crates/notecraft-engine/tests/onenote_structure_undo.rs`: all twelve structure changes, then undo all, redo all, undo all again, with the tree and the files hashed after each step and the tree read back from the files; undo of a delete brings the text back; a step whose bin item was emptied is dropped; a restore from the bin is a step.
- `crates/notecraft-engine/tests/onenote_templates.rs`: save as template, new page from it in another section, undo and redo, reopen; the section default, kept across a reopen and a rename, one undo step, and cleared.
- `crates/notecraft-engine/tests/onenote_stale_tree.rs`: the repros of 23.4 (two sessions adding pages, sections, groups, renames and moves; a file dropped in by another program; a section file changed by another program; a section deleted by another session).
- `crates/notecraft-engine/tests/onenote_search_facts.rs`: Find Tags, `type:pdf`, name search, and backlinks equal in both formats; the `index` command counts; edits and deletes update the rows; a real `onenote:` page link read from a OneNote file.
- `apps/notecraft-cli/tests/onenote_notebook.rs`: `search --tag`, the empty query, `index`, and MCP `get_backlinks` on a OneNote format notebook.
- `crates/notecraft-engine/src/session/export.rs`: the header time for a OneNote page and a markdown page.

### 23.8 Not done

- (Closed by section 24.) The page link and file attachment write gap (23.6).
- Merging the section and group tree of another session in memory (23.4).
- A byte for byte undo of a page that comes back from the Recycle Bin or moves to another section (23.2).
- The maintainer's hand check: undo a structure change, then open the notebook in OneNote.

## 24. Page links, section links, and file attachments (feat/onenote-links-files)

This section closes the gap of 23.6, the last open item that blocked flipping the default (PR 3.21 step e). It uses only the structure observed in the maintainer's link sample (S10) and file sample (S19) and the published specifications. Nothing is quoted from the samples.

### 24.1 The link form (observed, shape only)

A page link in a OneNote file is a hyperlink field code followed by display text (13.4): a hidden run with U+FDDF and `HYPERLINK "target"`, then the display runs flagged Hyperlink and HyperlinkProtected. The target OneNote makes for a page of a notebook on a drive is:

`onenote:<section file>#<page title>&section-id={GUID}&page-id={GUID}&end`

and for a section: `onenote:<section file>#section-id={GUID}&end`. The file name and the title are percent-encoded (a slash in a title is written as a backslash). OneNote adds `&base-path=<address of the notebook>` when the notebook is on a server. The page id is the page's NotebookManagementEntityGuid (the same GUID the page node carries). The section id is the section file GUID (the header file GUID, which is also the GUID of the section node); the sample that holds a section link did not settle this, and batch 13 confirmed it (25.1). An older form seen in a local file, `onenote:///C:/.../file.one#Title&section-id&page-id&object-id&F`, is read but not written.

Both questions the files could not answer were put to the hand check and answered by batch 13 (25.1): OneNote follows a link whose file name has no folder and which has no `base-path` (the sections of a folder notebook sit in one folder), and the section id is the section file GUID.

### 24.2 Export

`notecraft-onenote-export::links::LinkMap` holds every page a link can point to: its path in the notebook, title, section file name, section GUID, and page GUID. `LinkMap::resolve` uses the same resolver as the markdown side (`notecraft_markdown::LinkIndex`: path, then base name, case-insensitively, then alias, relative to the page the link is on), so `[[Plan]]`, `[[Plan|shown]]`, `[[Work/Plan]]`, and a link across sections resolve exactly as they do in the app. `Mapper::inline` writes a resolved link as a hyperlink run to `onenote_target(...)` with the display text, where the display text is the typed text or the page title.

The GUIDs are the ones the writer assigns: a notebook that is saved from the session uses the section and page GUIDs the session already holds (`OneSection.guid`, `OnePage.guid`), so a link written before a rename is still right after it. A conversion or an export of a notebook gives every section and page a GUID before any page is written (`link_pass` in `engine/onenote_export.rs`), so a link can point to a page that is written later or in another section. The GUIDs are new for each export (a copy of a notebook opened beside the first must not look like the same notebook). A single-section export links only within that section.

### 24.3 A link to a page that does not exist

Chosen: the source text (`[[Missing]]` or `[[Missing|shown]]`) is written as ordinary text, and the import reads `[[...]]` in plain text back as a page link (`push_text` in the import). So the link survives a round trip as typed, and it starts to work when a page with that title is made (the same behavior as a markdown notebook). The alternatives were a hyperlink with a made-up page id (OneNote would show an error on click, and a copy of the page would carry a wrong GUID) and the title as text (the brackets, and so the link, would be lost). The report counts these links ("Link target not written", with the target).

### 24.4 Import

An `onenote:` link with a page id that names a page of the imported notebook becomes `[[Page]]`. The display text is kept: when it is not the title the link is `[[Page|shown]]`; when it is a way of writing the page (the title, or `Section/Title`) the link is that form, so `[[Work/Plan]]` comes back as written. A link with a section id and no page id is a section link: NoteCraft has no section link, so it stays an ordinary link with the address as written (`LinkKind::Section`), and the export writes it back as a hyperlink as it is (`onenote:` is accepted as a web target). A link to a page outside the notebook is as before: the text and the address are kept and listed.

### 24.5 Renaming a page

In a OneNote format notebook a page keeps the id it had when the notebook was opened, and links go by title, so the path a link resolves against is made from the current title (`link_path`, `session/onenote_links.rs`). `page.rename` plans the rewrite before the rename with the planner a markdown notebook uses (`link_rename::plan`), applies the edits to the text of every page that links to it (in every section; a page is saved, which writes the new targets), and records the rename and the edits as one undo step. The files carry the new title in every link (the target holds the title; the GUIDs do not change). `links.update_on_rename` turns this off. Not done: renaming a section or moving a page does not rewrite links (the section file name is part of the target; a link to a moved page keeps its GUIDs, which OneNote follows, but the file name is stale).

### 24.6 File attachments

Root cause: the writer could write an embedded file (icon, name, and a file data store object holding the bytes) and the reader returned them, but nothing in the export mapped a markdown link to a file to one. `Mapper::inline` knew picture runs (read from the media, written as pictures) and web targets (written as hyperlinks); every other link target, which includes every `[name](attachments/<id>-name.ext)` link NoteCraft makes for a PDF, a text file, audio, video, or any other file, fell to "Link target not written" and was written as the name. Nothing in the app picked a different path, so every way of attaching a file (Insert File, drag and drop, paste of a file, a file picked in the Insert dialog) ended as text in the `.one` file; only a picture, which is a different run, survived.

Now a link whose target is a file the media can read becomes an embedded file object (`ElementContent::File`): the bytes are in the file data store, the name is the name without NoteCraft's id prefix, the extension is kept, and the source path was first the bare name; that was wrong, OneNote always writes the full path the file had (S19), and it is now a drive path made from the name (25.3). On import the file comes back as `[name](attachments/<id>-name.ext)` with the bytes in the media folder, as before. A link to an absolute path (a big file NoteCraft links in place, because it is over the copy limit) and a `file://` address are ordinary hyperlinks, because the bytes are not in the notebook; an absolute path is written as a `file:` address. A name that cannot be written as typed is reported ("File name approximated"). Printout grouping (a file and its picture pages) is not reconstructed.

### 24.7 Tests

- `crates/notecraft-engine/tests/onenote_links_files.rs`: every link form (plain, piped, `[[Section/Page]]`, across sections, missing) typed in a session, saved, and checked in the file (targets, GUIDs, display text, `strict::check`) and after a reopen; a rename across sections with the files checked and one undo; a PDF, a text file, and a file picked with Insert File embedded with their bytes, and `file://` and a drive path as hyperlinks; a conversion of a markdown notebook with links and a file.
- `crates/notecraft-onenote/src/observed/links.rs`, `crates/notecraft-onenote-export/src/links.rs`, `crates/notecraft-onenote-import/src/links.rs`: the target shape, the resolver, and the link kinds.
- `crates/notecraft-engine/tests/onenote_write_out13.rs`: the batch 13 files (24.8), strict clean and read back.

### 24.8 Batch 13 for the maintainer

Written by `NOTECRAFT_WRITER_OUT=<folder> cargo test -p notecraft-engine --test onenote_write_out13 -- --ignored`: `B13-L1-links/` (a notebook folder with two sections: same-section, piped, section-qualified, cross-section, and section links, a missing-page page, and the Conversion report), `B13-L2-missing.one` (two links to a page that does not exist), `B13-A1-files/` (a notebook folder with a PDF, a text file, a file made with Insert File, and the drive path and web links), and `B13-C1-control.one`. `CHECKLIST.txt` lists what to click and what to say.

### 24.9 Not done

- The sync mark of the batch 13 file notebook: not reproduced in batch 14 (25.6).
- Link rewriting when a section is renamed or a page is moved.
- A link to a page with no GUID yet (a page never written) is written as source text until the next save.
- Printout grouping of an attached file.

## 25. The sync mark on file attachments, and the results of batches 11 to 13 (fix/onenote-attachment-sync)

### 25.1 Results (Microsoft 365 OneNote desktop, the maintainer, 2026-12-08)

| Batch | Result |
|---|---|
| 11 (21.9) | All three folders work. The converted and the migrated notebooks have no `.notecraft` folder and show no extra group. The old-layout control still shows the `.notecraft` group, as expected. The decision of section 21 is confirmed |
| 12 (22.9) | All eight files open. E1 (observed equation kinds) shows built-up math that edits as an equation in OneNote. E2 (unobserved kinds, linear form) and E3 (inline) open; the maintainer did not report how they look |
| 13 (24.8), L1 | The links notebook works and every link is followed correctly. This confirms the relative `onenote:` form with no `base-path` (24.1), and that `section-id` is the section file GUID |
| 13, L2 and C1 | Missing-page links (kept as source text) work. The control works |
| 13, A1-files | The attachments open from OneNote, but the section shows a sync error (red mark). The maintainer could not say whether it is the per-page 0xE000020C message, or which page |

### 25.2 Evidence for the A1 mark

The notebook has two sections: B13 Files (pages Attached and Outside) and the Conversion report. The Conversion report section also exists in the L1 notebook, which had no mark, and the Outside page holds only the drive and web links. What is known, from the files and from the earlier hand checks (sections 12, 14 and 15):

- The earlier attachment pages that were clean (batch 3 C05a to C05c, batch 4 R7 and R8) were regenerated with the current writer and compared with A1 (`cargo xtask onenote-dump --structure` and `--compare`, and S19 across all revisions). They are one page each, hold one small text file (in an outline element, on the page, or with a picture), and have a **drive path as the source path** (`C:\note.txt`). The embedded file node, the icon container, the file data store entries, the declarations and the outline element are the same in A1 as in them, and as in S19, except the points below.
- Every embedded file of S19 (observed, two files) has the full path the file had when it was inserted in SourceFilepath (0x1D9D), null terminated, and the file name only in EmbeddedFileName (0x1D9C). A1 had the bare name in both. The batch 13 writer put the file name in SourceFilepath (24.6) on the guess that OneNote writes one; no clean file ever had a bare name.
- Other differences between A1 and the clean files that are not known to matter: three files on one page (three identical icon objects in the file data store), a PDF, two pages in the section, and the two hyperlinks (a `file:` address and a web address; no sample has a `file:` link, web links are clean since batch 6).
- LastModifiedTime, the page node detail (full), the null terminators, and the ascending order of the character properties are as in the clean files. The file data store (GUIDs, references, one list, each object a multiple of 8 bytes, header and footer GUIDs) is as in S19; sizes are far under any limit (the largest file is a few hundred bytes).

### 25.3 Cause and fix

Cause, probable, not proven: the bare name in SourceFilepath. It is the one property of an embedded file that differs from every clean file and from S19 and has a rule in the observed files (a full path, always). The other differences are listed as suspects and each has a file in batch 14.

Fix (`notecraft-onenote::write::emit::source_path_of`, `notecraft-onenote-export`): the export gives an embedded file the source path `C:\<name>` (NoteCraft keeps no original path, so a drive path made from the name stands in; the shape is that of the files that opened clean), and the writer keeps the path it is given, and for a file with no source path writes `C:\<name>` from the name instead of leaving the property out. The import reads the file name from the name first and from the last part of the path second, so nothing changes on the way back. Test: `crates/notecraft-onenote/tests/writer_rules.rs` (`an_attachment_source_path_is_kept_or_made_from_the_name`) and the batch 14 test.

### 25.4 Tests

`crates/notecraft-engine/tests/onenote_write_out14.rs`: every batch 14 file is strict clean and reads back; every embedded file of A1 and of every variant but V8 has a drive path, V8 has the bare name; V7 has no Conversion report section and no table of contents entry for it; the link variants carry their links.

### 25.5 Batch 14

`NOTECRAFT_WRITER_OUT=<folder> cargo test -p notecraft-engine --test onenote_write_out14 -- --ignored` writes eleven items and `CHECKLIST.txt`. Every item has its own section name and page titles. For each, the maintainer opens it, then File > Info > View Sync Status, and notes the message and the page of any mark.

| Item | What it isolates |
|---|---|
| B14-A1-files/ | The batch 13 A1 notebook with the fix: should be clean |
| B14-V1-pdf.one | One PDF only |
| B14-V2-txt.one | One text file only |
| B14-V3-insert-file.one | One file made with Insert File only |
| B14-V4-drive-link.one | Only the drive path link |
| B14-V5-web-link.one | Only the web link |
| B14-V6-two-files.one | Two files of different content on one page |
| B14-V7-a1-no-report/ | A1 as a notebook without its Conversion report section |
| B14-V8-bare-source-path.one | One text file written as batch 13 wrote it (bare name): the direct test of the cause |
| B14-V9-same-bytes.one | Two files with the same bytes (the file data store keeps two objects) |
| B14-C1-control.one | A plain line |

Reading: A1 clean confirms the fix. If A1 still has a mark, the clean variants clear their suspect and the marked ones name it; V8 marked with A1 clean confirms the source path.

### 25.6 Batch 14 results (the maintainer, 2026-12-08)

All eleven items open in OneNote with no sync mark: A1 with the fix, V7, C1, and V1 to V9. V8, written with the bare source path of batch 13, is clean too, so the bare name alone does not raise the mark and the cause in 25.3 is not confirmed. The batch 13 mark did not come back with the current writer and was not reproduced; it is recorded as unexplained, possibly a sync state of the first open. The fix (a drive path) stays, since it matches every observed file. Three identical icon objects on one page (A1, V6) are accepted.

### 25.7 Not done

Linked source paths of files NoteCraft keeps outside the notebook are still written as hyperlinks (24.6), not as embedded files.

## 26. Export to Markdown and Save As Markdown (feat/markdown-export-saveas)

This is the first half of PR 3.21 step e. The default is not flipped and the ask-once conversion is not built (26.7).

### 26.1 Commands

- `file.export_markdown` with `scope` (`page`, `section`, or `notebook`; default `page`), `path`, and for a page `page` (id, title, or path), for a section `section`, and `report` (a text file path). It is a copy: the open notebook is not changed.
- `file.save_as_markdown` with `path` and `report`: writes the whole notebook, then opens the copy in place of the current notebook and keeps the original (the same swap `notebook.convert` uses: `unlist_notebook`, `register_notebook`).
- `file.save_as` formats `markdown`, `markdown-section`, and `markdown-page` are copies and call `file.export_markdown`.

The source may be a notebook stored in OneNote format or a Markdown notebook. A OneNote source goes through the reader and the import mapping (`notecraft-onenote-import`, with the same report text). A Markdown source is copied.

### 26.2 Where it is in the UI

File > Export has three items: Export Page to Markdown, Export Section to Markdown, and Export Notebook to Markdown, for both storage kinds. File > Save As > Markdown Notebook Folder runs `file.save_as_markdown`. The File backstage pages now scroll. After a run a toast names the result and, when something has no Markdown form, the conversion report dialog lists it (the same dialog-plus-`report`-file pattern as the OneNote export). Picking is by `FilePicker`: a save file for a page, a folder for a section or a notebook.

### 26.3 What is written

- A page is one `.md` file, or a folder named like the file with the `.md` and `attachments/` when the page has attachments. The result `path` is the folder in that case. A OneNote page with ink or shapes is written as a `.notecraft` page (the canvas block holds them); otherwise it is plain `.md`.
- A section is a folder in NoteCraft's Markdown layout (`attachments/` inside).
- A notebook is a full Markdown notebook folder: `.notecraft/notebook.toml` (new id), `.section.toml` files, pages, attachments, and section groups as folders. A Markdown source copy gets a new notebook id (`adopt_markdown_copy`).
- A notebook or section target must be a new or empty folder and not inside the source notebook.

### 26.4 The report

Findings of the import mapping (`heading: item`), a line counting the pages kept as `.notecraft` because they hold ink or shapes, failed attachments, a line when a plain `.md` page loses the place of its text boxes, and the standing line that OneNote page versions, OneNote's own Recycle Bin, and NoteCraft page history are not written to Markdown. For a page, only findings naming the page are shown. A Markdown source reports nothing. The result JSON holds `findings`, `report` (at most 300 lines), and `report_path`.

### 26.5 What is lossy

- Ink, shapes, and page layout live in `.notecraft` pages, which only NoteCraft reads; a plain `.md` page keeps text but not the place of text boxes.
- Whatever the import report lists (tables with merged cells, some ink pens, and the like); tags move to the start of the paragraph (the existing mapping).
- OneNote page versions, the OneNote Recycle Bin, and NoteCraft history are not exported.
- Found, then fixed in 28.6: each OneNote to Markdown to OneNote round trip added one empty table row (the hidden empty header became a real row in `notecraft-onenote-export`).

### 26.6 Tests

- `crates/notecraft-engine/tests/markdown_export.rs` (9): a rich synthetic OneNote notebook to Markdown and opened (the round trip), re-export and the trip back, a page with an attachment (folder) and without (file), a Markdown page copy, a section from both formats, Save As switching the open notebook, the report lines and file, `file.save_as` formats, and refused targets.
- `apps/notecraft-cli/tests/markdown_export.rs` (3) and an MCP test in `apps/notecraft-cli/src/mcp/tests.rs`.
- `crates/notecraft-ui-egui/src/markdown_export_tests.rs` (2) and the changed `onenote_export_tests.rs` (the Export page scrolls).

### 26.7 Left for the flip

The default flip, the ask-once conversion with backup on open, the Settings option to always convert, the install and release notes, and a page option in the report dialog. (The empty table row fix is done: 28.6.)

## 27. A notebook OneNote opened and edited, read again (fix/onenote-reload-after-onenote-edit)

The second part of 6.6 item 6 and item 7, checked by the maintainer on 2026-12-08 with Microsoft 365 OneNote desktop on Windows.

### 27.1 The hand check

A notebook with the sections Alpha and Beta was made in NoteCraft and converted with `notebook.convert` (which also adds the Conversion report section).

| Step | What | Result |
|---|---|---|
| A.1, A.2 | Convert; open the folder in OneNote | Pass |
| A.3 | In OneNote: type a line on a page, add a page, rename the section Beta to Gamma | Done in OneNote |
| A.4 | Reopen the notebook in NoteCraft | Fail: none of the edits show; the section is still Beta; every page is listed twice. Opening the new notebook in OneNote with no edits at all already makes NoteCraft list every page twice. While duplicated, `notecraft-cli run --page` fails with "matches more than one page". Importing `Gamma.one` directly reports `TruncatedFile: cbExpectedFileLength is 287248, the input has 421696 bytes` |
| A.5 | Convert back to Markdown; the report and the backup | Pass, but the duplicate sections came along as "Alpha 2" and "Conversion report 2" |
| B | 6.6 item 7: save in NoteCraft while OneNote has the section open | Pass: saved with no message; OneNote reloaded the section and showed the new line |

### 27.2 Causes

What the specification makes authoritative ([MS-ONESTORE] 2.3.1, 2.3.3): `fcrFileNodeListRoot` and `fcrTransactionLog` say where the data starts, the transaction log says how many nodes of each file node list are committed, and only the first `cTransactionsInLog` transactions count. `cbExpectedFileLength` is the size of the file; nothing in the specification limits reading to it. The reader never stopped at `cbExpectedFileLength` (a mismatch was only the warning `TruncatedFile`); it stopped after `cTransactionsInLog` transactions.

What OneNote does (observed, no sample text or names are recorded here):

1. The sixteen `.one` files of the maintainer's private OneNote samples (all closed by OneNote before they were copied) each have `cbExpectedFileLength` equal to the file size and `cTransactionsInLog` equal to the number of sentinels in the log. So a file OneNote is done with has the header in step.
2. A converted notebook that the maintainer opened in OneNote and closed during an earlier batch: OneNote added one transaction to each of NoteCraft's `.one` files and to the `.onetoc2` (the logs hold two sentinels each), wrote `cTransactionsInLog` = 2, and wrote the new length. So NoteCraft's header is one OneNote updates; the writer needs no change for this.
3. The `Gamma.one` of this hand check is 134,448 bytes longer than its header says. A header OneNote had written would hold the real length (1 and 2), so OneNote had appended to the file but not yet written its header: the transaction count was the old one too, and the reader saw only the revision NoteCraft wrote. Why the header was not written is not proven. Most likely OneNote still had the section open (OneNote keeps sections open and writes the header later); the re-check in 27.6 asks for it.
4. The sentinel checksum: in every sample, and in OneNote's transaction on NoteCraft's files, the sentinel of transaction n is the CRC (zlib CRC-32 for `.one`, MsoCrc32Compute for `.onetoc2`, the same variants as 9.3 item 1) of every log byte before it, the earlier transactions and their sentinels included. For the first transaction this is the rule of 9.3 item 2; for later ones that rule was incomplete. A log longer than one fragment was not seen, so which bytes the CRC covers there is not known; the reader accepts the whole log or that fragment alone.
5. The duplicates come from the table of contents. In the earlier converted notebook (2.), OneNote's new revision of the `.onetoc2` keeps the old entries in the root's list and adds a new entry for every section after them: a new `FileIdentityGuid`, no color, and the order property counted again from 1. The reader took every entry, so every section was read twice; the import mapping then named the second copies "Alpha 2" and "Conversion report 2". In this hand check the table had its header written (the duplicates showed), so it was read with OneNote's revision.
6. The name: the writer writes `SectionDisplayName` ([MS-ONE] 2.2.91) into the section file. OneNote names a section after its file and leaves that property alone on a rename, and the reader preferred the property, so the renamed file still read as Beta. The old entry for `Beta.one` named a file that was gone.

### 27.3 What changed

- `txlog.rs`: transactions after `cTransactionsInLog` are read when the sentinel's checksum matches (the rule of 27.2, item 4); the first mismatch, an entry of zero, or a fragment that cannot be read ends the log. The counted transactions are read as before, with no checksum check. Bounded by the fragment cap and the input. A warning (`Other`) says how many were read.
- `header.rs`: a file longer than `cbExpectedFileLength` is the warning `Other` ("the file grew after the header was written"), not `TruncatedFile`; a shorter file is still `TruncatedFile`. The length never limits reading.
- `store.rs`: a second `ObjectSpaceManifestListReferenceFND` for the same object space replaces the first (the last-wins rule 2.1.6 gives for revision manifest list references), so a space is never read twice.
- `notebook.rs`: `read_toc` keeps one entry per file name (case and `.one` ignored): the last one, in its place, with the color of an earlier one when it has none. `assemble` matches a file name ignoring case, never reads one file for two entries, and skips an entry whose file is gone when a `.one` file of the folder has the entry's `FileIdentityGuid` as its `guidFile` (a section renamed in OneNote; that file is read under its own entry or at the end). The section name is the file name unless `SectionDisplayName` still matches it (`section_name_for_file`); the same rule applies when a single `.one` is opened (`onenote_import::map_file_with`), so restored and new sections follow it too.
- A copy of a section file under another name (a file no table of contents lists) is now shown under its own file name, not the display name inside it; `onenote_stale_tree.rs` expects that.

The writer is unchanged: its header is one OneNote updates (27.2, item 2).

### 27.4 Tests

- `crates/notecraft-engine/tests/onenote_reload_outside.rs` (3). A helper appends a second file to a NoteCraft section or table of contents the way OneNote does (the bytes after the end, every file chunk reference moved, new list ids, the new revision manifest list linked from the root space's manifest list, the new spaces from the root list, one more transaction with the checksum of 27.2 item 4, the header left stale). The tests: a line added this way is read past the stale header; opening alone (every section appended, the table of contents with the old and the new entries) lists each page once and the tree is unchanged; a typed line, an added page, and the rename Beta to Gamma show after a reopen, each page once, no Beta. Without the fix the last two fail with exactly the hand check's picture (Alpha and Conversion report twice, Beta once with the old content).
- `txlog.rs` unit tests: later transactions with a good checksum are read, a bad checksum ends the log, counted transactions need no checksum.
- `crates/notecraft-onenote/tests/package.rs` (3): repeated table of contents entries (also differing in case and in the `.one` suffix) give each section once; a renamed section is read once under its file name; the name rule.

### 27.5 Not proven

- That OneNote had the section open when the copy was read (27.2, item 3). If it had closed it, the header should have been written; then the stale header has another cause, and the re-check will show it.
- The checksum of a transaction in a second log fragment (27.2, item 4).
- How OneNote itself chooses among the repeated table of contents entries. The reader's rule (the last entry of a name wins, folder files are the truth) matches what OneNote showed in both notebooks.
- Whether OneNote ever writes a second `ObjectSpaceManifestListReferenceFND` for one space; the last-wins rule only guards against it.

### 27.6 The re-check (6.6 item 6 again)

With a build of this branch:

1. Make a notebook with sections Alpha (two pages) and Beta (one page), convert it with `notebook.convert`, and open the folder in OneNote.
2. Close NoteCraft. In OneNote, type a line on a Beta page, add a page to Beta, and rename Beta to Gamma.
3. With OneNote still open, open the notebook in NoteCraft. Expected: Alpha, Gamma, and Conversion report once each, Gamma with the new line and the new page. `notecraft-cli run --page <title>` finds each page.
4. Close OneNote (File > Exit, not just the window), then reopen in NoteCraft. Expected: the same.
5. Optional, for 27.5: after step 3 and again after step 4, send the folder (or run `cargo xtask onenote-dump <file>` on `Gamma.one` and on `Open Notebook.onetoc2`, and record the warning lines). The step 3 copy should show "more transactions than the header counts"; the step 4 copy should show none.
6. Convert back to Markdown: no "Alpha 2" or "Conversion report 2".

### 27.7 Not done

- A section deleted in OneNote leaves a table of contents entry whose file is gone and whose GUID no file has: it is still a skipped entry in the import report (the notebook does not show it).
- NoteCraft's own rewrite of a table of contents keeps entries the notebook does not show (13.1); after OneNote's duplicates are read as one, NoteCraft writes one entry per section, so the repeated entries go away at NoteCraft's next structure change.

## 28. Minor items of the maintainer's hand check (fix/handcheck-minor)

Seven small items from the hand check of the Markdown export and the command line. Each has a test.

### 28.1 `search --tag` with no tag name

The help said a bare `--tag` lists tagged items; the parser said `--tag needs a value`. The help is kept: a `--tag` with no name (last on the line, or followed by another option) means any note tag, so `search --tag` with no query lists every tagged item, and with a query keeps the hits on pages that carry any tag. `--tag=` and `--tag "#"` are still errors. docs/cli.md says the same. Tests: `search.rs` unit tests and `search_tag_without_a_name_lists_every_tagged_item`.

### 28.2 Report items are named

A report line counted items without saying what they were (`Not written: 2` then `(notebook)`). `ExportReport::lines` now lists each item as `<page or section>: <what>` (the detail was kept but never shown), identical items once, at most 50 per kind; an item with no page is `(notebook)`. The section color note of the writer (the color is kept in the table of contents) names its section. This is the text of the convert dry run, the export report, and the Conversion report page. Test: `report_lines_name_each_item_and_what_it_is`.

### 28.3 A To Do has no bullet

A task item (`- [ ] text`) was written as a bulleted list item with the To Do tag, so OneNote showed a bullet and a check box. In OneNote's own file (sample S16) a To Do is a tagged paragraph with no list node, and the import already reads a To Do paragraph back as a task item. The export now writes a task item with the To Do tag and no list node; a bullet item that is not a task keeps its bullet. The Markdown parser makes any list of task items a task list, so a numbered task item has no number either. Test: `a_task_item_has_the_to_do_tag_and_no_bullet`.

### 28.4 The picture name prefix is not doubled

A picture stored as `df83eb-pic.png` came back from a trip through OneNote format as `df83eb-df83eb-pic.png`: the export wrote the stored name into the picture's file name, and the attachment store put the content-hash prefix in front again. Two changes: the store does not add a prefix that the name already has for the same bytes (`stored_name`, case-insensitive; another content's prefix is part of the name and stays), and the export names the picture without the store's prefix (the same `attachment_name` rule as for files), so OneNote shows `pic.png`. Tests: `a_name_with_its_own_prefix_is_not_prefixed_again`, `a_stored_picture_is_named_without_its_hash_prefix`.

### 28.5 Export Page to Markdown writes `.md`

Export Page to Markdown wrote `Ideas/Ideas.notecraft`. The page came from a Markdown notebook whose pages are `.notecraft` pages because their text boxes have positions (an export or a conversion from OneNote format writes every page that way, since OneNote outlines always have a place), and the Markdown source path copied the page file as it was. The OneNote source path already chose the form by content. Both now use one rule (`page_form`): only ink or shapes keep a page as `.notecraft`; text boxes at positions (the default single text box included), pictures, files, tags, lists, and tables have a Markdown form, so such a page is a plain `.md` file without container markers or the canvas block, in a folder with `attachments/` when it has files, and the report says the place of the text boxes is not kept. Section and notebook exports are unchanged (26.3). Test: `a_notecraft_page_without_ink_or_shapes_exports_as_a_plain_md_page`.

### 28.6 No empty table row per round trip

The import writes every OneNote table with an empty header (OneNote tables have no header row) and NoteCraft hides an empty header. The export wrote that header as a real first row, so each OneNote to Markdown to OneNote trip added an empty row. The export now leaves out a header with no text when the table has body rows; a header with text is still the first (bold) row, and a table that is only an empty header keeps its one row. The round trip test of 26.6 no longer ignores those lines and checks the table has one header. Test: `a_hidden_empty_table_header_is_not_written_as_a_row`.

### 28.7 The report file

`report_path` was `null` from the command line. That is the rule of 26.1 and of the OneNote export (10.1): the report file is written only when the command gets a `report` path, and then always, with `Nothing was left out.` when the export lost nothing; without one, no file is written and `report_path` is `null`. The app follows it (the report dialog when there are lines, no file). The command line had no way to ask: `notecraft-cli export` now takes `--report <file>` for `markdown` and the OneNote formats (exit 2 with zip, html, and pdf). Test: `report_writes_the_report_file_and_names_it_and_without_it_there_is_none` (`apps/notecraft-cli/tests/markdown_export.rs`).

## 29. Hand check on 662690f, and the fixes (fix/handcheck-a6-tables)

The maintainer checked 662690f by hand on Windows with Microsoft 365 desktop. The OneNote edits were made through OneNote's COM scripting interface.

### 29.1 The record

| Item | Result |
|---|---|
| A.1 to A.5 (section 27.1), with OneNote open and with OneNote closed | Pass. `run --page` finds all 5 pages; `check` reports 0 problems |
| A.6: a notebook made in NoteCraft, converted to OneNote format (`notebook.convert`, which adds a "Conversion report" section), edited in OneNote, converted back to a Markdown folder (Notebook Properties > Convert to Markdown Folder) | Fail: the new report went into a new folder `Conversion report 2/` with no `.section.toml`, so the notebook went from 3 to 4 sections. Fixed in 29.2 |
| D (section 28): bare `--tag`, named dry run items, a To Do with no bullet, the picture name | Pass |
| A markdown table with a header, markdown to OneNote to markdown | Fail: it came back as an empty header row `\| \| \|` and `\| **A** \| **B** \|` as a body row. Fixed in 29.3 |
| B: saving in NoteCraft while OneNote had the section open | Pass: `"outcome":"saved"` with no message, and OneNote showed the edit |
| `import-onenote Gamma.one` (a section NoteCraft wrote and OneNote then edited) | Warning `DanglingObjectReference: object {...,0} is not declared (2 times)` on page B1. Fixed in 29.4 |
| The "Important" tag, read through OneNote's API | Reported as `completed="true"`. Not a defect: 29.5 |

### 29.2 A.6: one report section, a full section folder

The conversion back to markdown picked a free name with `unique_title` ("Conversion report" was taken by the section the first conversion added) and wrote only the page file into a new folder. Now both directions reuse the report section:

- To markdown: a top-level section named "Conversion report" (any letter case) is held back while the other sections are written. The new report page replaces its page titled "Conversion report" (or goes first when there is none); other pages the person added stay. The section is then written like every other section, `.section.toml` included (`write_section_dir`). Only when there is no such section is a new one made, still as a full section folder.
- To OneNote format: `Collected::add_report_section` puts the page into a top-level "Conversion report" section when there is one, replacing its report page and keeping that page's GUID, and adds a new section only otherwise.

The kept-aside folder and the backup zip still hold the earlier report. Test: `a_conversion_adds_a_conversion_report_page_both_ways` (engine `tests/onenote_format.rs`) converts markdown to OneNote, back, and to OneNote and back again, and checks one report section with one page, its `.section.toml`, and an unchanged section count.

### 29.3 A table header after a trip through OneNote

[MS-ONE] gives jcidTableNode (2.2.26), jcidTableRowNode, and jcidTableCellNode no header row property, and OneNote's own table in S11 has none (observed: the table nodes carry RowCount, ColumnCount, TableBordersVisible, TableColumnWidths, TableColumnsLocked, LastModifiedTime, and the children). The writer marks a markdown header only by making the first row bold (section 1, table row of the mapping). OneNote's API reports `hasHeaderRow="true"` for that table, so OneNote derives it from the bold first row (inference: nothing else differs from a table without a header). The import ignored the bold row and wrote the empty header NoteCraft hides, so the header came back as a bold body row.

The import now reads a table whose first row has text, is all bold (no picture, no link), and has at least one row after it as a table with that header: the row becomes the markdown header and its bold is dropped (a header is bold anyway). Any other table keeps the empty header, and the export still leaves an empty header out (28.6), so neither kind gains or loses a row. A OneNote table whose first row the person made bold now comes back with a header too, which matches what OneNote's API says about it. The import report line on table header rows says so.

Tests (engine `tests/onenote_handcheck_662690f.rs`): `a_markdown_table_header_comes_back_as_the_header` (markdown to OneNote to markdown twice: the header line is `| A | B |`, no bold cell, no extra row, and the OneNote table has three rows), `a_table_without_a_header_keeps_its_rows_both_ways` (the empty header is not a row, and two trips keep two rows), `a_bold_first_row_with_no_body_rows_stays_a_row`. Two older tests expected the empty header and now expect the real one: `an_exported_notebook_is_copied_again_unchanged_and_survives_the_trip_back` (OneNote to markdown to OneNote to markdown) and `a_simple_html_block_is_written_as_onenote_content`.

### 29.4 The dangling reference: ours, a null CompactID

The reader read CompactID 0 as `{guid at index 0, 0}` when the revision's global identification table has an entry at index 0, and as the null object only otherwise (a guess of the PR 3.16 reader, tests/README.md item 4). OneNote's tables and NoteCraft's both start at index 0 (observed in every sample, and `layout.rs` `Gid`), but no object is ever declared with n = 0: none of the 378 declarations in the samples, and the writer's `OidAlloc` starts n at 1. OneNote writes 0 for a null reference in a reference list; a page it edited held two, which resolved to `{guid at index 0, 0}`, an object no revision declares, hence "not declared (2 times)". The objects were not missing from a later revision or another object group: the references meant no object. Reading the samples gives no such warning, before and after the change.

Fix: `GidTable::resolve` reads CompactID 0 as the null object always (the packaged layout already did, [MS-ONESTORE] 2.7.8), and the model skips a null reference without a warning. Test: `a_null_reference_with_a_table_entry_at_index_0_is_no_object` (`notecraft-onenote` `tests/section.rs`) builds a section whose table starts at index 0 (`build_store_gid_from_zero`) with two null references among a page's paragraphs: before the fix it gave exactly the two warnings of the hand check, now none, and both paragraphs are read. The unit test `compact_id_resolution` is updated.

Not proven: Gamma.one itself was not available here, so the cause is shown by the synthetic file that reproduces the exact message. The re-check is item 1 of 29.6.

### 29.5 The completed state of a tag with no check box

S16 (observed) holds OneNote's own Important and Question tags: their NoteTagState has ActionItemStatus 1 (bit 0, completed) and NoteTagCompleted equal to NoteTagCreated, while an open To Do has status 0 and completion time 0. Section 12 already records this ("a tag without a check box is complete") and the writer follows it, so `completed="true"` in OneNote's API is how OneNote shows its own Important tags as well. Writing status 0 for a tag with no check box would differ from OneNote's own bytes, so the writer is not changed. The reader keeps no completed state for a tag that is not checkable (`model.rs`: completed only when checkable), so NoteCraft never shows such a tag as done. Test: `tag_states_are_written_as_onenote_writes_them` pins both state forms and the reader's view.

### 29.6 Re-check

1. `import-onenote Gamma.one` (the edited section of A.3): no `DanglingObjectReference` warning; page B1 shows the line typed in OneNote.
2. A.6 again: convert a NoteCraft notebook to OneNote format, edit in OneNote, convert back to a Markdown folder: one `Conversion report/` folder with its `.section.toml`, the section count unchanged, and the report page is the new one.
3. A markdown table with a header through convert (or export and re-import): it comes back as `| A | B |` with the header line, and opening the OneNote file shows the header row as before.

## 30. Hand check on 4abe5d7: a page OneNote lists but did not write (fix/onenote-saved-page-reference)

The maintainer re-checked 4abe5d7 on 2026-12-08 with Microsoft 365 OneNote desktop 16.0.20625.20174 on Windows 11, through `notecraft-cli`.

| Check | What | Result |
|---|---|---|
| 1 | A.6 convert to OneNote format and back to Markdown, twice | Pass |
| 2 | A table header through Markdown, OneNote, Markdown | Pass |
| 3 | `import-onenote Gamma.one` on a section OneNote edited (a word typed on a page) and saved twice, OneNote closed | Fail |
| 4 | `search` snippets hide the container comment | Pass |
| 5 | "No page matches" exits 3; the help says 3 is not found | Pass |
| 6 | `run` in a notebook without `--page` exits 2 | Pass |

Check 3: the import wrote two pages and skipped one with `BadReference in page object space has no active revision at byte 0`, the text typed in OneNote was in no page, the report named the skipped page "Untitled Page", added the note "the file grew after the header was written (OneNote may still have it open)", and the command exited 0. The file is private and is not committed; nothing below quotes its text, names, or identifiers.

### 30.1 What the file holds (observed)

Read with `cargo xtask onenote-dump --structure` and `--revisions`:

1. The header is in step with the transaction log: `cTransactionsInLog` is 9, the log holds 9 transactions with good checksums and then zero entries, and no later transaction exists, so the rule of 27.3 (read transactions past the count while their checksum matches) has nothing to add. Every file node list fragment in the file is reached from the root list; there are no unreferenced fragments.
2. `cbExpectedFileLength` (287,248) is exactly the end of the last committed data: the object group and property sets of the section's last revision end there. Every byte after it, 201,152 of them, is zero. So OneNote does keep that field: it records the committed data. The growth from 287,248 to 421,696 and then 488,400 bytes over two saves added only zeros, and no header or log change commits anything there. The bytes between the first structures and the last revision (about 268 KB) are zero too.
3. OneNote added three revisions to the section's root object space (the section with three page series) and two object spaces, each holding one revision in the version history context (role 1, context `{7111497f-1b6b-4209-9491-c98b04cf4c5a}`, roots jcidVersionHistoryContent and jcidVersionHistoryMetaData, [MS-ONE] 2.1.18). It added no revision to the two page object spaces NoteCraft wrote: the word typed on the first page is not in the file at all.
4. The third page series (the page OneNote added in the earlier A.3 step) lists one object space in ChildGraphSpaceElementNodes, and that space is one of the two above: it holds only the version history revision, no revision in the default context, so no page content. In every OneNote sample (the sixteen of 27.2), a page object space holds both: the page in the default context and its version history in the version history context. So the space is the page's own object space, and the page's content revision was never written to this file.
5. The series node repeats the page metadata under MetaDataObjectsAboveGraphSpace, with the page's CachedTitleString. The skipped page was not the page the word was typed on; the report named it "Untitled Page" only because the reader had no title for it.

So the reader did not misread the file: the content OneNote showed is not in it. Where OneNote keeps it (its local cache, a write it had not flushed) is not known. That OneNote itself would show the text when opening this file on a machine without its cache is not proven.

### 30.2 Causes

- The skip: a page object space with only a version history revision has no view in the default context, and the reader called that `BadReference` (a damaged reference) and named the page "Untitled Page".
- The note: section 27 guessed that a file longer than `cbExpectedFileLength` meant OneNote still had it open. 30.1 item 2 shows a closed file can carry zeros after that length, so the note was wrong here and suggested the wrong thing.
- Exit 0: `import-onenote` counted skipped pages in the report only.

### 30.3 What changed

- `error.rs`: a new error kind `ContentMissing`.
- `store.rs`: `ObjectSpace::has_other_contexts_only` (the space has revisions, every label is in a context other than the default one).
- `model.rs`: a page object space with no active view and only other contexts is `ContentMissing` ("page object space (it holds only the page's version history)", hint "OneNote lists this page, but the file holds no content for it"); any other space with no active view is still `BadReference`. The section head now also reads the page metadata the series node repeats (MetaDataObjectsAboveGraphSpace, CachedTitleString), and a page that cannot be read (unreadable or password protected) with no title of its own takes that cached title: by position when the series has one metadata object per page, else the first title for a series of one page (OneNote's series of one page can hold two metadata objects with the same title, 30.1).
- `header.rs`: a file longer than `cbExpectedFileLength` with only zeros after it gives no note at all. With data after it, the note is "the header does not count the last N bytes; what the transaction log commits there is read", with no guess about OneNote being open. A shorter file is still `TruncatedFile`.
- `notecraft-onenote-import`: `Imported.unread` lists every page and section that is not in the new notebook because it could not be read (password protected, damaged, content missing), each with its reason. The report page lists them as before.
- Engine: `file.import_onenote` returns `unread` (`what`, `kind`, `reason`) and puts one line per unread item first in `warnings`, which the app already shows after an import. Opening a notebook stored in OneNote format (`onenote_store::open`, `load_section_file`, `load_group_folder`) adds the same lines to the open warnings, which the app already shows, so a page that is not shown is named.
- `notecraft-cli import-onenote`: when `unread` is not empty, the notebook is still written, each item is named on stderr (`notecraft-cli: warning: the page <section> / <title> could not be read and is not imported: <reason>`, also with `--quiet` and `--json`), `--json` adds `"partial": true`, and the exit code is the new 7, partial result (docs/cli.md, exit codes).

### 30.4 Tests

- `crates/notecraft-onenote/tests/handcheck_4abe5d7.rs`: the structure of 30.1 built with the test builders (`samples::version_history_only_section`: a page that reads, and a series whose page space holds only a version history revision, with a cached title above the graph space): the page is `ContentMissing`, named by the cached title, no `BadReference`; zeros after the header length give no note; data after it gives the reworded note. The private test reads the maintainer's file when `NOTECRAFT_ONENOTE_HANDCHECK` names the folder that holds `handcheck-4abe5d7/Gamma.one` (else it returns): three pages, two read (one with content), the third `ContentMissing` with a title, no `BadReference`, no length note, only zeros after `cbExpectedFileLength`.
- `crates/notecraft-engine/tests/onenote_import.rs` (2): the import names the page in `unread`, `warnings`, and the report; opening the section in place names it in the open warnings.
- `apps/notecraft-cli/tests/import.rs`: exit 7 with the page named on stderr, `"partial": true` with `--json`; a file whose pages all read still exits 0.
- `crates/notecraft-engine/tests/onenote_reload_outside.rs`: the note of 27.3 is checked with the new wording.

### 30.5 Not done, not proven

- The text typed in OneNote cannot be read from this file: it is not in it (30.1 items 3 and 4). Reading "OneNote's latest content" needs a file OneNote wrote it to.
- Why OneNote's later saves of a closed section added only zeros, and whether OneNote would show the text from this file alone. Re-check: after typing in OneNote, close it (File > Exit), wait, copy the `.one` file, and run `cargo xtask onenote-dump --revisions` on the copy (record only the line `space N: ... revisions` counts and whether a page space shows `no view`); then open the copy in OneNote on another profile or machine and say whether the typed text and the added page show.
- 27.2 item 3 guessed that OneNote had the section open; with this file's header in step and zeros after the length, that guess is withdrawn for this lineage of `Gamma.one`. The rule of 27.3 (later transactions with a good checksum) stays: it reads nothing it should not.
- A version page (a page space revision in another context with page content, [MS-ONE] 2.1.17) is not used as a fallback when the default context is missing: this file has none, and which version OneNote would show is not known.
- `convert --to markdown` on a notebook stored in OneNote format leaves an unread page out of the Markdown folder; the open already names it, and the OneNote files are kept under `.notecraft/history/convert`, but the Conversion report does not list it yet.

## 32. Saving while OneNote has the section open (fix/onenote-save-conflict)

This is the maintainer's hand check B on 4abe5d7, which failed.

### 32.1 What was seen, and why

OneNote holds no file handle on an open `.one` (an exclusive ReadWrite open succeeded), so NoteCraft learns of OneNote only after OneNote rewrites the file. After OneNote rewrote Alpha.one (13,088 to 16,576 bytes) while NoteCraft had an unsaved edit, the page showed the conflict bar and also "This page's file was moved or deleted outside NoteCraft."; Keep my version took the bar away, the next `file.sync_onenote` brought it back, and Alpha.one was never written; the sync returned `{"saved":0,"failed":[],"waiting_for_answer":0}` while the status bar said "1 not written".

- The "moved or deleted" line came from the outside-edit path: `outside_text` returned nothing (the re-read went only through the table of contents, matched the section by GUID, and the page by GUID; any of the three failing looked the same), and nothing was mapped to "the file is gone", the page-file flow for markdown pages.
- Keep my version on such a "gone" page took the gone branch of `resolve_current_conflict`, which never recorded the outside file as seen: the section hash stayed the old one, so the next save's hash check (`write_section_plan`) raised the conflict again. That is the loop.
- `file.sync_onenote` counted only Saved, NeedsConfirm, and Failed; a Conflict outcome fell through and was not reported.

Which of the three lookups failed on the maintainer's file is not known (no copy of the file). The fix does not depend on it.

### 32.2 What changed

- `onenote_store::read_outside` re-reads a section and says what it found: `Missing` (the file is gone), `Unreadable(reason)` (there but not readable now, for example while OneNote writes it), or the pages. The re-read tries the table of contents first and then the section file alone, so a table of contents that cannot be read or no longer lists the section does not hide it. `outside_page` adds `PageMissing` (the file was read and the page is not in it).
- The notice under the title says "moved or deleted" only when the section file is really gone ("This page's section file was moved or deleted outside NoteCraft."). A page missing from a readable file says "This page is no longer in its section file. It was deleted or moved in OneNote." An unreadable file changes nothing until the next change or save.
- Keep my version records the section file as it is now as the new base (its hash, `ours` off so a copy is kept aside before the write, ink baselines cleared), on every branch, the "gone" one included. The next save re-reads the file, replaces only this page, copies every other page from OneNote's file, and writes. Pages OneNote added stay. If the file cannot be read, the hash of its bytes is still taken, so the next save says why it failed instead of asking again.
- When the base is taken, the section's other pages follow the file: a clean page shows OneNote's text, a page with unsaved text that OneNote also changed gets its own conflict bar, and the kept text of a page not shown yet is updated.
- A save that finds the file changed but this page as it was (OneNote changed only other pages) merges without asking: it takes the file as the base and writes the page into it, once.
- A file that cannot be read at save time is a failed save with the reason ("... cannot be read: ... It changed outside NoteCraft (OneNote may still be writing it), so NoteCraft will try again"), not a conflict.
- `file.sync_onenote` returns `saved`, `waiting_for_answer` (a count, as before), `waiting` (page and reason for each page that waits for an answer: the conflict bar, the gone question, or the loss question), `failed` (`"<page>: <reason>"`, now also read-only pages and pages with no section file), `not_written`, and `message`. Every page not written is in `waiting` or `failed`. The app toasts the result (`toast-onenote-sync`).
- Wording in OneNote format: the bar says "OneNote changed this section while it was open here. Your version is still open." (`bar-conflict-onenote`) and the status bar "Not saved: OneNote changed this section" (`status-not-saved-onenote-conflict`). Markdown notebooks keep the old strings.

### 32.3 The loss question (`notebook.onenote_confirm_save`, `onenote_cancel_save`)

The loss bar (section 3.4) shows only when the export mapping reports that writing a regenerated page would lose something (`loss_lines`) and the person has not agreed for that page this session. The conflict check runs before the page is mapped, so a page in conflict never reaches the question; that is why the hand check saw neither command. After Keep my version the next save maps the page, and the loss bar appears then if the page loses something; a page that loses nothing (such as text typed into a paragraph) is written without asking. The order is: conflict first, then loss. Nothing was changed here; `file.sync_onenote` now lists a page waiting on the loss question in `waiting` with its reason.

### 32.4 The side observation: `text.set_caret { at }` and the leading space

`at` is a byte offset into the page source, front matter and container markers included (docs/architecture.md section 11, docs/mcp.md, the command's argument help); the code and the docs agree, and neither was changed. Offset 22 lies in the front matter of a OneNote page, so the caret snapped to the first place text can go: the start of the page's first paragraph. To put the caret at the end of a line, find the line in the page text and add its length. The leading space was a real bug: the session kept " EDIT-B", but markdown drops the spaces at the start of a paragraph, so the export mapping wrote the paragraph without it, and the canonical markdown writer trimmed it on the way back. Both now keep up to three leading spaces (four would make a code block). Tests: `caret_offsets_are_bytes_of_the_page_source_and_a_leading_space_is_kept`, `a_leading_space_typed_at_the_start_of_a_paragraph_is_written`, `leading_spaces_of_a_paragraph_are_kept_up_to_three`.

### 32.5 Tests

`crates/notecraft-engine/tests/onenote_save_conflict.rs` (a second session plays OneNote and saves the same section file): Keep my version saves the page and keeps OneNote's change to the other page, with no loop; a save after OneNote changed only another page merges without asking; `file.sync_onenote` names the waiting page and the reason; an unreadable file is a failed save with the reason and no "moved or deleted" line; a moved section file says "moved or deleted"; a page deleted in OneNote says so, and Keep my version writes it back. UI: `the_conflict_bar_names_onenote_only_in_onenote_format`, `the_sync_toast_says_why_a_page_was_not_written`.

### 32.6 Not done, and the re-check

- If OneNote gave a page a new GUID when it rewrote the file (not seen, not ruled out), NoteCraft reads it as a page deleted in OneNote plus a new page, and Keep my version writes the page back next to OneNote's copy: two pages, nothing lost. The re-check below tells.
- Re-check (Windows, Microsoft 365): repeat B. Expected: the bar says "OneNote changed this section while it was open here."; no "moved or deleted" line unless the file was really moved; Keep my version, then `file.sync_onenote` returns `saved: 1`; Alpha.one is written; reopening it in OneNote shows the NoteCraft edit on that page and OneNote's edits on the other pages; the page appears once. If the line "This page is no longer in its section file" shows instead, note it: that is the GUID case above.
## Revision history

| Date | Phase | Change |
|---|---|---|
| 2026-12-04 | 3 | Created: the design for saving and exporting in OneNote's own format (decision 15): writer, reverse mapping, round trip and preservation, the storage format switch with a working copy and sync layer, UI and commands, layering, tests, risks, open questions, and estimates (PR 3.18 to 3.20). |
| 2026-12-04 | 3 | Section 7.2a (new): maintainer decisions on open questions 1, 3, 5, 6; the rest take the recommended answers. |
| 2026-12-05 | 3 | PR 3.20 step 1: section 3 rewritten for option (a2) (maintainer decision 1): the storage seam table, saving through the writer, outside edits through the existing conflict bar, structure changes, media cache, hybrid preservation bar, the drawing block, and the conversion with a journal; sections 4.1, 4.5, 5, 7.1, and 7.3 adjusted; PR 3.20 estimate 190-320 hours. |
| 2026-12-05 | 3 | Section 9 (new): PR 3.19 as built, the differences from the design, the spec corrections found in the step 1 re-read (two CRC variants, the sentinel and override CRC, node and header layouts, observed table of contents ids), preservation as built, and the hand check list of the nine output files. Section 8 stays empty until OneNote opens them. |
| 2026-12-05 | 3 | Section 10 (new): PR 3.20 as built (feat/onenote-export): commands, the OneNote store, outside edits, the loss question, the drawing block, the conversion, the differences from the design, tests, limits, and the hand check. |
| 2026-12-05 | 3 | Section 11 (new) and the section 8 record: OneNote rejected the first files; structure diff tool, read-only declarations with MD5 and the hashed chunk list, the write schema revision, observed layout, bisect files (fix/onenote-writer-accept). |
| 2026-12-05 | 3 | Section 10.6 (new) and 10.2 updated: the Notebook Properties dialog, the conversion journal and crash repair, the Conversion report page, and the backup fallback (feat/notebook-properties). |
| 2026-12-05 | 3 | Section 12 (new) and the section 8 record: the second hand check (batch 2): causes and fixes for C02, C05, the warning marks, and the lost tags; batch 3 (fix/onenote-writer-batch2). |
| 2026-12-05 | 3 | Section 14 (new) and the section 8 record: the third hand check (batch 3): the observed link layout, child levels, the page node identity as the likely cause of the sync mark, the batch 4 files (fix/onenote-writer-batch3). |
| 2026-12-05 | 3 | Section 13 (new, feat/onenote-format-ops): structure changes, search, and the Recycle Bin in a notebook stored in OneNote format as built; the crash-safety ordering instead of a journal; NoteCraft's own Recycle Bin store and why; page versions not built and why; 10.4 narrowed. |
| 2026-12-05 | 3 | Section 15 (new) and the section 8 record: the fourth hand check (batch 4): nesting fixed, the page node detail confirmed as the sync mark cause, R6 probably a collision, the link code review (property order), and the batch 5 link files (fix/onenote-writer-batch4). |
| 2026-12-06 | 3 | Section 16 (new): batch 5 results; the refused pages are caused by `RichEditTextUnicode` without its null terminator, not by the link layout; the terminator is written; batch 6. Section 9 text rule updated. |
| 2026-12-06 | 3 | 16.5 (new): batch 6 results: all six files open; links and non-ASCII text confirmed. |
| 2026-12-06 | 3 | Section 17 (new, feat/onenote-write-ink): the pen look decoded from the attribute object, ink written (one container per stroke, pen attributes, summary, page counters), NoteCraft strokes exported, shapes not written, the drawing block assessed, batch 7. Rows 1.8 and 9.6 updated. |
| 2026-12-06 | 3 | 17.8 (new): batch 7 results: all ten ink files open; ink writing confirmed; the I7 offset is the test placement. |
| 2026-12-06 | 3 | Section 18 (new, feat/onenote-write-shapes): shapes decoded and written, NoteCraft shapes exported, page color and rule lines written, ink alignment checked (mismatch found, fixed), batch 8; 17.3 and 17.7 point to it. |
| 2026-12-07 | 3 | 18.9 (new): batch 8 results: all ten files work; shapes, page color, rule lines, and alignment confirmed. |
| 2026-12-07 | 3 | Section 19 (new, feat/onenote-drawing-tags): drawing unblocked in a notebook stored in OneNote format (decision 7.2a changed), the store writes canvas strokes and shapes and drops the old ink containers only when the ink was touched, the warning for shapes OneNote cannot keep, the session's tag gallery passed to the export, custom tag icons and colors, batch 9. 3.4, 3.9, 7.2a, 12.4 updated. |
| 2026-12-07 | 3 | 19.8 (new): batch 9 results: every item works; drawing in OneNote format and custom tags confirmed. |
| 2026-12-07 | 3 | Phase 3 close, docs part (PR 3.13): update notes on the as-built text that later batches made stale (links, ink, shapes, drawing block). No design change. |
| 2026-12-07 | 3 | Section 20 (new, test/onenote-structure-batch10): batch 10, structure changes opened in OneNote, the generator command, the new-section order fix, and the pending manual checks. Section 8 gains the package and notebook folder rows and the pending rows; 6.6 notes which items are confirmed. |
| 2026-12-07 | 3 | Update note at the start of section 3: OneNote format becomes the native format and markdown becomes import and export (maintainer decision, PR 3.21); the sidecar moves outside the notebook folder. No design change to the sections below. |
| 2026-12-07 | 3 | Section 21 and 20.5 (new, fix/onenote-sidecar-outside): maintainer decision, a notebook in OneNote format keeps no `.notecraft` folder: the marker `notecraft.toml`, the per-user sidecar folder, the one resolver, migration of the older layout, conversion, moved and copied notebooks, the reader skipping dot folders, tests, batch 11; 3.3, 3.10, 7.2, 1.5 and 6.6 point to it; section 8 records batch 10 and the first part of the format switch check. |
| 2026-12-08 | 3 | Section 22 (new, feat/onenote-native-gaps-1): footnotes, definition lists, thematic breaks and simple HTML written as looks OneNote people make, equations written as OneNote objects for the observed kinds and as linear UnicodeMath for the rest, the equation findings and the samples still needed, the command line and MCP server on a OneNote format notebook, batch 12. Row 1.8 updated. |
| 2026-12-08 | 3 | Section 23 (new, feat/onenote-native-gaps-2): templates and the section default template, undo and redo of structure changes (`Op::OneNote`), note tags, page links, and attachments in the search index, the stale section file merge (the flaw check of 23.4), the real created time in the page header, and the page link write gap. 13.1, 13.4, 13.7, 22.7, and 22.10 updated. |
| 2026-12-08 | 3 | Section 24 (new, feat/onenote-links-files): the observed `onenote:` link shape, page and section links written and read back, the missing-link choice, rename rewriting in every section with one undo step, the file attachment root cause and fix, tests, and batch 13. 23.6 and 23.8 and the page link row of the mapping table updated. |
| 2026-12-08 | 3 | Section 25 (new, fix/onenote-attachment-sync): the results of batches 11, 12 and 13 (the relative `onenote:` link form and the section id confirmed), the sync mark on the batch 13 file notebook traced to the bare source path of embedded files (probable), the fix, and batch 14 (the fixed notebook, one variant for each other suspect, a control). Section 8 gains the rows; the unverified notes of 24.1 are removed; 22.5 and 24.9 updated. |
| 2026-12-08 | 3 | Section 26 (new, feat/markdown-export-saveas): `file.export_markdown` and `file.save_as_markdown`, the Export and Save As items, what is written, the report, what is lossy, tests, and what is left for the flip (PR 3.21 step e, first half). |
| 2026-12-08 | 3 | 25.6 (new): batch 14 results, all eleven items clean, V8 included, so the batch 13 mark is not reproduced and the cause stays unconfirmed; section 8 row filled. |
| 2026-12-08 | 3 | Section 28 (new, fix/handcheck-minor): bare `search --tag`, named report items, a To Do with no bullet, the picture prefix not doubled, Export Page to Markdown writes `.md` unless the page has ink or shapes, no empty table row per round trip, and the report file rule with `export --report`. 26.5 and 26.7 updated. |
| 2026-12-08 | 3 | Section 27 (new, fix/onenote-reload-after-onenote-edit): the hand check of 6.6 items 6 and 7 (A.1, A.2, A.5, and B pass; A.3 and A.4 fail), the causes (OneNote appends and writes the header later, the reader stopped at `cTransactionsInLog`; OneNote's table of contents revision repeats every entry; the renamed file kept its display name), the observed sentinel checksum over the whole log (9.3 item 2 corrected), the reader fixes, tests, what is not proven, and the re-check. Section 8 rows and the 6.6 status updated. |
| 2026-12-08 | 3 | Section 29 (new, fix/handcheck-a6-tables): the hand check on 662690f (A.1 to A.5, D, and B pass; A.6 and the table header fail; the dangling reference and the tag completed state), the fixes and tests, the re-check; section 8 rows; the table row of the mapping says a header is the bold first row. |
| 2026-12-09 | 3 | Section 32 (new, fix/onenote-save-conflict): hand check B on 4abe5d7 (fail) traced and fixed: the outside re-read classified (gone, unreadable, page missing), Keep my version records the outside file and the next save merges into it, a save merges without asking when only other pages changed, `file.sync_onenote` reports every page not written with a reason, OneNote wording for the bar and status, the loss question order (32.3), `text.set_caret` offsets and the kept leading space (32.4); 3.5 points to 32. |
| 2026-12-09 | 3 | Section 30 (new, fix/onenote-saved-page-reference): the hand check on 4abe5d7 (checks 1, 2, 4, 5, 6 pass; check 3 fails): the file holds no content for one page (only its version history) and only zeros after `cbExpectedFileLength`; `ContentMissing` with the cached title, the length note dropped for zeros and reworded otherwise, unread pages named by the import, the open, and the CLI (exit 7); tests; 27.2 item 3's guess withdrawn for this file; section 8 rows. |
