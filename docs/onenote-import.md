# OneNote import: design for the file reader (PR 3.16) and the import (PR 3.17)

> Stage: pre-alpha (Phase 2 closed; v0.0.3 next). Last reviewed: 2026-11-09. Last updated: 2026-12-08. Change: tables: a bold first row is read as the markdown header, and CompactID 0 is always the null object (fix/handcheck-a6-tables, docs/onenote-write.md section 29); earlier: 13.9 gains the run rules and the constructs no sample shows (feat/onenote-native-gaps-1); earlier: row Note tags: a custom tag keeps the icon its shape draws (feat/onenote-drawing-tags, docs/onenote-write.md 19.3); earlier: section 13.5 decodes shapes (kinds, box, arrow flag, two geometry forms) and the import maps them to shape objects (feat/onenote-write-shapes); earlier: section 13.2 decodes the pen look (color, width, height, tip, highlighter, transparency) from the attribute object of a stroke, and the shape notes of 13.5 add the container kinds (feat/onenote-write-ink); earlier: section 13.4 notes that links are still flagged by OneNote and points to batch 5 (fix/onenote-writer-batch4); earlier: section 13.4 records the run layout of a link (fix/onenote-writer-batch3); earlier: section 13.8 to 13.11 (new): merged cells, equation LaTeX, file printouts, style ids (feat/onenote-import-more); earlier: section 13 dump flags `--structure` and `--compare` (fix/onenote-writer-accept); earlier: section 14 (new): facts observed while building the writer (PR 3.19); earlier: section 13 (new): observed structures (PR 3.18: ink, page color, rule lines, link targets, section colors and groups, shapes partly); earlier: section 12 (new): findings from the first real files (LZX cabinets, file data store padding, ink titles, section names, report noise); earlier: pointer to docs/onenote-write.md (the design for decision 15); earlier: section 9b (new): observed structures, OneNote save and export in Phase 3, private real files, LZX; earlier: section 11 (new): the import as built (PR 3.17, feat/onenote-import); earlier: section 10 (new): the reader as built (PR 3.16, feat/onenote-reader); earlier: maintainer decisions on all open questions (section 9); earlier: verified every spec reference, section number, name, and constant against the published specs; answered the ink, equation, `.onex`, and OneNote 2007 questions from them; corrected the mapping table and estimates (branch docs/onenote-import-design), awaiting maintainer review before any crate code.

This doc is the design review step of PR 3.16 (build_plan/05-phase-3-polish-parity.md). It fixes the scope, the spec sections the reader implements (checked against the specs, section 0.1), the reader architecture, the mapping table PR 3.17 implements, the test corpus the maintainer builds in OneNote, and the testing plan. No crate code exists yet. The maintainer reviews this doc first.

## 0. Clean-room rule and the verification of the spec references

NoteCraft implements these formats only from Microsoft's published specifications:

- [MS-ONESTORE] OneNote Revision Store File Format (protocol revision 13.3, published 2025-05-20).
- [MS-ONE] OneNote File Format.
- [MS-FSSHTTPB] Binary Requests for File Synchronization via SOAP Protocol (data elements, for the packaged layout).
- The Cabinet format, for `.onepkg`: "Microsoft Cabinet Format" (the Cabinet SDK documentation, published on learn.microsoft.com under previous-versions), which defines CFHEADER, CFFOLDER, CFFILE, and CFDATA but not the compression formats; MSZIP data is specified by [MS-MCI] (Exchange Server Protocols open specification, "MSZIP"). There is no `[MS-CAB]` open specification on learn.microsoft.com; earlier drafts of this doc named one by mistake.
- LZX, for `.onepkg` folders with compression type 3: [MS-PATCH] Binary Patching Protocol, section 2.2 (the LZX DELTA compression and its LZXD bit stream; a Cabinet folder is LZXD without reference data), with the Cabinet Format documentation for the window size in `typeCompress`. Added 2026-12-04 after the first real `.onepkg` used it.
- Ink Serialized Format: published as a PDF, "Ink Serialized Format (ISF) Specification", on the Microsoft Download Center and linked from learn.microsoft.com/en-us/uwp/specifications/ink-serialized-format. It is not an `[MS-ISF]` open specification. Only its landing page was read; see section 9, question 1.

No other implementation's source code or reverse-engineering notes are read, searched, or described, and none is cited here. Code comments cite spec sections.

Exception (maintainer decision, 2026-12-04, section 9b): where the specs above say nothing (ink, shapes, file printouts, page color, rule lines, text link targets, and anything else section 5 marks "not in specs"), the format may be worked out by examining the bytes of OneNote files the maintainer made for this purpose. Only those files are studied; other programs' code, notes, or descriptions of the format are still never read. Every such fact is marked (observed) in this doc, with the sample it came from described structurally, and the reader treats observed structures leniently: anything that does not match is reported, never guessed.

### 0.1 Verification pass (2026-11-09)

The first draft was written without network access. This pass read the published web text of the specs on learn.microsoft.com: all pages of [MS-ONESTORE] (133 table of contents entries), all pages of [MS-ONE] (249), the [MS-FSSHTTPB] sections this doc cites (of 159), the Cabinet Format page, and the [MS-MCI] overview. Marks used below:

- (V): checked against the spec text in this pass; the section number and name are as published.
- (not in specs): searched for in the specs above and absent. The doc does not guess it.
- No mark: still unverified; every such item is also in section 9.

Constants (GUIDs, magic numbers, FileNodeIDs, JCIDs, PropertyIDs) are written here as the spec gives them and cite their section. They are copied into code with a comment naming the section, and unit tests pin them. The spec text is the source for the reader, not this doc.

Corrections the pass made to the first draft:

- The Header structure is [MS-ONESTORE] 2.3.1 (V); `guidFileType` values are now exact. The doc no longer relies on "secondary documentation".
- The packaged layout does not start with unrelated bytes: its first four GUID fields have the same layout as the Header, and `guidFileFormat` (offset 48) tells the two apart (2.3).
- File node names carry their suffixes (for example ObjectDeclaration2RefCountFND, RootObjectReference3FND) and the FileNodeID values are listed (3.2).
- The reader must read the transaction log ([MS-ONESTORE] 2.3.3 (V)), because the committed node count of each file node list comes from it (4.2).
- File data can live outside the section file, in a sibling `<name>_onefiles` folder of `.onebin` files ([MS-ONE] glossary (V), [MS-ONESTORE] 2.5.27 (V)); the reader needs a lookup for it (4.1).
- Ink, shapes, page color, rule lines, merged cells, file printouts, recycle bin, text hyperlink targets, `onenote:` link syntax, and equation structure are not described by [MS-ONE]. The mapping table (section 5) now says so per row.
- Version history pages are separate object spaces, not older revisions of a page (5, Versions row).
- Section groups are not entries in the `.onetoc2` entry list (2.2 and 5).
- `[MS-CAB]` and `[MS-ISF]` were wrong names (above). OneNote 2007 and `.onex` are not mentioned by any of these specs (2.4, 2.6).

Inconsistencies between the specs themselves, copied here as published. The reader keys on [MS-ONESTORE] and on JCIDs, and the corpus tests pin real files:

- [MS-ONE] 2.1.13 (V) lists FileNodeID 0xA1 and 0xA2 for object property sets, and 2.1.5 (V) says file data objects use FileNodeID 0x71. [MS-ONESTORE] 2.4.3 (V) has no such ids: it has 0x0A4 and 0x0A5 (ObjectDeclaration2RefCountFND and its Large form) and 0x072 and 0x073 (ObjectDeclarationFileData3RefCountFND and its Large form).
- [MS-ONE] 2.1.13 (V) gives the JCID 0x0012004D to both jcidParagraphStyleObject and jcidParagraphStyleObjectForText, and 0x00020001 to both TOC property sets (2.2.14, 2.2.15). The reader tells them apart by the property that references them (TextRunFormatting versus ParagraphStyle; TOCEntryIndex_OidIndex).
- [MS-ONESTORE] 2.8.1 (V) says the Packaging Start field is a 32-bit stream object header "with a Header Type of 0x00", while [MS-FSSHTTPB] 2.2.1.5.2 (V) says a 32-bit start header has Header Type 0x2. The packaged reader parses the stream object header by [MS-FSSHTTPB] and checks the type value 0x7A, and a packaged corpus file decides.

## 1. Goals and scope

Goals:

- PR 3.16 (reader): a new crate `notecraft-onenote` that reads the OneNote file types the specs and the corpus support (`.one`, `.onetoc2`, `.onepkg`, and `.onex` only if it turns out to be covered, see 2.4) from bytes into an in-memory OneNote tree, with errors that carry byte offsets and warnings for anything it skipped.
- PR 3.17 (import): maps that tree to `notecraft-model` and the folder format (docs/markdown.md) so that everything NoteCraft can show survives, writes the notebook through the normal save path, and produces an import report page. Entry points: File > Open, drag and drop, command `file.import_onenote`, and the same command from the command line.
- Rows: FM-09 and FM-10 (reading in 3.16, finished by 3.17). This doc changes no parity row.

Out of scope:

- OneNote 2007 sections. No spec describes or names an older format (2.6), so the reader cannot recognize them; they fail as `NotARevisionStore` with a hint.
- Password-protected sections. Detected through ObjectDataEncryptionKeyV2FNDX (FileNodeID 0x07C) and reported as `Encrypted`; the specs do not give the cipher, so decryption (PR 4.3) is an open question (section 9, question 11).
- Writing OneNote files (no export to `.one`). Not in the plan.
- Recycle bin contents: the specs do not describe a recycle bin; pages flagged deleted are skipped (see 4.6).
- Ink and shapes: [MS-ONE] does not describe them (section 5), so they are reported, not imported, unless a spec is found (section 9, question 1).
- Anything OneNote has that NoteCraft lacks goes to docs/post-parity.md, not here.


## 2. File types

### 2.1 Overview

| Type | What it is | Described by |
|---|---|---|
| `.one` | A section: a revision store file holding one section and its pages | [MS-ONESTORE] 2.3.1 Header (V), 3.1 File Header example (V); [MS-ONE] 2.1.14 SectionObjectSpace (V) and 2.2.17 jcidSectionNode (V) for the objects inside |
| `.onetoc2` | The notebook table of contents: a revision store file with the notebook's section list and notebook color | Same binary format as `.one` ([MS-ONE] 2.1.15 Table of Contents (V)); content per [MS-ONE] 2.2.14 jcidPersistablePropertyContainerForTOC (V) and 2.2.15 jcidPersistablePropertyContainerForTOCSection (V) |
| `.onepkg` | A notebook package, assumed to be a Cabinet (CAB) archive holding the notebook folder | CAB structures: Cabinet Format documentation (V). The `.onepkg` layout itself (file names, folders inside the cabinet) is (not in specs): no [MS-ONESTORE], [MS-ONE], or Cabinet page mentions `.onepkg`. Unverified until the corpus shows it. |
| `.onex` | Open question, see 2.4 | (not in specs) |
| Packaged layout | Not a file extension. The same logical revision store, serialized as FSSHTTPB data elements. A `.one` or `.onetoc2` stored on a server has this layout. | [MS-ONESTORE] 2.8 and 2.8.1 Packaging Structure (V), 2.7 (V), 3.5 Reading a File Encoded Using the File Synchronization via SOAP Over HTTP Protocol (V); [MS-FSSHTTPB] 2.2.1.12 Data Element Package (V) |
| `onefiles` folder | File data (pictures, embedded files) can be stored outside the section file | [MS-ONE] glossary (V): the folder sits in the same directory and is named after the file, `section.one` gives `section_onefiles`. [MS-ONESTORE] 2.5.27 (V): a `<file>` reference names a file in it with a UUID name and the extension `onebin`. |

### 2.2 `.one` and `.onetoc2`: identification

Both are revision store files with a common Header ([MS-ONESTORE] 2.3.1 (V)) that MUST be at the beginning of the file. The Header is 1024 bytes (the fields sum to 296 bytes plus `rgbReserved` of 728 bytes). The reader reads the first 1024 bytes and checks, in this order:

1. `guidFileFormat` (offset 48) MUST be `{109ADD3F-911B-49F5-A5D0-1791EDC8AED8}` (V, 2.3.1). If it is `{638DE92F-A6D4-4bc1-9A36-B3FC2511A5B7}` the file is the packaged layout (2.3). Otherwise `NotARevisionStore`.
2. `guidFileType` (offset 0) selects the kind (V, 2.3.1):

   | File | guidFileType |
   |---|---|
   | `.one` | `{7B5C52E4-D88C-4DA7-AEB1-5378D02996D3}` |
   | `.onetoc2` | `{43FF2FA1-EFD9-4C76-9EE2-10EA5722765F}` |

   An unknown `guidFileType` is `UnknownFileType` with offset 0, never a crash. `guidLegacyFileVersion` MUST be all zero and MUST be ignored (V).
3. Version fields, all four with the same value per kind (V, 2.3.1): `ffvLastCodeThatWroteToThisFile`, `ffvOldestCodeThatHasWrittenToThisFile`, `ffvNewestCodeThatHasWrittenToThisFile`, `ffvOldestCodeThatMayReadThisFile` are `0x0000002A` for `.one` and `0x0000001B` for `.onetoc2`. [MS-ONESTORE] 1.6 (V): if `ffvOldestCodeThatMayReadThisFile` is greater than `0x0000002A`, an implementation ignores all other data in the file. The reader applies that as `UnsupportedVersion`, using the per-kind value from the table (`0x1B` for `.onetoc2` is our reading; the spec states the rule for `0x2A` only). Any other value in the writer fields is the warning `NewerWriter`, not an error.
4. `guidFile` identifies the file. `guidAncestor` is the `guidFile` of the table of contents file (V, 2.3.1, citing [MS-ONE] 2.1.15), or all zero for none. The spec's table puts the table of contents file in the same directory as a `.one`, and in the parent directory of a `.onetoc2`; so a `.onetoc2` inside a subfolder is the table of contents of a section group, pointing at its parent's. `crcName` is the CRC (2.1.2) of the file name in UTF-16 with a trailing NUL.
5. `cTransactionsInLog` MUST NOT be zero. `fcrTransactionLog` and `fcrFileNodeListRoot` (both FileChunkReference64x32) MUST NOT be fcrZero or fcrNil. `fcrHashedChunkList` and `fcrFreeChunkList` may be fcrZero or fcrNil (the list does not exist). The legacy fields (`fcrLegacyFreeChunkList` = fcrZero, `fcrLegacyTransactionLog` = fcrNil, `fcrLegacyFileNodeListRoot` = fcrNil, `cbLegacyExpectedFileLength` = 0) are checked leniently: a mismatch is a warning. `grfDebugLogFlags` MUST be zero and `fcrDebugLog`, `fcrAllocVerificationFreeChunkList` MUST be fcrZero, all ignored (V). `fcrNil` is stp all ones and cb zero; `fcrZero` is both zero (V, 2.2.4). Every reference is bounds checked against the real input length. `cbExpectedFileLength` differing from the input length is the warning `TruncatedFile`, and reading continues with what is there.

OneNote 2007 sections: see 2.6.

### 2.3 Packaged layout (server copies, and anything written by the packaged writer)

Per [MS-ONESTORE] 2.8.1 Packaging Structure (V), the layout is, from byte 0: `guidFileType` (16 bytes; MUST be the `.one` value `{7B5C52E4-D88C-4DA7-AEB1-5378D02996D3}` as written, even for a table of contents file), `guidFile`, `guidLegacyFileVersion`, `guidFileFormat` (MUST be `{638DE92F-A6D4-4bc1-9A36-B3FC2511A5B7}`), `rgbReserved` (4 bytes, zero), Packaging Start (4 bytes, a 32-bit stream object header, type 0x7A, see the inconsistency note in 0.1), the Storage Index Extended GUID, `guidCellSchemaId` (16 bytes), the Data Element Package ([MS-FSSHTTPB] 2.2.1.12 (V)), and Packaging End (2 bytes, MUST be `0x1EB`, a 16-bit stream object header end of type 0x7A). `guidCellSchemaId` tells the file kind (V):

| File | guidCellSchemaId (also the storage manifest schema GUID, 2.7.1 (V)) |
|---|---|
| `.one` | `{1F937CB4-B26F-445F-B9F8-17E20160E461}` |
| `.onetoc2` | `{E4DBFD38-E5C7-408B-A8A1-0E7B421E1F5F}` |

So the first 64 bytes have the same field layout in both formats; the revision store Header and the Packaging Structure are told apart by `guidFileFormat` at offset 48. The reader checks that field, then reads the Header or the Packaging Structure. Section 4.2 says how the packaged layout is read.

### 2.4 `.onex`: not in the specs

None of [MS-ONESTORE], [MS-ONE], [MS-FSSHTTPB], or the Cabinet Format documentation mentions `.onex` (searched the full text of all four; no hit). So this doc still cannot tell what `.onex` is. The plan says to identify `.onex` from real files. The corpus checklist (section 7.2) asks the maintainer to export `.onex` and record exactly:

1. The OneNote version and the exact steps or menu wording that produced the `.onex`, and what OneNote does when asked to open one.
2. Size, and the first 64 bytes in hex of each file (the reader author interprets them; the maintainer need not).
3. Whether it starts with `PK` (a ZIP style package), `MSCF` (a CAB), a revision store header (matches 2.2 check 1 and 2), a packaging structure (matches 2.3), or something else.

Decision table, applied once the files exist:

| Observed | Action |
|---|---|
| Revision store header (2.2) with a known `guidFileType` | Same reader as `.one`; record the `guidFileType` here |
| Packaging structure (2.3) | Same reader as the packaged layout |
| CAB (`MSCF`) | Same unpacking as `.onepkg` (4.3) |
| Anything else (ZIP package, custom container, encrypted) | Stop. Do not reverse-engineer. Ask the maintainer whether to drop `.onex` from PR 3.16 and 3.17 scope or to find a Microsoft spec for it. Record the outcome here. |

Until the corpus exists, the reader recognizes files by content, never by extension, and File > Open lists `.onex` only if the table lands on one of the first three rows.

### 2.5 Sniffing order for any input

Extensions are hints only. `sniff(&[u8]) -> FileKind` looks at the first 1024 bytes: `MSCF` (0x4D 0x53 0x43 0x46, Cabinet Format CFHEADER.signature (V); CAB, `.onepkg`); otherwise `guidFileFormat` at offset 48 (2.2 and 2.3): revision store header (kind from `guidFileType`) or packaging structure (kind from `guidCellSchemaId`); otherwise unknown. Truncated or malformed input yields an error with the offset where the check failed.

### 2.6 OneNote 2007 sections: not in the specs

[MS-ONESTORE] covers `.one` and `.onetoc2` with `guidFileFormat` `{109ADD3F-...}` only (1.5 (V), 2.3.1 (V)). None of the specs names or describes an older OneNote format (the only hits for "2007" are references to a Unicode version and to Outlook). So there is no spec signature for OneNote 2007 sections. A file that fails the checks of 2.2 and 2.3 is `NotARevisionStore`, with a hint in the message that it may come from an older OneNote version. The error kind `OneNote2007` is dropped from 4.4. This answers the former open question 3: no signature can be written from the specs.

## 3. Spec map used by the reader

### 3.1 Layers and sections

| Layer | Spec section | Content |
|---|---|---|
| File header | [MS-ONESTORE] 2.3.1 Header (V); 3.1 File Header example (V) | Section 2.2 above |
| Chunk references | [MS-ONESTORE] 2.2.4 File Chunk Reference (V): 2.2.4.1 FileChunkReference32 (V), 2.2.4.2 FileNodeChunkReference (V), 2.2.4.3 FileChunkReference64 (V), 2.2.4.4 FileChunkReference64x32 (V) | Offset (stp) and size (cb) pairs; fcrNil and fcrZero are defined in 2.2.4; the reader checks every reference against the input length and against already visited ranges |
| Transaction log | [MS-ONESTORE] 2.3.3 Transaction Log (V), 2.3.3.1 TransactionLogFragment (V), 2.3.3.2 TransactionEntry (V) | Per transaction, a list of (FileNodeListID, new node count) entries ended by a sentinel (srcID 0x00000001). Only the first `cTransactionsInLog` transactions are committed; later entries and the nodes they add MUST be ignored. The last committed entry for a list gives how many nodes of that list are valid. |
| Hashed chunk list | [MS-ONESTORE] 2.3.4 Hashed Chunk List (V), 2.3.4.1 HashedChunkDescriptor2FND (V) | Optional integrity data; read leniently, a mismatch is a warning |
| Free chunk list | [MS-ONESTORE] 2.3.2 and 2.3.2.1 FreeChunkListFragment (V) | Not needed to read; skipped |
| File node lists | [MS-ONESTORE] 2.4 File Node List (V), 2.4.1 FileNodeListFragment (V), 2.4.2 FileNodeListHeader (V) | A fragment is a 16-byte header (uintMagic 0xA4567AB1F5F7F4C4 (V), FileNodeListID at least 0x00000010 (V), nFragmentSequence starting at 0 and sequential (V)), the file nodes, padding, `nextFragment` (FileChunkReference64x32, fcrNil for the last fragment), and an 8-byte footer 0x8BC215C38233BA4B (V). A list ends at a ChunkTerminatorFND (0x0FF), when fewer than 4 bytes remain before `nextFragment`, or when the committed node count from the transaction log is reached (in that case `nextFragment` is ignored). |
| File nodes | [MS-ONESTORE] 2.4.3 FileNode (V) | 32-bit header: FileNodeID (10 bits), Size (13 bits), StpFormat (2 bits), CbFormat (2 bits), BaseType (4 bits; 0 no reference, 1 reference to data, 2 reference to a file node list), Reserved (1 bit, MUST be 1). StpFormat: 8 bytes, 4 bytes, 2 bytes compressed, 4 bytes compressed. CbFormat: 4 bytes, 8 bytes, 1 byte compressed, 2 bytes compressed. A compressed stp or cb is multiplied by 8. |
| Root file node list | [MS-ONESTORE] 2.1.14 Root File Node List (V) | Starts at `Header.fcrFileNodeListRoot`. Only: one or more ObjectSpaceManifestListReferenceFND (0x008), exactly one ObjectSpaceManifestRootFND (0x004), zero or one FileDataStoreListReferenceFND (0x090) |
| Object space | [MS-ONESTORE] 2.1.4 Object Space (V), 2.1.6 Object Space Manifest List (V), 2.1.7 Root Object (V), 3.3 Root Object Space (V) | Object space manifest list, revision manifest lists, object group lists |
| Revisions | [MS-ONESTORE] 2.1.8 Revision (V), 2.1.9 Revision Manifest (V), 2.1.10 Revision Manifest List (V), 2.1.11 Context (V), 2.1.12 Revision Role (V), 2.1.13 Object Group (V) | A role is a 4-byte integer; 0x00000001 is the active view. Later FileNodes for the same (context, role) pair override earlier ones. Dependency overrides patch objects. |
| Objects | [MS-ONESTORE] 2.6.1 ObjectSpaceObjectPropSet (V), 2.6.2 to 2.6.4 ObjectSpaceObjectStreamOfOIDs, OfOSIDs, OfContextIDs (V), 2.6.5 ObjectSpaceObjectStreamHeader (V), 2.6.6 PropertyID (V), 2.6.7 PropertySet (V), 2.6.8 prtFourBytesOfLengthFollowedByData (V), 2.6.9 prtArrayOfPropertyValues (V), 2.6.14 JCID (V), 2.2.1 ExtendedGUID (V), 2.2.2 CompactID (V), 2.1.3 Global Identification Table (V) | Property sets with typed values. PropertyID is 26 bits of id plus 5 bits of type (V, 2.6.6): 0x1 NoData, 0x2 Bool, 0x3 one byte, 0x4 two bytes, 0x5 four bytes, 0x6 eight bytes, 0x7 length-prefixed data, 0x8 ObjectID, 0x9 array of ObjectIDs, 0xA ObjectSpaceID, 0xB array of ObjectSpaceIDs, 0xC ContextID, 0xD array of ContextIDs, 0x10 array of property values, 0x11 child PropertySet. CompactID is 8 bits n plus 24 bits guidIndex into the global identification table (V, 2.2.2). JCID: 2 bytes index plus the flags IsBinary, IsPropertySet, IsGraphNode (ignored), IsFileData, IsReadOnly (V, 2.6.14). |
| File data store | [MS-ONESTORE] 2.5.21 FileDataStoreListReferenceFND (V), 2.5.22 FileDataStoreObjectReferenceFND (V), 2.6.13 FileDataStoreObject (V), 2.5.27 and 2.5.28 ObjectDeclarationFileData3RefCountFND and LargeRefCountFND (V) | FileDataStoreObject: guidHeader `{BDE316E7-2665-4511-A4C4-8D4D0B7A9EAC}`, cbLength (8), 4 unused, 8 reserved, FileData padded to 8 bytes, guidFooter `{71FBA722-0F79-4A0B-BB13-899256426B24}` (V). A FileDataReference begins with `<file>` (a `.onebin` in the onefiles folder), `<ifndf>` (a FileDataStoreObject by GUID), or `<invfdo>` (invalid) (V). |
| Encryption | [MS-ONESTORE] 2.5.19 ObjectDataEncryptionKeyV2FNDX (V) | FileNodeID 0x07C. Its data: header 0xFB6BA385DAD1A067, encryption data (MUST be ignored), footer 0x2649294F8E198B3C (V). The specs identify an encrypted object space; they do not specify the cipher or key derivation ((not in specs); see open question 11). |
| Packaged layout | [MS-ONESTORE] 2.8.1 (V), 3.5 (V), 2.7.1 to 2.7.8 (V); [MS-FSSHTTPB] 2.2.1.12 Data Element Package (V), 2.2.1.12.1 Data Element Types (V), 2.2.1.12.2 Storage Index Data Element (V), 2.2.1.12.3 Storage Manifest (V), 2.2.1.12.4 Cell Manifest (V), 2.2.1.12.5 Revision Manifest Data Elements (V), 2.2.1.12.6 Object Group Data Elements (V) with 2.2.1.12.6.1 Object Declaration, .2 Object Data BLOB Declaration, .4 Object Data, .5 Object Data BLOB Reference, 2.2.1.12.8 Object Data BLOB Data Elements (V) | See 4.2. Data element types: Storage Index 0x01, Storage Manifest 0x02, Cell Manifest 0x03, Revision Manifest 0x04, Object Group 0x05, Data Element Fragment 0x06, Object Data BLOB 0x0A (V). |
| Object model | [MS-ONE] 2.1.13 Property Sets (V) and 2.1.12 Properties (V) (the JCID and PropertyID tables), 2.2 Complex Types (V), 2.3 Simple Types (V) | See section 5. Properties not in the 2.1.12 table, and property sets not in the 2.1.13 table, MUST be ignored and MUST be rewritten as read (V); the reader keeps them as Unknown. |
| `.onepkg` | Microsoft Cabinet Format documentation (V): CFHEADER, CFFOLDER, CFFILE, CFDATA; [MS-MCI] (V) for MSZIP | See 4.3 |

### 3.2 FileNodeIDs the reader decodes ([MS-ONESTORE] 2.4.3 table (V), structure section in brackets)

| Id | Structure | Id | Structure |
|---|---|---|---|
| 0x004 | ObjectSpaceManifestRootFND [2.5.1] | 0x05A | RootObjectReference3FND [2.5.16] |
| 0x008 | ObjectSpaceManifestListReferenceFND [2.5.2] | 0x05C | RevisionRoleDeclarationFND [2.5.17] |
| 0x00C | ObjectSpaceManifestListStartFND [2.5.3] | 0x05D | RevisionRoleAndContextDeclarationFND [2.5.18] |
| 0x010 | RevisionManifestListReferenceFND [2.5.4] | 0x072 | ObjectDeclarationFileData3RefCountFND [2.5.27] |
| 0x014 | RevisionManifestListStartFND [2.5.5] | 0x073 | ObjectDeclarationFileData3LargeRefCountFND [2.5.28] |
| 0x01B | RevisionManifestStart4FND [2.5.6] | 0x07C | ObjectDataEncryptionKeyV2FNDX [2.5.19] |
| 0x01C | RevisionManifestEndFND (no data) | 0x084 | ObjectInfoDependencyOverridesFND [2.5.20] |
| 0x01E | RevisionManifestStart6FND [2.5.7] | 0x08C | DataSignatureGroupDefinitionFND [2.5.33] |
| 0x01F | RevisionManifestStart7FND [2.5.8] | 0x090 | FileDataStoreListReferenceFND [2.5.21] |
| 0x021 | GlobalIdTableStartFNDX [2.5.9] | 0x094 | FileDataStoreObjectReferenceFND [2.5.22] |
| 0x022 | GlobalIdTableStart2FND (no data) | 0x0A4 | ObjectDeclaration2RefCountFND [2.5.25] |
| 0x024 | GlobalIdTableEntryFNDX [2.5.10] | 0x0A5 | ObjectDeclaration2LargeRefCountFND [2.5.26] |
| 0x025 | GlobalIdTableEntry2FNDX [2.5.11] | 0x0B0 | ObjectGroupListReferenceFND [2.5.31] |
| 0x026 | GlobalIdTableEntry3FNDX [2.5.12] | 0x0B4 | ObjectGroupStartFND [2.5.32] |
| 0x028 | GlobalIdTableEndFNDX (no data) | 0x0B8 | ObjectGroupEndFND (no data) |
| 0x02D | ObjectDeclarationWithRefCountFNDX [2.5.23] | 0x0C2 | HashedChunkDescriptor2FND [2.3.4.1] |
| 0x02E | ObjectDeclarationWithRefCount2FNDX [2.5.24] | 0x0C4 | ReadOnlyObjectDeclaration2RefCountFND [2.5.29] |
| 0x041 | ObjectRevisionWithRefCountFNDX [2.5.13] | 0x0C5 | ReadOnlyObjectDeclaration2LargeRefCountFND [2.5.30] |
| 0x042 | ObjectRevisionWithRefCount2FNDX [2.5.14] | 0x0FF | ChunkTerminatorFND (no data) |
| 0x059 | RootObjectReference2FNDX [2.5.15] | | |

The spec also marks which ids occur in `.one`, `.onetoc2`, or both (2.4.3); the reader accepts any listed id in either kind and does not reject on that column, because the published column is hard to read reliably and the files decide. This is a leniency decision, not a spec rule. The RootObjectReference3FND `rootRole` values for [MS-ONE] files are 0x00000001 default content root, 0x00000002 metadata root, 0x00000004 version metadata root ([MS-ONE] 2.1.8 (V)); [MS-ONESTORE] 2.7.4 (V) also lists 0x00000003 as the encryption key root.

Section numbers without (V) fall under section 9.

## 4. Reader architecture: crate `notecraft-onenote`

### 4.1 Crate facts

- Layer L2. Depends on `notecraft-core` and `notecraft-model` only, plus the pure-Rust crates in 4.3. No file I/O: every entry point takes bytes, or a caller supplied lookup for sibling files. Builds for wasm32 (`cargo xtask wasm`). No `unsafe`, no `unwrap`, `expect`, or `panic!` outside tests.
- Entry points:
  - `sniff(bytes) -> FileKind`.
  - `read_section(bytes, lookup, opts) -> Result<Read<Section>, ReadError>` where `Read<T> { value, warnings }`; `lookup` is the caller supplied way to fetch sibling bytes, here the `<name>_onefiles/<uuid>.onebin` files that `<file>` references point to (2.1). A missing file is a warning and the object keeps no data.
  - `read_toc(bytes, opts) -> Result<Read<Toc>, ReadError>` (section order, groups, colors, section file names).
  - `read_notebook(toc_bytes, lookup, opts)`: the caller (engine, which does file I/O) supplies a lookup from a relative path to bytes for the sibling `.one` files.
  - `read_package(bytes, opts) -> Result<Read<Notebook>, ReadError>`: unpack the CAB in memory, read the `.onetoc2`, read each section. A section that fails becomes a warning plus a `Skipped` entry, so one bad section does not lose the notebook.
- Output: an in-memory OneNote tree (`Notebook`, `SectionGroup`, `Section`, `Page`, `Outline`, `OutlineElement`, `RichText`, `Table`, `Image`, `Ink`, `EmbeddedFile`, and so on) that follows [MS-ONE] and does not use NoteCraft content types. `notecraft-model` supplies shared small types (colors, ids, dates, geometry). Mapping to NoteCraft content is PR 3.17.

### 4.2 Layers

1. Bytes and cursor: a bounds checked reader with an absolute offset; every read returns `Err(ReadError { kind: Eof, offset, .. })` on overrun.
2. Header (2.2) and sniff.
3. Transaction log (3.1): read the `TransactionLogFragment` chain from `fcrTransactionLog`, keep only the first `cTransactionsInLog` transactions, and build the map FileNodeListID to committed node count. Then file node lists: follow `FileNodeListFragment` chains from a reference, stop at the committed count. Guards: fragment count cap, a visited set of offsets to stop cycles, magic and footer checks, `cb` must fit in the input.
4. File nodes: decode node id, size, StpFormat, CbFormat, and base type (inline data, reference to a list, reference to data), expanding compressed references (3.1). Unknown node ids are skipped by size with warning `UnknownFileNode`. Node ids are those of 3.2.
5. Object spaces: root list to object space manifests to revision manifest lists to revisions (with roles) to object group lists to object declarations. Build per revision a map from `ExtendedGuid` to object declaration. The view of the active revision (role 0x00000001, default context) feeds the object model. Page versions are not older revisions: they are separate object spaces found through the version history object space (section 5, Versions row).
6. Object properties: parse `ObjectSpaceObjectPropSet` into a typed property list in file order, using the PropertyID type codes of 3.1. Unknown property ids and unknown JCIDs are kept as `Unknown` and warned about (deduplicated by id), as [MS-ONE] 2.1.12 and 2.1.13 require them to be ignored and preserved.
7. Object model: walk from the root object of each object space with typed accessors per [MS-ONE] property, resolving object references through CompactID and the global id table. The walk uses an explicit stack or a depth limit, never unbounded recursion.

Packaged layout (per [MS-ONESTORE] 2.8.1 (V), 2.7 (V), and 3.5 (V)): parse the Data Element Package into data elements, each with a type (3.1), Extended GUID, and serial number ([MS-FSSHTTPB] 2.2.1.12 (V)). As 3.5 describes: read the Packaging Structure to get the file kind; read the Storage Index (2.2.1.12.2) and the Storage Manifest (2.2.1.12.3); the Storage Manifest (2.7.1) names the Data Root; take the Cell ID from it; find the matching Storage Index Cell Mapping and the Cell Manifest (2.2.1.12.4) for its current revision; map that revision through the Storage Index Revision Mapping to the Revision Manifest (2.2.1.12.5); then read its Object Group references and each Object Group element (2.2.1.12.6) for Object Data (an ObjectSpaceObjectPropSet) or an Object Data BLOB Reference (file data, 2.7.6). Objects are declared with the JCID in a Static Object MetaData declaration (partition 4). CompactIDs are not used: the mapping table of 2.7.8 (V) is built from the Object Data's extended GUID and cell id arrays instead. The default context ExtendedGUID `{00000000-0000-0000-0000-000000000000}, 0` is transmitted as `{84DEFAB9-AAA3-4A0D-A3A8-520C77AC7073}, 1` (2.7.3 (V)). The output is the same object space, revision, and object structures as the desktop layout, so layers 6 and 7 are shared; only the container parsing (3 to 5) differs. FSSHTTPB compact integers and stream objects follow the common types of [MS-FSSHTTPB]; every variable length value is capped by 4.5.

### 4.3 `.onepkg` (Cabinet)

`read_package(bytes)`: parse CFHEADER (signature `MSCF`; `reserved1` to `reserved3` are zero; `versionMajor`/`versionMinor` are 1.3 in the spec's sample; `cbCabinet`, `coffFiles`, `cFolders`, `cFiles`, `flags`; the optional reserve sizes `cbCFHeader` 0 to 60 000, `cbCFFolder` and `cbCFData` 0 to 255 when flag 0x0004 is set), enumerate CFFOLDER (`coffCabStart`, `cCFData`, `typeCompress`) and CFFILE (`cbFile`, `uoffFolderStart`, `iFolder`, `szName`, with `_A_NAME_IS_UTF` 0x80 meaning UTF-8 names) entries, decompress CFDATA blocks (each MSZIP block starts with the bytes 0x43 0x4B and decompresses to at most 32 KiB; compression none, MSZIP, or LZX ([MS-PATCH] 2.2, added 2026-12-04, section 12); any other method is an error), produce `(sanitized path, Vec<u8>)` in memory. All sources: Cabinet Format documentation (V) and [MS-MCI] (V). The `csum` of a CFDATA block is zero or the CSUMCompute XOR checksum given in the documentation; a mismatch is a warning.

Candidate pure-Rust crates (licenses and wasm builds to be confirmed with `cargo deny` and a wasm build at implementation):

| Crate | License (to confirm) | Notes |
|---|---|---|
| `cab` | MIT | Reads Cabinet files over `Read + Seek`; supports uncompressed, MSZIP, and LZX through pure-Rust dependencies. First choice. Check that its dependencies are permissive and wasm-clean and that it exposes uncompressed sizes before extraction (needed for the budgets below). |
| own reader over `flate2` (pure-Rust `miniz_oxide` backend) | MIT OR Apache-2.0 | Fallback: a small CFHEADER/CFFOLDER/CFFILE/CFDATA reader written from the Cabinet Format documentation and [MS-MCI], MSZIP only. Choose it if `cab` fails the budget or license checks. |

Safety:

- Entry count at most 10 000; per entry uncompressed at most 256 MiB; total uncompressed at most 1 GiB; compression ratio at most 200:1 per entry. The declared size from CFFILE is checked first and the bytes actually produced are counted too, so a lying header cannot exceed the caps.
- Path checks on every CFFILE name: convert `\` to `/`; reject (skip with warning `UnsafePath`) names that are absolute, have a drive letter, contain a `..` component, contain NUL or control characters, or normalize to empty; collapse repeated separators; reject duplicates after case folding. The package is unpacked in memory, but the caller may write sections out, so only the sanitized name is exposed.
- Only `.one` and `.onetoc2` entries are read; other entries are listed in the report as skipped.
- A multi-cabinet set (flags 0x0001 previous and 0x0002 next cabinet, or `iFolder` 0xFFFD, 0xFFFE, 0xFFFF for continued files) is `Unsupported`; a `.onepkg` is expected to be one cabinet (unverified, 2.1). `szName` is at most 255 bytes plus NUL in the header fields; names are bounded by the entry caps.

### 4.4 Errors and warnings

```
ReadError { kind: ReadErrorKind, offset: u64, context: &'static str }
ReadErrorKind: Eof, BadMagic, BadGuid, UnsupportedVersion, Encrypted,
  NotARevisionStore, UnknownFileType, BadReference, Cycle, LimitExceeded(Limit),
  BadProperty, BadCab, UnsafePath, Utf16, Unsupported
```

Warnings are `ReadWarning { kind, offset, detail }`: UnknownFileNode, UnknownProperty, UnknownObject (a JCID not in [MS-ONE] 2.1.13, for example ink), TruncatedFile, DanglingObjectReference, SkippedRecycleBin, LimitedString (string cut at the cap), UnsafePath, SkippedSection, NewerWriter, and anything else lenient reading skipped. Kinds are stable and machine readable, so the PR 3.17 import report lists them with counts and the first offset. An error ends only the smallest enclosing unit where possible (object, page, section, package entry): a page that fails becomes `Page::Unreadable { error }` plus a warning, and the section's other pages still import.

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

Encrypted sections (reported `Encrypted`), and objects with a JCID or property the specs do not list (kept as `Unknown`, reported). Pages with IsDeletedGraphSpaceContent are read as normal pages but marked `deleted`; the import skips them and the report counts them (open question 4). Conflict pages are read the same way and skipped.


## 5. Mapping table for PR 3.17

Names are [MS-ONE] structure and property names, checked in the verification pass (V); the PropertyID values are in [MS-ONE] 2.1.12 (V) and the JCID values in 2.1.13 (V). "Test" names the golden file in `crates/notecraft-onenote/tests/corpus/` (section 7) that PR 3.17 imports and compares. The final column says what is lossy or not in the specs. Units from the spec: offsets and widths are floating point in half-inch increments ([MS-ONE] 2.3.18, 2.3.21, 2.3.6 (V)); font size is in half points, 12 to 288 (2.3.16 (V)); `Time32` counts seconds from 1980-01-01 00:00:00 UTC (2.3.1 (V)); `TopologyCreationTimeStamp` and `LastModifiedTimeStamp` are FILETIME (2.3.32, 2.3.66 (V)); colors are COLORREF (2.2.8) or Color with a, r, g, b bytes (2.2.7 (V)).

| OneNote content | [MS-ONE] object and properties | NoteCraft target | Lossy | Test |
|---|---|---|---|---|
| Notebook | `.onetoc2` default content root jcidPersistablePropertyContainerForTOC, JCID 0x00020001 (2.2.14 (V)): TOCEntryIndex_OidIndex (2.2.96 (V)), NotebookColor (2.2.95 (V)), EnableHistory (2.3.103 (V)). Each entry is a jcidPersistablePropertyContainerForTOCSection (2.2.15 (V)): FileIdentityGuid (2.2.93, equals the section's `Header.guidFile`), NotebookElementOrderingID (2.3.102), FolderChildFilename (2.2.94), NotebookColor (0xFFFFFFFF means no color) | Notebook folder (markdown.md 2.1, 2.2); section order from NotebookElementOrderingID | Notebook color has no home unless NoteCraft keeps one: dropped with a report line | `nb-groups` |
| Section group | (not in specs) as an entry: TOCEntryIndex_OidIndex lists only section entries, although 2.2.14 says a child can be "a section or a subdirectory". A group is a subdirectory with its own `.onetoc2` whose `guidAncestor` is the parent's `guidFile` (2.3.1 (V)); its name is then the directory name and its color the nested TOC's NotebookColor. How a group's position among sections is stored is (not in specs). | A group is a folder with order files (markdown.md 2.1, 2.2) | Group position and name rules are unverified (open question 7); if the corpus shows no group data, groups are ordered by name and reported | `nb-groups` |
| Section | Section object space (2.1.14 (V)): jcidSectionNode, JCID 0x00060007 (2.2.17 (V)) with ElementChildNodesOfSection (2.2.48 (V), page series) and TopologyCreationTimeStamp; metadata root jcidSectionMetaData, JCID 0x00020031 (2.2.31 (V)) with SectionDisplayName (2.2.91 (V), overrides the file name) and NotebookColor (MUST be set) | Section folder (markdown.md 2.2), name and color in the section settings | Folder name is the display name sanitized by markdown.md 2.3 | `sec-basic` |
| Page | Page series jcidPageSeriesNode, JCID 0x00060008 (2.2.18 (V)) whose ChildGraphSpaceElementNodes (2.2.65 (V)) is the ordered array of page object space ids; the first page of a series is top level, the rest are subpages (1.3.2 (V)). Each page is a PageObjectSpace (2.1.10 (V)): default root jcidPageManifestNode (JCID 0x00060037, 2.2.34), metadata root jcidPageMetaData (JCID 0x00020030, 2.2.30 (V)) with PageLevel (2.3.74), CachedTitleString (2.2.62), TopologyCreationTimeStamp; page content (reached through the manifest's ContentChildNodes) in jcidPageNode (JCID 0x0006000B, 2.2.19 (V)) | Page file in the section; subpage level as indent in the section order file (markdown.md 2.3); dates in frontmatter `created` and `modified` (markdown.md 3.1) | Created time is the page metadata's TopologyCreationTimeStamp (FILETIME); modified time is the page node's LastModifiedTime (Time32). Both UTC. | `page-basic` |
| Page title | jcidTitleNode, JCID 0x0006002C (2.2.29 (V)), found through the page node's StructureElementChildNodes (2.2.64); outlines flagged IsTitleText, IsTitleDate, and rich text flagged IsTitleTime (2.1.16 (V)); CachedTitleStringFromPage (2.2.63) | First heading or frontmatter `title` (markdown.md 3.1) | Title formatting beyond text dropped | `page-basic` |
| Page size and margins | jcidPageNode: PageWidth (2.3.6), PageHeight (2.3.7), PageSize enumeration (2.3.36 (V); 0 means auto size, with ISO and ANSI sizes listed), PortraitPage, PageMarginTop, Bottom, Left, Right, PageMarginOriginX and Y | `notecraft:` page style keys (markdown.md 2.5) | Page color and rule lines are (not in specs): jcidPageNode has no property for them. They cannot be imported; the corpus `Layout` page tells whether OneNote stores them in an object the specs do not describe. | `page-style` |
| Outline | jcidOutlineNode, JCID 0x0006000C (2.2.20 (V)): OffsetFromParentHoriz and OffsetFromParentVert (set for outlines not inside a title), LayoutMaxWidth, LayoutMaxHeight, LayoutMinimumOutlineWidth (2.3.49), IsLayoutSizeSetByUser | Note container with x, y, width in the canvas block (markdown.md 3.3, 3.4) | Half-inch units converted to NoteCraft units; auto growth rules differ; sizes taken as stored | `outline-layout` |
| Outline element tree | jcidOutlineElementNode, JCID 0x0006000D (2.2.21 (V)): ElementChildNodes (children, 2.2.52), ContentChildNodes (2.2.46), OutlineElementChildLevel (2.3.8, indent), ListNodes (2.2.57 (V)); jcidOutlineGroup, JCID 0x00060019 (2.2.22) | Nested lists and paragraphs inside the container (markdown.md 3.2) | Indent without a list becomes an extra indent, reported if used | `outline-nesting` |
| Rich text | jcidRichTextOENode, JCID 0x0006000E (2.2.23 (V)): text in RichEditTextUnicode (2.2.5 (V), null-terminated UTF-16 WzInAtom) or TextExtendedAscii (2.2.89 (V)); TextRunIndex (2.2.76 (V), run end positions), TextRunFormatting (2.2.77 (V), one jcidParagraphStyleObjectForText per run); per run: Bold, Italic, Underline, UnderlineType, Strikethrough, Superscript, Subscript, Font, FontSize, FontColor, Highlight (COLORREF, 2.2.6), LanguageID, Charset (2.3.55), Hidden, MathFormatting, Hyperlink (2.2.43 (V)); paragraph: ParagraphAlignment (left, center, right, 2.3.94 (V)), ParagraphSpaceBefore and After, ParagraphLineSpacingExact | Markdown text with the markers of markdown.md 3.2 (bold, italic, underline, strike, sub and superscript, highlight colors) | Per run fonts, sizes, colors that markdown.md 3.2 has no form for are dropped with counts. TextRunData and TextRunDataObject (2.2.90, 2.2.82 (V)) SHOULD be empty and are ignored. | `text-format` |
| Styles (observed, see 13.11) | jcidParagraphStyleObject (2.2.44 (V)) with ParagraphStyleId (2.2.83 (V)): "the name of the style", default "Normal"; NextStyle | Heading levels, code, quote blocks (markdown.md 3.2) | The names "Heading 1" to "Heading 6", "Code", "Quote", "Citation" are (not in specs): the spec only says the id is a string. The mapping matches names seen in the corpus and keeps unknown names as plain paragraphs (open question 8). Redefined styles are baked into run formatting. | `text-styles` |
| Bullet and number lists | jcidNumberListNode, JCID 0x00060012 (2.2.25 (V)): NumberListFormat (2.3.20 (V): first character is the length; a numbering character 0xFFFD followed by a format character from MSONFC of [MS-OSHARED] makes a numbered list, none makes a bulleted list), ListRestart, ListFont, ListMSAAIndex, ListSpacingMu; nesting through OutlineElementChildLevel | Markdown lists (markdown.md 3.2) | Custom bullet glyphs and restart values approximated, reported | `lists` |
| Hyperlinks | (observed, section 13.4: the target is in the run text as a field code) Run property Hyperlink (2.3.75 (V)) is a boolean that marks a text run as a link, and HyperlinkProtected (2.3.77) marks display text. The link target of a text run is (not in specs): WzHyperlinkUrl (2.2.78 (V)) is referenced only by jcidImageNode. | `[text](url)` (markdown.md 3.2) for images with WzHyperlinkUrl; for text, only if the corpus shows where the target lives | Text link targets are unverified (open question 9); until resolved the import keeps the link text and reports the link as dropped | `links` |
| `onenote:` links | (not in specs): no `onenote:` syntax. NotebookManagementEntityGuid (2.2.58 (V)) "can be used to construct a hyperlink to a page" and MUST NOT be used for a section; the URL form is not given. | `[[Page]]` when the target page's NotebookManagementEntityGuid is in the imported notebook (markdown.md 5), else the URL kept and listed in the report | Depends on the unverified text link target above | `links-onenote` |
| Note tags | Normal tag definition jcidNoteTagSharedDefinitionContainer, JCID 0x00120043 (2.2.41 (V)): NoteTagLabel (2.2.3, 1 to 199 characters), NoteTagShape (2.3.86 (V), the icon list), ActionItemType (2.3.85 (V), 0 to 99), NoteTagHighlightColor, NoteTagTextColor, NoteTagPropertyStatus. State per object: NoteTagStates (2.2.88 (V), at most 9 per object; jcidRichTextOENode, jcidImageNode, jcidTableNode, jcidEmbeddedFileNode) of NoteTagState (2.2.42 (V)): NoteTagCreated, NoteTagCompleted, ActionItemStatus, NoteTagDefinitionOid | Note tags (markdown.md 4): default gallery slugs where definitions match, custom tags carried with name, icon, colors | The spec gives no list of default tags, only numeric ids, labels, and shapes (2.3.86 lists a long set of icons). Mapping to the gallery is by label and shape; unknown shapes map to the nearest icon, reported. A custom tag takes the gallery icon whose shape it has (the inverse of the export table, docs/onenote-write.md 19.3); a shape with no gallery icon is a dot, reported. | `tags-default`, `tags-custom` |
| To Do state | A checkable NoteTagShape (the table's Checkable column, 2.3.86 (V)); completed when NoteTagCompleted is nonzero and the ActionItemStatus Completed bit is set; task tags (follow-up flags) have ActionItemType 100 to 105 with due dates and shapes 89 to 93 (2.1.9 (V), 2.3.85 (V), 2.3.88 TaskTagDueDate) | Task checked or unchecked (markdown.md 3.2, 4) | Follow-up due dates have no home: dropped, reported | `tags-default` |
| Tables (observed, see 13.8) | jcidTableNode, JCID 0x00060022 (2.2.26 (V)): RowCount, ColumnCount, TableColumnWidths (2.2.66), TableColumnsLocked, TableBordersVisible; rows jcidTableRowNode (0x00060023); cells jcidTableCellNode (0x00060024, 2.2.28 (V)) with CellShadingColor (2.2.97 (V)) | Table block (PR 3.4) with column widths, shading, hidden borders | Merged cells are (not in specs): the table objects have no merge properties, so none occur | `tables` |
| Equations (observed, see 13.9) | (not in specs) as a structure. The only equation marker is the run property MathFormatting (2.3.80 (V)), "whether a text run is formatted as a mathematical expression". A run flagged this way is text. TextRunIsEmbeddedObject (2.3.79 (V)) marks a run that is exactly the single character U+FFFC, a placeholder for an embedded object whose data (TextRunDataObject) SHOULD be ignored. | Equation form of markdown.md 3.2 (PR 2.7) with the run's text as the formula; if it does not parse, plain text | The spec says nothing about the syntax of that text; the corpus `Equations` page shows what is stored. Structure (fractions, matrices) may arrive as linear text. | `equations` |
| Ink, ink in containers, shapes | (observed, section 13.2 and 13.5: ink and shapes are imported) (not in specs). [MS-ONE] 2.1.13 and 2.1.12 have no ink, stroke, pen, highlighter, or shape properties or property sets (searched the full text for ink, stroke, handwriting, drawing, shape: no hits). Any ink objects in a file are property sets with JCIDs and PropertyIDs the spec does not list; per 2.1.13 an unknown property set MUST be ignored and rewritten as read. | none | Ink and shapes cannot be imported from the specs. The reader reports each unknown object with its JCID and counts them in the import report as "content NoteCraft could not read". See open question 1. | `ink-canvas`, `ink-inline`, `shapes` (fixtures only, expected output is the warning list) |
| Pictures | jcidImageNode, JCID 0x00060011 (2.2.24 (V)): PictureContainer (2.2.59, an object id) to jcidPictureContainer14, JCID 0x00080039 (2.2.36 (V)), a file data object in DIB, EMF, JPEG, PNG, TIFF, or WMF; PictureWidth, PictureHeight, LayoutMaxWidth, LayoutMaxHeight, OffsetFromParentHoriz and Vert, ImageAltText (2.2.79), ImageFilename (2.2.75), WzHyperlinkUrl | Attachment file in the page attachments folder (markdown.md 2.4) and an `images` entry with position, size, alt text (markdown.md 3.4) | Crop and rotation are (not in specs): the image node has no such properties. DIB, EMF, TIFF, WMF are converted or kept as attachments and reported. | `pictures` |
| Background picture | jcidImageNode with IsBackground (2.3.61 (V)) | Page background picture if supported, else an image behind containers | Reported if dropped | `pictures-bg` |
| Embedded files | jcidEmbeddedFileNode, JCID 0x00060035 (2.2.32 (V)): EmbeddedFileContainer (2.2.4) to jcidEmbeddedFileContainer, JCID 0x00080036 (2.2.33 (V)), EmbeddedFileName (2.2.71), SourceFilepath (2.2.72), PictureContainer (the icon), PictureWidth and PictureHeight | Attachment (markdown.md 2.4) and a `files` entry in the canvas block | Only the icon form survives, not thumbnail view | `attachments` |
| Audio and video | jcidEmbeddedFileNode with AudioRecordingGuid (2.2.60 (V), set for .wma .mp3 .wav .wmv .avi .mpg), IRecordMedia (2.3.62: audio or video), AudioRecordingDuration; the page's AudioRecordingGuids | Attachment (as embedded files) | Playback position metadata dropped | `attachments` |
| File printouts (observed, see 13.10) | (not in specs): no printout concept in [MS-ONE] (searched). A printout is expected to be an embedded file plus picture images; the corpus decides. | PR 3.8 printout model if the corpus shows a linkable structure, else attachment plus images | Unverified | `printouts` |
| Page metadata | Created: TopologyCreationTimeStamp (jcidPageMetaData); modified: LastModifiedTime (jcidPageNode); authors: Author (2.2.67) from the object `jcidReadOnlyPersistablePropertyContainerForAuthor`, JCID 0x00120001 (2.2.16 (V)), AuthorOriginal and AuthorMostRecent (2.2.68, 2.2.69) on outline elements, with CreationTimeStamp (Time32) | Frontmatter `created` and `modified`; authors into history (PR 3.5) | Authors have no frontmatter key | `page-basic` |
| Versions and authors | Not older revisions of the page. A page's version history is a VersionHistoryObjectSpace (2.1.18 (V)): revision role 0x1 with the context ExtendedGUID `{7111497f-1b6b-4209-9491-c98b04cf4c5a}`, 1; root jcidVersionHistoryContent (JCID 0x0006003C, 2.2.37) listing jcidVersionProxy objects (JCID 0x0006003D, 2.2.38 (V): VersionContextNodes, LastModifiedTimeStamp FILETIME, AuthorMostRecent, CreationTimeStamp). Each version is a version history page, a PageObjectSpace with role 0x1 and not the default context (2.1.17 (V)). The page metadata flag HasVersionPages (2.3.84) says whether they exist. | Page history entries (markdown.md 10, PR 3.5) | Only the versions the file still holds | `versions` |
| Deleted pages | IsDeletedGraphSpaceContent (2.3.73 (V)) on jcidPageMetaData marks a deleted page. A recycle bin section or folder is (not in specs). | Skipped, counted in the report | By design | `recycle` |
| Conflict pages | jcidConflictPageMetaData, JCID 0x00020038 (2.2.35 (V)); conflict pages are listed by the page manifest's ChildGraphSpaceElementNodes (2.1.2 (V)) | Skipped, counted in the report (not a parity feature) | By design | `conflict` (if the corpus can make one; otherwise a synthetic unit test) |
| Unknown content | Unknown object type or property | Skipped with a warning | Listed in the import report page | all |

Every row is a test; PR 3.17 adds a report line for any content type it drops. About 22 rows are implementable from the specs; the ink row is not.

## 6. Reading rules (lenient and bounded)

- Never trust a size, offset, count, or id: check it against the input length and a limit before use.
- Text decoding: RichEditTextUnicode is a null-terminated UTF-16 string (WzInAtom, [MS-ONE] 2.2.9 (V)), read little endian as everything in the format; TextExtendedAscii (2.2.89 (V)) is a non-null-terminated extended ASCII string with no line feeds, decoded with the code page that the run's Charset (2.3.55 (V), a character set id such as ANSI_CHARSET or SHIFTJIS_CHARSET) and RichEditTextLangID (2.3.53) select; the spec does not give the mapping table, so unknown charsets fall back to Windows-1252 with a warning. Invalid sequences become U+FFFD with a warning.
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
| `Ink` | Observation only (the specs do not describe ink, section 5; the files show what the reader must report as unknown objects). Page "Ink": strokes in three pens (pen, highlighter, pencil) with different widths and colors, pressure variation if you have a pen, a drawn shape, ink inside a text container (a circle around a word), an erased stroke. |
| `Media` | Page "Pictures": a PNG, a JPEG, a picture with alt text, a resized, a cropped, and a rotated picture. Page "Background": a picture set as page background. Page "Files": a PDF attached as a file, a text file attached, a Word file inserted as a file printout. |
| `Equations` | Page "Math": two equations from Insert > Equation, one inline in a sentence. Record the text OneNote shows for each (the specs only flag the run as math, section 5). |
| `Layout` | Page "Containers": four containers at different positions and widths on a page with a custom page color, rule lines on, and a custom paper size (page color and rule lines are not in the specs; this page shows whether they are stored at all). |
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
| Packaged layout | Create `NCCorpus` in OneDrive, let it sync, then download sections from OneNote on the web or the OneDrive web page (say which route). At least `Basic`, `Text`, `Media`. | Packaged layout tests |
| Damaged files | Made by hand (hex tool or script) from the above: a file truncated at half, a file with 16 zeroed bytes in the header, a `.onepkg` truncated mid CAB. Keep tiny. | Error and offset tests |
| OneNote 2007 and protected | If you can: a section saved in the OneNote 2007 format (the reader cannot recognize it, so this only records what it looks like in `OBSERVED.md`) and a password protected section (password recorded in the README), one page each | `NotARevisionStore` and `Encrypted` detection tests |
| `OBSERVED.md` | Per file: size, first 64 bytes in hex, and what OneNote showed when opened | Section 2.4 decisions, header tests |

### 7.3 Tests the corpus feeds

- PR 3.16: `sniff` on every file; header parse and `.one` versus `.onetoc2` classification; a read of every section without errors and with a stable warning list (snapshot per file); tree shape assertions per section (page titles, levels, text, formatting flags, list structure, table sizes, tag names, picture counts and sizes, ink stroke counts, file names); version counts for `Versions`; `.onepkg` entry list and path checks; the damaged files return the expected error kind and offset; packaged layout files read to the same tree shape (page titles and text) as their desktop twin.
- PR 3.17: golden imports (expected output folders checked in) per the Test column of section 5.
- Fuzz seeds: all corpus files, minimized.


## 8. Fuzzing and testing plan

Fuzz targets (the PR 1.14 setup under `fuzz/`), one per entry point: `fuzz_sniff`, `fuzz_header`, `fuzz_file_node_list`, `fuzz_object_space` (desktop layout), `fuzz_packaged` (FSSHTTPB data elements and the packaging structure), `fuzz_transaction_log`, `fuzz_section` (full `read_section`), `fuzz_toc`, `fuzz_cab` (CAB to entries), `fuzz_package` (CAB then everything). Seeds come from the corpus. Properties checked: no panic, no abort, no unbounded memory (2 GiB RSS limit, 20 s per input), and every `Err` carries an offset at most the input length. A short corpus smoke run of each target in CI, as for the PR 1.14 targets.

Other tests:

- Unit tests per primitive (cursor, compact ids, extended GUID, property value decoders, FSSHTTPB integers) using the byte examples of [MS-ONESTORE] section 3 (3.1 File Header (V), 3.2 Root File Node List (V), 3.3 Root Object Space (V), 3.4 Section Object Space Objects (V), 3.5 (V)); and the constants of 2.2, 2.3, 3.1, and 3.2 pinned with the section that gives them. The byte values inside the 3.x examples were not re-read in the verification pass.
- Truncation and bit flip tests: cutting a corpus file at every offset, or flipping one byte, gives an error or a partial result, never a panic.
- Limit tests: constructed inputs hit each limit of 4.5 and return `LimitExceeded` of the right kind.
- CAB tests: traversal names, absolute names, drive letters, duplicate names, a high ratio entry, many entries.
- Determinism: reading twice gives equal trees and equal warning lists.
- `cargo xtask wasm` builds the crate.

### 8.1 Estimate check

PR 3.16 plan estimate: 140-240 hours. Bottom-up, by layer:

| Piece | Hours |
|---|---|
| Corpus README, design fixes (the spec verification pass is done, section 0.1) | 2-4 |
| Cursor, errors, limits, header, sniff | 10-16 |
| File node lists and file nodes, chunk references, cycle guards | 18-30 |
| Transaction log, object spaces, revisions, roles, dependency overrides, file data store with `<file>` references | 24-40 |
| Property sets and typed values | 12-20 |
| Packaged layout (data elements, storage index, cell and revision mapping; the spec now gives the exact GUIDs and a reading procedure, 3.5) | 20-36 |
| Object model walk and OneNote tree types for the content types of section 5 (no ink, shapes, printouts, equations structure) | 20-36 |
| `.onetoc2` and notebook assembly | 6-10 |
| `.onepkg` (CAB wrapper, bounds, path checks, tests) | 8-14 |
| Fuzz targets, truncation tests, corpus tests, CI wiring | 10-18 |
| Review rounds, progress docs | 6-10 |
| Total | 136-234 |

That sits inside the plan's 140-240 range; the low end is 4 hours under it, so there is no new risk at the bottom. The verification pass moved 6 to 10 hours out of the table (the first draft counted it as PR work) and ink dropped out because the specs do not describe it. What pushes the estimate to the top: the packaged layout (the specs give GUIDs and a reading procedure but no worked byte example; the stream object header inconsistency of 0.1 may cost time) and the `.onex` outcome. ISF is not in the table and not needed (section 9). Recommendation: keep 140-240 for PR 3.16.

PR 3.17 plan estimate: 120-200 hours. The mapping table has about 22 implementable rows at roughly 3 to 7 hours each (mapping, golden file, report line), which is 66-154 hours, plus the entry points (File > Open, drag and drop, `file.import_onenote`, CLI) at 16-28 hours and the report page at 8-12 hours: about 90-194 hours in total. That is inside the plan at the middle and top and under it at the low end. The ink, shape, printout, page color, and rule line rows are reports, not imports, which is what removes the ISF risk the first draft carried. If the maintainer finds a spec for ink (open question 1), it is added as a separate 25-45 hours in whichever PR it lands in.

## 9. Maintainer decisions (2026-12-04)

The maintainer answered every open question below on 2026-12-04. These decisions are binding for PR 3.16 and 3.17:

| # | Question | Decision |
|---:|---|---|
| 1 | Ink and shapes (absent from [MS-ONE]) | Not imported. The import report lists each page whose ink or shapes were left out. |
| 2 | Corpus | The priority set: Basic, Text, Lists, Tables, Tags, Media sections, exported as `.one` and `.onepkg`, plus the notebook folder with `.onetoc2` and a OneDrive download. Ink last (observation only). The maintainer commits it to `crates/notecraft-onenote/tests/corpus/` with a README. |
| 3 | `.onex` and `.onepkg` | `.onex` is dropped from scope and from the File > Open filter if the corpus shows a layout no Microsoft spec describes (gaps note, no reverse engineering). `.onepkg`: unpack the documented CAB and read the `.one` and `.onetoc2` inside by content. |
| 4 | Deleted pages | Skipped and counted in the import report. |
| 5 | Limits | As proposed: 512 MiB per file, 1 GiB per package, 10,000 package entries. |
| 6 | CAB | The `cab` crate if its license and wasm build check out, else our own bounded MSZIP reader on `flate2`; LZX only if the corpus needs it. |
| 7 | Section groups | Ordered by name with the default color, reported in the import report. |
| 8 | Style names | Map the English built-in names (Heading 1 to 6, Code, Quote, Citation); anything else imports as plain formatted text. |
| 9 | Hyperlink targets | Keep the link text and report the link as dropped, until the corpus shows the storage through documented structures; the same for `onenote:` links. |
| 10 | Mapping code | A separate L3 crate (for example `notecraft-onenote-import`), so the reader stays free of NoteCraft content types. |
| 11 | Password protection | PR 4.3 shrinks to detecting protected sections and a clear message (unlock in OneNote, then import); no decryption. |
| 12 | Page color, rule lines, merged cells, crop and rotation, printouts | Reported as not readable in the import report, with a docs/gaps.md note. |
| 13 | Spec conflicts | Follow [MS-ONESTORE] over [MS-ONE] for FileNodeIDs; accept both documented packaging header values and let the corpus decide. |

## 9b. Maintainer decisions, second round (2026-12-04)

After the first real files arrived (two sections and one package, kept private and not committed):

| # | Question | Decision |
|---:|---|---|
| 14 | Content the specs do not describe (ink, shapes, printouts, page color, link targets) | Work it out from the bytes of the maintainer's own sample files (section 0 exception), marked (observed). This replaces decisions 1, 9, and 12 where an observed structure is found and verified; until then they stay reported. The maintainer supplies small controlled samples (for example one page with known pen strokes). |
| 15 | Saving and exporting in OneNote's own format (design: [onenote-write.md](onenote-write.md); PR 3.18 to 3.20) | In Phase 3, before the beta: NoteCraft writes `.one` sections and `.onepkg` packages (File > Export, Save As), and a notebook can be stored in OneNote format. Markdown stays the default; the user can switch a notebook's format at any time. The maintainer confirms each writer output opens in OneNote. |
| 16 | Real sample files | Kept private: used for local checks only, never committed. Committed tests use files built from the specs and from observed structures; an opt-in test reads private files from a path in an environment variable. Decision 2's committed corpus is replaced by this. |
| 17 | LZX in `.onepkg` | Needed (the real package uses Cabinet LZX), read from Microsoft's published LZX spec ([MS-PATCH] LZXD). Replaces the LZX part of decision 6. |

## 9a. Open questions (answered, kept for the record)

Answered by the specs in the verification pass (kept short for the record):

- Ink and [MS-ISF] (old question 1): [MS-ISF] is not an open spec by that name. The ISF specification is a PDF on the Download Center (linked from learn.microsoft.com/en-us/uwp/specifications/ink-serialized-format). More important, [MS-ONE] has no ink at all: no ink container, stroke, pen, highlighter, or shape property or property set. So ISF would not help read ink from a `.one`, because the specs do not say which objects hold ISF blobs. The plan's allowed list is fine; ISF is not needed for anything the specs describe. No ISF design work is in this doc and the 20-40 hour line is removed from 8.1.
- OneNote 2007 detection (old question 3): no spec describes or names an older format. `NotARevisionStore` with a hint (2.6).
- Equations (old question 8, how stored): a text run with the boolean MathFormatting; no math markup is specified (section 5, Equations row). Plain text of the run is the only thing the specs support; the corpus shows its syntax.
- File type GUIDs: `.one` `{7B5C52E4-D88C-4DA7-AEB1-5378D02996D3}`, `.onetoc2` `{43FF2FA1-EFD9-4C76-9EE2-10EA5722765F}` (2.2).
- Spec access (old question 10): done; network access to learn.microsoft.com worked for the pass.

Still open:

1. Ink and shapes: the specs cannot read them (above). Choices: (a) ship PR 3.16 and 3.17 without ink and say so in the import report (proposed, since "everything NoteCraft can show survives" cannot be met from the specs for ink); (b) the maintainer finds a Microsoft spec that describes ink in the revision store; (c) the corpus `Ink` page is inspected to see what OneNote writes, with the clean-room limit that bytes are only interpreted through documented structures, so this reaches the same wall as (a). Which?
2. Corpus size: this doc asks for about 13 sections, server downloads, and a protected section. Priority if time is short: Basic, Text, Lists, Tables, Tags, Media, plus the exports (`.one`, `.onepkg`, folder, server copy). `Ink` is now an observation-only fixture, so it can go last.
3. `.onex` and `.onepkg`: no Microsoft spec mentions either (searched). Confirm that if the corpus shows a layout no Microsoft spec describes, `.onex` is dropped from scope (and from the File > Open filter) with a note in docs/gaps.md, not reverse engineered. For `.onepkg`, the CAB container is documented but the layout inside it is not; is it acceptable to rely on what the corpus shows for the inner file names (a documented container, an undocumented convention)? Proposed: yes, since the inner files are `.one` and `.onetoc2`, which are read by content.
4. Recycle bin and deleted pages: a deleted flag exists on page metadata (IsDeletedGraphSpaceContent); a recycle bin is not in the specs. Skip (proposed), or import deleted pages into the NoteCraft trash (markdown.md 10)?
5. Limits in 4.5 and 4.3 (512 MiB per file, 1 GiB per package, 10 000 entries): acceptable defaults?
6. CAB: try the `cab` crate first (license and wasm check), fall back to our own MSZIP reader on `flate2`? The Cabinet Format page says cabarc supports MSZIP and no compression only; LZX has its own document (not read; wanted only if the corpus shows it). The numeric `typeCompress` values are not on the Cabinet Format page ("defined in each compression format's specification"); the MSZIP block signature 0x43 0x4B ("CK") is (V).
7. Section groups: how a group's name, position, and color reach the table of contents is not specified (section 5). Is "order groups by name and report it" acceptable when the corpus shows nothing more?
8. Style names: [MS-ONE] gives a style id string but not the names of the built-in styles. Match the English names ("Heading 1" to "Heading 6", "Code", "Quote", "Citation") and keep others as plain text, even though localized builds may write other names?
9. Hyperlink targets in text: the specs mark a run as a link but do not say where the URL is stored. Keep link text and report the link as dropped until the corpus shows the storage, or ask the maintainer for a spec reference? Same for the `onenote:` URL form.
10. Where the OneNote-to-model mapping lives: a module in `notecraft-onenote` or a separate L3 crate (proposal: separate, so the reader stays free of NoteCraft content types). Decide before PR 3.17.
11. Password protection: the specs identify an encrypted object space (ObjectDataEncryptionKeyV2FNDX) but do not specify the cipher, the key derivation, or how a password becomes a key. PR 4.3 (decryption) cannot be built from [MS-ONESTORE] and [MS-ONE] alone. Is there another allowed Microsoft spec, or does PR 4.3 shrink to detection and a clear message?
12. Page color and rule lines, merged cells, crop and rotation, file printouts: absent from [MS-ONE]. Accept that these are reported as "not readable" rather than imported, with a docs/gaps.md note?
13. Spec inconsistencies (0.1): confirm the plan to follow [MS-ONESTORE] over [MS-ONE] when their FileNodeIDs differ, and to let corpus files decide the packaging header type.

## 10. As built (PR 3.16, branch feat/onenote-reader)

Written 2026-12-04, after the code landed. Sections 0 to 9 stay as the approved design; this section says what was built, which specification section each part implements, where the code differs from the design, and what waits for the maintainer's corpus (`crates/notecraft-onenote/tests/corpus/`, not committed yet).

### 10.1 What exists

Crate `notecraft-onenote` (L2, `pub const LAYER: u8 = 2`). It has no dependencies at all, not even `notecraft-core` or `notecraft-model` (the tree uses its own small types; PR 3.17 maps to the model), no file I/O, no `unsafe`, and builds for wasm32 (`cargo xtask wasm`). Decision 6 (CAB): the `cab` crate and `flate2` were not used. MSZIP needs the history window kept across blocks ([MS-MCI] 2), which `flate2`'s pure-Rust backend cannot carry between separate raw deflate streams, so the Cabinet reader and the RFC 1951 inflate are our own (about 800 lines with tests, fuzzed, bounded). No new dependency, so no license entry.

| Module | Holds |
|---|---|
| `error` | `ReadError { kind, offset, context, hint }`, `ReadErrorKind`, `Limit`, `WarnKind`, `ReadWarning`, `Read<T>`, `Limits` (section 4.5 and decision 5), `ReadOptions`, a capped `Warnings` sink |
| `cursor`, `guid` | Bounds checked little endian reader with absolute offsets; `Guid` in the persisted order and `ExGuid` |
| `header` | Header, file chunk references, `sniff`, the GUID constants |
| `txlog` | Transaction log: committed node count per file node list |
| `nodelist` | File node list fragments and file nodes, the FileNodeID table |
| `propset` | ObjectSpaceObjectPropSet, PropertySet, property values, WzInAtom strings |
| `store` | Object spaces, revisions (dependency chains, contexts, roles), object groups, global identification tables, object declarations, file data store, `View` of the active revision |
| `fsshttpb` | The packaged layout: compact integers, extended GUIDs, stream object headers, data elements, assembly of the same `Store` |
| `pid` | PropertyIDs and JCIDs of [MS-ONE] 2.1.12 and 2.1.13 as constants, `shape_is_checkable` |
| `tree`, `model`, `read` | The OneNote tree, the object model walk, `read_section` |
| `inflate`, `cab` | RFC 1951 inflate with history, Cabinet reading, entry path checks |
| `notebook` | `read_toc`, `read_notebook`, `read_package`, the `Folder` trait |

Entry points (all take bytes, none touches the file system):

- `sniff(bytes) -> FileKind`: by content, never by extension: `Section`, `TableOfContents`, `PackagedSection`, `PackagedTableOfContents`, `Cab`, `Unknown`.
- `read_section(bytes, files: &dyn Files, opts) -> Result<Read<Section>>`: either layout. `Files::read(name)` is asked for `{GUID}.onebin` (the name after `<file>`, 2.5.27); the caller maps it into `<section>_onefiles/`. A closure works as `Files`; `NoFiles` supplies nothing.
- `read_toc(bytes, opts) -> Result<Read<Toc>>`.
- `read_notebook(toc_bytes, folder: &dyn Folder, opts) -> Result<Read<Notebook>>`: `Folder` has `read(path)` and `list()` (relative paths with `/`); it finds sections, their `_onefiles` folders, and subfolders with their own `.onetoc2` (section groups, decision 7: ordered by name, no color). A section that fails is a `Skipped` entry plus a `SkippedSection` warning.
- `read_package(bytes, opts) -> Result<Read<Notebook>>`: unpacks the Cabinet in memory and uses the shallowest `.onetoc2` as the notebook table of contents; entries that are not sections, tables of contents, or `.onebin` files are counted in one warning. Without a table of contents, sections are read in name order.

### 10.2 Specification sections used

| Part | Section |
|---|---|
| Header, file type by guidFileType and guidFileFormat, version rule | [MS-ONESTORE] 2.3.1, 1.6, 3.1 |
| File chunk references, nil and zero | 2.2.4 to 2.2.4.4 |
| Transaction log | 2.3.3, 2.3.3.1, 2.3.3.2 |
| File node list fragments, header, footer, terminator, committed count | 2.4, 2.4.1, 2.4.2, 3.2 |
| File nodes and their chunk references (compressed stp and cb) | 2.4.3, 2.2.4.2 |
| Root file node list, object space manifest lists, revision manifest lists | 2.1.14, 2.1.6, 2.1.10 |
| Revision manifests, contexts, roles, dependencies, root objects | 2.1.7 to 2.1.12, 2.5.1 to 2.5.8, 2.5.15 to 2.5.18 |
| Global identification table and CompactID | 2.1.3, 2.2.2, 2.5.9 to 2.5.12 |
| Object groups and object declarations | 2.1.13, 2.1.5, 2.5.13, 2.5.14, 2.5.23 to 2.5.32, 2.6.15, 2.6.16, 2.6.14 (JCID) |
| Encryption marker | 2.5.19 (reported, not read) |
| File data store and `<file>`, `<ifndf>`, `<invfdo>` references | 2.5.21, 2.5.22, 2.5.27, 2.5.28, 2.6.13 |
| Property sets and all property types | 2.6.1 to 2.6.9, 2.1.1 |
| Packaged layout | 2.8, 2.8.1, 2.7.1 to 2.7.8, 3.5; [MS-FSSHTTPB] 2.2.1.1, 2.2.1.2, 2.2.1.3, 2.2.1.5, 2.2.1.7, 2.2.1.9, 2.2.1.10, 2.2.1.11, 2.2.1.12 and 2.2.1.12.1 to 2.2.1.12.8 |
| Object model | [MS-ONE] 2.1.5, 2.1.8, 2.1.9, 2.1.10, 2.1.12, 2.1.13, 2.1.14, 2.1.15, 2.1.16, 2.2.1 to 2.2.97, 2.3.x simple types, 3.1 |
| Cabinet | Microsoft Cabinet Format documentation: CFHEADER, CFFOLDER, CFFILE, CFDATA, the checksum method (`CSUMCompute`), UTF names |
| MSZIP | [MS-MCI] 1.3 and 2; RFC 1951 3.2.1 to 3.2.7 |

### 10.3 What the reader does for each content type

Sections: display name (SectionDisplayName), creation time, page series in order, pages in order. Pages: title (CachedTitleString, else the title outline text), level (PageLevel, else first of a series is 1 and the rest 2), created (TopologyCreationTimeStamp, FILETIME to Unix seconds), modified (LastModifiedTime, Time32 to Unix seconds, 1980 epoch), author, size and margins (half inches), orientation, deleted, conflict, encrypted. Content: title block outlines, outlines with position and width, outline elements and groups (indent levels), rich text with runs (TextRunIndex and TextRunFormatting; bold, italic, underline, strikethrough, super and subscript, font, size in half points, color, highlight, hidden, language, charset, math, hyperlink flags), paragraph style name and the style's own formatting, alignment and spacing, lists (NumberListFormat with the numbering character and format character, restart, font), tables (rows, columns, widths, borders, cell shading, cell content), pictures (bytes through the file data store or the onefiles lookup, format by signature, alt text, file name, link, size, position, background flag), embedded files (name, source path, extension, bytes, icon bytes, audio or video kind), and note tags with state (shape, action item type, label, colors, created, completed, due, checkable by the table of 2.3.86, task tags 100 to 105). Text comes from RichEditTextUnicode, else TextExtendedAscii decoded as Windows-1252.

Warnings (`WarnKind`), on the page where they arise unless noted:

| Case | Warning |
|---|---|
| Object whose JCID [MS-ONE] 2.1.13 does not list (ink, shapes, printouts) | `UnknownObject` and `NotReadable` |
| Property id not in 2.1.12 (once per section and JCID) | `UnknownProperty`; on a page node, table, or picture also a `NotReadable` note naming page color and rule lines, merged cells, or crop and rotation |
| Text run flagged Hyperlink | `LinkTargetDropped` (decision 9) |
| `IsDeletedGraphSpaceContent`, conflict page | `DeletedPage`, `ConflictPage` (the page is still read) |
| Encrypted page object space | `EncryptedSpace` (the page is not read); an encrypted root object space is the error `Encrypted` |
| Missing `.onebin`, bad data store reference | `MissingFileData` |
| Caps (depth, visits, strings, blobs) | `LimitReached`, `LimitedString` |
| Charset other than ANSI or default in extended ASCII | `BadText` |
| Header writer versions, legacy fields, footers, sequence numbers, lengths | `NewerWriter`, `SpecMismatch`, `TruncatedFile` |
| Unknown FileNodeID | `UnknownFileNode` |
| Package entry with an unsafe or duplicate name | `UnsafePath` |

Page warnings are on `Page::warnings`; section level ones on `Section::warnings`; file level ones (header, transaction log, lists) in `Read::warnings`.

### 10.4 Differences from the design

1. Own Cabinet and MSZIP code, no `cab` or `flate2` (10.1). The compression ratio cap (200:1) applies only above 64 MiB of output, so small highly compressible entries pass.
2. `max_total_objects` (5,000,000) is checked against the object declarations of the whole file as well as against the objects visited by the walk.
3. The table of contents reader finds entries by structure, because the specifications give no PropertyID for `TOCEntryIndex_OidIndex`, `NotebookColor`, `FolderChildFilename`, and `NotebookElementOrderingID` (section 2.1.12 does not list them; only `FileIdentityGuid`, 0x1C001D94, appears, in [MS-ONESTORE] 2.7.2). Section order is the order of the entry array. Consequence: no section color and no notebook color are read (`Section::color` and `Notebook::color` stay `None`; the `NotebookColor` of `jcidSectionMetaData` is not read either). Section and notebook colors therefore join the content that the published specifications do not let us read, until the corpus shows the ids (a docs/gaps.md note).
4. `jcidParagraphStyleObject` and `jcidParagraphStyleObjectForText` share JCID 0x0012004D; the reader tells them apart by the property that references them (section 0.1). Properties are matched by their 26 bit id, which also covers the NoteTagStates type that 2.1.12 prints wrongly.
5. Version history pages and `jcidVersionProxy` objects are not read (a PR 3.5 and 3.17 concern); `HasVersionPages` is not exposed.
6. Hashed chunk lists, free chunk lists, ObjectInfoDependencyOverrides (reference counts), and data signature groups are skipped, as section 3.1 said ("not needed to read").
7. `.onex` is not handled specially: `sniff` returns `Unknown` for anything that is not a revision store, a packaging structure, or a Cabinet, and the error is `NotARevisionStore` with a hint. The File > Open decision waits for the corpus (section 2.4).

### 10.5 What waits for the corpus

`crates/notecraft-onenote/tests/README.md` lists 15 assertions to re-check against real files. The main ones: the packaged layout (the two specifications disagree about the Packaging Start header; the pairing of declarations with data, and of cell IDs with object space and context references, is built from the structure definitions only); the real PropertyIDs of the table of contents and section color properties; whether `.onebin` files wrap their data; the file names inside a `.onepkg`; where text link targets are stored; and which properties and JCIDs ink, shapes, page color, rule lines, merged cells, crop, rotation, and printouts use (the reader only reports that something it cannot read is there). FM-09 and FM-10 stay as they are; PR 3.17 finishes them.

### 10.6 Tests

Unit tests per primitive (cursor, GUIDs, compact integers, extended GUIDs, stream object headers, file node references, property sets, inflate, CSUMCompute, path checks, time conversions). Integration tests build spec made inputs byte by byte (`tests/common/`): sections after the [MS-ONE] 3.1 example, every content type, both layouts (the packaged file reads the same tree as the desktop file), notebooks, packages, truncation at every offset, flipped bytes, a fragment cycle, every limit, and the Cabinet name and size caps. [MS-ONESTORE] section 3 prints its example values as parsed fields, not as bytes, so only the Header example and the file node header example are reproduced. Fuzz targets `onenote_section`, `onenote_toc`, and `onenote_package` (`fuzz/`) share their checks with the stable mutation tests in `tests/fuzz_props.rs`; a 120,000 case run of each came back clean.

## 11. As built (PR 3.17, branch feat/onenote-import)

### 11.1 What exists

| Part | Where | Layer |
|---|---|---|
| Mapping: the reader's tree in, folders, file names, and page text out (no file I/O, builds for wasm32) | crate `notecraft-onenote-import` (`import_notebook`, `import_section`, `Imported`) | L4 |
| Disk side: `DiskFolder` (the reader's `Folder` trait with listing caps), sniffing by content, `import_to_folder`, attachments through `store_attachment_bytes`, `notebook.toml` and `.section.toml` through the normal writers | `crates/notecraft-engine/src/onenote_import.rs` | L5 |
| Command `file.import_onenote { path, out, open? }` | `crates/notecraft-engine/src/cmd/onenote.rs` | L5 |
| Command line `notecraft-cli import-onenote <file> --out <folder>` (runs the command above on an empty session); `file.import_onenote` is blocked for the MCP server (it writes a folder) | `apps/notecraft-cli/src/import.rs`, `mcp/guard.rs` | app |
| File > Open and drag and drop of `.one`, `.onetoc2`, `.onepkg` ask where to put the notebook, then run the command | `crates/notecraft-ui-egui/src/app_shell.rs` | L6 |

The import report is the first section of the new notebook (`Import report/Import report.md`). It has a summary table, one list per kind of finding (what was left out and why, with the page it came from), and a fixed "Never imported" list. Nothing is dropped silently: every reader warning that matters, every skipped page or section, and every content type below the "reported" rows lands in it.

### 11.2 Decisions and deviations

1. The mapping crate is L4, not L3 (decision 10 named L3). It writes page text with the markdown writer of `notecraft-markdown` (L3), and `cargo xtask layers` allows a crate to depend only on strictly lower layers. It still has no file I/O.
2. Page file names come from the title (markdown.md 2.3). A page with a canvas (positioned outlines, placed pictures or files) is a `.notecraft` page; the rest are `.md`.
3. Names: a section is named by its display name, then by its file name without the extension (the reader sets it when the file has no display name, which real files do not, section 12), then by the file stem of a single `.one` file, then `Section N`. Section and notebook colors are not set (gaps.md).
4. Page levels: `level - 1`, at most 2, and never more than one deeper than the page before it.
5. Pictures and files are stored by the engine with `store_attachment_bytes`; the mapping writes the placeholder token `import-attachment-N-end` and the engine replaces it with the stored link. Identical bytes share one token. A picture or file with no data in the file, and one that cannot be stored, are counted in `failed_attachments` and listed on the report page (section 12).
6. Links: the reader keeps no target for text links (decision 9). The mapping keeps the text and reports each link; a run whose text is itself an `onenote:` URL naming a page of the notebook becomes `[[Page]]` (the stem when unique, otherwise the section path). The GUID layout it scans for is unverified against real files.
7. Tables are GFM tables with an empty header row, unless the first row is all bold text and has rows after it: that row becomes the header (docs/onenote-write.md 29.3). Widths, shading, hidden borders, and cells with more than one paragraph are reported, since the table form has no place for them.
8. Note tags map by label to the default gallery slug, otherwise to a custom tag (dot icon, checkbox icon when checkable) added to the session `TagSet` (at most 50 per import; the rest are reported). A plain "To Do" tag is a task item. The app saves custom tags through its normal preference observer.
9. The destination folder must not exist or must be empty; the import never writes into a folder that has files in it.
10. `.onex` is refused with a plain message (decision 6). A password protected section gives the "unlock it in OneNote" message (decision 11).
11. The CLI reports engine argument errors with exit code 2, like the other commands that run through the registry.

### 11.3 Mapping table and its tests

Tests are in `crates/notecraft-onenote-import/tests/map.rs` unless named otherwise. The corpus goldens of section 5 are not written yet (tests/README.md in that crate lists them).

| Content type | Result | Test |
|---|---|---|
| Notebook, sections, pages, levels, dates | folders, files, frontmatter | `structure_levels_titles_and_dates`, `titles_and_file_names`, `unnamed_sections_use_the_fallback_name` |
| Section groups | folders ordered by name, reported | `groups_follow_sections_and_are_reported` |
| Page size | `notecraft.paper_size` | `paper_size_is_written_when_it_matches` |
| Outlines | containers with x, y, width | `outline_position_and_width`, `an_unpositioned_page_is_markdown` |
| Character formatting | bold, italic, underline, strike, sub, superscript, highlight | `character_formatting`, `body_font_and_size_are_not_repeated` |
| Styles | headings, code, quote | `style_names_become_headings_code_and_quotes` |
| Paragraph alignment | align comment | `alignment_comment_goes_above_the_paragraph` |
| Lists | bullets, numbers, levels | `bullet_and_number_lists_with_levels`, `other_number_styles_are_reported` |
| Tables | GFM, formatting reported | `tables_become_gfm_tables_and_formatting_is_reported` |
| Pictures | attachment, width, placed or inline | `pictures_inline_and_placed`, `an_emf_picture_is_a_file_with_a_report_line` |
| Attached files | attachment link, canvas file object | `files_become_links_and_no_data_is_reported` |
| Note tags | default, custom, To Do, checked | `tags_default_custom_and_to_do` |
| Equations | inline math or plain text | `equations_are_inline_math_or_plain_text` |
| Page links | `[[Page]]` | `links_to_pages_in_the_notebook_become_page_links`, `duplicate_names_link_with_the_section_path` |
| Deleted, conflict, encrypted, unreadable pages and sections | skipped, counted, listed | `skipped_pages_and_sections_are_counted_and_listed` |
| Reader warnings (ink, shapes, page color, rule lines, merged cells, crop, rotation, printouts) | report lines | `reader_warnings_flow_into_the_report` |
| Deep nesting | bounded | `deep_nesting_is_bounded` |
| End to end, headless, command arguments, busy folder, `.onex`, packaged and cabinet input | folder on disk | `crates/notecraft-engine/tests/onenote_import.rs` |
| Command line | `import-onenote` | `apps/notecraft-cli/tests/import.rs` |
| File > Open, destination picker, cancel, drop with no notebook | UI flow | `crates/notecraft-ui-egui/src/onenote_import_tests.rs` |

### 11.4 What waits for the corpus

Verification of every row against real files (FM-09 and FM-10 are P with that as the Missing part), the section and notebook colors, the real section names (a table of contents entry gives the file name), where text link targets live and the `onenote:` syntax, and what ink, shapes, page color, rule lines, merged cells, crop, rotation, and printouts look like in real files. Goldens go to `crates/notecraft-onenote-import/tests/golden/` (marked in `tests/corpus_goldens.rs`).

## 12. Findings from the first real files (2026-12-04, fix/onenote-real-files)

The maintainer's first real files were a section of 22 pages (117 MB, many pictures and PDF printouts), a one page section with one picture, and a `.onepkg` holding one section. Only structural facts are recorded here; the files are private and are not in the repository. The opt-in test `crates/notecraft-engine/tests/onenote_corpus.rs` reads any folder named by the environment variable `NOTECRAFT_ONENOTE_CORPUS` and checks structure and counts only (it passes at once when the variable is unset).

### 12.1 Bugs the files showed, and the fix

| What happened | Cause | Fix |
|---|---|---|
| `.onepkg` imported to zero sections, the report said "no table of contents" | The Cabinet folder used LZX (`typeCompress` 0x1203: type 3, window 2^18). The reader had no LZX, and an unsupported folder was only a warning that the import hid | `lzx.rs`: LZXD from [MS-PATCH] 2.2 (verbatim, aligned offset, and uncompressed blocks; Intel E8 translation; window and repeat offsets kept across CFDATA frames; 2^15 to 2^21 windows; bounded and fuzzed, target `onenote_lzx`). An unsupported method or a bad window is an error with a plain message, and a package with no sections is an error. The folder decodes to the same section structure as a plain `.one` (a PNG inside came out with valid chunk CRCs). The file uses verbatim and aligned blocks; no uncompressed block was seen, so the alignment before an uncompressed block (a whole 16 bit word of padding when already aligned) follows the specification text and is not confirmed by a real file |
| Every picture failed with "file data store object {GUID} not found" | The GUID was in the file data store list, but the object did not read: [MS-ONESTORE] 2.6.13 pads the FileData so the whole FileDataStoreObject (36 header bytes, data, padding, 16 byte footer) is a multiple of 8 bytes. The reader padded the data alone to 8 bytes, so the footer was looked for in the wrong place (data length 761473 needs 3 bytes of padding, not 7) | `read_fdso` pads to the whole object; a writer that pads the data alone is still accepted. The test builder now writes the real layout |
| Pictures and files vanished from math pages, with `failed_attachments` 0 and no attachments folder | The picture data was never read (previous row). A picture with no data was skipped with no line, and only a file with no data was counted | A picture or file with no data is counted (`missing_data`, in `failed_attachments`) and listed on the report page. A store failure is counted too and appended to the report page |
| The page title and file name were 21 U+FFFC characters | The title text of the page was ink in text: OneNote puts U+FFFC for each embedded object, and the title was only those (an object with JCID 0x00060014 that the specifications do not list sits there). The importer used the title as it was | Page, section, and group names drop U+FFFC, U+FFFD, control, and zero width characters and collapse blanks. A name with nothing left is "Untitled Page", and a file name of only substitute characters (`-`, `.`, `_`) is too |
| A page, picture, or file line for every page ("page color, rule lines, or other page settings", "picture crop, rotation", "file printout") | The reader turned every property the specifications do not list into such a note. Real pages, pictures, and printout files carry unlisted properties always (every page and every picture), so the lines said nothing | Unknown properties stay in the reader's warning list (`UnknownProperty`, once per JCID and property) and no longer make report lines. The report's standing "Never imported" list names page color, rule lines, picture crop and rotation, merged cells, and printout layout. An unknown object (ink in text) is still one line per page |
| Sections of a notebook or package were named "Section 1", "Section 2" | A real section file has no SectionDisplayName property; OneNote shows the file name without its extension | The reader fills the display name from the file name when the file has none |
| A package of one section carried the note "the package has no table of contents; sections are read in name order" | Always added when there was no table of contents | Only with two or more section files |

### 12.2 What the files showed (structure only)

- The 22 page section: 105 pictures (PNG and JPEG) and 5 embedded files, text with bold and lists, two page levels. The last modified time of the pages is the time of the export, not of the edit; the created times are real. The page order is the file order.
- File data store: one FileDataStoreObject per picture or file, referenced as `<ifndf>{GUID}`; the 5 PDFs and the pictures are all in the store (no `<file>` references, no `.onebin` files, so test assertion 6 of the reader's `tests/README.md` is still open).
- A pasted picture is named like "Untitled picture.png" whatever its format; the importer now gives the stored file the extension of its bytes.
- Printouts of a PDF are an embedded file node plus one picture per printed page; the pictures are page level images with positions, and the importer keeps them as placed pictures.
- No real section file had a SectionDisplayName; the `.onepkg` entry was named like the section (a file name with a space in it).
- Cost on the 117 MB file with the release build: 0.7 s and about 240 MB of memory (the file is read once into memory, picture data is copied once into the tree, and the writer streams each attachment to disk). A decoded cabinet folder is held in memory, as before (caps in 4.5).
- The properties the specifications do not list that these files carry (page node, picture node, text, paragraph styles, file node) are in the reader's warning list; their ids are not copied here because they say nothing yet. Which of them mean crop, rotation, page color, or rule lines still needs files that have those features, made on purpose.

### 12.3 What is still not checked against real files

Tables, tags, equations, links, section groups, notebooks as `.onetoc2` folders, page versions, and the recycle bin (the 22 page section has none of them). The reader's `tests/README.md` list stands for those rows.

## 13. Observed structures (PR 3.18)

Everything in this section was worked out from the bytes of the maintainer's own private sample files (section 0 exception, decision 14), with no other implementation, note, or web description. Every fact is marked (observed). The samples are made in OneNote for Windows (Microsoft 365 desktop) and are never committed; this section names structure only, no personal text, names, paths, URLs, or GUID values. The samples are called S1 to S19 as in build_plan/05-phase-3-polish-parity.md; S3, S15, and S18 come later.

### 13.1 The dump tool

`cargo xtask onenote-dump <file> [--bytes] [--all-bytes] [--text] [--revisions] [--revision N]` prints, for a `.one`, `.onetoc2`, or `.onepkg`, the object spaces, roots, objects with their JCID, and every property with its id, type, and size. Content text is left out unless `--text` is given. A property id the reader does not know is marked `(unlisted)`. `--structure <file>` prints a raw structural dump (header, transaction log, node lists, object chunks, layout) and `--compare <a> <b>` diffs two files by it (`observed/structure.rs`; docs/onenote-write.md section 11). It is the tool used for every finding below (`crates/notecraft-onenote/src/observed/dump.rs`).

### 13.2 Ink (observed)

- A page object space holds ink as children of the page node (the same list as outlines and pictures): an ink container (JCID 0x00060014) per drawing run. The container has the usual offset properties (zero in every sample, because the strokes carry page positions) and an object id property (0x3415) that points to a stroke list (JCID 0x0002003B). The stroke list (property 0x3416) holds the stroke objects (JCID 0x00020047).
- A stroke has a point blob (0x340B) and a link (0x3409) to an attribute object (JCID 0x00120048) whose blob (0x340A) has one 32 byte descriptor per value stream. All 31 strokes of the samples have two streams (x and y) or three (x, y, pressure). The 32 byte entries are not interpreted: stream 0 is x, stream 1 is y, stream 2 is pressure, by order.
- The point blob is a stream of unsigned LEB128 varints. The first is twice the number of values that follow. The values are the streams one after another, `count` values each. In a stream the first value is absolute and every next value is a difference from the one before. A value is sign coded in its lowest bit (the rest is the magnitude; 1 means negative). x and y are in hundredths of a millimeter from the page origin (1270 per half inch, so they match the half-inch units used elsewhere); pressure runs 0 to 32767. The reader accepts a blob only when it is used up exactly.
- The container also holds eight floats (properties 0x349E to 0x34A5): the bounding box of the stroke as x, y, width, height in half inches, then the same box grown by a constant margin. The reader does not use them.
- An erased stroke (S5 against S5a) is absent from the active revision; the reader reads the active revision, so only strokes still on the page come in. Strokes in S4 (ink over text and in a table) are also page children with page positions.
- Pen look (observed, found in the revision history of the pen sample; section 17 of docs/onenote-write.md has the evidence): the attribute object (JCID 0x00120048) of a stroke carries it. The strokes of a page that still has the red, green, and blue pen strokes are only in the older revisions of that sample (its active revision keeps default pen strokes), which is why the earlier reading of the active revision saw one pen only. Properties of the attribute object (ids without the type bits):
  - 0x340C, 0x340D: pen width and height, a float each, in hundredths of a millimeter. The default pen has 100 and 100 (the stored floats carry a few low bits of noise, for example 100.00002); the pen sample has 25 (thin), 50 (medium), and 350 (thick) for width and height alike, and 500 by 70 for the highlighter.
  - 0x340F: pen color, a u32 COLORREF (red in the low byte). Absent on the default pen, which is black. Seen: 0x002512E7 (red), 0x003A8C00 (green), 0x008B4F00 (blue), 0x0000FCFF (yellow, the highlighter).
  - 0x3411 (bool, true), 0x3412 (u8, 1), 0x3413 (u8, 9), 0x3414 (u8, 0x7F): present on the highlighter only. By their values they are the highlighter flag, the pen tip (1 is a rectangle, a round pen has none), the raster operation (9, the mask pen operation of ISF), and the transparency (0 opaque, 255 clear; 127 is half clear). The meaning of 0x3411 as "highlighter" and of the codes is read from these values and from the ISF drawing attribute names ([MS-ISF]); only one pen of each kind was seen.
  - A highlighter stroke has two value streams (x, y), no pressure; every other pen has three.
  - Strokes of one pen share one attribute object.
- Other properties (observed): a stroke has 0x3419 (u32, the stroke number on the page, from 1 in drawing order), 0x341A (a GUID of its own), 0x341B (u16, 0x0409), 0x341C and 0x3610 (u8, zero), and 0x341D (8 bytes, a FILETIME of when it was drawn). The container has 0x1D4E (u32, 1 for plain ink) and a modified time. A page with ink has on its page node 0x1D5C and 0x3653 (u32 counters that equal the stroke count on a page that was only drawn on), 0x1D5D (one zero byte), and 0x35D7, the object id of an ink summary object (JCID 0x00020054) with 0x35D8 (20 zero bytes) and 0x3654 (the stroke count). A stroke that OneNote converted to a shape lacks the language, time, and flag properties.
- S7 (ink to shape) is a set of strokes after OneNote converted them; the converted shape objects are the shape structures of section 13.5, which the reader does not decode yet.

Mapping: points become page units (1/96 inch), pressure becomes 0 to 1 (1 when the stroke has none), the pen color is the stroke color (the default pen is NoteCraft's black), the pen width in hundredths of a millimeter becomes the stroke width in page units (1 mm is 3.78), a highlighter stroke is a highlighter whose alpha is 255 minus its transparency, long strokes are thinned to 2,000 points, and the strokes go in the canvas block of a `.notecraft` page (`write_canvas_ordered`). The pen tip and height are not kept (NoteCraft pens are round).

### 13.3 Page color and rule lines (observed)

- Page color is property 0x1D2A on the page node, a u32 read as a COLORREF (the byte order is the one the rest of the format uses; no sample proves it against a known color, question 3 below). The import writes `notecraft.color`.
- Rule lines: the page node has a preset id (0x352D, one byte) and an array of line sets (0x352C). Each set has an angle in degrees (0x352E; 0 is horizontal lines and 90 is the vertical margin line), a spacing (0x3532), and an array (0x352F) whose entry carries a color (0x3533, ARGB). Two more numbers per line entry (0x3530, 0x3531) are not understood. Presets seen: 1 (a page the maintainer named for plain lines), 2 ("college"), and 7 ("large grid"). Grids have two sets, both with the line color; lined pages have a horizontal set and a red vertical margin set. A page without rule lines has none of these properties. The default page has no color property. The writer writes presets 1, 2, and 7 with exactly these sets (docs/onenote-write.md 18.3); the per-line numbers 0x3530 and 0x3531 and the page layout floats (0x1C9E to 0x1CA1) and spacing and count properties (0x1CD3 to 0x1CD8) are copied from the samples without being understood.
- Mapping: preset 1 is `paper: lined, paper_spacing: narrow`, 2 is `lined` (college, the default spacing), and 7 is `grid, paper_spacing: large`. The first set's color is `notecraft.rule_color`. Other preset ids are reported ("rule lines preset N is not decoded") and the page gets no rule lines. Preset 1 is the lowest id and the first menu item, so narrow lines is an inference from order, not from a named sample (question 2).

### 13.4 Text link targets (observed)

- A link in rich text stores its target in the text itself. A run starts with the character U+FDDF, the word HYPERLINK, a space, and the target in double quotes; the display text follows the closing quote, in that run or in the hyperlink runs after it. The field code run carries the hyperlink flags and often has no display text of its own.
- Web links hold the address. `onenote:` links hold the section file name, the section, page, and object ids as `section-id=`, `page-id=`, and `object-id=` GUIDs in braces, and a base path. The page-id is the page's NotebookManagementEntityGuid, so the existing GUID match turns a link to a page of the imported notebook into `[[Page]]`. A link to a page outside the notebook keeps its text and is listed. Since feat/onenote-links-files (docs/onenote-write.md section 24): the display text is kept (`[[Plan|shown]]`, or `[[Work/Plan]]` when the text is that form), a link with a section id and no page id stays an ordinary link, and `[[Page]]` typed in plain text (what the export writes for a link to a page that does not exist) is read back as a page link.
- A run flagged as a link whose text is an address (typed or pasted) has no field code; the text is the target.
- Run layout (observed, and what the writer writes, docs/onenote-write.md section 14): the field code, closing quote included, is a run of its own with Hidden, Hyperlink, and HyperlinkProtected set. The display text follows in runs with Hyperlink and HyperlinkProtected set and Hidden not set. A typed or pasted address is a run with Hyperlink only. The reader drops a field code run that holds nothing else.
- Status of the writer (docs/onenote-write.md section 15): pages written with this layout open, but OneNote flags them; the batch 5 files test the property order and each flag. The layout above is what was observed, not yet shown to be accepted.
- Mapping: the reader strips the field code from the run and the paragraph text and sets `CharFormat.link`; the import writes a markdown link for web targets and `[[Page]]` for matched pages. The standing line "the specifications do not say where the target is stored" is gone.

### 13.5 Shapes (observed, imported as shape objects)

Source: the shapes sample (one of each kind drawn from the Draw tab shape gallery) and the ink-to-shape sample (strokes OneNote converted to shapes). Everything below is (observed).

- A shape is an ink container (JCID 0x00060014) with a kind (0x1D4F): 11 for the open kinds (line, arrow) and 12 for the closed kinds (rectangle, oval, triangle, diamond, graph). The container also holds a variant (0x1D4E, 2 to 4; not decoded, it does not follow the kind), the usual stroke list, and for lines an arrow flag (0x3630).
- Geometry is a float array: 0x1DAC for kind 11 and 0x1DAA for kind 12. The gallery form is a 2 by 3 matrix of six floats (a, b, c, d, e, g, with b and c zero in every sample: a scale and an offset in half inches) followed by the unit shape's points as x, y pairs. The point set tells the shape apart: line, arrow, rectangle, oval, triangle, diamond, and axes each have their own signature. The decoder returns nothing (the container stays plain ink) for a nonzero b or c (a rotated shape), a negative scale, or a point set it has not seen.
- The ink-to-shape sample uses a second form: an identity matrix followed by four axis-aligned corners. Every converted stroke in the sample was a rectangle, so that form is read as a rectangle.
- The box (x, y, width, height) times 1270 per half inch is in hundredths of a millimeter, the same unit as ink points. In both samples the box lies on the bounding box of the outline strokes (the private samples test checks it within 6 units).
- The outline strokes are an ordinary stroke list: line 2 points, arrow 2 plus a 3 point head, rectangle a closed 5 point polyline, triangle 4, diamond 5, oval 51, axes 3.
- Arrow flag 0x3630: set on the arrow, absent on the plain line. Double headed arrows were not sampled.
- Not found: shape color, line weight, and fill. The attribute object of every sampled shape stroke is the default pen, so the shape takes its look from the pen of its outline (the writer does the same, docs/onenote-write.md section 18). Rotation is not decoded (a rotated shape reads as plain ink). The properties 0x1C46 and 0x1C47 (on triangle and diamond) and the exact meaning of 0x1D4E are not decoded.
- Import: the reader returns `InkGroup::shape`; the import makes a NoteCraft shape (oval becomes ellipse, units times the ink unit, color and width from the first outline stroke's pen, fill none) and skips the outline strokes. The report counts "N shapes". A container whose geometry is not decoded stays plain ink, as before.

### 13.6 Section and notebook colors, section groups (observed)

- The section color is property 0x1CBE (u32 COLORREF) on the section metadata object, and the table of contents entry of the section carries the same property, a position (0x1CB9), and the file name (0x1D6B). The reader uses the table of contents color first, then the section's own. The notebook (table of contents root) has no color property in S13. Section colors show in the import (`ImportSection.color`).
- A table of contents entry whose name has no `.one` extension and matches a subfolder is a section group; the reader now treats it as a group (before, it was reported as a skipped section) and reads the group's folder. The group entry in S13 has no color.
- Section names: a section file has an empty display name (observed, section 12); the file name is the name.

### 13.7 Other structures: what was and was not decoded

Per sample, what the reader decodes and what is still reported:

| Sample | Decoded | Not decoded (still reported) |
|---|---|---|
| S1, S2, S4, S5, S5a | strokes with positions and pressure, in every revision state; pen color, width, height, highlighter flag, tip, raster operation, transparency (section 13.2) | pen texture, if OneNote has any (no sample) |
| S6 | shape kinds, geometry, arrow flag (decoded, 13.5) | shape color, weight, fill, rotation |
| S7 | strokes, converted rectangles (identity form, 13.5) | other converted kinds |
| S8 | printout group and page number (section 13.10); the file and its page pictures feed the PR 3.8 model | nothing known left |
| S9 | page color, rule lines (presets 1, 2, 7) | other presets, the two unknown line numbers |
| S10 | text link targets (web, onenote: with page ids) | |
| S11 | merged cell counts across and down (section 13.8) | header rows (no flag found), widths, shading, hidden borders: read, but a markdown table cannot show them; reported |
| S12 | crop and rotation are baked into the picture data (the picture is stored already cropped and turned) | nothing more to do |
| S13 | section colors, group entries, order | notebook color |
| S14 | the structure of built-up equations, written as LaTeX (section 13.9) | kinds not seen in the sample stay readable text and are reported |
| S16 | single tag pages: tag definitions and checked states | custom tag colors and the icon are not in the sample; follow-up due dates have no NoteCraft form (reported) |
| S17 | style ids (section 13.11) | nothing known left |
| S19 | attachments of 18.8 MB are read whole (checked by size, PDF header and %%EOF, PNG magic) | nothing known left |

### 13.8 Merged table cells (observed)

- A table cell can carry `CellMergeAcross` (0x35DD) and `CellMergeDown` (0x35DE) (unsigned 32 bit). A value of 2 or more on the first cell is the number of columns or rows the cell spans; a covered cell carries 0. The reader keeps them beside the table as `OutlineElement.table_merges` (by content index), so the table type did not change.
- Header rows: no flag was found in the sample; a first row that is all bold is read as the header (docs/onenote-write.md 29.3). Column widths, shading, and hidden borders are read as before.
- Import: a markdown table has no merged cells, no widths, no shading, and no hidden borders. Each merged cell stays one cell, the text stays in the first cell, and the report lists the page and the count ("Merged table cells (split into single cells)"). The summary row "Merged table cells" counts them.

### 13.9 Equations (observed)

- An equation is a run of runs flagged math. The property 0x3499 holds one entry per run (only used when its length equals the number of runs). Each entry has a kind (0x344F), an argument count or slot (0x3450), and up to two characters (0x3453, 0x3454). The run text holds marker characters U+FDD0 (start of a group), U+FDEE and U+FDEF (separators and end), and math italic letters.
- Kinds decoded with a sample that shows them: superscript, subscript, sum with limits, delimiters (parentheses), stacks (a stack inside delimiters is a binomial), function names (a known name such as cos, else an operator name), and fractions. The binomial theorem and a Fourier series in S14 import to LaTeX that NoteCraft typesets.
- Run rules (written by the export, docs/onenote-write.md 22.5): the paragraph text is the equation with the markers; a run starts at each marker and each change of object; the run that starts an object carries the kind and the argument count, an argument run carries its number; plain text between objects has kind 0x90000000. The runs use the math font, the math flag, the embedded object flag, language 0x0001007F and charset 0. The kinds in the maintainer's sample are fraction 0x10, superscript 0x1F, subscript 0x1D, sum 0x15, delimiters 0x0D, stack 0x1B and function 0x11.
- Not observed: roots, integrals, products, matrices, accents, limits, delimiters other than round brackets, and an equation inside a line of text. The export writes these as linear UnicodeMath text; the import reads text without markers that looks linear (and has no backslash) back to LaTeX. Samples to create (Insert > Equation, one page): a fraction, a square root, a cube root, a 2x2 matrix, an integral with limits, a product, a limit, a hat accent, x^2, and an equation inside a sentence.
- Import: LaTeX in `$$..$$` when the equation is the whole paragraph, else `$..$`. Math italic letters become ASCII, Greek letters commands. An unknown kind, an unsafe character, depth over 24, or over 2000 nodes does not get guessed: the run text is written in readable form and the report lists "Equations that NoteCraft cannot typeset".

### 13.10 File printouts (observed)

- An embedded file that was printed to OneNote carries a 16 byte group id (0x1D84). The page pictures of the printout are page level images that carry the same group id and a page number (0x1DF9, starting at 1). OneNote lists them in no fixed order.
- Import: the file link paragraph, then the pictures sorted by page number, each stored as "<file stem> page N.png" with alt text "<file stem> page N", which is the PR 3.8 printout model. Pictures whose group matches no file stay plain pictures. The summary row "File printouts" counts files with pages. In S8 the attached PDF equals the source file byte for byte.

### 13.11 Style ids (observed)

- OneNote for Windows writes the built-in style ids h1 to h6, p, blockquote, cite, and code. They map to headings 1 to 6, a normal paragraph, a quote, a quote, and a code block (decision 8). A quote drops the gray italic look of the style itself, because the quote block already carries it.

### 13.12 Other findings from the samples

- S4 holds the same content as S5 and S5a (ink only); it has no ink inside text, tables, or outlines, so that case has no observed structure and stays covered by the synthetic mapping test of ink positions only.
- S16 holds four single tag pages (no custom tag colors, no icon). S11 has no header row flag. S19 holds a file of 18.8 MB, not 8 MB; it is read and imported whole.

Tests: synthetic builders in `crates/notecraft-onenote/tests/common/observed.rs` write the structures above with invented values; `tests/observed.rs` reads them; `crates/notecraft-onenote-import/tests/map.rs` has the mapping tests; both crates have an opt-in `samples_private.rs` that reads the folder in the environment variable `NOTECRAFT_ONENOTE_SAMPLES` (it does nothing when unset).


## 14. Observed while building the writer (PR 3.19, structure only)

- The CRC fields of the maintainer's files match two variants: the zlib CRC-32 in `.one` and the MSO CRC in `.onetoc2` (docs/onenote-write.md 9.3). The reader still ignores them.
- The dependency override node of a group carries a CRC of the object reference counts; the sentinel of a transaction carries a CRC of the entries before it.
- The table of contents ids 0x1CB9 (order), 0x1D6B (name), 0x1CBE (color), and 0x1CF6 (entries) are seen in the maintainer's `.onetoc2` files; `FileIdentityGuid` is 0x1D94.
- OneNote's own files carry a hashed chunk list, contexts, and internal properties that NoteCraft files leave out; the four build number fields of the header hold one constant.
- A section group folder is listed by the reader as a skipped section entry of its parent.
- The reader still does not read section or notebook colors (known gap).

## Revision history

| Date | Phase | Change |
|---|---|---|
| 2026-11-07 | 3 | Created: design for PR 3.16 and PR 3.17 (scope, file types, reader architecture, mapping table, corpus plan, test plan, estimate check, open questions). |
| 2026-11-09 | 3 | Verified against the published specs: all section numbers, structure and property names, GUIDs, and constants marked (V) with their sections; added the transaction log, file node ids, onefiles lookup, packaged layout GUIDs, CAB details; answered ink, equations, `.onex`, OneNote 2007, and file type GUID questions from the specs; corrected the mapping table (versions, section groups, page size, pictures, tags, tables) and marked what the specs do not contain; updated the estimates and open questions. |
| 2026-12-04 | 3 | Section 9: the maintainer's decisions on all 13 open questions; the questions move to 9a. |
| 2026-12-04 | 3 | Section 10 (new): As built for PR 3.16 (crate, entry points, specification sections used, warnings, differences from the design, what waits for the corpus, tests). |
| 2026-12-04 | 3 | Section 11 (new): As built for PR 3.17 (mapping crate, engine writer, command, command line, File > Open and drop, report page, mapping table with tests, what waits for the corpus). |
| 2026-12-04 | 3 | Section 9b (new): second round of decisions (observed structures from the maintainer's own files, OneNote format save and export in Phase 3, private real files, LZX); section 0 exception added. |
| 2026-12-04 | 3 | Decision 15 now has its design in docs/onenote-write.md (writer, round trip, notebook format switch, PR 3.18 to 3.20). |
| 2026-12-04 | 3 | Section 12 (new): findings from the first real files; LZX added to the reader ([MS-PATCH] 2.2 in the allowed specifications, 4.3 updated); file data store padding, ink titles, report noise, and section names fixed. |
| 2026-12-05 | 3 | Section 13 (new): observed structures (PR 3.18, feat/onenote-observed): the dump tool, ink, page color, rule lines, text link targets, section colors and groups, partial shapes; mapping rows for ink, page color, rule lines, and text links are now imported (section 13 overrides the rows of section 5 that say not in specs). |

| 2026-12-05 | 3 | Section 14 (new): facts observed while building the writer (PR 3.19). |
| 2026-12-05 | 3 | Section 13: the dump flags `--structure` and `--compare` (fix/onenote-writer-accept). |
| 2026-12-05 | 3 | Section 13.4: the run layout of a link (hidden field code run, display runs), as the writer now writes it (fix/onenote-writer-batch3). |
| 2026-12-05 | 3 | Sections 13.8 to 13.12 (new): merged table cells, equation LaTeX, file printouts, style ids, other sample findings (feat/onenote-import-more); mapping rows for styles, tables, equations, and file printouts marked observed. |
| 2026-12-05 | 3 | Section 13.4: the writer status of the link layout (flagged by OneNote, batch 5 pending) (fix/onenote-writer-batch4). |
| 2026-12-06 | 3 | Section 13.2: the pen look is decoded from the attribute object (color, width, height, highlighter, tip, raster operation, transparency), with the other ink properties; 13.5: shape container kinds; 13.7 and the mapping updated (feat/onenote-write-ink). |
| 2026-12-06 | 3 | Section 13.5 rewritten (feat/onenote-write-shapes): shape kinds, the two geometry forms, the arrow flag, the box on the outline; the import maps shapes to shape objects; 13.3 names the properties the writer copies. |
| 2026-12-07 | 3 | Note tags row: custom tags keep the icon their shape draws; the observed definition properties are listed in docs/onenote-write.md 19.3. |
| 2026-12-08 | 3 | Section 13.9: the equation run rules, the kinds no sample shows and the samples to create; the import reads linear UnicodeMath back to LaTeX (feat/onenote-native-gaps-1). |
| 2026-12-08 | 3 | Section 13.4: the link mapping (display text kept, section links kept as links, `[[Page]]` text read as a page link) for docs/onenote-write.md section 24. |
| 2026-12-08 | 3 | Tables: a bold first row with rows after it is read as the header; CompactID 0 is read as the null object also when the table has an entry at index 0 (fix/handcheck-a6-tables, docs/onenote-write.md 29). |
