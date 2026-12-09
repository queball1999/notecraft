# Phase 3: polish and parity

> Stage: pre-alpha (Phase 2 closed; v0.0.3 next). Last reviewed: 2026-11-05. Last updated: 2026-12-09. Change: PR 3.22 added (agent-drivable UI and command line, maintainer request of 2026-12-08), first part landed (feat/agent-drivable); Phase 3 estimate 1,322-2,262 hours; earlier: PR 3.21 Notes (hand check on 4abe5d7): a page OneNote lists but did not write is named, unread pages make `import-onenote` exit 7 (fix/onenote-saved-page-reference, docs/onenote-write.md section 30); earlier: PR 3.21 Notes (hand check B on 4abe5d7): the save conflict with OneNote open fixed (fix/onenote-save-conflict, docs/onenote-write.md section 32); earlier: PR 3.22 added (OneNote UI parity round, 102-183 hours, rows UI-01 to UI-47): step a, the quick fixes, done on feat/onenote-ui-parity-round; Phase 3 now 1,350-2,321 hours; earlier: PR 3.21 Notes (hand check on 662690f): A.6, table header, and dangling reference fixed (fix/handcheck-a6-tables, docs/onenote-write.md section 29); earlier: PR 3.21 Notes (reload fix): the reload after an edit made in OneNote fixed (fix/onenote-reload-after-onenote-edit, docs/onenote-write.md section 27): a file OneNote appended to is read past a stale header, repeated table of contents entries are listed once, and a section renamed in OneNote shows its new name; earlier: PR 3.21 step e first half: Export to Markdown and Save As Markdown (feat/markdown-export-saveas); earlier: PR 3.21 notes: batches 11 to 13 pass, the attachment sync mark of batch 13 fixed (probable cause the bare source path), batch 14 pending (fix/onenote-attachment-sync); earlier: PR 3.21 link and attachment write gap closed (feat/onenote-links-files); earlier: PR 3.21 step c done (templates, structure undo, tag and attachment search in OneNote format; branch feat/onenote-native-gaps-2); earlier: PR 3.21 added (OneNote format as the native format, markdown as import and export; maintainer decision, 2026-12-07), Phase 3 estimate 1,248-2,138 hours; earlier: PR 3.13 status (docs part done, remaining items listed; Phase 3 not closed, v0.0.4 not released) and update notes for PR 3.19 and 3.20 that batches 2 to 9 made stale; earlier: PR 3.20 follow-up note: structure changes, search, and the Recycle Bin in a notebook stored in OneNote format (feat/onenote-format-ops, docs/onenote-write.md section 13); earlier: OneNote import follow-up (feat/onenote-import-more): merged cells, equation LaTeX, file printouts, style ids; earlier: PR 3.20 follow-up note: the Notebook Properties dialog, the conversion journal, the Conversion report page, and the backup fallback (feat/notebook-properties); earlier: the OneNote acceptance fix (fix/onenote-writer-accept): OneNote rejected the first files, the writer now matches OneNote's structure more closely; earlier: PR 3.20 Notes (landed): OneNote export, Save As, and the format switch (feat/onenote-export); earlier: PR 3.19 Notes (landed): the OneNote writer (feat/onenote-writer); earlier: PR 3.18 Notes (landed); earlier: PR 3.17 follow-up note: the first real OneNote files (fix/onenote-real-files); earlier: PR 3.18 to 3.20 added (observed OneNote structures, the OneNote writer, export and the notebook format switch; design in docs/onenote-write.md, decision 15), Phase 3 estimate 984-1,686 hours; earlier: PR 3.17 Notes (landed): the OneNote import (feat/onenote-import); earlier: PR 3.16 Notes (landed): the OneNote file reader (feat/onenote-reader); earlier: OneNote import decisions recorded under PR 3.16 (maintainer); earlier: PR 3.16 design doc drafted (docs/onenote-import.md); earlier: follow-up notes for PR 3.2, 3.9, and 3.11 (fix/phase3-finish); earlier: PR 3.2 notes: the recognizer and replay follow-up (fix/ink-shape-more); earlier: PR 3.3 follow-up note (fix/canvas-zorder); earlier: PR 3.9 follow-up note (fix/single-instance); earlier: PR 3.5 follow-up notes (fix/versions-templates); earlier: PR 3.6 and 3.8 follow-up notes (fix/export-attachments); earlier: PR 3.12 landed (performance targets), Notes (landed) added; earlier: ribbon groups collapse to fit the window width (fix/ribbon-fit, follow-up to PR 3.11); earlier: PR 3.11 landed (localization plumbing), Notes (landed) added; earlier: PR 3.15 notes (landed); earlier: PR 3.10 landed (touch and palm rejection), Notes (landed) added; earlier: PR 3.14 notes (landed); earlier: PR 3.8 notes (landed); earlier: PR 3.9 landed (Notes (landed) added); earlier: PR 3.7 landed (printing through craft-print), Notes (landed) added; earlier: PR 3.4 landed (tables and spell check), Notes (landed) added; earlier: PR 3.3 landed: Notes (landed) added (feat/selection-tools); earlier: PR 3.2 landed (Notes (landed) added); earlier: PR 3.6 landed (PDF export engine, EX-02); earlier: PR 3.1 landed: Notes (landed) added (feat/shapes); earlier: PR 3.5 landed (Notes (landed) added); earlier: release numbering stays on 0.0.x until the plan is complete (v0.1.0; maintainer decision); earlier: Phase 2 close review (stage line, review date); earlier: stage line: Phase 1 merged into main (#55); earlier: Phase 3 estimate 664-1,126 hours with OneNote import; OneNote import of every OneNote file type (`.one`, `.onex`, `.onetoc2`, `.onepkg`) moved into Phase 3 with full fidelity (PR 3.16, 3.17; maintainer decision, 2026-10-16); Ink Replay scheduled in PR 3.2 (maintainer decision, 2026-10-15); Phase 3 estimate 404-686 hours.


Goal: close the gap to OneNote for everyday use. Shapes, ink to shape, selection tools, table editing, spell check, trash and page versions, templates, print and PDF, HTML export, copy link to page, new window, Quick Access Toolbar, touch, localization plumbing, performance, and import of OneNote's own files (`.one`, `.onex`, `.onetoc2`, `.onepkg`), and, by the maintainer decision of 2026-12-07, OneNote's own format as the native storage format with markdown as an import and export format (PR 3.21). Ends with the v0.0.4 beta.

Plugins and the in-app Agent chat panel are not OneNote features and are not in this plan (docs/post-parity.md). The full CLI and the MCP server (PR 3.14, 3.15; maintainer decision, 2026-10-15) and agent control of the window and CLI (PR 3.23; maintainer request, 2026-12-08) follow the related craft apps and are.

| | |
|---|---|
| Phase branch | `phase/3-polish-parity` |
| Hours | see "Estimate" |
| Checklist rows | IN-07 to IN-10, CV-07 to CV-12, TX-07, TX-12, ST-09 to ST-11, AT-06, LK-04, EX-01 to EX-04, FM-09, FM-10, SH-16, SH-21, FM-12, FM-13 (PR 3.21 extends FM-12 and FM-13), UI-01 to UI-47 (PR 3.22; rows scored `-` excepted) |

## Entry criteria

- Phase 2 closed; v0.0.3 published.

Parallel tracks: PRs 3.1 to 3.5 (canvas and structure) and 3.6 to 3.8 (export) touch different crates and can run at the same time on separate branches. PR 3.16 (OneNote reader) is a new crate and can run beside both.

## PR 3.1: shapes and ruler

| | |
|---|---|
| Branch | `feat/shapes` |
| Hours | 30-50 |
| Rows | IN-07, IN-09 |

Steps: Draw tab Shapes gallery with at least 15 presets (line, arrow, double arrow, rectangle, rounded rectangle, ellipse, triangle, right triangle, diamond, pentagon, hexagon, parallelogram, trapezoid, star, cloud, axes 2D); stroke color, width, fill; resize and rotate handles; hold Shift for constrained proportions; ruler overlay that ink snaps to, rotated with two fingers or the mouse wheel; Add Pen on the pen gallery (a pen is kind, color, and width; up to 24 saved through `craft-settings`, parsed leniently so a damaged settings file loses only the bad pens; docs/architecture.md section 10.6). Inside the estimate.

Commits:

1. `feat(canvas): add shape model and geometry for 16 presets`
2. `feat(ui): add shapes gallery to the draw tab`
3. `feat(canvas): resize and rotate shapes with handles`
4. `feat(canvas): add ruler that ink snaps to`
5. `test(canvas): shape geometry and hit testing`

PR title: `feat(canvas): add shapes and the ruler`.

Notes (landed): Branch `feat/shapes`. Commits: `feat(canvas): add shape model and geometry for 16 presets`, `feat(storage): read and write shapes in the canvas block`, `feat(engine): add shape and ruler commands with undo and saving`, `feat(ui): add shapes gallery, shape drawing, handles, and the ruler`, `test(ui): shapes gallery, drawing, handles, and ruler in the real window` (the plan's five commits were regrouped by layer; the geometry tests live with commit 1, the UI tests with the last). Design and limits are in docs/architecture.md section 10.7 and docs/markdown.md section 3.4. Decisions: (1) `Shape` and `ShapeKind` are in `notecraft-core` next to `Stroke` (storage, at L1, has to read and write them); the geometry, hit testing, handles, and the ruler are in `notecraft-canvas`. (2) The file form is a box (`x`, `y`, `w`, `h`) plus `rot`, not the `from` and `to` of the old example in markdown.md; a line is the box diagonal with signed sides, and `from` and `to` still read for lines. Rotating or dragging the end of a line moves its end points, so a line's `rot` stays 0. (3) One op, `Op::EditShape`, with the shape before and after at an index, covers insert, change, and delete; selection is session state and not an undo step. (4) `shape.set_style` with nothing selected sets what new shapes get (outline color, width, fill), and the pen supplies the rest, which is how "stroke color, width, fill from the current pen and the existing color menus" is met without three new commands; the style menus sit under the Shapes dropdown (Shape Fill, Shape Outline, Shape Weight), because three more Draw ribbon buttons made the tab wider than a 1280 point window. (5) After one shape is drawn the tool goes back to selecting and the new shape is selected, as OneNote does. (6) Painting order: above text and pictures, below ink; the canvas block `z` list is still not used. (7) The ruler is session state (`draw.ruler`, never saved); the snap runs in `ink.add_stroke` (an optional `snap` reach in page units), so the control channel gets the same behavior as the window, and the stroke becomes two points on the edge. (8) Add Pen was already complete (the editable pen list, `draw.tool_add`, textured pens, and the lenient settings parser), so nothing was added for it. (9) Two-finger rotation uses egui's `rotation_delta`, which covers multi-touch and trackpad twists; whether a real touch screen reports it, and whether it fights the page's pinch zoom over the ruler, is for PR 3.10 and hands-on step 29. No new dependencies. Not done: lasso/selection of several shapes, flips, z-order commands (`draw.bring_to_front` and the rotate and flip stubs stay Coming Soon, PR 3.3), unknown shape kinds from a newer version are dropped when the shapes list is next saved, and the text width of the ruler numbers is not rotated with the ruler.

## PR 3.2: ink to shape

| | |
|---|---|
| Branch | `feat/ink-to-shape` |
| Hours | 32-56 |
| Rows | IN-08, IN-13 |

Steps: classify a finished stroke as line, rectangle, ellipse, triangle, or arrow with a geometric recognizer (corner detection and fit error); replace the stroke with a shape when confidence passes a threshold; toggle on the Draw tab; undo restores the ink. Approach (docs/architecture.md section 10.5, from the related WordCraft app's `crates/engine/src/cmd/ink_shape.rs`): bounded, dependency-free fits in order line, arrow (shaft plus two barbs), ellipse (RMS of the normalized radius), then a polygon of up to 8 corners from an iterative Ramer-Douglas-Peucker pass with crowded and near-straight corners merged; strokes under a minimum size stay ink. Improve on it with rotated rectangles and ellipses and a double arrow. A port of its code needs an ATTRIBUTION.md row. Ink Replay (scheduled by the maintainer, 2026-10-15; docs/architecture.md section 10.6): Draw tab button replays the page's strokes in drawing order, each drawn up to a fraction of its length at about 400 units per second with a short gap between strokes; a transport bar with play, pause, rewind, and skip; replay is view-only and needs no format change, since stroke order in the canvas block is drawing order.

Commits:

1. `feat(canvas): recognize basic shapes from strokes`
2. `feat(ui): add ink to shape toggle`
3. `test(canvas): recognizer accuracy on sample strokes`
4. `feat(ui): replay ink in drawing order`

PR title: `feat(canvas): convert ink to shapes and replay ink`.

Notes (landed): Branch `feat/ink-to-shape`. Commits: `feat(canvas): recognize basic shapes from strokes` (includes the accuracy table test, the plan's commit 3), `feat(ui): add ink to shape toggle and replay ink in drawing order` (commits 2 and 4 together: the engine commands and the window came as one piece). The recognizer, its fits, and the accuracy table are in docs/architecture.md section 10.5; Ink Replay is in 10.6. Decisions: (1) the recognizer is written from the plan's description, not ported, so no ATTRIBUTION.md row. (2) The stroke is added as one undo step and the conversion is the next one, so undo restores the ink as asked. (3) Confidence comes from the real outline distance, the better of ellipse and polygon wins for a closed stroke (a hexagon is nearly round), and recognition adds Diamond, Parallelogram, Trapezoid, Pentagon, Hexagon, and turned rectangles beyond the plan's list. (4) The Draw button reads "Ink to Shape" (it was "Automatic Shapes"); the mode is remembered in the settings. (5) Replay is session view state; commands `replay.*` are the transport bar, and transport commands with no replay running answer `active: false` instead of failing. (6) Replay takes no speed control, and the bar is also shown in Full Page View. No new dependencies. Not done: real-pen tuning of the threshold (hand check). Follow-up (fix/ink-shape-more): the recognizer also takes rounded rectangles, stars (outline, and five chords in one stroke), clouds, parallelograms and trapezoids in any turn, and scalene triangles (as the nearest triangle preset; the presets cannot show a strongly scalene one, so it stays ink); the cloud is judged by lobe structure because its preset is shallow, the star in five chords by its distance from the chords, and a rounded rectangle must beat a plain one by 0.04 of confidence. The accuracy table has 20 shapes and 45 look-alike non-shapes (docs/architecture.md section 10.5). Ink Replay has a speed control: 0.5x to 4x buttons in the bar, `replay.speed { speed }`, `speed` on `replay.play` and `draw.ink_replay`, the speed kept for the session, and `draw.ink_replay { from }` to start at a stroke (decision 6 above no longer holds). No new dependencies.

Notes (follow-up, fix/phase3-finish, 2026-12-04): a right click on an ink stroke opens a menu with Replay from Here (`canvas/stroke_menu.rs`); it runs `draw.ink_replay { enabled: true, from: <stroke id> }` for the topmost stroke within 5 screen points of the pointer, and does nothing on empty page. It opens with any tool (a right click draws nothing) and does not open when the spell menu took the click. Hand check: hands-on checklist step 32.

## PR 3.3: selection, z-order, snapping, insert space

| | |
|---|---|
| Branch | `feat/selection-tools` |
| Hours | 34-56 |
| Rows | CV-07 to CV-10 |

Commits:

1. `feat(canvas): add lasso and rectangle selection across object kinds` (a stroke is picked when at least 60 percent of its sampled points are inside the loop, as in WordCraft's lasso; docs/architecture.md section 10.4)
2. `feat(engine): move, delete, and recolor selections`
3. `feat(engine): add bring forward and send backward`
4. `feat(canvas): add grid snap and alignment guides`
5. `feat(canvas): add insert space tool`
6. `test(canvas): selection and z-order`

PR title: `feat(canvas): add selection tools, z-order, and snapping`.

Notes (landed): Branch `feat/selection-tools`. Commits: `feat(canvas): add lasso and rectangle selection, snapping, and insert space math`, `feat(markdown): find the text span of a picture or file attachment`, `feat(engine): select, move, delete, recolor, arrange, and insert space`, `feat(ui): lasso, rubber band, selection box, arrange, snapping, insert space`, plus settings and docs (the plan's six commits were regrouped by layer; tests live with each). Design is in docs/architecture.md section 10.4. Decisions: (1) one engine selection across five kinds; the layout-measured kinds (pictures, files, containers) travel as `boxes` arguments. (2) Z-order reorders strokes among strokes and shapes among shapes only; the canvas block `z` list stays unused, so shapes still paint below ink and pictures and containers are not ordered. (3) `insert.space` picks the tool and `space.insert` does the work; the tool returns to typing after one use. (4) Snapping defaults: grid off, guides on; ink is not an alignment target. (5) A press inside a multi-selection moves the whole selection, even on a selected shape, picture, or file. (6) `draw.color` and `draw.thickness` recolor the selection and also change the pen. Not done: live preview of picture and container movement (a ghost box is shown), containers dragged by their move bar do not snap. No new dependencies.

Follow-up (fix/canvas-zorder): the `z` list of the canvas block is now written, read, and used, so Arrange orders strokes, shapes, pictures, files, and containers in one paint order (docs/markdown.md section 3.4, docs/architecture.md section 10.4a). The canvas draws in passes (`canvas/zpaint.rs`), hit testing respects it, page versions and template thumbnails (`canvas/preview.rs`) and the PDF and HTML exports follow it, selection drags and Insert Space move objects live, ink is an alignment target, and a container dragged by its move bar snaps. Rows CV-07 to CV-10 keep P with a hand check as the main Missing.

## PR 3.4: table editing and spell check

| | |
|---|---|
| Branch | `feat/tables-spell` |
| Hours | 30-50 |
| Rows | TX-07, TX-12 |

Steps: Insert > Table grid picker; contextual Table tab (insert and delete rows and columns, header row, alignment); Tab moves between cells; writes GFM tables with column padding kept tidy. Spell check through the OS spell checker where available (Windows spell checking API needs `unsafe` bindings, so use a safe wrapper crate or a pure-Rust checker with an openly licensed dictionary; decide in the PR and record in docs/architecture.md).

Commits:

1. `feat(ui): add table insert picker`
2. `feat(engine): add table row and column commands`
3. `feat(ui): add contextual table tab`
4. `docs: record spell check approach`
5. `feat(ui): underline misspellings and suggest fixes`

PR title: `feat(ui): edit tables and check spelling`.

Notes (landed): Branch `feat/tables-spell`. Commits: `feat(engine): add table row and column commands` (with the `notecraft_markdown::table` module), `feat(markdown): add spell checker with a bundled English (US) word list` (the checker, the session state, and the spell commands), and the UI, settings, and docs commits after them (the plan's five commits were regrouped by layer). Design is in docs/architecture.md section 14 and docs/markdown.md section 3.2. Decisions: (1) A table under the caret is edited as pipe text like any block, so typing edits a cell; Tab, Shift+Tab, and Enter are cell-aware in `text.tab` and `text.enter`. (2) GFM has one line per cell, so Enter goes to the same column of the next row (a new row after the last) instead of breaking a line. (3) GFM needs a header: an empty header is not drawn, a new table has one, and Header Row moves the first row into or out of it; Insert Above on a header with text adds the row below, and Delete Rows clears the header. (4) Selection from one cell to another is the block of cells the commands act on; Select Column and Select Row use that. (5) The Table Layout tab is a contextual tab after Help, shown while the caret is in a table (`CONTEXT_TABS`); it is not selected for the user and has no key tips. (6) Spell check is a pure-Rust checker with the SCOWL word list (111,372 words, 1.09 MB, license in ATTRIBUTION.md): no OS bindings, no new crate, works in the browser build. Only English (US). (7) The user dictionary is `user-dictionary.txt` in the settings folder; `[spelling] enabled` is the setting; F7 toggles checking instead of opening a dialog. New dependency: `craft-atomic` for the desktop app (already in the workspace). Not done: other languages, a step-through Spelling dialog, cell shading, borders, sorting, merging, tables inside lists or quotes, and a hands-on look with a real keyboard.

## PR 3.5: trash, version history, templates

| | |
|---|---|
| Branch | `feat/trash-history` |
| Hours | 30-50 |
| Rows | ST-09, ST-10, ST-11 |

Commits:

1. `feat(storage): keep page snapshots in notecraft history`
2. `feat(ui): add page versions pane with restore`
3. `feat(ui): add notebook recycle bin with restore and purge`
4. `feat(engine): add page templates from a templates section`

PR title: `feat(storage): add trash, page versions, and templates`.

Notes (landed): Branch `feat/trash-history`, 2026-11-07. ST-09 D, ST-10 P, ST-11 P. Decisions and deviations: (1) Templates are not a `Templates` section in the notebook (the plan's commit 4 said so); the maintainer asked for the settings folder, so there are built-in templates plus the user's `.md` files in `<settings folder>/templates`, listed in a Templates pane, and the default template of a section is `default_template` in its `.section.toml`. (2) Versions use the session clock (`Clock::unix_now`, minute resolution), so tests set the time. The ten minute rule is per page, and the newest copy on disk seeds it after a restart. Keys are `notecraft.id`, else `path-<hash of the path>` (a page with no id loses its versions on rename or move). Copies over 8 MiB are skipped. The keep count (50) is `Session::set_versions_keep`; there is no settings key yet. (3) Restore is one new op, `Op::SetPageFile` (whole file text), not a pile of stroke ops. The text on the page is kept as a version first, and the restored page is an unsaved change that saves through the normal path (outside-edit check, read-only rules). (4) Recycle Bin restore reuses `Plan` (a `Move` out of the trash, a `WriteText` that removes the `origin.toml`, an order-file rewrite), so Undo is exact. Delete, Empty, and the purge are not undoable. The purge limit is OneNote's 60 days; docs/markdown.md said 30 and now says 60. (5) Trash slot names now come from the session clock plus a process counter. The old name (system seconds and a per-plan counter) could repeat for two steps planned in the same second, which made the second undo fail; it showed up as soon as tests used a fixed clock. (6) Not built: author names in the versions list, a rendered (inked) version view, a settings key for the keep count, template previews, and templates with ink or positions. A page opened on its own (no notebook folder) has no versions and no Recycle Bin.

Follow-up (fix/versions-templates, 2026-12-04): closes what note (6) left out. (1) The version view is `PageView` (engine, `session/page_view.rs`, built from the file text with the readers that open a page) drawn by `canvas/preview.rs`, which reuses the canvas's paper, title, flow layout, shape, and ink painters with no input handling; it is also what draws template thumbnails. Its paint order mirrors the canvas's today (paper, highlighter, title, text and pictures, shapes, pens), so a z-order change in the canvas must be copied there. (2) Authors: a `<file>.author` sidecar beside each copy, plus `saver.author` in the history folder naming who saved the file last, so a copy is attributed to the person whose text it holds; the name is `[history] author`, else `USER` or `USERNAME`. (3) Settings `[history] keep` (1 to 500), `interval_minutes` (1 to 1440), `author`. (4) A `.md` page keeps no id, so its history folder is renamed in the same transaction as the rename or move (`FsOp::Move`, one undo step) instead of giving the page an id, which would change a plain markdown file; a `.notecraft` page is keyed by its id from its first copy. Not followed: renames made outside NoteCraft and the promotion of a `.md` page to `.notecraft`, which start a new history. (5) Templates: a user template is the whole page file (`.md`, or `.notecraft` with a canvas block), its pictures are copied to `<name>.attachments/`, and applying it copies them into the section's `attachments` folder through a new `Content::CopyFrom` op in the same undo step; `create_page_full` is the one page-creating function. (6) Built-in templates: 16, with `Basic` renamed `Blank` and `Meeting Notes` now `Simple Meeting Notes`.

## PR 3.6: PDF export engine

| | |
|---|---|
| Branch | `feat/pdf-export` |
| Hours | 40-70 |
| Rows | EX-02 |

Steps: follow docs/printing.md sections 3 and 4. Pure-Rust PDF writer (evaluate `krilla` and `printpdf` for license, font subsetting, and wasm builds; record the choice); text as real text with subset fonts; ink as variable-width paths; highlighter with blend mode; pagination with line-aware cuts; link annotations. Golden tests: text extraction and rasterized comparison.

Commits:

1. `docs: record pdf writer choice`
2. `feat(engine): lay out pages for pdf with line-aware cuts`
3. `feat(engine): write text, ink, shapes, and images to pdf`
4. `feat(engine): add pdf link annotations`
5. `feat(ui): add export to pdf`
6. `test(engine): golden pdf output`

PR title: `feat(engine): export pages and sections to PDF`.

Notes (landed): PR 3.6 landed on `feat/pdf-export` (2026-11-07). Writer: `krilla` 0.8.2 over `printpdf` 0.12.8 (both MIT or MIT OR Apache-2.0 and both build for wasm32; krilla is the lower-level one and the engine lays out glyphs itself); the choice and the evidence are in docs/architecture.md section 13.1 and docs/printing.md section 7, so the export module is not gated out of wasm. New dependencies: `krilla` (features `raster-images` only), `skrifa` (already in the workspace, now also in the engine), `epaint_default_fonts` (the fonts egui ships; the engine falls back to Ubuntu-Light and Hack when the caller passes no font), `craft-atomic` (the engine writes the file), and `lopdf` as a dev-dependency of the engine and the UI crate to read PDFs back in tests. The engine cannot use egui's text layout, so it breaks lines itself with skrifa advances (no kerning or shaping) and follows the canvas's flow-layout constants rule for rule; `export/tags.rs` keeps a copy of the canvas's tag `apply`. Deviations from the plan: commits 2 and 3 are one commit (layout and writing share the display list and could not be tested apart); a rasterized comparison is not done (no practical pure-Rust PDF rasterizer for tests); the shapes hook is a marked comment in `layout.rs`. Cut rule beyond docs/printing.md: nearest gap within 15 percent, else a short move down into the margin, else up within 60 percent, so no line of text is split unless text fills the whole range. "Page n of m" counts the whole PDF. Command: `file.export_pdf` with `scope` page or section and a `path`; the shell asks `FilePicker::save_pdf` when the path is missing. The CLI render command (PR 3.14) calls `notecraft_engine::export::export_pdf` or `Session::pdf_job`, which return bytes.

## PR 3.7: printing through craft-print

| | |
|---|---|
| Branch | `feat/print` |
| Hours | 20-34 |
| Rows | EX-01 |

Steps: File > Print opens the `craft-ui` print settings dialog with the options in docs/printing.md section 2; preview from the PDF; send through `craft-print`. The Printing workflow runs on this PR.

Commits:

1. `build(deps): add craft-print`
2. `feat(app): print pages through craft-print`
3. `feat(ui): add print dialog with preview`
4. `test(app): print to file on every os`

PR title: `feat(app): print with preview`.

Notes (landed): Branch `feat/print`. Commits: `build(deps): add craft-print`, `feat(engine): add file.print, page ranges, and print preview sheets`, `feat(ui): add print dialog with preview`, `feat(app): print pages through craft-print` (the plan's commit 4, print to file, is tested in each layer instead of one commit: engine `cmd/print.rs`, UI `print_tests.rs`, app `printing.rs`; the app's `Cargo.toml` lines are in the last commit). Decisions: (1) The engine never touches a printer. `file.print { printer | path, ... }` builds the PDF with `export_pdf` (no layout code is repeated) and either writes it (`path`, print to file, atomic) or parks a `PrintJob` in the session outbox (`Session::take_print_job`); the shell hands it to a `PrintHost` trait implemented in the app with craft-print on a worker thread. `file.print` and `file.print_preview` without arguments open the dialog (like Insert Table); with arguments `file.print_preview` is a dry run that reports pages and sheets. A script must name a printer or a path, so nothing goes to the default printer by accident. (2) The dialog uses `craft_ui::printing::State` for printer, copies, two-sided, and black and white; craft-ui has no preview or paper controls, so those are NoteCraft's. (3) There is no PDF rasterizer, so the preview is `export::preview_sheets`: the same layout, cut points, and per-sheet transform as the writer, returned as drawing operations and painted with egui (window font, pictures as boxes, dotted paper left out); the first 12 pages and 32 sheets are previewed. (4) Page choice is current page, current section, or a range such as `1-3, 5` by position in the section (`parse_page_range`), not PDF sheet numbers. (5) craft-print has no file target, so print to file is NoteCraft's own PDF write. (6) Paper defaults to the page's own size (Letter when automatic) instead of a locale guess. (7) Jobs go at the PDF's own size (`Scaling::Exact`) because the engine already cut for the paper. New dependency: `craft-print` 0.1.0 from storytold/craft-libs at rev 457a0788 (MIT OR Apache-2.0; the same rev as the other craft crates), which pulls `craft-winprint-gdi` (storytold/winprint.rs 417ac3c, BSD-3-Clause) on every platform and, on Windows only, `winprint` (5f80b9b, BSD-3-Clause) with `winsafe`, `roxmltree`, `miniz_oxide`, and `tempfile`. Warning: winprint's build script lists `reqwest`, `rustls`, and `aws-lc-sys` (which wants a C toolchain and may want cmake) as build-dependencies, so Cargo.lock grew by about 117 packages; none are compiled on macOS or Linux, but the Windows Printing job is the first real build of them. `craft-ui` is now also an app dependency (printer types). Not done: collate, printer driver options (`printer_options`), Windows Printing Preferences, printer paper lists, the CLI `print` command (PR 3.14), and a hand check on real printers.

## PR 3.8: HTML export, notebook zip, PDF printouts

| | |
|---|---|
| Branch | `feat/html-zip-printout` |
| Hours | 40-70 |
| Rows | EX-03, EX-04, AT-06 |

Steps: self-contained HTML (inline CSS, images as data URIs, ink as inline SVG); notebook zip (the folder as is, minus `.notecraft/index.sqlite`); Insert > File Printout renders PDF pages to images on the canvas (evaluate a pure-Rust PDF rasterizer; if none is good enough, ship the printout as page-one preview only and keep the row P).

Commits:

1. `feat(engine): export pages to self-contained html`
2. `feat(engine): export a notebook as zip`
3. `docs: record pdf rasterizer choice`
4. `feat(canvas): insert pdf pages as a file printout`
5. `test(engine): html and zip export`

PR title: `feat(engine): add HTML export, notebook zip, and PDF printouts`.

Notes (landed): Branch `feat/html-zip-printout`. Commits: `feat(engine): draw shapes in the PDF export` (the 3.6 follow-up), `feat(engine): export pages as html and notebooks as zip` (plan commits 1, 2, and 5 for the engine, merged because both share the export command file), `feat(app): add html and zip exports to the File export page`, `feat(canvas): insert pdf pages as a file printout`, and `docs: record pdf rasterizer choice and PR 3.8 notes`. Decisions: HTML is one string function in `notecraft-engine::export` (`export_html`) over the same `PdfPage` data as the PDF, with its own asset trait for picture bytes; pictures are embedded as the original files (not re-encoded), equations as PNG, ink as per-stroke centerline paths (pressure in pieces of six points) and shapes as the PDF's paths, so files stay small; the cap is 64 MiB, reported in the command result and the toast; the zip nests everything under one folder named after the notebook and the shell flushes saves first; the rasterizer is `hayro` (pure Rust, evaluated against pdfium bindings and others in docs/architecture.md section 15.3), so printouts insert all pages up to 50 rather than page one only, and AT-06 stays P for the limits listed in the row. File Printout without a point appends in the flow; with the canvas insert point it places the icon and stacks the pages below it. The File tab changes are three buttons in their own function (`export_web_and_zip`) below the PDF ones. New dependencies: `zip` 9.5 (MIT), `hayro` 0.9 (Apache-2.0 OR MIT; its bundled standard fonts are BSD-3-Clause), and the engine now lists `image` (already used by the canvas) for PNG encoding.

Notes (landed, follow-up to PR 3.6 and 3.8, branch `fix/export-attachments`): closed the EX-02 and EX-03 leftovers that are not hand checks. Decisions: (1) PDF file attachments go through krilla's `Document::embed_file` (the catalog name tree; viewers list them as attachments), not a file attachment annotation, because krilla 0.8.2 has none and a post-pass with lopdf was judged riskier than a non-clickable icon; caps 16 MiB a file and 64 MiB in all, left-out files counted in `PdfOutput`, the command result, and the toast. (2) Pictures come from `PictureSource::original` (PNG, JPEG, WebP bytes passed to krilla as they are), 16 MiB a file and 128 MiB in all; the print preview skips originals and textures. (3) Textured pens are rendered to pixels from the canvas's own mesh coordinates and clipped to the stroke path (an image fill, not a vector approximation), bounded per stroke and per page. (4) HTML attachments are `<a download>` data URI links (1 MiB a file, 8 MiB in all; options `max_file_bytes` and `max_files_total`). (5) HTML ink is one filled outline path per stroke from `width_at` and the smoothed centerline, with round join discs. (6) Shaping uses `rustybuzz` directly for Latin, Greek, and Cyrillic words (the decision and the not-done list are in docs/architecture.md section 13.6); krilla's `simple-text` stays off. New dependency: rustybuzz 0.20.1 (MIT) and the new crates it brings, core_maths (MIT), unicode-bidi-mirroring, unicode-ccc, and unicode-script (MIT or Apache-2.0). Hand checks: docs/printing.md sections 7.1 (steps 8 to 11) and 7.2.

## PR 3.9: URL scheme, multiple windows, Quick Access Toolbar

| | |
|---|---|
| Branch | `feat/url-windows-qat` |
| Hours | 24-40 |
| Rows | LK-04, CV-12, SH-16 |

Commits:

1. `feat(app): handle notecraft urls and copy link to page`
2. `build(packaging): register the notecraft url scheme in installers`
3. `feat(app): open a second window on the same session`
4. `feat(ui): add customizable quick access toolbar`

PR title: `feat(app): add notecraft links, new window, and the quick access toolbar`.

Notes (landed): Branch `feat/url-windows-qat`. Commits: `feat(app): handle notecraft urls and copy link to page` (includes the engine side of windows and the toolbar model, the paste offer, and the Tags Summary links), `feat(app): open a second window and add the quick access toolbar`, `build(packaging): register the notecraft url scheme in installers` (the plan's order had windows before packaging; the commits follow the layers instead). Link design is in docs/markdown.md section 5.5. Decisions: (1) URL reading and writing is in `notecraft-markdown` (L3, `url.rs`) so the canvas parser and the engine share it; bare `notecraft://` URLs in text become link runs with unchanged text. (2) `page.copy_link` writes an id for a `.md` page too, with only the `id` key, as markdown.md 3.1 says. (3) The pasted-link offer is a question bar after the existing ones (stored relative to the page body so a first save that adds frontmatter does not break it). (4) There is no single-instance handling in the app in this PR, so a second launch with a URL starts a second NoteCraft process (added later by fix/single-instance: see the follow-up below). (5) Extra windows are immediate egui viewports. Each has its own `Selection` kept in the session; the shell swaps it in with `Session::enter_window` while the window is drawn and while its commands run, so there is one set of page texts, one undo history, and one text caret (the caret belongs to the page, so clicking in the other window's page moves it). Zoom, tool, and the find bar are session-wide. An extra window has the page list, section tabs, and canvas, not the ribbon. Where native windows are not available egui draws the window inside the main one, which is how the harness tests run. (6) Back and Forward (`nav.back`, `nav.forward`, Alt+Left and Alt+Right) are new; a page change by any command is recorded after the command runs (`Registry::run`), 50 entries, pages that are gone are skipped. (7) The toolbar replaced the Undo and Redo buttons at the right of the tab strip. It holds command ids only, so ribbon buttons that send arguments are not offered. No new dependencies. Not done: macOS reading the Apple event for a clicked link, handing a link to a running instance, toolbar below the ribbon and drag to reorder, per-window ribbons, hand checks.

Notes (follow-up, fix/single-instance, 2026-12-04): a second launch with a path or a `notecraft://` link hands it to the running app and exits (`apps/notecraft/src/single.rs`, docs/architecture.md section 19). Decisions: (1) a loopback port with a random token in `instance.json` in the settings folder (mode 0600), not a Unix socket or named pipe, so one safe implementation serves every OS and no new dependency is needed; (2) only `open url` and `open path`, one line of at most 8 KiB, validated with the existing URL parser and an absolute path check; (3) the new process waits 1.5 s and then starts normally; `--new-instance` skips the hand-off; it is also off with `--control` and without a settings folder; (4) the window comes to the front with `ViewportCommand::Visible`, `Minimized(false)`, and `Focus`. macOS Apple events were checked: winit 0.30.13 offers no event for opened URLs, and the documented route (an `NSApplicationDelegate` through objc2) needs `unsafe`, so it is not read; LK-04 keeps that as Missing. No new dependencies.

Notes (follow-up, fix/phase3-finish, 2026-12-04): the toolbar can sit below the ribbon, items reorder, and boxes and pickers stand on it (docs/architecture.md section 20). Decisions: (1) the place is a command (`qat.position`) and a setting (`[quick_access] below_ribbon`, not written while above); reset leaves the place alone. (2) Reordering is `qat.move { command, to }`; the UI offers Move Up and Move Down in the Customize menu's Order list and the item menu, and a drag that moves by where the pointer is released. (3) A control is an item id `control:<name>` in the same list, mapped to the command it runs (`CONTROLS`); the front end draws the ribbon's own box or picker for it, so the argument comes from the control, not the list. The list of controls is the font box, the size box, the two color pickers of the Home tab, and a Pen Color picker (the Draw tab keeps pen colors in each pen's menu, so the toolbar has its own button for `draw.color`). (4) With the ribbon collapsed the strip sits under the tabs and a peek opens under it; the ribbon keeps its total height, so the page does not move and the fit of architecture.md section 17 is unchanged. (5) Idle (disabled) buttons are not Tab stops, as before. Not done: dragging controls, a wider strip that wraps, the hand check (hands-on checklist step 32). No new dependencies.

## PR 3.10: touch and palm rejection

| | |
|---|---|
| Branch | `feat/touch` |
| Hours | 20-36 |
| Rows | IN-10 |

Commits:

1. `feat(core): add touch gestures for pan and zoom`
2. `feat(canvas): ignore touch while a pen is in range`
3. `test(core): gesture recognition`

PR title: `feat(canvas): add touch input and palm rejection`.

Notes (landed): Branch `feat/touch`. Commits: `feat(core): add touch gestures for pan and zoom` (the recognizer, the palm guard, and their tests; the plan's third commit, `test(core): gesture recognition`, is folded in because the tests live in the same file), `feat(canvas): ignore touch while a pen is down` (the command, the setting, the canvas wiring, and the ribbon button; the plan says "in range", the code uses pen down plus a grace period, see 3), `test(ui): touch gestures and palm rejection in the real window` (plus the docs). Design is in docs/architecture.md section 10.8. Decisions: (1) The recognizer (`notecraft_core::touch`) takes timestamped `TouchEvent`s and returns `Gesture`s (`Tap`, `Pan`, `Zoom`, `Twist`, `Cancel`); it reads no clock, so the tests are plain event lists. Constants: slop 8 points, tap at most 0.3 s, twist lock at 0.1 rad, pan lock at 16 points, zoom lock at 8 percent. A two-finger gesture whose center is not on the ruler never reports a twist; on the ruler it stays quiet until it has turned, moved, or stretched enough to lock to the twist (then only the twist is reported) or to pan and zoom (then no twist), so a pinch over the ruler does not turn it. (2) egui's own multi-touch zoom and rotation would double the recognizer's, so the canvas skips `zoom_delta` and the ruler skips `rotation_delta` while `multi_touch()` is set; the trackpad paths (egui `Event::Zoom` and `Event::Rotate`, macOS) are unchanged. (3) What each OS gives, from winit 0.30 and egui 0.36: no OS reports a hovering pen to egui (Windows sends it as a mouse move; macOS and Linux send no pen events), and no OS reports a touch contact size. So "pen in range" is not available and the palm size check is built and tested in core but not fed. Palm rejection is pen down plus `PALM_GRACE_SECS` = 0.5 s after it lifts (long enough for a palm that lands just before the pen tip or lifts just after, short enough that touch does not feel dead between words), and a finger that is already down when the pen lands is dropped (its stroke is canceled). A pen is a touch with a force, the same rule the ink capture already used for pressure; that is Windows only, so on macOS and Linux a stylus is a mouse or a force-less touch and the guard cannot see it (the OS driver's palm rejection is what helps there). `PalmGuard::set_in_range` is ready for a platform that reports hover. (4) Draw with Touch is `draw.touch { enabled? }`, a setting that is not undoable and is saved in the settings file as `[draw] draw_with_touch`; the default is off, as in OneNote with a pen, so a touch-only device turns it on once. With it off, a finger never draws (it pans) but a tap still reaches the page; with it on, a finger draws with the current tool, a second finger drops the stroke, and two fingers pan and zoom. While the touches down are a gesture or a palm, text selection, shape drawing, and the rubber band stay quiet; a finger that lands on the ruler body is the ruler's (it drags it). (5) The Draw tab's Input Mode group now holds Panning Hand and Draw with Touch as two stacked icon-only buttons (the names are the tooltips and the screen reader names; the Draw tab is already as wide as a 1280 point window, and a labeled button pushed it into a scroll bar; the Panning Hand command is still Coming Soon). No new dependencies. Not done: a real-hardware check (hands-on step 30); two-finger tap as a right click; long press to select text; a palm size or hover feed from a platform that reports them (waits for winit); the mouse that egui emulates from a rejected palm can still move the text caret on a tap, because egui builds it before the canvas reads the events.

## PR 3.11: localization plumbing

| | |
|---|---|
| Branch | `feat/i18n` |
| Hours | 30-50 |
| Rows | SH-21 |

Steps: string table in `locales/en-US.ftl` (Fluent, `fluent-bundle`), every UI string moved there, `cargo xtask text` exempts `locales/` (already in AGENTS.md section 2); a pseudo-locale for testing text expansion.

Commits:

1. `feat(ui): add fluent string table with en-US`
2. `refactor(ui): move all ui strings to the string table`
3. `feat(ui): add pseudo-locale for layout testing`

PR title: `feat(ui): move UI strings into a string table`.

Notes (landed): Branch `feat/i18n`. Commits: `feat(i18n): add notecraft-i18n with a Fluent en-US string table`, `refactor(ui): move ribbon strings to the string table`, `refactor(ui): move pane strings to the string table`, `refactor(ui): move dialog, bar, toast, and canvas strings to the string table`, `refactor(engine): move engine and storage user messages to the string table`, `feat(ui): add pseudo-locale for layout testing` (the plan's three commits split by area; the pseudo-locale itself is in commit 1 and its layout test in the last). Design is in docs/architecture.md section 16. Decisions: (1) no craft-libs localization crate exists at the pinned commit, so a new L0 crate `notecraft-i18n` wraps `fluent-bundle` 0.16 and `unic-langid` 0.9 (both Apache-2.0 OR MIT, pure Rust); L0 lets storage, engine, and UI use one lookup. (2) Engine text is looked up in the engine when the text is made, in the process locale, instead of returning ids to the UI; this keeps every notice, toast, and error a plain `String` as the commands, the command line, and the tests already expect. `CommandSpec` text stays English metadata, and the table repeats it as `cmd-<id>-label` and `-desc` (a test keeps them equal), so the CLI and control channel text is not locale dependent. (3) The ribbon data holds message ids; `Item::literal` marks font, theme, paper, number, and zoom items that are shown as written. (4) The UI imports the lookup as `tr` and `tr_args`, since many functions have a local `t` (theme tokens). (5) The pseudo-locale is a transform of the en-US result (accents, about one third longer, in brackets), chosen by the hidden environment variable `NOTECRAFT_LOCALE=en-XA`; no setting was added. (6) Counts use Fluent plural selectors; one export toast has optional sentences chosen inside a single message. (7) `PICTURE_FILTERS`, `PAGE_FILTERS`, `REGIONS`, the window `TITLE` consts, and the replay control names became functions, because they are text. New dependencies: `fluent-bundle` and `unic-langid` (plus their small pure-Rust dependencies: `fluent-syntax`, `fluent-langneg`, `intl-memoizer`, `intl_pluralrules`, `tinystr`); no bundled assets. Layout findings in the pseudo-locale at 1280 points: the Draw tab (Ink Help) and the View tab (Theme, Dark Mode) run past the window edge and cross the Ribbon Display Options button; the other tabs fit. Not done: command argument error reasons, undo labels, built-in template names, picture decode errors, About Copy text; the full list is in docs/gaps.md and docs/parity-checklist.md (SH-21 P).

Follow-up (fix/ribbon-fit, 2026-11-10): the pseudo-locale layout test found the Draw and View tabs wider than a 1280 point window; ribbon groups now collapse step by step from the right (small buttons, icons, one dropdown per group, then More Options) and expand with the window, with kittest checks at 1280, 1024, and 800 points in en-US and en-XA (docs/architecture.md section 17).

Follow-up (fix/phase3-finish, 2026-12-04): the template names and category headings, the picture and attach error text, and the labels of the About Copy block are in the string table (docs/architecture.md section 16). Decisions: command argument error reasons stay English because they are the control protocol's and the command line's text; undo step labels stay because nothing shows them (the tooltips use the command text); the page title and body of a built-in template and the export content are page content, not UI. `PictureError` and `AttachError` look their text up in `Display`, so the canvas placeholder and exports follow the process locale (the canvas crate now depends on `notecraft-i18n`, an L0 crate of the workspace). No new external dependencies.

## PR 3.12: performance

| | |
|---|---|
| Branch | `perf/targets` |
| Hours | 30-50 |
| Rows | CV-11 |

Steps: measure every SCRD section 11 target on a mid-range laptop per OS (cold start under 2 s, sidebar under 500 ms at 1,000 pages, 60 FPS at 500 objects, under 200 MB memory, MSI under 50 MB); fix the misses (mesh caching for ink, texture atlases, lazy page parsing); add criterion benches and record numbers in docs/architecture.md.

Commits:

1. `perf(canvas): cache tessellated ink meshes`
2. `perf(ui): reduce per-frame allocations in the canvas`
3. `perf: record performance targets and results`

PR title: `perf: meet the SCRD performance targets`.

Notes (landed): Branch `perf/targets`. Commits: `test: add benches for the SCRD performance targets`, `perf(ui): bound the ink mesh cache and presize ink meshes`, `feat(app): add --perf-log`, and `docs: record performance targets and results` (the plan's three commits, split differently because the benches had to exist first to show what was slow; the plan's "cache tessellated ink meshes" was already built in PR 1.10, so that commit bounded and hardened it instead). Decisions: (1) Only what runs headless is measured, on a 4-core 2.1 GHz Xeon with no GPU; docs/architecture.md section 18 has every number, the machine, and the steps to measure the rest on a real laptop per OS. CV-11 stays P. (2) The sidebar (1.3 ms at 1,000 pages), headless memory (9.6 MiB), search, flow layout of 500 containers (under 1 ms warm), and PDF export of a long page (25 ms) were far inside their targets, so nothing was changed there; pages were already parsed lazily. (3) The real miss was ink: 500 strokes cost 12.3 to 13.5 ms of CPU a frame, 6.6 ms of it ours. The mesh cache was unbounded and judged a mesh stale from the point count and last point only; it is now capped (4,096 meshes, 1.5 million vertices, stale ones evicted) and compares a hash of the width and every point. The pen and highlighter passes reserve their vertex buffers once, which took our part from 6.6 ms to 1.25 ms (frame 9.7 ms; the other 8.4 ms is egui tessellating 225,000 vertices). (4) Texture atlases were not built: the benches show nothing an atlas would fix. If a real laptop misses 60 FPS with a full page of ink, the next step is a GPU vertex cache for ink (the highlighter multiply callback is the pattern). (5) `notecraft --perf-log` (one new flag, `apps/notecraft/src/perf.rs`) logs the time to the first frame and, once a second while frames are drawn, the frame count and the UI work and frame gap (mean, 95th percentile, worst). Memory is read from the OS tools, not by the app (reading it on Windows without `unsafe` or a new crate is not possible). (6) New dependencies: none; criterion (already in the workspace for the storage bench) is now a dev-dependency of three more crates. Not done: every real-OS measurement, a memory reading of the whole app, and the MSI size (built on Windows in CI).

## PR 3.14: command line render, export, print

| | |
|---|---|
| Branch | `feat/cli-render` off `phase/3-polish-parity` |
| Hours | 12-20 |
| Rows | none |

Steps: `notecraft-cli render <page> --format pdf|html|png [--out <file>]`, `notecraft-cli export <notebook> --format zip|html|pdf [--out <path>]`, and `notecraft-cli print <page> [--printer <name>] [--copies <n>]` (through craft-print) call the same engine paths as the File tab; no rendering code is duplicated. PNG output reuses the canvas painter's software path. Depends on PR 3.6, 3.7, and 3.8.

Commits:

1. `feat(cli): add render to pdf, html, and png`
2. `feat(cli): add export to zip, html, and pdf`
3. `feat(cli): add print through craft-print`

PR title: `feat(cli): add render, export, and print`.

This PR is part of the command line decision of 2026-10-15 (docs/cli.md). It can land at any point after PR 3.8 and before PR 3.13.

Notes (landed): Branch `feat/cli-render`. Commits: `feat(cli): add render, export, and print` (the plan's three commits are one commit, because the three subcommands share `pagejob.rs`, the option parsing, and one test file; docs are in it too). Decisions: (1) No rendering code is repeated. Every subcommand opens a headless `Session` on the notebook (or the page file, through `file.open`) and runs the same registry commands as the File tab: `file.export_pdf`, `file.export_html`, `file.export_zip`, and `file.print`; failures map to the usual exit codes (an engine invalid-arguments error is exit 2). The only direct engine calls are HTML to stdout (`PdfJob::export_html`, since the command writes files) and PNG. (2) PNG: the app paints with wgpu and there is no headless software painter, so `render --format png` writes the first page of the page's PDF drawn by the `hayro` rasterizer that File Printout uses (`printout::rasterize_pdf`, 144 dpi, longest side 2000 px); a page that takes several PDF sheets gets a note on stderr and in the JSON `note`. The PDF options for it come from the new `cmd::pdf_options_from_args`, so paper and orientation are checked by the same code. (3) `render` takes a page id, notebook path, or link target, or a page file path (opens in its own notebook or as a loose page). Without `--out`, only html writes (to stdout); pdf and png need `--out`. (4) `export`: zip is `file.export_zip` (default `<notebook>.zip` in the current folder); html and pdf write one file per section that has pages into a folder (`--out`, default `<notebook>-html` or `-pdf`), named after the section path with `/` shown as ` - `, or one file with `--section <path>` (an unknown section is exit 3). Sections without pages are skipped and reported. (5) `print`: needs `--printer <name>`; with neither `--printer` nor `--out` it exits 2, so nothing reaches the default printer. `--out <file.pdf>` is print to file (the engine's `path`), `--list-printers` lists what craft-print finds, and `--copies`, `--scope`, `--duplex`, `--grayscale`, `--paper`, `--orientation` pass through to `file.print`. The `craft-print` job mapping is a 15-line copy of `apps/notecraft/src/printing.rs`: the engine cannot hold it (it builds for wasm32 and must not depend on craft-print) and the two binaries are both L7, so a shared home would have needed a new crate. New dependencies: the CLI now lists `craft-atomic` and `craft-print` (already in the workspace) and, as dev-dependencies, `lopdf`, `image`, and `zip`; no new package. Not done: printing page ranges (`pages`) from the command line, a multi-page PNG (one file per PDF sheet), and a hand check on a real printer.

## PR 3.15: MCP server

| | |
|---|---|
| Branch | `feat/cli-mcp` off `phase/3-polish-parity` |
| Hours | 24-40 |
| Rows | none |

Steps: `notecraft-cli mcp [--notebook <path>] [--allow-destructive]` serves the tools, resources, and safety rules in docs/mcp.md over stdio, headless, on the same command registry and engine as the other subcommands. Destructive tools stay off unless `--allow-destructive` is given. Every tool call is bounded (input size, result size) and never panics. The bridge to a running app (`mcp --connect <port>`) stays post-parity because it needs the full control channel (docs/post-parity.md). Depends on PR 1.16, 2.11, and 3.14.

Commits:

1. `feat(mcp): add the stdio transport and tool dispatch`
2. `feat(mcp): expose commands, pages, and search as tools and resources`
3. `feat(mcp): enforce the safety rules and add protocol tests`

PR title: `feat(cli): add an MCP server over stdio`.

This PR is part of the command line decision of 2026-10-15 (docs/cli.md). It can land at any point after PR 3.14 and before PR 3.13.

Notes (landed): Branch `feat/cli-mcp`. Commits: `feat(cli): add an MCP server over stdio` (the plan's three commits are one commit: the transport, the tools, and the safety rules share one module and one test file, and docs are in it). Decisions: (1) No MCP crate: the protocol is newline-delimited JSON-RPC on `serde_json`, about 400 lines, with no async runtime and no new dependency (the crates looked at were either async or far larger than the surface used). It speaks protocol versions 2025-06-18, 2025-03-26, and 2024-11-05, `initialize`, `ping`, tools, resources and resource templates, and JSON-RPC batches. (2) It is a module of `notecraft-cli` (`src/mcp/`: `rpc.rs`, `tools.rs`, `guard.rs`, `tests.rs`), not a new L6 crate: it needs only what the CLI links, and docs/architecture.md said "would be" a crate. (3) Every call opens a fresh headless `Session` on a fresh scan, runs registry commands (`page.new`, `text.set_caret`, `text.insert`, `text.delete`, `draw.pen`, `ink.add_stroke`, `insert.file_attachment`, `page.delete`, `section.delete`, any command through `execute_command`), and saves through `run_page::save_all`, so a file changed on disk is never written over. The shared pieces were pulled out of the subcommands, not copied: `search::run_search` with `ranked_json` and `tagged_json`, `render::page_pdf` and `first_page_png`, and `check::aliases_of`; `search`, `render`, and `check` use the same functions. (4) Tools: all 13 of docs/mcp.md, plus the destructive `delete_page` and `delete_section`, which exist only so there is a tool to hide. `get_backlinks` returns linked mentions only (unlinked mentions are not built). `render_canvas` has no `scale` (the rasterizer is fixed; other than 1 is an error). `edit_note` takes byte offsets and does not take `container` yet. Page ids are the session's ids (`<notebook id>/<path>`), not `pg_...`. (5) Safety: a destructive list (delete, move, recycle bin and version delete, outside-version and discard, page conversions and repair) is refused with `destructive_refused` and its tools are hidden without `--allow-destructive`; a never list (`file.open*`, `file.new_notebook`, `file.close_notebook`, `file.print*`, `file.recent.*`, `link.open_url`, `attachment.open`, `view.new_window`, `window.close`) is refused even with the flag; every `path` argument is resolved (links followed) and must be inside the notebook folder, and an export onto an existing file counts as destructive. (6) Limits: request line 1 MB (skipped and answered, the server goes on), arguments 256 KB, text per result 256 KB (cut with a note), 4 MB of base64 per image or PDF, 500 pages per list, 32 messages per batch. There is no time cap and no cancel: each call is bounded work. A panic in a handler is caught and returned as `internal`. (7) Logs: `--log-level info` writes method, tool name, outcome, and time to stderr, never arguments or content; `Globals` now keeps the `--log-level` value for it. (8) Not built: the `MCP: <tool>` undo label (each call has its own short-lived session, so there is no history; it returns with the bridge), `--connect`, notifications for changed pages, and a time limit on `render_canvas`. A `.md` page that gets ink or an attachment is saved as a `.notecraft` page, so the result carries `page` and `previous_page`. Tests: protocol tests over in-memory pipes (handshake and versions, tool list with and without the flag, each tool, resources, destructive refusal and allowance, malformed JSON and messages, oversize line, arguments, and result, unknown tool and method) and end-to-end tests that spawn the binary over real stdio. New dependencies: none.


## PR 3.16: OneNote file reader

| | |
|---|---|
| Branch | `feat/onenote-reader` off `phase/3-polish-parity` |
| Hours | 140-240 |
| Rows | FM-09, FM-10 (reading; PR 3.17 finishes them) |

Clean-room rule: implement only from Microsoft's published open specifications for the OneNote file formats ([MS-ONESTORE], [MS-ONE], and [MS-FSSHTTPB] for the packaged layout), never from decompiled code or other implementations' source. Cite the spec sections in comments.

Scope: every file type OneNote opens or exports for notes: sections (`.one`, `.onex`), notebook folders (`.onetoc2` plus their sections), and notebook packages (`.onepkg`).

Steps:

- Design doc first (`docs/onenote-import.md`), reviewed by the maintainer before code: spec sections used, each file type, the mapping table PR 3.17 implements, and the test corpus.
- Test corpus: the maintainer builds notebooks in OneNote that cover every content type and exports each as `.one`, `.onex`, and `.onepkg`, keeps the notebook folder (`.onetoc2` and its sections), and adds a copy downloaded from OneDrive (the packaged layout). Commit them under `crates/notecraft-onenote/tests/corpus/` with a README saying who made them and how. Identify `.onex` from these files (header and file format ids) and record the result in the design doc; if it uses a layout the published specs do not cover, stop and ask the maintainer.
- New crate `notecraft-onenote` (L2, depends on `notecraft-core` and `notecraft-model`; no file I/O, so it builds for wasm): reads both layouts of the revision store (the desktop file and the packaged file), then the object model into an in-memory OneNote tree. `.onetoc2` gives section order, section groups, and section colors. `.onepkg` is a CAB archive, unpacked in memory with a pure-Rust crate (license checked by `cargo deny`), bounded in entry count and total size, with entry paths checked against traversal.
- Lenient and bounded: caps on input size, object count, reference depth, and string length; every failure is an error value with a byte offset, never a panic. Unknown properties become warnings for the import report.
- Detect and report what this PR cannot read: OneNote 2007 sections (OneNote itself asks to upgrade those) and password-protected sections (PR 4.3).
- Fuzz every entry point with the targets set up in PR 1.14.

Notes (design drafted): docs/onenote-import.md (2026-11-07) holds the design for review: file types and how each is identified, reader layers and limits, the mapping table PR 3.17 implements, the corpus the maintainer builds, and 10 open questions (ink via [MS-ISF], `.onex`, recycle bin, and others). Spec section numbers not seen during drafting are marked for a verification pass before code. No code yet.

Commits (after design approval):

1. `docs: add onenote import design with spec references`
2. `test(onenote): add a sample corpus made in OneNote`
3. `feat(onenote): parse the revision store file layout`
4. `feat(onenote): parse the packaged file layout`
5. `feat(onenote): read the object model into a notebook tree`
6. `feat(onenote): read onetoc2 notebooks and onepkg packages`
7. `test(onenote): fuzz every entry point`

PR title: `feat(onenote): read OneNote section, notebook, and package files`.

Decisions (maintainer, 2026-12-04; docs/onenote-import.md section 9): design approved. Ink, shapes, page color and rule lines, merged cells, crop and rotation, and printouts are not in the published specs, so they are reported in the import report, not imported; hyperlink targets are kept as text and reported until the corpus shows their storage; deleted pages are skipped; section groups are ordered by name; English built-in style names are mapped; `.onex` is dropped if the corpus shows an undocumented layout; `.onepkg` is read through the documented CAB container; the mapping lives in a separate L3 crate; limits as proposed (512 MiB per file, 1 GiB per package, 10,000 entries). The maintainer builds the priority corpus (Basic, Text, Lists, Tables, Tags, Media; `.one`, `.onepkg`, the folder, a OneDrive copy) and commits it to `crates/notecraft-onenote/tests/corpus/`. Work that does not need the corpus (crate, header and file node lists from the spec, CAB, limits, errors, fuzz targets) starts now.

Notes (landed, 2026-12-04): Branch `feat/onenote-reader`. Commits: `feat(onenote): parse both layouts of the revision store` (the plan's commits 3 and 4 together: the packaged layout shares the object space types and `header::sniff` reads its schema GUID, so the two cannot compile apart), `feat(onenote): read the object model into a notebook tree` (commit 5), `feat(onenote): read onetoc2 notebooks and onepkg packages` (commit 6), `test(onenote): spec made inputs, hostile input, and limits`, and `test(onenote): fuzz every entry point` (commit 7). Commits 1 (design doc) and 2 (corpus) are not part of this change: the design landed earlier and the corpus is the maintainer's. What was built and which specification section each part uses is in docs/onenote-import.md section 10 and docs/architecture.md section 21. Decisions: (1) the crate has no dependency at all (not even `notecraft-core` or `notecraft-model`; the tree has its own small types). (2) Decision 6: the `cab` crate and `flate2` were not used; MSZIP keeps its history window across blocks ([MS-MCI] 2), which needs our own RFC 1951 inflate, so the Cabinet reader and the inflate are about 800 lines of our own code, bounded and fuzzed; no new dependency, no license entry. (3) Both layouts of the revision store give the same `Store`, and one object model walk reads either; a test reads the same sample section from both and compares the trees. (4) The table of contents reader finds its entries by structure because the published specifications give no PropertyID for `TOCEntryIndex_OidIndex`, `NotebookColor`, `FolderChildFilename`, or `NotebookElementOrderingID`; so section and notebook colors are not read until the corpus shows the ids (docs/gaps.md). (5) Page warnings carry what the decisions say is reported: unknown JCIDs (ink, shapes, printouts), unknown properties on pages, tables, and pictures (page color and rule lines, merged cells, crop and rotation), text links with no documented target, deleted and conflict pages, and encrypted pages; an encrypted section is the error `Encrypted`. (6) [MS-ONESTORE] section 3 prints example values as fields and not as bytes, so the tests build inputs from the structure definitions; `crates/notecraft-onenote/tests/README.md` lists the 15 assertions to re-check against the corpus. Fuzz: targets `onenote_section`, `onenote_toc`, and `onenote_package` in `fuzz/` with stable twins in `tests/fuzz_props.rs` (a 120,000 case run of each was clean). No new dependencies. Not done: the real corpus, `.onex` (waits for a file), version history pages, section and notebook colors, text link targets, and anything in the "waits for the corpus" list. FM-09 and FM-10 stay as they are (PR 3.17 finishes them).

## PR 3.17: OneNote import with full fidelity

| | |
|---|---|
| Branch | `feat/onenote-import` off `phase/3-polish-parity` |
| Hours | 120-200 |
| Depends on | 3.16, and the PRs whose features it maps into (2.5 note tags, 2.7 equations, 3.1 shapes, 3.4 tables, 3.5 versions, 3.8 printouts) |
| Rows | FM-09, FM-10 |

Steps: map the OneNote tree to `notecraft-model` so that everything NoteCraft can show survives the import:

- Structure: section groups; sections with names, colors, and order; pages with subpage levels, titles, and created and modified dates; page color, rule lines, and paper size.
- Containers: position and width; paragraphs with all character and paragraph formatting; styles (Heading 1 and the rest); bullet and number lists with their styles and levels; hyperlinks; tables with column widths, shading, and hidden borders; equations.
- Ink and media: strokes with color, width, pressure, pen tip, and highlighter; ink on the canvas and inside containers; shapes; pictures with position, size, and alt text; background pictures; file attachments; file printouts.
- Note tags, custom tags included (name, icon, colors), with their checked state.
- Links between OneNote pages (`onenote:` links) rewritten as `[[Page]]` links (docs/markdown.md section 5); links that point outside the imported notebook stay as plain URLs and are listed in the report.
- Page versions and authors, where PR 3.5 stores them.

Entry points, as in OneNote: File > Open accepts `.one`, `.onex`, `.onetoc2`, and `.onepkg`, and asks where to put the converted notebook (OneNote asks where to unpack a `.onepkg` the same way); drag and drop of the same files; a new command `file.import_onenote`, which the command line runs headless through the registry. The engine writes the notebook folder through the normal save path. A report page at the top of the new notebook lists anything skipped and why; nothing is dropped silently.

Tests: each corpus notebook imports to checked-in expected output (golden files); the design doc's mapping table links each OneNote content type to its test.

Commits:

1. `feat(onenote): map notebook structure, page metadata, and paper`
2. `feat(onenote): map outlines, formatting, lists, and tables`
3. `feat(onenote): map ink, shapes, pictures, attachments, and printouts`
4. `feat(onenote): map note tags, equations, and page links`
5. `feat(ui): open and import OneNote files with an import report`
6. `test(onenote): golden imports of the sample corpus`

PR title: `feat(onenote): import OneNote files with full fidelity`.

PR 3.16 can start as soon as Phase 3 opens; PR 3.17 lands after the PRs it maps into and before PR 3.13.

Notes (landed, 2026-12-04): Branch `feat/onenote-import`. Built from the parts that need no corpus; the golden step (commit 6) waits for `crates/notecraft-onenote/tests/corpus/` (marked in `crates/notecraft-onenote-import/tests/corpus_goldens.rs`, listed in its `tests/README.md`). Commits: `feat(onenote): map the OneNote tree into NoteCraft pages and a report` (the plan's commits 1 to 4 together: one mapping crate, one report, tested by tree), `feat(engine): add file.import_onenote and the OneNote folder writer`, `feat(cli): add import-onenote to convert a OneNote file to a notebook`, `feat(ui): open and import OneNote files with an import report` (commit 5). What was built and the mapping table with its tests are in docs/onenote-import.md section 11. Decisions and deviations: (1) the mapping crate is L4, not L3 (decision 10): it uses the markdown writer (L3) and a layer may depend only on lower ones; (2) the disk side (the reader's Folder trait, sniffing, writing) is in the engine, `onenote_import.rs`; (3) the command takes `path`, `out`, and `open`; both paths are optional in the schema and the app fills them with pickers, headless without them fails with `invalid_args`; (4) File > Open and a drop route `.one`, `.onetoc2`, `.onepkg` to the import, `.onex` is refused; (5) the destination must be new or empty; (6) the MCP server cannot run the command (it writes a folder). Not done: corpus goldens, section and notebook colors, real section names, text link targets (reported), ink, shapes, page color, rule lines, merged cells, crop, rotation, and printouts (reported, decisions 1 and 12), page versions and authors.

Notes (landed, follow-up, branch `fix/onenote-real-files`, 2026-12-04): the maintainer's first real files (a 22 page, 117 MB section, a one page section, and an LZX `.onepkg`) found six bugs, all fixed with synthetic regression tests (docs/onenote-import.md section 12). (1) Cabinet LZX (type 3) is read: `crates/notecraft-onenote/src/lzx.rs`, the LZXD format of [MS-PATCH] 2.2 (now in the allowed specifications), window kept across CFDATA frames, bounded, fuzz target `onenote_lzx` with the stable twin `lzx_survives_mutated_input`; the test encoder is `tests/common/lzx.rs`. An unsupported method or window is an error, and a package with no sections is an error, so there is no silent empty import. (2) FileDataStoreObject padding counts the 36 byte header, so every `<ifndf>` picture and file was lost before; fixed in `read_fdso`. (3) A picture or file with no data is counted (`Summary.missing_data`, in `failed_attachments`) and listed; a failed store is appended to the report page. (4) Page, section, and group names drop U+FFFC and control characters, and an empty or hollow name is "Untitled Page" or "Section". (5) Unknown properties no longer make "page color, rule lines", "crop, rotation", or "merged cells" report lines; the standing list says so once. (6) A section with no display name takes its file name. The opt-in test `crates/notecraft-engine/tests/onenote_corpus.rs` (`NOTECRAFT_ONENOTE_CORPUS`) checks real files by structure. FM-09 and FM-10 stay P: tables, tags, equations, links, groups, versions, and the goldens are unchecked.

## PR 3.18: observed OneNote structures (ink, shapes, printouts, page color, links)

| | |
|---|---|
| Branch | `feat/onenote-observed` off `phase/3-polish-parity` |
| Hours | 60-110 |
| Depends on | 3.16, 3.17, and the maintainer's samples (below) |
| Rows | FM-09, FM-10 (finishes the parts the specs do not describe) |

Clean-room rule: decision 14 of docs/onenote-import.md section 9b. The format of content the specs do not describe is worked out only from the bytes of the maintainer's own files, which stay private (decision 16). Every fact is marked (observed) in docs/onenote-import.md with the sample number it came from, described structurally. The reader treats observed structures leniently: what does not match is reported, never guessed. A structure counts as known only when two samples agree on it.

Steps:

- Wait for the first samples (S15, S1, and S10 are enough to start), then decode in the order ink, shapes, page color and rule lines, text link targets and `onenote:` links, section and notebook color and table of contents property ids, style ids, merged cells, crop and rotation, printouts, equations. A developer command `cargo xtask onenote-dump <file>` prints the header, transaction log, file nodes, and object property sets of a file as text (it uses only the reader; it ships here so PR 3.19 can use it).
- Extend the reader tree with the new content (strokes with points, pressure, color, width, pen tip; highlighter; shapes; printout groups; page color; rule line kind and color; link targets; merged cells; crop and rotation) and map each into the import: ink to `notecraft-canvas` strokes and shapes, page color and rule lines to the page style, links to `[text](url)` and `[[Page]]`, printouts to the PR 3.8 printout form, merged cells to the table form PR 3.4 has, section and notebook colors. Rows of the import report that said "not readable" become real mappings, and the report keeps a line for whatever a sample did not explain.
- LZX in `.onepkg` (decision 17): read from Microsoft's published LZX spec ([MS-PATCH] LZXD), bounded and fuzzed like the rest of the Cabinet reader. Done before this PR in `fix/onenote-real-files` (PR 3.17 follow-up note); nothing left here.
- An opt-in private test (`NOTECRAFT_ONENOTE_SAMPLES`, `#[ignore]`) reads every sample and checks the decoded structure against the sample's notes file. Committed tests use structures built by test builders from the same facts, never a copy of a OneNote file.
- Update docs/onenote-import.md (new "observed" rows in section 5, a new section 12 "Observed structures (PR 3.18)") and docs/gaps.md.

Samples the maintainer makes (OneNote desktop, Microsoft 365; keep them in one private folder). For each sample also write a short `<name>.txt` that says exactly what was done, in order, the OneNote version and build, and for ink and shapes the pen, color, and width picked in the UI. Do not edit a sample in anything else afterwards. Names are `S<n>-<short name>.one` unless said otherwise:

| # | File | What to make |
|---|---|---|
| S1 | `S1-ink-one-stroke.one` | New section, one page, nothing else. With Draw > the default black pen (note its name and width), draw one single straight horizontal stroke with the ruler, then one single dot. Save |
| S2 | `S2-ink-pens.one` | One page with four strokes, each a separate stroke: red thin pen, blue medium pen, green thick pen, and a yellow highlighter stroke over a line of typed text. Note each pen's name, color, and width |
| S3 | `S3-ink-pressure.one` | Only if a pressure pen is available: one page with a stroke drawn light then hard, and the same drawn with the mouse. Note which is which |
| S4 | `S4-ink-in-text.one` | A page with a typed paragraph and a pen stroke drawn across the middle of it, and a second page where a stroke is drawn inside a table cell and another inside an outline next to a picture |
| S5 | `S5-ink-erase.one` | A page with three strokes; erase the middle one with the stroke eraser, and erase half of the third with the point eraser. Also keep a copy from before the erase named `S5a-before-erase.one` |
| S6 | `S6-shapes.one` | One page with one each of: line, arrow, rectangle, rounded rectangle, ellipse, triangle, five point star, each with a known outline color and weight; one with a fill color; one rotated by 30 degrees. Note which is which |
| S7 | `S7-ink-to-shape.one` | A page where a rectangle and an ellipse were drawn with a pen and converted with Ink to Shape, and the same two left as ink |
| S8 | `S8-printout.one` | Insert > File Printout of a small PDF you made yourself (two pages, a few words on each, original content). Keep the PDF as `S8-printout-source.pdf` |
| S9 | `S9-page-color-rules.one` | Five pages: default; page color light yellow; rule lines Narrow; rule lines College plus a rule line color; a Large grid with a page color. Note the exact menu choices |
| S10 | `S10-links.one` | One page with: a web link on typed text (`https://example.org/a`), a pasted bare URL, a link to another page of the same section (Copy Link to Page, pasted), a link to a section (Copy Link to Section), a link to a paragraph, and a link to a page in a second section. Two other pages named `Target A` and `Target B` |
| S11 | `S11-tables.one` | A 3 by 4 table with two merged cells (one horizontal, one vertical), different column widths, and a shaded cell; a second table with hidden borders; a third with a header row set |
| S12 | `S12-picture-crop.one` | A picture inserted from a file you made, then cropped; a second copy rotated 90 degrees and a third flipped horizontally; one picture with alt text; one set as the page background if OneNote allows |
| S13 | `S13-notebook/` and `S13.onepkg` | A notebook with a section group holding two sections, a second top level section, three different section colors, and a notebook color. Keep the notebook folder (the `.onetoc2` files and sections) and export the notebook as `.onepkg`. List the names inside the package with `expand -D S13.onepkg` and paste the list into the notes file |
| S14 | `S14-equations.one` | Three equations typed with Alt+=: a fraction, a matrix, and `x^2 + y^2`; one converted by Ink to Math if available; plus the same text without math formatting |
| S15 | `S15-baseline-a.one`, `S15-baseline-b.one`, `S15-baseline-c.one` | The smallest files: (a) a brand new section with one page that has a title and nothing else, saved and closed; (b) the same file after typing the word `a` and saving; (c) the same file after adding a second page and saving. The most important set for PR 3.19: it shows the minimal valid layout and how a save appends |
| S16 | `S16-tags.one` | One page with a default tag of each of five kinds, a To Do checked and unchecked, a custom tag with its own name, icon, and colors, and a follow-up flag with a due date. Note the custom tag settings |
| S17 | `S17-styles.one` | One page with Heading 1 to 6, Quote, Citation, Code, and Normal, each as one line of its own name; plus a line whose style was changed and then reset |
| S18 | `S18-layout.one` | Three pages: one with the title, date, and time shown and two outlines at known positions and widths; one with page size Letter and one with A4 and custom margins; one with an outline resized by hand |
| S19 | `S19-files.one` | A picture, an attached file (about 50 KB), and a large attached file (about 8 MB), so the file data store and any `_onefiles` folder show up; keep the whole folder |

Do not send the samples anywhere. Tell the agent the folder path and set `NOTECRAFT_ONENOTE_SAMPLES` on the machine that runs the opt-in test.

Commits:

1. `feat(xtask): add onenote-dump to print the structure of a OneNote file`
2. `feat(onenote): read observed ink, shapes, and page color`
3. `feat(onenote): read observed link targets, colors, styles, and merged cells`
4. (dropped: LZX landed in `fix/onenote-real-files`)
5. `feat(onenote): map observed structures into the import`
6. `test(onenote): opt-in tests over the private samples`

PR title: `feat(onenote): read the OneNote structures the specs leave out`.

Notes (design drafted, 2026-12-04): docs/onenote-write.md section 1.9 says when the writer may write an observed structure (two samples, a round trip, a hand check).

Notes (landed): Branch `feat/onenote-observed`. Commits: `feat(onenote): add onenote-dump structure tool`, `feat(onenote): read ink strokes, page color and rule lines`, `feat(onenote-import): import ink, page color and rule lines`, `feat(onenote): read text link targets from field codes`, `feat(onenote): read section colors and section group entries`, `test(onenote): synthetic observed structures and mapping tests`, and the docs. What landed: the dump tool (`cargo xtask onenote-dump <file>`, structure only unless `--text`); ink (container, stroke list, stroke, attribute descriptors, the varint point codec) into canvas ink strokes; page color and rule lines (presets 1, 2, and 7) into the `notecraft:` frontmatter keys; text link targets from the inline field code into markdown links and `[[Page]]`; typed web addresses as links to themselves; section colors and section group entries; synthetic builders in `crates/notecraft-onenote/tests/common/observed.rs`; mapping tests; opt-in `samples_private.rs` tests in both crates (`NOTECRAFT_ONENOTE_SAMPLES`). The "Ink and shapes" and "Section and notebook colors, page color, and rule lines" lines of the report standing list are replaced. Decisions: (1) stream roles by order (x, y, pressure), no GUID table; (2) strokes are imported as a black pen of width 2 because pen color, width, tip, highlighter, and transparency were not found in any property of the strokes, attributes, containers, or groups (S2); (3) rule preset 1 maps to narrow lines by menu order, and the page color is read as a COLORREF; both are asked in the report below. Not done: shapes (partly decoded, section 13.5), merged cells, header rows, widths, custom tag details, style names, equation LaTeX, printout import, notebook color, rule presets other than 1, 2, and 7, pressure and paper size for S3, S15, and S18 (samples pending). No new dependency except the workspace crate `notecraft-core` in the import crate (L4 over L0).

Notes (landed, follow-up feat/onenote-import-more): the import now writes equations as LaTeX, feeds file printouts into the PR 3.8 model, reports merged cells (cells stay single), and maps built-in style ids; see docs/onenote-import.md sections 13.8 to 13.12. Header rows, widths, shading, hidden borders, custom tag colors, and follow-up due dates stay reported.

## PR 3.19: OneNote writer

| | |
|---|---|
| Branch | `feat/onenote-writer` off `phase/3-polish-parity` |
| Hours | 160-280 |
| Depends on | 3.16, 3.17, and 3.18 for the observed structures (the writer starts with the spec only parts) |
| Rows | FM-12 |

Clean-room rule: the specs plus (observed) facts only (docs/onenote-write.md section 0). The design is docs/onenote-write.md; the maintainer reviews it and answers its open questions (section 7.2) before any code.

Steps:

- In `notecraft-onenote` (L2, wasm32): a `write` module tree: the revision store writer (header, transaction log with its sentinel, file node lists and fragments, object space, revision, and object group lists, global identification tables, property sets, file data store, CRC32 and the other check values), a `WriteTree` input type, the `.onetoc2` writer, the Cabinet writer (uncompressed, optional MSZIP), the carry API for preserved objects, and the reader's strict mode. Bounded: caps mirror the reader's limits; no `unsafe`, no panics.
- New crate `notecraft-onenote-export` (L4, wasm32): the reverse mapping of docs/onenote-write.md section 1.8 from the NoteCraft model, markdown, and canvas into a `WriteTree`, with the `WriteReport`. Shared vocabulary (style ids, tag shapes, color tables) moves into a `vocab` module of `notecraft-onenote` so both mappings use one table.
- Land it in hand checked steps: empty section, text and formatting, lists, tables, pictures and files, tags and tasks, section groups with `.onetoc2`, `.onepkg`, then the observed structures as PR 3.18 provides them. After each step the maintainer opens the generated file in OneNote (docs/onenote-write.md section 6.6) and records the result in section 8.
- Tests: round trip properties (docs/onenote-write.md 2.1), golden bytes, strict read-back, the preservation test, fuzz targets `onenote_roundtrip` and writer bounds, and the opt-in private files test.

Commits:

1. `feat(onenote): add a strict mode to the reader`
2. `feat(onenote): write the revision store file layout`
3. `feat(onenote): write the object model for sections and pages`
4. `feat(onenote): write notebooks and packages`
5. `feat(onenote): map NoteCraft pages to OneNote objects with an export report`
6. `feat(onenote): keep untouched pages and unknown objects when writing back`
7. `test(onenote): round trip, golden, and fuzz tests for the writer`

PR title: `feat(onenote): write OneNote sections, notebooks, and packages`.

Notes (landed): Branch `feat/onenote-writer`. Design as built, spec corrections, and the maintainer hand check are in docs/onenote-write.md section 9. Commits (regrouped by what was testable, not the seven planned): the section writer with the strict check, the notebook and package writer (`.onetoc2`, Cabinet with stored or MSZIP folders), the preservation helpers, the new crate `notecraft-onenote-export` (L4), the canonical round trip test, and golden, bounds, strict, and fuzz tests, then the docs. Decisions: (1) The input is the reader's own tree, so no `WriteTree` type; `WriteOptions { seed }` makes every identifier deterministic. (2) `write::strict::check` replaces `ReadOptions::strict`, so the reader is unchanged except for one `pub mod write;` line. (3) One object group and global id table per object space; one transaction; no hashed chunk list, no contexts, no OneNote internal properties: the files are leaner than OneNote's, and only the maintainer's check shows whether OneNote accepts them. (4) `.one` uses the zlib CRC-32 and `.onetoc2` the MSO CRC; the sentinel and dependency override CRCs follow the corrected rules of docs/onenote-write.md 9.3. (5) Table of contents property ids are observed ids (docs/onenote-write.md 9.3, item 12). (6) The export mapping does not set the hyperlink flag, because the reader warns when a link has no target; links are reported as not written. (Superseded: text link targets are written as HYPERLINK field codes since PR 3.20, and OneNote opens them.) (7) `vocab` was not moved to `notecraft-onenote`; `onenote-dump` was not built. (8) Preservation: `PageSource::Copy` keeps a whole page space, `Regenerate` re-attaches foreign top level objects; tested on 15 private samples (counts only). New dependencies: none. New commands and settings: none. Fuzz: target `onenote_roundtrip`, with a stable twin in `tests/fuzz_props.rs`. Not done: acceptance in OneNote (section 8 of docs/onenote-write.md is empty), observed-only content (ink, shapes, links, page color, rule lines), LZX writing, and all of PR 3.20. (Update, 2026-12-07: acceptance in OneNote followed in batches 2 to 9, and links, ink, shapes, page color, and rule lines are written and confirmed; see the PR 3.20 follow-ups.)

## PR 3.20: OneNote export, Save As, and the notebook format switch

| | |
|---|---|
| Branch | `feat/onenote-export` off `phase/3-polish-parity` |
| Hours | 190-320 |
| Depends on | 3.19 |
| Rows | FM-12, FM-13 |

Maintainer decision (2026-12-04, docs/onenote-write.md 7.2a): a notebook in OneNote format is edited directly in its `.one` files (option a2), not through a working copy; drawing was blocked there until ink was written (lifted on 2026-12-07 after batches 7 and 8 confirmed ink and shapes in OneNote; see the follow-ups below). Step 1 of this PR rewrites docs/onenote-write.md section 3 for that and re-estimates the hours (expect them to rise).

Steps (docs/onenote-write.md sections 3 and 4):

- Commands `file.export_onenote_section`, `file.export_onenote_package`, `file.export_onenote_notebook`, `file.save_as`, `notebook.convert`, `notebook.format`, `file.sync_onenote`, and the two section conflict answers; File > Export items, the new File > Save As page, and the export report toast.
- A storage format setting per notebook (`storage` and `format = 2` in `notebook.toml`), a notebook `root` and `content_root` in the session, the working copy in the settings folder, and `OneNoteStore` in the engine: the sync after page saves (debounced, atomic through craft-atomic), the watcher on the `.one` files, outside change reload, the section conflict bar (after the existing bars in the stacking order), the copy of any file NoteCraft did not write, and the conversion journal.
- The Notebook Properties dialog (`file.notebook_properties`, Coming Soon today) with the Storage format row and Convert, the status bar item, the preflight report, the backup, and the "Conversion report" page.
- Command line: `notecraft-cli export --format onenote-section|onenote-package|onenote-notebook` (alias `export-onenote`) and `convert --to markdown|onenote [--yes]`; the MCP guard rules of docs/onenote-write.md 4.5.
- Tests: sync and conflict tests on temp folders, conversion both ways with crash points, UI tests (egui_kittest) for the pages, dialog, and bar order, CLI tests, and the maintainer's hand checks (docs/onenote-write.md 6.6).

Commits:

1. `feat(engine): add the OneNote export commands and Save As`
2. `feat(engine): store a notebook in OneNote format with a working copy`
3. `feat(engine): sync sections to OneNote files and handle outside changes`
4. `feat(engine): convert a notebook between formats with a backup and report`
5. `feat(ui): add the Export items, Save As page, and Notebook Properties format switch`
6. `feat(cli): add OneNote export formats and the convert subcommand`
7. `test(onenote): sync, conversion, and UI tests`

PR title: `feat(onenote): export, Save As, and store notebooks in OneNote format`.

Notes (landed): Branch `feat/onenote-export`. Design as built and the hand check are in docs/onenote-write.md section 10. Commits (regrouped by what was testable): the design rewrite for option (a2) and the re-estimate (step 1), HYPERLINK field codes in the writer, the engine (export commands, Save As, the OneNote store, `notebook.convert`, the drawing block, the file watcher), the CLI and MCP guard, and the UI. Decisions: (1) No working copy: the session holds the pages and a save rewrites the section file (`onenote_store.rs`, `session/onenote.rs`); the page ids and paths stay the markdown-style virtual ones, rooted at the media cache `.notecraft/media` (not the settings folder as section 3.7 said). (2) The storage kind lives in `notecraft-storage` (`storage_kind.rs`) and `notebook.toml`. (3) Foreign objects (ink) are kept through re-attach on a regenerated page, so the loss question appears only for real losses (the export report items). (4) A conversion stages the new files, moves the old ones into `.notecraft/history/convert/`, moves the new ones in, and writes the kind last; it stops when the backup zip cannot be written. (5) The exporter skips NoteCraft's container layout comments. (6) The `report` argument of the export commands is a file too, and the MCP guard keeps it inside the notebook folder. New dependencies: none. New commands: `file.export_onenote_section`, `file.export_onenote_package`, `file.export_onenote_notebook`, `file.save_as`, `file.sync_onenote`, `notebook.convert`, `notebook.format`, `notebook.onenote_confirm_save`, `notebook.onenote_cancel_save`. New settings: `storage` and `format = 2` in `notebook.toml`. Not done: add, rename, move, and delete of sections and pages, search, page versions, and the trash in OneNote format (refused with a message); the Notebook Properties dialog itself (the Storage format row is on File > Info); a conversion journal for crash repair; the maintainer check in OneNote. Acceptance fix (`fix/onenote-writer-accept`): OneNote rejected the first `.one` and `.onepkg` files, so the writer was changed to match OneNote's own structure (read-only declarations with MD5 and a hashed chunk list, the write schema revision, the store layout) and `cargo xtask onenote-dump --structure` and `--compare` were added; details and the bisect files are in docs/onenote-write.md section 11.

Follow-up (`feat/onenote-format-ops`): structure changes, search, and the Recycle Bin in a notebook stored in OneNote format, as in docs/onenote-write.md section 13. The commands keep their ids and branch to the OneNote store (`session/structure/onenote_ops.rs`, `onenote_ops.rs`); the writer and exporter crates needed no change. Decisions: (1) pages and sections are written through `write_section_with` with `PageSource::Copy` for every page that did not change, and a copied page that changes level has its own metadata level changed too (the reader takes the level from there); (2) no journal for these ops: the write order (file before table, copy before removal) and craft-atomic keep every crash state openable (13.2); (3) the Recycle Bin is NoteCraft's `.notecraft/trash` (a deleted page is a one page `.one` file made by copy), because no observed file shows OneNote's own bin (13.3); (4) the search index is built from the tree in memory into `.notecraft/index.sqlite` (13.4); (5) page versions are not built: the reader exposes no older revisions (13.5). Not done: see 13.7. No new dependencies.

Follow-up (`feat/notebook-properties`, the parts that do not depend on OneNote accepting the files): (1) The Notebook Properties dialog (`notebook_props.rs`, original UI drawn in code) shows the display name, a color row (the eight nav colors), the folder (read-only, with Open Folder), the contents, and the storage format row with Convert; OK applies `notebook.rename` and `notebook.set_color`. `file.notebook_properties { id? }` returns what it shows and is Ready; `file.notebook_open_folder` returns the folder for the app to open (blocked for MCP). It opens from File > Info (a Notebook Properties button; the Storage format row stays there too) and the notebook's right-click Properties. There is no separate default format row: the storage format row is the format choice. (2) `convert_files.rs`: `notebook.convert` writes `.notecraft/convert.journal` (JSON, atomic) before staging, records the old and new top-level entries before the first move, and the notebook kind is the point of no return; `open_folder_for_navigation` calls `recover`, which rolls back (kind still old) or finishes (kind already new) and puts a message first in the open warnings. A journal that cannot be read is renamed `convert.journal.bad` and the notebook is left alone. Tests simulate a crash at ten points (`CrashAt`), both directions. (3) A conversion adds a section "Conversion report" with one page (numbered when a section has the name); for OneNote format it is added to the export in memory, so the source notebook is not touched. (4) The backup zip goes beside the notebook, else into `.notecraft/history/convert/`, with a note in the result and the report dialog. Aside folders are made unique when two conversions share a second. New dependencies: none. New commands: `file.notebook_open_folder`; `file.notebook_properties` is Ready; `notebook.convert` takes `report_page`. Not done: the maintainer check in OneNote.

Follow-up (hand check batches 2 to 9, fix/onenote-writer-accept, batch2, batch3, batch4, feat/onenote-write-ink, feat/onenote-write-shapes, feat/onenote-drawing-tags): OneNote rejected the first files; each batch of the maintainer's checks in OneNote desktop (Microsoft 365, Windows) found a cause and the writer was fixed (docs/onenote-write.md sections 11 to 19). Confirmed in OneNote: text, lists and nesting, tables, pictures, attachments, links, non-ASCII text (the page text needs its null terminator, section 16), note tags, custom tags with their icon shape and colors, ink with its pen look, shapes, page color, rule lines, and ink over text. Since 2026-12-07 drawing works in a notebook stored in OneNote format (decision 7.2a, item 5 changed): a save writes the page strokes and shapes, and a page with shapes OneNote cannot keep as shapes asks first. Not done: shape fill and rotation as OneNote shapes, page versions, OneNote's own recycle bin, tags, attachments, and links in the search index, undo of structure changes, and the rest of the checks in 6.6 (see PR 3.13).

## PR 3.21: OneNote format as the native format

| | |
|---|---|
| Branch | `feat/onenote-native` off `phase/3-polish-parity`, with one branch per step below (a: `fix/onenote-sidecar-outside`) |
| Hours | 174-302 |
| Depends on | 3.17 to 3.20 |
| Rows | FM-12, FM-13 (FM-01 to FM-04 keep their scores: markdown read and write stay as the import and export path) |

Maintainer decision (2026-12-07): NoteCraft's native storage format becomes OneNote's own (`.one`, `.onetoc2`, `.onepkg`); markdown becomes an import, export, and interchange format. New notebooks are created in OneNote format. Opening or importing a markdown notebook or file asks once, converts it to OneNote format, and keeps a backup of the markdown. Any notebook, section, or page can be saved as or exported to markdown. The maintainer wants this inside Phase 3, alongside the other work. Docs: SCRD.md section 4.9, docs/architecture.md section 25, docs/markdown.md (status note), docs/onenote-write.md.

Order matters: the default flips only at step e, and only after steps a to d close every gap that would lose data or features. Until step e, `storage = "markdown"` stays the default for new notebooks and nothing in this PR changes what a user gets by default. Each step ends with `cargo xtask ci` green and its own PR into `phase/3-polish-parity`.

### Step a: the sidecar outside the notebook folder (in progress)

Hours: 16-28. Branch: `fix/onenote-sidecar-outside` (another session is implementing it; this plan only records the target).

NoteCraft's own data for a OneNote-format notebook (the search index, page history, the media cache, the Recycle Bin, convert staging and backups) moves out of the notebook folder to the per-user app data dir, keyed by notebook id. Only a small root marker file stays in the notebook folder. The folder then holds nothing but OneNote files and the marker, so OneNote and file sync services see a clean notebook.

Acceptance:

- A notebook opened in OneNote format makes no `.notecraft/` directory in its folder; the marker file is the only NoteCraft file there.
- The index, history, media cache, trash, and conversion journal paths resolve through one app data dir function, and a notebook folder moved or copied to another machine opens and rebuilds its sidecar.
- A notebook already holding an old `.notecraft/` sidecar is migrated on open (moved, journaled, crash safe), and the old folder is removed only after the new location is verified.
- Markdown notebooks keep `.notecraft/` in the folder (it is part of that format, docs/markdown.md 2.1) and are unchanged.
- Tests: open, save, close, and reopen on a temp folder with a read-only notebook folder except the marker; migration with a crash at each step; the file watcher ignores the marker.

### Step b: close the gaps: markdown constructs, equations, CLI and MCP

Hours: 40-70. Branch: `feat/onenote-native-gaps`.

- Markdown-only constructs are emulated so a save in OneNote format keeps them and a markdown export brings them back: footnotes, definition lists, HTML blocks, and thematic breaks. The emulation uses OneNote structures the reader and writer already handle (for example a footnote as a superscript reference plus a paragraph in a marked outline, a thematic break as a line of a fixed text style), with a marker that only NoteCraft reads. OneNote shows readable content for each. The loss question of docs/onenote-write.md 3.4 no longer lists these.
- Equation structure: equations are written and read as OneNote math structure (not only as text), including fractions, scripts, roots, and matrices that the page's LaTeX uses; a round trip keeps the LaTeX.
- CLI and MCP: `notecraft-cli` commands (`info`, `text`, `check`, `search`, `index`, `render`, `export`, `print`, `run`) and the MCP server open, read, and edit OneNote-format notebooks; `convert` and `import` take the new default; the MCP guard rules of docs/onenote-write.md 4.5 are updated for the new default. docs/cli.md and docs/mcp.md are updated.

Acceptance:

- For each of the four constructs, a test page saved in OneNote format and read back gives the same markdown, and the page opens in OneNote with readable text (maintainer hand check in step f).
- An equation page round-trips byte-stable in the canonical form; the property test of docs/onenote-write.md 2.1 covers equations.
- Every CLI command in the list above has a test on a OneNote-format temp notebook; the MCP server lists, reads, and edits its pages; no CLI path writes markdown into a OneNote-format notebook.
- `cargo xtask ci` is green, including the fuzz twins for the new parse paths.

### Step c: templates, structure undo, tag and attachment search (done, 2026-12-08)

Hours: 30-50. Branch: `feat/onenote-native-structure`.

- Page templates and a section's default template work in a OneNote-format notebook (docs/onenote-write.md 13.7): New Page from Template, Save Current Page as Template, and the default template, through the same commands.
- Structure undo: `edit.undo` and `edit.redo` reverse page and section add, rename, move, indent, and delete in a OneNote-format notebook. A step is a pair of file-set snapshots (the changed `.one` files and the `.onetoc2`) kept in the sidecar, applied with the same write order and craft-atomic rules as docs/onenote-write.md 13.2.
- Search by tag and by attachment name and text works in a OneNote-format notebook: the index built from the in-memory tree gains the tag, link, and attachment tables (docs/onenote-write.md 13.4), so Find Tags, the Tags Summary page, and attachment search match a markdown notebook.

Acceptance:

- A template round trip: save a page as a template, make a page from it in a OneNote-format notebook, and the new page matches.
- Undo and redo of each structure command restore the tree and every `.one` file to the byte level of the earlier state (test with hashes), and a crash between steps leaves a notebook that opens.
- Find Tags and attachment search return the same hits for a notebook in markdown and in OneNote format (a shared test fixture).

Notes (landed, 2026-12-08): Branch `feat/onenote-native-gaps-2`, design and findings in docs/onenote-write.md section 23. Decisions: (1) Structure undo does not keep file-set snapshots in the sidecar, as the plan said. A step is a pair of data-only actions (`Op::OneNote { run, back }`, `undo/onenote.rs`) that call the same engine functions the change used, so an undo rewrites the files the way the change did and nothing big is stored; deletes go to and come from the NoteCraft Recycle Bin. The one place bytes are kept in a step is a section color change (the file, up to 8 MiB), because rewriting the color does not give the same bytes. (2) The byte level acceptance holds for new, rename, move and color of sections, groups, indent, and page rename, in both directions, and for every table of contents write after the first. A page that comes back from the bin or moves to another section is written into its section again with the same text, order, level, and GUID but new internal object ids, so those section files differ in bytes and not in content (the test lists the exact files). The first table of contents write of a notebook differs by 16 bytes from the converter's, so the hash comparison starts after it. (3) The default template of a section is a line in `section_templates.txt` in NoteCraft's data folder, keyed by the section GUID in the file, because OneNote's section file has no place for it. (4) Tag, link, and attachment rows are built into the OneNote search index (`virtual_tree`), per page only when its text changed. (5) The stale tree check of the markdown fix found the table of contents safe (it already keeps entries it does not show) and the section file refusing writes from a tree behind the file with no way to recover; `onenote_sync_section` merges the page list from the file before a page change writes (docs/onenote-write.md 23.4). (6) The header under the page title shows the real created time for both storage kinds. Found, not fixed: a page link `[[Page]]` or a file attachment typed in NoteCraft is written to a OneNote file as plain text (23.6), so those two do not survive a save and reopen until the exporter writes the `onenote:` link form and embedded files. Tests: `onenote_structure_undo`, `onenote_templates`, `onenote_stale_tree`, `onenote_search_facts` in the engine, and the OneNote notebook tests of the CLI. Hours: spent inside the 30-50 estimate. Not done: the maintainer hand check (undo a structure change, open in OneNote), step f.

Notes (landed, 2026-12-08): Branch `feat/onenote-links-files`, design in docs/onenote-write.md section 24. The write gap that blocked step e is closed. Page links (plain, piped, `[[Section/Page]]`, across sections) are written as OneNote page links (hidden field code, `onenote:<file>#<title>&section-id=&page-id=&end`, the writer's GUIDs) and read back; a link to a page that does not exist is kept as the source text (read back as a link); a page rename rewrites the links in every section of a OneNote notebook and is one undo step; files a page links to are embedded files (the exporter had no mapping for them, so every attachment became text); `file://` and drive links are hyperlinks. Left: link rewriting on a section rename or page move, and the hand check of batch 13.

Notes (hand check, 2026-12-08): Branch `fix/onenote-attachment-sync`, docs/onenote-write.md section 25. Batches 11 and 12 and the links part of batch 13 passed in OneNote: no `.notecraft` group, built-up equations that edit as equations, every link followed (the relative `onenote:` form with no base path works, and the section id is the section file GUID), missing-page links and the control fine. The file notebook of batch 13 opens and its attachments open, but the section showed a sync mark. Probable cause: the source path of every embedded file was the bare file name, while OneNote always writes the full path and every clean file had one. Fixed: the path is a drive path made from the name. Batch 14 has the fixed notebook and one file for each other suspect (PDF, text file, Insert File, drive link, web link, two files, same bytes, no Conversion report, the old bare path) and a control; the maintainer's result decides whether the mark is gone. Step e (flip the default) waits for it.

### Step d: the remaining lossy items

Hours: 50-90. Branch: `feat/onenote-native-lossless`.

- Rotated and filled shapes: written as OneNote shapes with rotation and fill. Needs a new observed sample from the maintainer (docs/onenote-write.md 19.7); until then they stay ink outlines with the warning. If no sample arrives, the item ends as a documented limit and the warning stays (see exit rule below).
- Dotted rule lines (a preset OneNote's file does not have, section 18.8): written as a NoteCraft marker the reader restores, shown as the nearest OneNote preset in OneNote.
- Ink textures (pencil, rainbow and the like): the texture name is kept as a NoteCraft marker next to the plain pen, so reopening in NoteCraft restores it; OneNote shows the plain pen.
- Tag icon color for gallery tags and the marker tag: written and read back (docs/onenote-write.md 19.3 and 19.7).
- NoteCraft page history: page versions are stored in the app data dir sidecar (step a) as section copies, shown in History > Page Versions for OneNote-format pages (docs/onenote-write.md 13.5), with the author and interval settings of docs/markdown.md section 10. OneNote's own version pages stay in the file.

Exit rule for this step: an item that OneNote's files cannot carry and that no observed sample can settle stays in the loss question and the export report, and is listed in docs/gaps.md with its reason. The flip in step e is allowed with such items only when the maintainer says so in writing.

Acceptance:

- Each item has a round-trip test (NoteCraft to OneNote format and back keeps shape rotation and fill, dotted rule lines, textures, tag icon color, the marker tag, and page versions) or a gaps.md entry with the reason.
- The loss question and the export report list only what is still not kept, and say so in one line each.

### Step e: flip the default, ask-once conversion, Save As and Export to Markdown

Hours: 30-50. Branch: `feat/onenote-native-default`.

- New notebooks are created in OneNote format (`file.new_notebook`, the Start page, `notecraft-cli`); the `storage` default and the Notebook Properties format row follow.
- Opening or importing a markdown notebook, section folder, or loose `.md` or `.notecraft` page (File > Open, drag and drop, `notecraft <path>`, the recent list) asks once: "Convert to OneNote format? The markdown is kept as a backup." Convert runs the existing journaled `notebook.convert` with the backup (zip beside the notebook, or in the app data dir when that place is not writable). Keep as markdown opens it in the markdown store and does not ask again for that notebook (the choice is stored in the notebook marker). The answer is a setting for each notebook, and a "do not ask again, always convert" option is in Settings.
- Save As and Export to Markdown for a notebook, a section, and a single page: `file.save_as` formats `markdown` (notebook folder) plus `markdown-section` and `markdown-page`, and File > Export gets the same three items. The export report names what markdown cannot carry (shapes, ink textures, tag icons, OneNote version pages) and what it emulates (footnotes and the other step b constructs come back as markdown). Attachments are written to an `attachments/` folder as docs/markdown.md specifies.
- docs/markdown.md, docs/onenote-write.md, docs/cli.md, the File backstage text, and the install and release notes name OneNote as the native format.

Acceptance:

- A fresh install creates a OneNote-format notebook, and the `.one` and `.onetoc2` files open in OneNote (hand check, step f).
- Opening each of the sample markdown notebooks in `testdata/` shows the question once, converts with a backup, and the backup is verified by reading it back; declining keeps the notebook as markdown and does not ask again. A crash at each conversion point is rolled back or finished (the existing journal tests, run for the new entry points).
- Markdown export of a notebook, a section, and a page, re-imported, gives pages equal to the originals for every construct that markdown and OneNote format share, and the report lists the rest. A markdown notebook exported from a OneNote-format notebook opens, converts, and exports again without growing.
- `cargo xtask ci`, `cargo xtask text`, and `cargo xtask parity --check` are green.

Notes (landed, first half): Branch `feat/markdown-export-saveas`. `file.export_markdown` (page, section, notebook) and `file.save_as_markdown`; `file.save_as` formats `markdown`, `markdown-section`, `markdown-page`; File > Export has three items, File > Save As runs the notebook save; `notecraft-cli export --format markdown [--page|--section]`; MCP has no new tool (`file.save_as_markdown` is blocked). Design, losses, and tests are in docs/onenote-write.md section 26. Not built: the default flip, the ask-once conversion with backup, the Settings option, the install and release notes, and the empty table row fix in the export crate.

Notes (reload fix, 2026-12-08): Branch `fix/onenote-reload-after-onenote-edit`, docs/onenote-write.md section 27. The 6.6 item 6 hand check (convert, edit in OneNote, reopen) failed: OneNote's edits did not show, every page was listed twice, and the renamed section kept its old name. Causes: OneNote appends transactions before it updates the header, and the reader stopped at the header count; OneNote's table of contents revision repeats each entry; the section display name is not updated on a rename. Fixed in the reader with synthetic tests that simulate OneNote's append. Item 7 (save while OneNote has the section open) passes. Left: the re-check of 27.6.

Notes (hand check on 662690f, 2026-12-08): Branch `fix/handcheck-a6-tables`, docs/onenote-write.md section 29. A.1 to A.5 pass with OneNote open and closed, the D items and B pass. Fixed, each with a test: A.6 (converting back wrote a second "Conversion report 2" folder with no `.section.toml`; the report section is now reused in both directions), the table header (no [MS-ONE] property exists; the writer bolds the first row, and the import now reads an all-bold first row with rows after it as the header), and the `DanglingObjectReference` warning on a page OneNote edited (CompactID 0 is the null object, also when the table has an entry at index 0). The Important tag keeps ActionItemStatus 1, as OneNote writes its own (S16). Left: the re-check of 29.6.

Notes (hand check B on 4abe5d7, 2026-12-09): Branch `fix/onenote-save-conflict`, docs/onenote-write.md section 32. B failed: OneNote holds no handle on an open `.one`, so NoteCraft learned of OneNote only when it rewrote Alpha.one; the page then showed a "moved or deleted" line, Keep my version looped (the gone branch never recorded the outside file, so every save raised the conflict again), and `file.sync_onenote` reported nothing. Fixed, each with a test (`crates/notecraft-engine/tests/onenote_save_conflict.rs`): the re-read says gone, unreadable, or page missing, and the notice says which; Keep my version takes the outside file as the base and the next save writes only that page into it, keeping OneNote's other pages; a save merges without asking when only other pages changed; `file.sync_onenote` lists every page not written (`waiting`, `failed`) with the reason and the app toasts it; the bar and status bar name OneNote in OneNote format; the loss question comes after the conflict (32.3). Also: export toasts use singular and plural forms, toast paths use the system separator, Export Page to Markdown given a folder in the app names the file after the page, and a leading space typed into a paragraph survives the save to OneNote format (`text.set_caret` offsets are bytes of the page source, as documented). Left: the re-check of 32.6.
Notes (hand check on 4abe5d7, 2026-12-09): Branch `fix/onenote-saved-page-reference`, docs/onenote-write.md section 30. Checks 1, 2, 4, 5, 6 pass. Check 3 (`import-onenote` on a section OneNote edited and saved, OneNote closed) failed: one page skipped as `BadReference`, the text typed in OneNote lost, exit 0. The file holds no content for that page (its object space has only its version history revision) and only zeros after `cbExpectedFileLength`, which matches the end of the committed data; the typed text is not in the file. Fixed: such a page is `ContentMissing`, named by the title the section caches; zeros after the header length give no note and data after it gets a note that does not guess OneNote is open; the import, the open of a notebook in OneNote format, and `import-onenote` name every unread page (`unread` in the result, the warnings the app shows, stderr), and `import-onenote` exits 7, partial result (docs/cli.md). Open: the re-check of 30.5 (does OneNote write the edits to a closed section, and does it show them from the file alone); a convert to Markdown does not list unread pages in its report yet.

### Step f: hand checks

Hours: 8-14. Done by the maintainer, with Claude preparing the files (docs/onenote-write.md batch format).

- Every structure from steps b and d written into a batch of files and opened in current Microsoft 365 desktop OneNote: the four markdown constructs, equations, rotated and filled shapes, dotted rule lines, ink textures, tag icon color, the marker tag.
- The default flow on a clean profile: new notebook, edit, close, open in OneNote, edit there, reopen in NoteCraft.
- Open and convert a markdown notebook, check the backup, export to markdown, and open the export in a text editor.
- The pending checks of docs/onenote-write.md 6.6 and section 20 (the format switch with an edit made in OneNote, saving in NoteCraft while the section is open in OneNote, structure changes opened in OneNote).

Acceptance: each result is recorded in docs/onenote-write.md section 8 and the evidence cells of FM-12 and FM-13. FM-12 and FM-13 become D only when the 6.6 checks pass (Exit criteria below).

Commits (one group per step):

1. `fix(storage): keep the index, history, media cache, and trash outside a OneNote notebook folder`
2. `feat(onenote): emulate footnotes, definition lists, HTML blocks, and thematic breaks`
3. `feat(onenote): write and read equation structure`
4. `feat(cli): open, read, and edit OneNote-format notebooks from the command line and MCP`
5. `feat(engine): templates, structure undo, and tag and attachment search in OneNote format`
6. `feat(onenote): keep shape rotation and fill, dotted rule lines, ink textures, tag icon color, and the marker tag`
7. `feat(engine): keep page history for OneNote-format pages in the sidecar`
8. `feat(engine): create notebooks in OneNote format and convert markdown on open after one question`
9. `feat(engine): save and export a notebook, section, or page as markdown`
10. `docs(onenote): record the native format decision, the hand checks, and the new defaults`

PR title: `feat(onenote): make OneNote format the native format, markdown import and export`.

Risks: the flip changes what every new user gets, so it is last and behind the closed gaps. A gap that cannot be closed without a new OneNote sample (step d) can hold the flip; the exit rule above says what happens. NoteCraft's own data outside the folder means a notebook copied without the app data dir loses history and the Recycle Bin (the files and the pages are intact); the migration and the Notebook Properties dialog say so.

## PR 3.22: OneNote UI parity round

- Branch: `feat/onenote-ui-parity-round` (step a); later steps on their own `feat/` branches.
- Source: the maintainer's tab by tab comparison of OneNote for Microsoft 365 desktop (16.0.20625) with NoteCraft at 4abe5d7 (2026-12-08): 37 UI differences, recorded as rows UI-01 to UI-47 in docs/parity-checklist.md (cloud items split out).
- Rule: OneNote features only. Cloud and AI services are not built unless the maintainer decides so; their rows are scored `-` with the reason.

### Step a: quick fixes (done, 2026-12-08)

The window title shows the page, full ribbon labels, the plain File tab, Cut and Copy grayed out with no selection, the current view pressed, the "+ New Section" link, Screen Clipping before Pictures, Time Stamp as three large buttons, Select as a large button, a labeled Panning Hand, and the date and time line under the title falling back to the modified time. Tests: `ui_parity_tests` (7 harness tests), `ribbon::button::tests`, `local_created_tests`.

### Step b: the rest (planned)

Bigger items, each its own small PR. The title bar work (UI-02, UI-03, and UI-39 if the maintainer moves Feedback there) needs a title bar NoteCraft draws itself on Windows, macOS, and Linux (no OS decorations, drag, double-click to maximize, window buttons); try it on all three systems before the rest of the row.

### Items and hours

| Row | Item | Status | Hours |
|---|---|---|---|
| UI-01 | Window title "<Page> - NoteCraft" | done (step a) | 1-2 |
| UI-05 | File tab as plain text | done (step a) | 1-1 |
| UI-06 | "+ New Section" link in the notebook pane | done (step a) | 1-2 |
| UI-11 | Date and time line under the title (modified time fallback, accessible name) | done (step a) | 1-2 |
| UI-17 | Cut and Copy grayed out with no selection | done (step a) | 1-2 |
| UI-19 | Screen Clipping before Pictures | done (step a) | 1-1 |
| UI-20 | Time Stamp as three large buttons | done (step a) | 1-1 |
| UI-22, UI-30, UI-36 | Full large button labels (break between words, at most two lines) | done (step a) | 2-3 |
| UI-25 | Select as a large toggle | done (step a) | 1-1 |
| UI-26 | Panning Hand labeled | done (step a) | 1-1 |
| UI-35 | Current view pressed | done (step a) | 1-1 |
| UI-02 | Title bar drawn by NoteCraft with the search box centered | step b | 14-26 |
| UI-03 | Quick Access Toolbar in the title bar | step b | 3-6 |
| UI-07 | Collapse the navigation pane (`view.navigation.toggle`) | step b | 4-8 |
| UI-08 | Page list header: Add Page icon button, Sort pages (`page.sort`) | step b | 6-10 |
| UI-09 | Section color bars in the tree | step b | 1-2 |
| UI-10 | Tabs Layout (`view.tabs_layout`) | step b | 8-14 |
| UI-14 | Paragraph Alignment dropdown | step b | 2-3 |
| UI-15 | Subscript split button with Superscript | step b | 2-3 |
| UI-16 | Delete button in Basic Text | step b | 1-2 |
| UI-21 | Equation and Symbol split buttons | step b | 3-6 |
| UI-23 | Pen gallery: split buttons named by type, color, width; pen types | step b | 16-30 |
| UI-24 | Stroke Eraser in the pen gallery | step b | 3-5 |
| UI-27 | "Automatic Shapes" name | step b | 1-1 |
| UI-29 | Undo group on the Draw tab: check and match | step b | 1-2 |
| UI-31 | History tab groups and split buttons | step b | 3-5 |
| UI-32 | Check Accessibility | step b | 10-20 |
| UI-34 | Zoom combo box with the percentage | step b | 3-5 |
| UI-45 | Switch Background | step b | 2-4 |
| UI-46 | New Quick Note | step b | 6-12 |
| UI-47 | Always on Top (`view.always_on_top`) | step b | 1-2 |
| Total | | | 102-183 |

Not planned (Microsoft services or integrations, docs/target-app-parity.md sections 7 and 10): Dictate (UI-12), Outlook Tasks (UI-13), Spreadsheet (UI-18), Immersive Reader (UI-33), Share (UI-38), Online Video (UI-41), Translate (UI-43). Needs maintainer decision: Sticky Notes (UI-04), Math Assistant (UI-28), Feedback in the title bar (UI-39), Transcribe (UI-40), Stickers (UI-42), Live Captions (UI-44). UI-37 (Help tab) needs no work.
## PR 3.23: agent-drivable UI and command line

| | |
|---|---|
| Branch | `feat/agent-drivable` off `phase/3-polish-parity` (Now, first part); later parts on their own branches |
| Hours | 74-124 (Now 46-76, Next 28-48; Later is post-parity) |
| Rows | none (not a OneNote feature) |

Maintainer request, 2026-12-08: an AI agent can drive all of NoteCraft, the window and the command line, the way a person does, through the one command registry. The model is the related craft apps' agent control (one registry for the ribbon, scripts, control channel, CLI, and MCP; an MCP server that bridges to the running window; agents never need to click a dialog). Like the command line and the MCP server (maintainer decision, 2026-10-15), this follows the related craft apps rather than OneNote, so it is in the build plan by maintainer decision; the in-app Agent chat panel (Later) is beyond OneNote parity and is in docs/post-parity.md. Design: docs/control-protocol.md (methods), docs/mcp.md section 7 (bridge and auto mode), docs/architecture.md section 27.

### Now (46-76 hours)

| Step | What | Hours | Status |
|---|---|---|---|
| a | Control channel documented in `notecraft --help` (the auth handshake, every method) and in docs/control-protocol.md | 2-4 | done |
| b | Method discovery: `help` (alias `methods`), `command.list`, and `command.find` (alias `find_commands`) with a JSON Schema per command, built from the registry's argument metadata (`cmd::discover`, shared with the MCP `find_commands` tool) | 6-10 | done |
| c | `state.get` (alias `state`): notebook, section, page, caret (byte offsets), selected objects, tool, open dialogs with their button ids, backstage, toasts, unsaved pages, theme, zoom; `path` picks one value | 6-10 | done |
| d | A command for every dialog button: `dialog.close` and `dialog.answer` (button ids per dialog, field values for Insert Table and Notebook Properties); a button presses the same commands a click does | 6-10 | done |
| e | `notecraft-cli mcp --connect HOST:PORT`: the MCP server bridges to a window started with `--control PORT`; `--token-file` or the settings folder's `control.token`; tools map onto control methods (docs/mcp.md section 7) | 12-20 | spec only |
| f | Auto mode: `notecraft-cli mcp` with no `--notebook` and no `--connect` bridges to a running app the user allowed (Next, step k), else runs headless on the last notebook, and upgrades to the app on the next call if no work has happened yet | 6-10 | spec only |
| g | Input for UI tests: `input.pointer` (down, move, up, with button, pressure, and pointer kind), `input.key`, and `input.text`, injected as egui events at the start of the next frame, so double-click and other mouse-only behaviors are testable | 8-12 | spec only |

### Next (28-48 hours)

| Step | What | Hours |
|---|---|---|
| h | Atomic `batch` (control channel and MCP): a list of `{id, args}` run in one undo step; the first failure rolls the session back and the error names the failing step's index and code | 8-14 |
| i | `pending` and job status for long calls (export, print, conversion, render): a call over a time budget answers `{pending: <job id>}`; `job.status` and `job.wait` finish it | 8-14 |
| j | An agent usage guide served over MCP (`skill_reference` tool and a `notecraft://guide` resource): ids and how to find them, the page id format (`<notebook id>/<section path>/<page file>`), caret units (bytes of the page markdown), file commands need a `path`, dialogs, known traps | 4-8 |
| k | Preferences > Assistant toggle "Let AI agents connect" (off by default), stored in `config.toml`; while on, the app serves the control channel on a fixed local port with a token and writes `agent.json` (port, pid) for auto mode; `--control` keeps working for tests regardless | 8-12 |

### Later (post-parity, docs/post-parity.md)

A docked Agent chat panel with page and selection context (selection pills), per-message undo, and Ask, Edits, and All approval modes. Recorded as a maintainer request (2026-12-08), not scheduled: OneNote has no agent chat.

### Safety

- The channel listens on 127.0.0.1 only and needs the token from the settings folder; nothing changes there.
- The MCP bridge keeps the headless server's rules: destructive commands need `--allow-destructive`, the never list stays refused, and paths are checked the same way.
- `dialog.answer` can only press buttons the dialog shows; it cannot reach a file picker (file commands need a `path`).

Commits (first part):

1. `feat(control): add help, command discovery, state, and dialog commands`

PR title: `feat: make the window and CLI agent-drivable (discovery, state, dialogs)`.

Notes (first part landed, branch `feat/agent-drivable`): Decisions: (1) `command.list` and `command.find` are answered on the connection thread from `Registry::builtin()` and do not wait for a frame; `state.get` runs on the UI thread. (2) Each command's schema is JSON Schema (`type`, `properties` with `type` and `description`, `required`, `additionalProperties: false`, since the registry refuses unknown arguments); argument types are named as JSON Schema names them (`boolean`, not the CLI's `bool`). (3) Search: every query word must appear in the id, label, or description; a word in the id ranks first, then the label, then the description; ties keep id order; at most 8 words, 200 characters, 200 results. (4) Dialogs keep their state in the front end, so `dialog.close` and `dialog.answer` are registry commands (listed, schema-checked, stable ids) that the shell runs itself; without a window they fail with `invalid_args` ("no dialog is open"). Dialog ids: `print`, `insert_table`, `export_report`, `conversion_report`, `convert_notebook`, `notebook_properties`, `missing_item`, `customize_tags`, `whats_new`. Print has only `cancel` (an agent prints with `file.print` and its arguments); the tag editor inside Customize Tags is the `tag.*` commands. (5) `state.get` path errors use `-32000` with `not_found`. (6) The MCP server gained `find_commands`. Not built in this part: steps e, f, g and all of Next. Tests: proto (help, list, find, state forwarding, path selection), a TCP test that finds a command, reads state, opens Insert Table, and answers it, shell tests for every dialog, engine tests for the schema and the search, and an MCP test for `find_commands`. No new dependencies.

## PR 3.13: close Phase 3 and ship the beta

Follow 00-conventions.md section 6; release v0.0.4.

Status (2026-12-07): the docs part is done on `chore/phase-3-close-docs`; Phase 3 is NOT closed and v0.0.4 is NOT released. The maintainer has not approved cutting v0.0.4. Do not bump a version, tag, or edit the release workflow until the maintainer says so.

Done (docs):

- CHANGELOG.md has an "Unreleased (v0.0.4, beta)" section that summarizes PRs 3.1 to 3.20 for users.
- docs/release-notes-0.0.4.md is the draft of the release notes (highlights, OneNote format, other changes, known limitations, the hand checks not yet verified in the app, and upgrade notes), marked unreleased.
- ROADMAP.md, docs/roadmap.md, docs/gaps.md, and docs/parity-checklist.md carry the Phase 3 status; the parity scores follow what is confirmed (FM-12 and FM-13 stay P, see below); stale statements about OneNote format (drawing blocked, ink or shapes not written, links flagged) are corrected or marked as superseded in docs/onenote-write.md and this file.
- The maintainer's OneNote desktop hand check (docs/onenote-write.md sections 16 to 19, batches 6 to 9) confirmed: text, lists and nesting, tables, pictures, attachments, links, non-ASCII text, note tags (including custom icons and colors), ink, shapes, page color, rule lines, ink over text, and drawing and editing in a notebook stored in OneNote format.

What remains before Phase 3 can close:

1. The maintainer's hand checks, steps 21 to 32 of the hands-on checklist in docs/roadmap.md (links, search, tags, Find Tags, equations, highlight and stamps, shapes, the ruler, touch, Ink to Shape and replay speed, Quick Access Toolbar and the string table). Record each result in the evidence cell of its rows and re-score (LK-01 to LK-08, TX-09, TX-10, TX-13, IN-07 to IN-10, IN-13, SH-16, SH-21).
2. The remaining OneNote hand checks of docs/onenote-write.md 6.6 that the acceptance record does not show: a `.onepkg` and a notebook folder opened in OneNote, the format switch with an edit made in OneNote, saving in NoteCraft while the section is open in OneNote, and a notebook changed in NoteCraft (a section moved into a group, a page moved, a section renamed) opened in OneNote (13.7). FM-12 and FM-13 become D only when 6.6 passes for every structure the writer writes (see Exit criteria).
3. Samples S3, S15, and S18 (optional): pressure and paper size, the baseline files, and the layout; they only widen what the import reports.
4. PR 3.21 (OneNote format as the native format), including its hand checks (step f). The maintainer wants it inside Phase 3.
5. The version bump and the release (`cargo xtask version set 0.0.4`, a WHATS_NEW.md section, the CHANGELOG heading with a date, the stage lines), pending the maintainer's approval; code signing (issue #5) is meant to land before the beta.
6. The PR from `phase/3-polish-parity` into `main`, after items 1 to 4, with `cargo xtask ci` green.
7. At the phase end, review every doc in `docs/` and bump "Last reviewed" (AGENTS.md section 8).

## Beta hardening

Not new features. Between v0.0.4 and v0.0.5, work only from docs/gaps.md: beta bug reports, crash reports, parity rows still at P, accessibility fixes, docs completeness. Use `fix/` and `docs/` branches off `main` (no phase branch). Release candidates `0.0.5-rc.n` from the `release` branch until a candidate has had two weeks with no new P1 bugs.

| | |
|---|---|
| Hours | 80-160 |
| Ends with | v0.0.5 |

## Estimate

| PR | Hours |
|---|---|
| 3.1 shapes and ruler | 30-50 |
| 3.2 ink to shape, ink replay | 32-56 |
| 3.3 selection tools | 34-56 |
| 3.4 tables and spell check | 30-50 |
| 3.5 trash, history, templates | 30-50 |
| 3.6 PDF export | 40-70 |
| 3.7 print | 20-34 |
| 3.8 HTML, zip, printouts | 40-70 |
| 3.9 links, windows, QAT | 24-40 |
| 3.10 touch | 20-36 |
| 3.11 localization plumbing | 30-50 |
| 3.12 performance | 30-50 |
| 3.13 close and beta | 8-14 |
| 3.14 command line render, export, print | 12-20 |
| 3.15 MCP server | 24-40 |
| 3.16 OneNote file reader | 140-240 |
| 3.17 OneNote import | 120-200 |
| 3.18 observed OneNote structures | 60-110 |
| 3.19 OneNote writer | 160-280 |
| 3.20 OneNote export, Save As, format switch | 190-320 |
| 3.21 OneNote format as the native format | 174-302 |
| 3.22 OneNote UI parity round | 102-183 |
| 3.23 agent-drivable UI and command line | 74-124 |
| Total | 1,424-2,445 |

Beta hardening (section above) adds 80-160 hours outside the phase.

## Exit criteria

- Every row listed at the top scored D (AT-06 may stay P, see PR 3.8). FM-12 and FM-13 are D only when the maintainer's hand checks (docs/onenote-write.md section 6.6) pass in OneNote desktop for every structure the writer writes.
- NoteCraft writes `.one` sections and `.onepkg` packages, a notebook can be stored in OneNote format and switched back, and every export says what it left out (decision 15).
- OneNote format is the native format (PR 3.21, maintainer decision of 2026-12-07): new notebooks are created in it, opening a markdown notebook asks once and converts with a backup, any notebook, section, or page can be saved as markdown, and the gaps that lose data are closed or listed in docs/gaps.md first.
- The beta is followed by the hardening work above, ending in v0.0.5.
- Overall parity about 70% (docs/target-app-parity.md).
- v0.0.4 published.

## Revision history

| Date | Phase | Change |
|---|---|---|
| 2026-10-14 | -1 | Created. Control channel, MCP, CLI, and plugins moved to docs/post-parity.md (not OneNote features). |
| 2026-10-14 | -1 | Renamed the project from QNote 2.0 to NoteCraft (`.qnote` pages are now `.notecraft`); stated that NoteCraft is related to, but independent of, the ArtCraft apps. |
| 2026-10-15 | 0 | Added PR 3.14 (command line render, export, print) and PR 3.15 (MCP server) after the maintainer decision of 2026-10-15; Phase 3 estimate 392-666 hours. |
| 2026-10-15 | 0 | Re-estimated at the Phase 0 close: no actual Phase 0 hours were recorded and Phase 0 moved no scope into this phase, so the estimate is unchanged. |
| 2026-10-15 | 1 | Notes from the WordCraft ink survey: Add Pen in PR 3.1, the recognizer approach in PR 3.2, the lasso pick rule in PR 3.3. Hours unchanged. |
| 2026-10-15 | 1 | Ink Replay scheduled in PR 3.2 (maintainer decision, 2026-10-15), adding 12-20 hours and row IN-13; Phase 3 estimate 404-686 hours. Add Pen confirmed inside PR 3.1's estimate. |
| 2026-10-16 | 1 | Added PR 3.16 (OneNote file reader) and PR 3.17 (OneNote import with full fidelity) for `.one`, `.onex`, `.onetoc2`, and `.onepkg`, moved up from Phase 4 by maintainer decision; Phase 3 estimate 664-1,126 hours (on top of Ink Replay). |
| 2026-10-18 | 1 | Stage line: Phase 1 merged into main (#55); the v0.0.2 alpha is next. |
| 2026-11-05 | 2 | Phase 2 close: reviewed (Last reviewed bumped), stage line set to Phase 2 closed. |
| 2026-11-05 | 2 | Version numbering: v0.0.4 beta, v0.0.5 after beta hardening, 0.0.x through Phase 4, and v0.1.0 when the plan is complete (maintainer decision); replaces v0.9.0, v1.0.0, and 1.x. |
| 2026-11-07 | 3 | PR 3.5 landed on feat/trash-history: Notes (landed) added; templates live in the settings folder, not a Templates section. |
| 2026-11-07 | 3 | PR 3.1 landed: Notes (landed) added to PR 3.1. |
| 2026-11-07 | 3 | PR 3.6 landed (feat/pdf-export): Notes (landed) added to the PR section. |
| 2026-11-09 | 3 | PR 3.2 landed (feat/ink-to-shape): Notes (landed) added to PR 3.2. |
| 2026-11-09 | 3 | PR 3.3 landed (feat/selection-tools): Notes (landed) added to the PR section. |
| 2026-11-09 | 3 | PR 3.4 landed (feat/tables-spell): Notes (landed) added to the PR section. |
| 2026-11-10 | 3 | PR 3.7 landed (feat/print): Notes (landed) added to the PR section. |
| 2026-11-10 | 3 | PR 3.14 landed (feat/cli-render): Notes (landed) added to the PR section. |
| 2026-11-10 | 3 | PR 3.10 landed (feat/touch): Notes (landed) added to the PR section. |
| 2026-11-10 | 3 | PR 3.15 landed (feat/cli-mcp): Notes (landed) added to the PR section. |
| 2026-11-10 | 3 | PR 3.11 landed (feat/i18n): Notes (landed) added to the PR section. |
| 2026-11-10 | 3 | PR 3.11 follow-up (fix/ribbon-fit): one-line note on collapsing ribbon groups. |
| 2026-11-10 | 3 | PR 3.12 landed (perf/targets): Notes (landed) added to the PR section. |
| 2026-12-04 | 3 | Follow-up notes for PR 3.6 and 3.8 (fix/export-attachments). |
| 2026-12-04 | 3 | PR 3.5 follow-up (fix/versions-templates): notes added to the PR section. |
| 2026-12-04 | 3 | Follow-up note for PR 3.9 (fix/single-instance, LK-04). |
| 2026-12-04 | 3 | PR 3.3 follow-up note: one paint order across kinds, live drags, ink snapping (fix/canvas-zorder). |
| 2026-12-04 | 3 | Follow-up notes for PR 3.2, 3.9, and 3.11 (fix/phase3-finish: Replay from Here, the toolbar below the ribbon, the remaining strings). |
| 2026-12-04 | 3 | PR 3.16 and 3.17: design approved with the maintainer's decisions (docs/onenote-import.md section 9). |
| 2026-12-04 | 3 | PR 3.17 Notes (landed): the OneNote import without the corpus goldens (feat/onenote-import). |
| 2026-12-04 | 3 | PR 3.18 to 3.20 added after decision 15 (OneNote format save and export, notebook format switch, observed structures from the maintainer's samples); Phase 3 estimate 984-1,686 hours; design in docs/onenote-write.md. |
| 2026-12-04 | 3 | PR 3.17 follow-up note: the first real OneNote files (fix/onenote-real-files). |
| 2026-12-05 | 3 | PR 3.18 Notes (landed). |
| 2026-12-05 | 3 | PR 3.19 Notes (landed): the OneNote writer (feat/onenote-writer). |
| 2026-12-05 | 3 | PR 3.20 Notes (landed): OneNote export, Save As, and the notebook format switch (feat/onenote-export). |
| 2026-12-05 | 3 | PR 3.19 and 3.20 acceptance fix note (fix/onenote-writer-accept). |
| 2026-12-05 | 3 | PR 3.20 follow-up note: Notebook Properties dialog, conversion journal, Conversion report page, backup fallback (feat/notebook-properties). |
| 2026-12-05 | 3 | PR 3.20 follow-up note: structure changes, search, and the Recycle Bin in OneNote format (feat/onenote-format-ops). |
| 2026-12-07 | 3 | PR 3.13 status: docs part done (CHANGELOG Unreleased section, draft release notes, status docs); remaining items listed (hand checks steps 21 to 32, optional samples S3, S15, S18, the version bump and release pending approval, the PR into main). Update notes for the OneNote follow-ups (batches 2 to 9). Phase 3 not closed. |
| 2026-12-07 | 3 | PR 3.21 added: OneNote format becomes the native storage format and markdown becomes import and export (maintainer decision), in six steps (sidecar outside the folder, gap closing, templates and structure undo and search, remaining lossy items, the default flip with ask-once conversion and Save As or Export to Markdown, hand checks); 174-302 hours; Phase 3 estimate 1,248-2,138 hours. |
| 2026-12-08 | 3 | PR 3.21 step c done (feat/onenote-native-gaps-2): templates, structure undo, tag and attachment search in OneNote format; Notes (landed) added with the deviation from the snapshot plan; docs/onenote-write.md section 23. |
| 2026-12-08 | 3 | PR 3.21: page links, section links, and file attachments written in OneNote format (feat/onenote-links-files); Notes (landed) added. |
| 2026-12-08 | 3 | PR 3.21: Notes (hand check) added: batches 11 to 13 recorded, the attachment sync mark fixed, batch 14 pending (fix/onenote-attachment-sync). |
| 2026-12-08 | 3 | PR 3.21 step e first half: Export to Markdown and Save As Markdown (feat/markdown-export-saveas); Notes (landed) added. |
| 2026-12-08 | 3 | PR 3.21: Notes (reload fix) added: 6.6 item 6 failed and fixed, item 7 passes (fix/onenote-reload-after-onenote-edit). |
| 2026-12-08 | 3 | PR 3.21: Notes (hand check on 662690f) added: A.6, the table header, and the dangling reference fixed (fix/handcheck-a6-tables). |
| 2026-12-09 | 3 | PR 3.22 added: the OneNote UI parity round from the maintainer's tab by tab comparison (37 items, rows UI-01 to UI-47), 102-183 hours with an estimate per item; step a (quick fixes) done on feat/onenote-ui-parity-round. Phase 3 total 1,350-2,321 hours. |
| 2026-12-09 | 3 | PR 3.21: Notes (hand check B on 4abe5d7) added: Keep my version no longer loops, the sync reports every page not written, OneNote wording (fix/onenote-save-conflict). |
| 2026-12-09 | 3 | PR 3.21: Notes (hand check on 4abe5d7) added: a page OneNote lists but did not write is named as content missing, unread pages named by the import, the open, and the CLI (exit 7) (fix/onenote-saved-page-reference). |
| 2026-12-09 | 3 | PR 3.23 added: agent-drivable UI and command line (maintainer request, 2026-12-08), split into Now, Next, and Later (Later is post-parity); 74-124 hours; Phase 3 estimate 1,322-2,262 hours. First part landed (feat/agent-drivable): help, command discovery with schemas, state, dialog commands, `--help`; Notes added. |
