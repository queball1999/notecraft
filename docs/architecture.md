# Architecture

> Stage: pre-alpha (Phase 2 closed; v0.0.3 next). Last reviewed: 2026-11-05. Last updated: 2026-11-10. Change: new section 17, performance (PR 3.12, CV-11): benches, measured numbers against the SCRD targets, the bounded ink mesh cache, the `--perf-log` flag, and the steps to measure the rest on a real laptop; earlier: new section 16, localization (PR 3.11, SH-21); `notecraft-i18n` added to the crate table; earlier: the MCP server is a module of notecraft-cli (PR 3.15); earlier: new section 10.8, touch gestures and palm rejection (PR 3.10, IN-10); earlier: `notecraft-cli` lists craft-print and craft-atomic (PR 3.14); earlier: section 15 (PR 3.8): HTML export, notebook zip, and the PDF rasterizer evaluation; 13.2 shapes written; earlier: new section 13.5, printing through craft-print (PR 3.7, EX-01); earlier: new section 14, table editing and the spell check approach (pure-Rust checker with the SCOWL word list; PR 3.4); earlier: section 10.4 as built in PR 3.3 (selection, arrange, snapping, Insert Space); earlier: sections 10.5 and 10.6 describe ink to shape and ink replay as built (PR 3.2); earlier: new section 13, PDF export engine and the krilla writer choice (PR 3.6, EX-02); earlier: section 10.7: shapes and the ruler (PR 3.1, feat/shapes); earlier: section 5.2 page versions, Recycle Bin, and page templates (PR 3.5); earlier: notebook folders are polled on the kqueue systems (fix/notebook-watch-kqueue); earlier: loose pages are polled on the kqueue systems (fix/loose-watch-kqueue); earlier: release numbering stays on 0.0.x until the plan is complete (v0.1.0; maintainer decision); earlier: Phase 2 close review (stage line, review date); earlier: page ids and times written on first save of a `.notecraft` page (feat/page-ids, LK-03 Missing narrowed); earlier: Customize Tags edits the default tags (rename, icon, colors), hides and resets them, and orders the list that sets Ctrl+1 to Ctrl+9 (LK-06); earlier: section 3 notes link rewriting on rename (PR 2.3); earlier: section 3.6 lists the file safety guarantees, where each is kept, and its tests (PR-G review); earlier: section 12 describes the live equation preview; earlier: note tags (PR 2.5); earlier: section 3 notes the page link index and resolver (PR 2.2); earlier: section 3.4 describes the hardened recovery journal (stable FNV-1a names, canonical page paths, pruning) and the single-read page write; earlier: section 12 records the equation renderer choice (PR 2.7); earlier: section 8 notes the Linux graphics backend choice; earlier: stage line: Phase 1 merged into main (#55); earlier: OneNote import of every OneNote file type (`.one`, `.onex`, `.onetoc2`, `.onepkg`) moved into Phase 3 with full fidelity (PR 3.16, 3.17; maintainer decision, 2026-10-16); section 10.3a describes textured pens and the pencil; earlier: highlighter true multiply paint callback (section 10.3); PR 1.9 landed (.notecraft pages and saving ink; one save path with auto-save); PR 1.7: dirty tracking, auto-save, recovery journal, and outside edit handling (sections 3.2 to 3.4, 7); ink design (PR 1.10) added to section 4; PR 1.3: notecraft-markdown parses blocks with source spans; the canvas renders pages from session page text (the seam for PR 1.1); page text read from disk when a page is shown (FM-01 scored D); PR 1.2 landed (rebuildable notebook index); page text read from disk when a page is shown (FM-01 scored D). PR 1.8: sections 5 and 6 describe undo as built; also: PR 1.4: markdown write (span-replacement Editor, canonical serializer) and atomic page writes in storage; PR 1.10 follow-ups (anti-aliased ink edges, marked current pen, WordCraft survey notes); Ink Replay scheduled in PR 3.2 (IN-13); PR 1.11 follow-ups (eraser sizes, grazing point eraser); PR 1.11: sections 10.3 and 10.4 describe the highlighter and erasers as built; section 5.1: structure editing and how undo works on disk (PR 1.13); Ink Replay scheduled in PR 3.2 (IN-13). PR 1.5: text editing in containers; Draw tab parity (feat/draw-tab-parity): OneNote Draw groups, editable pen list saved in settings, pen menu with palette and Eyedropper, Format Background, smooth curves for ink, Rule Lines thumbnail margin fix; attachment storage note (PR 1.12); ST-07: the navigation reads the notebook index, frontmatter titles show, and a background thread keeps the index current (feat/nav-from-index); loose pages are watched and recoverable, their close can be undone, and file.new_notebook with a missing parent is an error; earlier: new section 3.5 describes opening a page file (its notebook, or the loose page view; fix/open-page-file); section 3.2 auto-save timing and save errors shown (fix/save-feedback).

How NoteCraft is built. Until Phase -1 lands, this describes the target; each phase updates it to match the code.

## 1. Layers

NoteCraft follows the ArtCraft layered pattern. A crate may depend only on crates in lower layers. `cargo xtask layers` checks this on every CI run, and fails if anything below L6 depends on `egui`, `eframe`, `winit`, or `rfd`.

```text
+--------------------------------------------------------------------------+
| L7  apps          notecraft (desktop)  notecraft-cli  notecraft-web (P4) |
+--------------------------------------------------------------------------+
| L6  front end     notecraft-ui-egui                                      |
+--------------------------------------------------------------------------+
| L5  engine        notecraft-engine  (session, commands, undo,            |
|                   clipboard, export)                                     |
+--------------------------------------------------------------------------+
| L4  canvas        notecraft-canvas  (ink, shapes, layout, hit            |
|                   testing, zoom and pan)                                 |
+--------------------------------------------------------------------------+
| L3  markdown      notecraft-markdown (parse, render, page links,         |
|                   note tags, equations)                                  |
+--------------------------------------------------------------------------+
| L2  model         notecraft-model   (notebook tree, page, canvas         |
|                   objects)                                               |
+--------------------------------------------------------------------------+
| L1  storage       notecraft-storage (files, index.sqlite, watch,         |
|                   auto-save, attachments)                                |
+--------------------------------------------------------------------------+
| L0  core          notecraft-core    (geometry, color, units,             |
|                   strokes, input events)                                 |
+--------------------------------------------------------------------------+
```

Plus `xtask` (build tooling, not shipped) and `testdata/`. The MCP server (PR 3.15, docs/mcp.md) is a module of the L7 `notecraft-cli` (`apps/notecraft-cli/src/mcp/`), started by `notecraft-cli mcp`; it adds no crate and no dependency.

## 2. Crates

| Crate | Layer | Owns | Key dependencies |
|---|---|---|---|
| `notecraft-core` | L0 | `Point`, `Vec2`, `Rect`, `Color`, `Stroke`, `InputEvent`, units (px96) | `serde` |
| `notecraft-i18n` | L0 | the en-US string table (`locales/en-US.ftl`), `t` and `t_args` lookup, the pseudo-locale (section 16) | `fluent-bundle`, `unic-langid` |
| `notecraft-storage` | L1 | notebook folder scan, page file read and write, `index.sqlite`, file watcher, auto-save timer, attachment copy | `rusqlite` (bundled), `notify`, `craft-atomic`, `craft-settings` |
| `notecraft-model` | L2 | `Notebook`, `Section`, `Page`, `Container`, `InkStroke`, `Shape`, `ImageObj`, `FileObj` | `notecraft-core` |
| `notecraft-onenote` | L2 | (Phase 3) read OneNote `.one`, `.onex`, `.onetoc2`, and `.onepkg` from bytes into `notecraft-model`; no file I/O | `notecraft-core`, `notecraft-model`, a pure-Rust CAB reader |
| `notecraft-markdown` | L3 | markdown to blocks, blocks to markdown with minimal diffs, page link parse and resolve, note tags, equation layout | `comrak`, `latex-rust` |
| `notecraft-canvas` | L4 | stroke smoothing, eraser, shapes, ink to shape, container layout, hit testing, viewport | `kurbo` |
| `notecraft-engine` | L5 | `Session`, command registry, undo/redo, clipboard model, PDF and HTML export | the crates above |
| `notecraft-ui-egui` | L6 | ribbon, File backstage, navigation, canvas widget, themes, dialogs | `egui`, `eframe`, `craft-ui` |
| `notecraft` | L7 | desktop app: window, logging, minimal control channel (tests), printing, macOS quit | `notecraft-ui-egui`, `craft-print`, `craft-quit` |
| `notecraft-cli` | L7 | command line (docs/cli.md): info, text, check, search, index, render, export, print, commands, run | `notecraft-engine`, `notecraft-markdown`, `notecraft-storage`, `craft-print`, `craft-atomic` |
| `notecraft-web` | L7 | browser build (Phase 4) | `notecraft-ui-egui`, `eframe` web |

## 3. Data flow

### 3.1 Opening a notebook

```text
user picks folder
  -> notecraft-storage: scan folders, read notebook.toml and .section.toml
  -> notecraft-storage: open index.sqlite, diff mtimes and hashes, queue changed pages
  -> notecraft-model: build Notebook tree (navigation can draw now)
  -> background worker: parse queued pages (notecraft-markdown), update links, tags, search index
  -> notecraft-storage: start file watcher
```

Navigation must appear in under 500 ms for 1,000 pages (SCRD section 11). Page bodies are parsed lazily, except in the background reindex.

The navigation reads the index (ST-07): `open_folder_for_navigation` builds the notebook, section, and page tree from `Index::sidebar` (page order and frontmatter titles) and falls back to the folder reader when the index file is missing, empty, unreadable, or built under another notebook id. It never repairs the index on the UI thread. `SessionIo` runs one refresh thread per open notebook (`io/index_sync.rs`): on first sight, when the folder watcher reports a change outside `.notecraft`, and when a result is stale. The thread calls `refresh_or_rebuild`, reads the frontmatter title of added and changed pages (first 64 KiB, `notecraft-markdown`) into the `fm_title` column (schema version 2), and returns the tree built from the rows; `Session::apply_index_refresh` swaps it in only when it differs and the tree was not read again meanwhile (a per-notebook generation). After a structure edit the tree is still read from the folder (the folder is the truth), with the remembered frontmatter titles applied.

Page links (PR 2.2): the same refresh thread fills the `links` and `page_aliases` tables (`link_index.rs`; schema version 6) and sends the aliases back with the tree, and the session keeps them (`Session::remember_link_aliases`). The canvas does not read the index for links: `Session::link_index` builds a `notecraft_markdown::LinkIndex` from the open notebook's tree plus those aliases, and the canvas keeps it while `Session::link_fingerprint` stays the same, so a link restyles the moment a page is added, renamed, or removed, with no index in the way. Commands: `link.follow`, `link.picker.open`, `link.picker.choose`, `link.picker.move`, `link.picker.close`.

Links through renames (PR 2.3): `link_rename.rs` is a pure planner (page list with old and new paths plus page text in, byte edits out, using `LinkIndex` before and after). `Session::link_fix` (session/rename_links.rs) feeds it from memory or disk, and `commit_renaming` in session/structure.rs puts the edits, as `FsOp::PatchText` operations, in front of the rename's own operations in one notebook-level transaction. `PatchText` edits an open page's text in memory (marking it dirty) or rewrites an unloaded page on disk after checking the bytes, and refuses read-only pages. The refresh thread finds pages renamed outside NoteCraft by `notecraft.id` (`pages.fm_id`, schema 8) and the session offers the fix (`Session::consider_outside_renames`, `link_fix_offer`; question bar after canvas unreadable). Commands: `links.update_on_rename`, `links.fix_after_rename`, `links.fix_dismiss`. Page ids: `session/page_ids.rs` stamps `notecraft.id`, `created`, and `modified` into a `.notecraft` page on the save path (after the conflict check, never for read-only, conflicted, or `.md` pages), so the refresh has an id to pair on; the clock and the id source are session inputs (`stamp::Clock`, `stamp::IdSource`) so tests are deterministic.

The index (PR 1.2) is `notecraft_storage::index::Index`, native only (SQLite compiles from C, so the module is cfg-ed out on wasm32 and `cargo xtask wasm` stays green). `Index::open_or_rebuild` deletes and recreates a file that is not a database, fails `PRAGMA quick_check`, or has a newer `user_version`. `Index::refresh(root)` scans the folder, stats every page, and reads and hashes only pages whose modified time or size changed, in one transaction; it reports added, changed, and removed page ids so the Phase 2 reparse knows what to visit. `IndexWorker` runs open and refresh on a named thread and hands back a `WorkerReport` through a channel. The sidebar reads sections and pages straight from the tables.

### 3.2 Editing

```text
ribbon click, shortcut, gesture, or control channel (tests)
  -> command id + args
  -> notecraft-engine: registry looks up the command, runs it inside the command guard
  -> command mutates notecraft-model through an undoable transaction
  -> engine marks the page dirty and emits change events
  -> notecraft-ui-egui repaints; auto-save (1.5 s after the last edit, 30 s cap, and on focus loss) flushes dirty pages
  -> notecraft-markdown serializes with minimal diffs; notecraft-storage writes via craft-atomic
```

Dirty tracking (PR 1.7) is a set of page ids in the session. The call an editing path makes is `Session::mark_page_dirty(page_id)`; it ignores pages with no file (the sample notebooks). Anything that goes through `Session::commit`, `undo`, or `redo` already calls it for page text (`ReplaceText`) and strokes (`InsertStroke`, `DeleteStroke`), so PR 1.5 only has to call `edit_page_text` or `commit`; a path that changes page content some other way calls `mark_page_dirty` itself. `Session::save_page(id)` and `save_dirty()` write the page text (strokes join in PR 1.9) with `write_page_text` and return a `SaveOutcome`. Rules: a page whose `PageNotice` is read-only is never written; a page whose file changed since NoteCraft last read or wrote it is not written over (the file is read first and compared by hash; a difference becomes a conflict, section 3.3); a failed write leaves the page dirty.

`notecraft_engine::io::SessionIo` is the clock and the threads. The front end calls `pump(session, now, focused)` once per frame and `flush(session)` on quit. Like OneNote there is no Save button: it saves 1.5 s after the last edit (`SAVE_AFTER_IDLE`), at most 30 s after the first unsaved edit while typing goes on without a pause (`SAVE_MAX_WAIT`, also the retry time after a failed save), when focus is lost, and when another page is shown; it keeps the recovery journal fresh every 2 s; and it owns the watcher and the page reader. Edits are noticed through `Session::revision`, and `pump` returns when the next save falls due. A failed save is kept per page (`save_error`) and handed out once (`take_new_save_failures`): the shell raises one toast for it, and the status bar shows "Cannot save: <reason>" for the shown page until it saves. A page in conflict shows "Not saved: changed outside NoteCraft" in the status bar, and the Recovery bar and the page's Conflict bar stack instead of hiding each other. `flush` returns the pages that stayed unsaved and sit in the journal; the quit path toasts and logs a notice that they are kept for recovery. The echo of NoteCraft's own page write (same bytes, within 5 s, its temporary sibling, or its folder) does not mark the notebook index stale, so an auto-save does not start a folder diff; a save that changes the page's frontmatter title (or is the first save of the page) is not skipped, so the navigation shows the new title right after the save; a failed index refresh is logged. `AppShell::with_io` turns it on (the desktop app does; tests do not, so they read pages inline and never write). The quit path is the close request seen in `AppShell::logic` plus the app's `on_exit`, both calling `flush_unsaved`; on macOS, `on_exit` ends the process after the flush (craft-quit). Saves run on the UI thread (a save is one small atomic write); reads do not.
### 3.3 Outside edits

The watcher (`notify`, `notecraft_storage::watch::FolderWatcher`) reports changed paths after the folder has been quiet for 300 ms. On the kqueue systems (FreeBSD, OpenBSD, NetBSD, DragonFly) `notify` is not used: a kqueue folder watch misses edits to files, and its watch on a page can be lost when a save renames a temp file over it, so the notebook folder is polled every 500 ms instead (size, modified time, and inode of every entry, without following links, skipping `.notecraft`, at most 100,000 entries and 64 levels). NoteCraft's own saves show up too; the session tells them apart by comparing a hash of the file text with the hash of what it last read or wrote, so they change nothing. `Session::note_outside_change(path)` maps a path to a page and queues a read; the read happens on the reader thread (`notecraft_storage::reader::PageReader`), and `Session::finish_read` applies it.

- A page with no unsaved edits reloads. Its undo steps refer to the old text, so they are dropped; this is logged, with no toast (maintainer decision, 2026-10-15).
- A page with unsaved edits keeps the user's text. The outside version is held (`Session::current_conflict`) and a bar over the page offers Keep my version (`file.keep_my_version`: the next save replaces the file) or Use outside version (`file.use_outside_version`: the text is replaced, undo steps dropped). The page is not saved while the question is open, and its text stays in the recovery journal. If the outside version equals the user's text there is nothing to ask. Nothing is overwritten silently. A side-by-side Compare is not built: OneNote has none.
- A page that is shown but not yet read, or that failed to read, just reads again when it is next shown.
- Unsaved text follows its page. A rename, move, or delete (and the undo of each) re-keys the whole save state with the page id (dirty mark, disk hash, conflict, queued reads, pending recovery) and queues the old path's journal entry for deletion, so the edit saves to the new file; saving first was rejected because a step would then write files the user did not ask to save. Opening a notebook folder again saves its dirty pages first and keeps the text of any page whose save did not succeed (conflict, failure, read-only) instead of reading it again.
- A page whose file is gone (moved, renamed, or deleted outside the app) is never recreated silently. A watcher read that finds no file sets a "moved or deleted" notice; a page with unsaved text, or one edited afterwards, raises the conflict bar with no outside version: Keep my version recreates the file on the next save, Use outside version drops the unsaved text.
- A watcher read handed out before the session last wrote a page is dropped (a per-page save counter), so a late read of an older own save cannot revert the page or raise a false conflict.
- Page encoding: `read_page_file` decodes a page (UTF-16 by byte order mark or ASCII-text guess, UTF-8, else Windows-1252) and reports a `PageEncoding`; a page that is not UTF-8 is read-only (`PageText::read_only`), tracked in the save state (`legacy`) so no notice change can make it editable, and never written by `save_page`, recovery restore, or a reload. `page.convert_encoding` keeps the original bytes in `.notecraft/history/` and rewrites the file as UTF-8 (docs/markdown.md section 1, rule 7).
- Page loading uses the same reader thread: with `Session::set_background_reads(true)` (which `SessionIo` sets), `load_current_page` queues a `ReadRequest` instead of reading inline, and the page appears when the answer arrives. With it off (tests, the command line), reads are inline.

### 3.4 Crash recovery

`notecraft_storage::Journal` keeps one JSON file per unsaved page in `recovery/` inside the settings folder, written with craft-atomic. Entries are named `fnv-<16 hex>.json`, the FNV-1a 64 hash of a canonical form of the page path (the canonical path when the file exists, else the canonical parent folder plus the file name, else the absolute path with `.` and `..` resolved; lower-cased on Windows and macOS), so a Rust upgrade never orphans an entry and `a/../b.md`, a relative path, or another case map to one entry; the entry stores the path as the user sees it. Entries from older versions (named by `DefaultHasher`) still load, and are removed, by the path stored inside them, whenever a page is saved, discarded, or rewritten. `SessionIo` refreshes an entry every 2 s while the page text changes and deletes it when the page is saved, replaced by the outside version, or discarded; on quit it also journals any page that could not be saved (for example one in conflict). When a notebook folder is opened, entries for pages in it are compared with the files; an entry that equals its file is deleted, any other is offered (`Session::pending_recovery`) on a bar with Restore (`file.restore_unsaved`: the text comes back as unsaved changes) and Discard (`file.discard_unsaved`). Entries for notebooks that are not open wait. The journal reads at most 2,000 entries and skips any that do not parse. `Journal::prune` runs before each offer and deletes what can never be offered back: files that do not parse, are over twice the page size cap, have a wrong version or an empty path, older duplicates for one page (the newest wins), and the oldest entries beyond 2,000. It never deletes the newest valid entry of a page, and never judges by whether the page file exists: a page whose file vanished keeps its entry, which raises the "moved or deleted" question. `write_page_text` opens the existing file once and compares it through that one handle (reading at most one byte more than the new text), so a huge or changing file cannot be read twice with different results.

### 3.5 Opening a page file

`file.open { path }` (the Start page, File > Open, `notecraft <file>`, and a Page entry in the recent list) shows the page the file holds. The path must exist; a missing file or notebook folder is an `invalid_args` error whose message says it was not found, nothing is recorded, and sample data is never shown. The front end turns that error, for an entry in the recent list, into a "Not Found" dialog (`missing_item.rs`) with Remove from Recent (`file.recent.remove`) and Keep.

1. The engine walks up from the file's folder (at most 64 levels) to the nearest ancestor with a `.notecraft/` folder (`open::find_notebook_root`). Only folders are looked at; nothing is created.
2. If one is found and the file is a page of that notebook (the section and group rules of docs/markdown.md section 2.2 decide, so a page at depth 1 or deeper counts), the notebook is opened, or switched to when it is open already (matched by folder, so it is not read again), and the page is selected (`Session::select_page_by_id`). The output has `notebook` and `page`.
3. Otherwise (no notebook, or a file directly in the notebook folder, which is in no section) the file opens as a loose page (`session/loose.rs`, output `loose: true` and `page`).

A loose page is the smallest sound design that reuses every existing path: a one-section, one-page notebook with id `loose-<hash of the path>` whose folder is the file's folder, registered in the same folder map as other notebooks, so reading, auto-save, undo, text editing, and attachments need no special cases. Its tree is the minimal one: a notebook named for the file, with one section named for the folder, holding the one page. What differs is enforced in the session: the loose folder is left out of `notebook_roots()` and `notebook_folders()`, so no index is built and no recursive notebook watcher starts there (and no `.notecraft/` folder appears); `page_id_for_path` matches only the loose file, never its neighbors; structure edits (new, rename, move, delete) fail with a reason, because the folder is not a notebook. Opening the same file again selects the same notebook. Outside edits and crash recovery work as for any page: `SessionIo` (`io/loose.rs`) starts a `FolderWatcher::start_file` for each open loose page (the file's folder, not recursive, events filtered to that file name, so a busy folder such as Downloads costs next to nothing); on the kqueue systems (FreeBSD, OpenBSD, NetBSD, DragonFly), where a folder watch never reports edits to a file in it, the file itself is polled every 500 ms instead (size, modified time, and inode, so an atomic replace is seen too) and feeds its events to `note_outside_change`. The recovery journal already lives in the settings folder, so loose pages are journaled like others; the first time a loose page is seen, the journal is checked for text saved for that file and offered back. Close Notebook on a loose page is undoable: undo (`relist_loose`) rebuilds the loose page from its file name instead of scanning the folder as a notebook. `file.new_notebook` with a parent folder that does not exist is `invalid_args` with a message, like the open commands. OneNote has no such view; it is recorded as a kept extra in docs/post-parity.md.

### 3.6 File safety guarantees (review, 2026-11-05)

One table of what NoteCraft promises about the files it opens, converts, and saves, where each promise is kept, and the test that guards it. Sections 3.2 to 3.5 give the details. Reviewed after the file safety branches (fix/dirty-follows-structure, fix/page-kind-safety, fix/open-page-file, fix/save-feedback, fix/encoding-safety, fix/read-only-edits, fix/journal-hardening) were merged into Phase 2.

| Promise | Kept by | Guarded by (tests) |
|---|---|---|
| A write never leaves a half-written page: temp file, flush, rename | `write_page_text` through craft-atomic | `page_file::tests::a_longer_or_shorter_existing_file_is_rewritten` |
| A save never writes over a file that changed since NoteCraft last read or wrote it; it becomes the conflict bar | `Session::save_page` reads the file and compares hashes first | `a_save_does_not_overwrite_a_file_that_changed_underneath`, `an_outside_change_to_a_page_with_unsaved_strokes_is_a_conflict` |
| A page cut short at the 64 MiB cap, or not saved as UTF-8 text, is never written, and edits to it are refused instead of being shown and lost | `PageText::read_only`, the save state's `legacy` set, `Session::commit` | `a_read_only_page_is_never_written`, `bad_bytes_show_decoded_text_with_a_notice_and_are_read_only`, `ink_and_style_changes_are_refused_on_a_non_utf8_page` |
| A page that is not UTF-8 is shown decoded (UTF-16 or Windows-1252), never with replacement characters, and the bar names the encoding guessed | `decode_page_bytes`, `Bar::NotUtf8` | `invalid_utf8_is_read_as_windows_1252`, `utf16_with_a_bom_is_decoded`, `a_non_utf8_page_shows_the_convert_bar` |
| Convert to UTF-8 keeps the original bytes first, and converts nothing if the file changed since it was read | `keep_original_bytes` (`.notecraft/history/`), `Session::convert_current_page_to_utf8` | `a_windows_1252_page_opens_read_only_and_converts`, `a_page_that_changed_since_it_was_read_is_not_converted` |
| Convert to Markdown and Repair keep a copy of what they replace, and a failure leaves one copy and a notice | `page.convert_to_markdown`, `page.repair_canvas` | `a_failed_convert_is_reported_with_a_notice_and_leaves_one_copy`, `a_broken_canvas_block_can_be_repaired`, `a_page_whose_canvas_block_cannot_be_read_is_kept_and_not_saved_over` |
| Unsaved text survives a crash, a failed save, a conflict, and quit | the recovery journal (section 3.4), `SessionIo::flush` | `a_crash_leaves_a_journal_that_the_next_run_offers_back`, `a_page_that_cannot_be_saved_stays_in_the_journal_on_quit`, `a_failure_found_on_quit_is_reported_and_journaled` |
| The journal keeps its entries through a Rust upgrade and path spellings, and pruning never drops the newest real entry of a page | FNV-1a names of canonical paths, `Journal::prune` | `old_style_entries_load_and_are_removed_by_stored_path`, `opening_a_notebook_prunes_dead_journal_files_but_keeps_real_entries` |
| Unsaved text follows its page through rename, move, delete, and undo | `Session::rekey_page`, journal cleanup of the old path | `a_rename_queues_the_journal_cleanup_of_the_old_path`, `a_deleted_dirty_page_saves_into_the_trash_never_the_original_path` |
| A page whose file vanished outside is never recreated silently | the "moved or deleted" notice and conflict bar | `a_page_deleted_outside_gets_a_notice_and_is_not_recreated` |
| A late watcher read of an older own save never reverts the page | the per-page save counter | `a_late_read_of_an_older_own_write_does_not_revert_the_page` |
| A failed save is never silent | `save_error`, one toast per page, the status bar | `a_failure_found_on_quit_is_reported_and_journaled` |
| Promoting a `.md` page to `.notecraft` (first stroke or placed object) keeps its text and rolls back on failure | `Session::save_page` (`Promoted`), `change_page_kind` | `a_markdown_page_with_ink_is_promoted_on_save`, `a_picture_placed_at_a_point_promotes_a_markdown_page_and_reloads` |
| A save keeps the file it replaces as a page version (best effort; a failure is logged and never stops the save) | `Session::snapshot_before_overwrite`, `notecraft_storage::versions` | `the_old_file_is_kept_before_the_first_overwrite_and_then_every_ten_minutes`, `a_failure_to_keep_a_version_never_blocks_the_save` |
| Opening a file never creates folders or shows sample data in place of a missing file | `file.open`, `open::find_notebook_root` | `a_missing_page_file_is_an_error_and_shows_no_sample_data`, `a_file_outside_any_notebook_opens_as_a_loose_page_and_saves_in_place` |

Known limits, accepted: the Windows-1252 fallback can be the wrong guess for a file in another legacy encoding (the bar names the guess, and Convert keeps the original); between the hash check in `save_page` and the atomic rename there is a short window in which an outside writer can still lose its change (as with any editor that does not lock files); a page over the size cap stays read-only for good.

## 4. Commands

- Ids are `area.verb` strings, for example `page.new`, `ink.set_color`, `view.zoom_in`. They are stable once released.
- Each command declares: id, label, description, argument schema (serde), whether it is undoable, whether it is destructive, and its default shortcut.
- A command not implemented yet is registered with `status = ComingSoon`. The UI shows the badge and a toast; the control channel returns a clear "not implemented" error.
- Every action being a command is what keeps the CLI and MCP server (and post-parity options such as a command palette) cheap to add later without touching features.
- Implemented in `crates/notecraft-engine/src/cmd/` (PR 0.2): `ids.rs` declares every id, `builtin.rs` holds the specs, and `Registry::run(&mut Session, id, args)` checks the JSON arguments and returns errors with stable codes (`not_found`, `coming_soon`, `invalid_args`, `internal`). The egui shell's `AppShell::dispatch` turns an error into a toast.
- The canvas (PR 0.7) splits view state the same way: the zoom and each page's style (rule lines, page color, paper size) live in the session and change only through commands, so Ctrl+wheel and pinch dispatch `view.zoom` like the ribbon does. The scroll position is front-end state in `notecraft-ui-egui/src/canvas`. The page-to-screen math is `notecraft_canvas::Viewport`, with no egui types.
- File commands (PR 0.8) take an optional `path`. A button sends them without one, and the shell asks its `FilePicker` (the OS dialogs through `rfd` in the desktop app, a fake in tests) and runs the command again with the chosen path; canceling runs nothing. The control channel always passes a path. The recent list lives in the session and the app saves it in `config.toml`.
- Shortcuts (PR 0.9) are data in the engine: `cmd::shortcuts::default_map()` turns each command's `default_shortcut` (plus a few bindings with arguments, such as Ctrl+2 to Ctrl+9 for note tags) into key chords, most modifiers first. The egui shell matches them each frame, with Ctrl as egui's command modifier (Cmd on macOS), and dispatches the commands; nothing is matched while a text field has focus. Tests reject duplicate chords and bindings with invalid arguments.
- Ink saving (PR 1.9) uses the one save path, `Session::save_page(id)` (auto-save, dirty tracking, the outside-edit check, and the recovery journal from PR 1.7 apply to ink as to text): it writes the page text and its strokes together, and the journal holds that same whole-file text. A `.notecraft` page is held as its whole file text, and only the canvas block's `"ink"` value is rewritten (`notecraft_storage::write_ink`). A `.md` page with a stroke is promoted to `.notecraft` (the page id changes and the session re-keys it); `page.convert_to_markdown` goes back. `PageSource::visible_text` hides the canvas block from the layout.
- Ink (PR 1.10) follows the same split. The front end turns egui events into `notecraft_core::PointerSample`s (page units, time, optional pressure, source kind) and feeds a `notecraft_canvas::ink::StrokeBuilder`, which smooths with a one-euro filter and gives a stroke a speed-based width when the device reports no pressure. When the pen lifts, the canvas sends `ink.add_stroke { points }`; the session keeps one `InkLayer` (strokes in paint order plus a grid index) per page id, and the active tool and pen (`draw.type`, `draw.pen`, `draw.color`, `draw.thickness`). Drawing is a renderer-agnostic triangle list (`tessellate`) that the egui layer turns into a `Mesh`. The `Stroke` type serializes to the canvas block's `ink` entries (docs/markdown.md section 3.4); PR 1.9 writes it to the file. The Draw tab keeps a list of pens and highlighters in `InkState` (`draw.tool_select`, `draw.tool_add`, `draw.tool_delete`); the app saves it in `config.toml` under `[draw]`. The mesh runs a Hermite curve through the stored points (`smooth_centerline`; the saved points are not changed) and the stroke in progress is tessellated in finished chunks so a frame only works on the newest points.

- Page text (PR 1.3) enters the session through `Session::set_page_source(page_id, text)`, which is not a command: `Session::load_current_page` calls it after every command when the page shown comes from a notebook folder and has not been read yet (read through `notecraft_storage::read_page_file`, bounded at 64 MiB; a cut or unreadable page gets a `PageNotice` the canvas draws under the title). The canvas parses the text of the page shown with `notecraft_markdown::parse` (frontmatter, then blocks that keep their source byte spans), caches the result per page and text revision, and draws the blocks in flow layout from theme tokens. The markdown crate has no egui types; `canvas/flow.rs` is the only place blocks meet the painter.

- Page writing (PR 1.4): `notecraft_markdown::Editor` collects span replacements against the page text and `finish()` splices them, so bytes outside the edited spans never change; `canonical` serializes new blocks. `notecraft_storage::page_file::write_page_text` writes the result through `craft-atomic` and skips the write when the bytes are unchanged. Auto-save, the recovery journal, and the conflict check landed in PR 1.7 (sections 3.2 to 3.4).

## 5. Undo and redo

A change to the document is a `Transaction` (`notecraft_engine::undo`): a labeled list of reversible `Op`s. `Session::commit` applies the ops in order, then records the transaction. If an op does not fit the document as it is (a stale stroke index, a text range that no longer matches), the ones already applied are reversed and nothing is recorded. Undo applies the inverses of a step in reverse order; redo applies the step again. Today's ops are `InsertStroke`, `DeleteStroke`, `ReplaceText`, `SetPageStyle`, `MovePage`, and `Fs` (the file operations of section 5.1); each later PR adds the ops its commands need.

- Stacks: history is per page, capped at 500 steps or 64 MiB (an estimate of each op's size), oldest dropped first and the newest always kept. A second stack holds notebook-level transactions (`Scope::Notebook`: moves, renames with link updates) that touch several pages and undo as one step. Starting a new step clears the redo steps of its own stack only.
- Order: Undo takes the newest step among the shown page's stack and the notebook stack, so steps undo in the order they happened, from any page. Redo mirrors it. A step that can no longer be reversed (the file was reloaded under it) is dropped.
- Merge: a transaction marked `merge_into_previous()` joins the previous step of its stack, so the two undo together. The stroke eraser (PR 1.11) uses it: the first stroke a drag erases starts a step and the rest join it, so one drag is one undo step. With no previous step it starts one.
- Typing: `Session::edit_page_text` is the engine call text editing (PR 1.5) makes. With `typing` set, consecutive insertions in one place coalesce into one step up to a word boundary (a word and the space after it), runs of Backspace or Delete coalesce, and a run is capped at 512 bytes. Another step, a moved caret, or an undo starts a new step.
- Commands: `edit.undo` and `edit.redo` (Ctrl+Z, Ctrl+Y, Ctrl+Shift+Z) are not themselves steps. The Undo and Redo buttons at the right of the tab strip run them and are disabled while their stack is empty (`Session::can_undo`, `can_redo`). The History tab keeps OneNote's contents (unread notes, authors, page versions, recycle bin), so the stack is not listed there; `History::undo_steps` and `redo_steps` return the labeled steps for any view that wants them.
- Opening a different set of notebooks clears the history.

### 5.1 Structure editing (PR 1.13)

Creating, renaming, moving, coloring, and deleting notebooks, section groups, sections, and pages are ordinary transactions (`Scope::Notebook`) made of `FsOp`s (`notecraft_engine::undo::FsOp`), so each edit is one undo step that includes its effects on the files. The folder is the truth, and the tree in memory follows it.

- Ops: `Create { rel, content, slot }` (a folder, a file with text, or a copy of a file), `Move { from, to }` (a rename or a move of a file or folder), `WriteText { rel, before, after }` (a settings file: `.section.toml` for page order and levels, section order, and colors; `notebook.toml` for the display name, color, and section order), and `Unlist` / `Relist` (closing a notebook and opening it again). Paths are relative to the notebook folder, checked to hold only plain components, so an op cannot leave the notebook.
- Inverses are exact: `Move` swaps its paths; `WriteText` swaps `before` and `after` (the old file text is read when the edit is planned, `None` when the file did not exist); `Create` is undone by moving the made entry into its trash `slot`, and a redo moves it back from there, so what was created comes back byte for byte. `Unlist` and `Relist` swap.
- Order of work: the plan builds the ops against the tree as it is, then `Session::commit` applies them one by one. If one is refused (a target exists, a source is gone, a path leaves the notebook), the ones already applied are reversed with their inverses and nothing is recorded. Every file step checks first and never overwrites: a rename or move onto an existing name fails, and the commands choose a free name (`Plan 2`, compared ignoring case) before they try. A rename that only changes letter case goes through a temporary name, so volumes that ignore case still accept it. The settings files are written with `craft-atomic`.
- Failures and consistency: an op that changes the disk marks its notebook dirty. After a step is applied, rolled back, undone, or redone, `Session::resync_dirty` reads the dirty notebooks from disk again and replaces their trees, then fixes the selection. So even if an inverse fails half way (someone else changed the files meanwhile), the tree shown matches the files, the broken step is dropped from the history (the same rule as other stale steps), and nothing is lost: files are only ever moved, never deleted.
- Ids are paths (`<notebook id>/<path>`), so a rename or move changes them. `Move` calls `Session::rekey_ids`, which renames everything stored per id: page text, styles, notices, ink, the selection, and the history (page stacks and the ops inside them), so a text edit made before a rename still undoes after it, and undoing the rename gives the old ids back.
- Delete goes to the trash folder: `.notecraft/trash/<seconds>-<n>/<name>` with an `origin.toml` beside it (original path, kind, index, level, time). It is a `Move` plus a `WriteText`, so Undo is the exact inverse. The Recycle Bin (list, restore, delete, empty, and the 60 day purge) reads the trash back in PR 3.5 (section 5.2). Trash slots are named `<seconds>-<n>` from the session clock and a counter, so two steps planned in one second never choose the same slot. Closing a notebook (`file.close_notebook`) is the notebook-level delete: its folder is never touched.
- Moving a page to another section moves its file and copies the files in the old section's `attachments/` folder that its text links to (the link text stays valid because it is relative); the originals stay for other pages. Moving inside a section only rewrites the order. A section or group moves as a folder, with everything in it. Nesting stays within 8 levels, and a group cannot move into itself.
- A notebook with no folder (the sample notebooks) cannot be edited; the commands say so. `page.move` is the exception: it moves pages in memory there, as Phase 0 did.
- New pages are `.md` files with no text, named `Untitled Page` (numbered when taken); sections and groups get a color from the default list and a `.section.toml`, and a new section also gets one `Untitled Page` in the same step; the first write to `notebook.toml` puts in the notebook's current id and name, so ids stay stable. `file.new_notebook` creates the folder and `notebook.toml` and opens it; like Open it is not an undo step.

### 5.2 Page versions, Recycle Bin, and page templates (PR 3.5)

Three History and Insert features share one pane mechanism: the session holds `VersionsState`, `RecycleState`, and `TemplatesState` (`panes.rs`), commands change them, the egui front end draws them (`history_panes.rs`, `templates_pane.rs`) and returns commands, and one side pane is open at a time (opening one closes the search, Tags Summary, and the other panes). `Session::refresh_panes` reads the lists again when what they depend on changed (the page shown, a save of it, a version added or deleted, the notebook shown, a change to its trash); `Registry::run` calls it after every command and the app calls it every frame.

- Page versions (`session/page_versions.rs`, `notecraft_storage::versions`; file rules in docs/markdown.md section 10.1). `Session::save_page` calls `snapshot_before_overwrite(page, old_file_text, new_text)` just before `write_page_text`, when the file exists and its text differs. The ten minute rule uses the session clock (`Clock::unix_now`, minute resolution); the last snapshot time per page is kept in memory and read from disk the first time. Restore is `Op::SetPageFile { page, before, after }`: the whole page file as the session holds it (`file_text`, so text, canvas block with ink, container places, objects, and style), applied with `Session::load_page_file`. Its inverse swaps the texts, so it is one undo step; the text it replaces is kept as a version first. Commands: `history.page_versions`, `history.versions.select`, `.restore`, `.delete`, `.close`. The pane previews the text of a version (frontmatter and canvas block left out); ink is not drawn.
- Recycle Bin (`session/structure/recycle.rs`, `notecraft_storage::trash`; rules in docs/markdown.md section 10.2). Restore is a transaction of `FsOp`s built with the same `Plan` that deletes: a `Move` out of the trash, a `WriteText` that removes the `origin.toml` (so the empty slot folder goes), and the order-file rewrite (`insert_block` for a page, `child_order` for a section). Undo is therefore the exact inverse and puts the item back in the bin with its note. Delete, Empty, and the purge call `purge_slot` (slot names are checked, nothing outside `.notecraft/trash` can be removed) and are not undoable; a history step that needed a purged file fails to apply and is dropped like any stale step. `Session::set_notebook_root` runs `purge_old_trash` (60 days). Commands: `history.recycle_bin`, `history.recycle.restore`, `.delete`, `.empty` (asks first unless `confirm: true`), `.cancel`, `.close`.
- Page templates (`templates.rs`, `session/structure/templates.rs`; format in docs/markdown.md section 10.3). `insert.page_template` with a `template` argument is `create_page_with` with the template text (one undo step, the same as New Page); without one it opens the pane. `page.new` (`Session::create_page` with no title) uses the section's `default_template` when it names a template that can be read. Saving the page shown as a template strips the canvas block and container markers (the same steps as Convert to Markdown) and the page's id and times, and writes `<settings folder>/templates/<name>.md` with `create_file_new` (atomic, never overwrites). `Session::set_templates_dir` is how the app passes the folder; with none, only the built-in templates exist. The default is a `.section.toml` rewrite (`insert.page_template_default`, one undo step). Commands: `insert.page_template`, `insert.page_template_save`, `.delete`, `.default`, `.close`.

## 6. Never crash

- Lints: every `lib.rs` denies `unwrap_used`, `expect_used`, `panic`, `unimplemented`, `todo`, `unreachable`. `unsafe` is forbidden workspace-wide, so OS integrations (pen pressure, spell check, camera) go through safe wrapper crates.
- Parsers are lenient and bounded (limits in docs/markdown.md section 9). Fuzz targets for the markdown, frontmatter, canvas, and toml parsers live in `fuzz/` (nightly, outside the workspace), and the same checks run in `cargo test`.
- The command guard wraps each command in `std::panic::catch_unwind`. If a dependency panics anyway, the guard rolls back the transaction, logs the error, and shows a toast. The document stays as it was before the command.
- The guard rolls back by restoring a snapshot of the session taken before the command. The snapshot includes the undo history, so a command that panics or fails after recording a step leaves both the document and the undo and redo stacks as they were. The snapshot stays cheap because ink layers and history steps are shared (`Arc`), not copied; page text is a string per page, so a very large notebook is a reason to revisit this (a transaction-level rollback is the alternative, since every change is already a reversible `Op`). A command that returns an error is rolled back the same way.
- All writes use `craft-atomic`. A crash mid-save leaves the old file intact.

## 7. Threads

| Thread | Does |
|---|---|
| UI (main) | egui frame, input, command dispatch |
| IO worker | page file reads (PR 1.7), index updates, reindexing |
| Watcher | file system events, debounced and forwarded to the IO worker |
| Control listener (tests only, `--control`) | accepts connections, forwards commands to the UI thread through a channel |

Commands always run on the thread that owns the session (the UI thread in the desktop app). Other threads send requests and wait for replies on a channel.

## 7a. Note tags

`notecraft_markdown::tags` finds inline `#name` tags in paragraph source (grammar: docs/markdown.md section 4.2) and `tag_defs` holds the default gallery and custom tags (`TagSet`). The session keeps the `TagSet`; `tag.apply` and `tag.remove` are formatting edits (`format::toggle_tag`, `format::remove_tags`) so each is one undo step. The canvas takes known tag names out of the paragraph runs (`canvas/tag_view.rs`) and draws icons from `icons/tags.rs`. After each index refresh the engine fills the `tags` table (`tags_index::update_tag_index`) for pages whose content hash changed. Custom tags are saved by the app in `config.toml` (`[tags]`). `TagSet` holds the gallery in order plus the hidden default tags (still known, so tagged text keeps its icon); `edit`, `hide`, `move_tag`, `reset_tag`, and `reset_all` back the commands `tag.edit`, `tag.hide`, `tag.move`, `tag.reset`, and `tag.reset_all`. Ctrl+1 to Ctrl+9 run `tag.apply_nth`, which picks the nth tag of the list at run time. `TagSet::restore(&SavedTags)` and `to_saved_all()` are the settings round trip (differences only).

## 8. Settings and logging

- Settings live in `config.toml`, read and written through `craft-settings`, in the platform settings folder (`%APPDATA%\NoteCraft`, `~/Library/Application Support/NoteCraft`, `$XDG_CONFIG_HOME/notecraft`).
- Page templates the user saves are `.md` files in `templates/` inside the settings folder (docs/markdown.md section 10.3); they are not in `config.toml`.
- Logs follow SCRD section 12: `logs/notecraft.log`, rotated each launch, 16 MiB cap, `RUST_LOG` override, `NOTECRAFT_NO_PREFS=1` disables file logging and settings writes. Note content is never logged. Implemented in `apps/notecraft/src/logging.rs` (PR -1.6); the settings folder is computed there until `craft-settings` arrives in Phase 0.
- Graphics backend: eframe's defaults (Vulkan first, GL as fallback, `WGPU_BACKEND` honored) except on Linux, where `apps/notecraft/src/graphics.rs` lists the Vulkan adapters before eframe starts and selects GL when none is a real GPU (only llvmpipe, or no Vulkan), because Mesa's software Vulkan on X11 trips a winit 0.30 panic (gaps rank 1). An explicit `WGPU_BACKEND` always wins; a probe failure keeps the defaults.

## 9. Quality gates

`cargo xtask ci` (also the CI gate, see `.github/workflows/ci.yml`). All eight gates are implemented (PRs -1.2 to -1.4).

| Step | Tool |
|---|---|
| Format | `cargo fmt --all -- --check` |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` |
| Test | `cargo test --workspace` |
| Text | `cargo xtask text` (ASCII only, AGENTS.md section 2) |
| Assets | `cargo xtask assets` (ATTRIBUTION.md rows) |
| Layers | `cargo xtask layers` |
| WASM | `cargo xtask wasm` (L0 to L5 build for `wasm32-unknown-unknown`) |
| Parity | `cargo xtask parity --check` (checklist summary and build plan hour totals are current) |

Other workflows mirror the related craft apps: `printing.yml` (craft-print on all three OSes), `freebsd.yml` and `windows-arm64.yml` (nightly and on the `release` branch), `packaging-lint.yml`, and `release.yml` (see docs/releasing.md).

## 10. Ink and drawing design

How ink works today (PR 1.10) and how the next ink PRs build on it. The WordCraft survey of 2026-10-15 informed this section: WordCraft is a related craft app with the same patterns, and its Draw tab was read for ideas (no code was copied; if a later PR ports code, it adds an ATTRIBUTION.md row first).

### 10.1 Pipeline

```
egui events -> PointerSample (core, L0) -> StrokeBuilder (canvas, L4: one-euro filter,
  speed-based width when no pressure) -> ink.add_stroke -> InkLayer per page (strokes in
  paint order + GridIndex) -> tessellate (canvas: triangle list + Edge tags) -> egui Mesh
  (ui-egui: color, zoom, AA fringe)
```

Engine crates never see egui. The tessellator returns page-unit positions, indices, and one `Edge` tag per vertex; the egui side picks the color and the screen-space fringe.

### 10.2 Anti-aliased edges

Meshes are drawn with a one-pixel fringe so edges fade instead of stair-stepping, at any zoom and display scale.

- Tessellation (`ink/tessellate.rs`) adds a strip of quads along every outline chain: both ribbon sides, both caps, and, at a sharp turn, only the wedge of the join disc that shows past the ribbon (the rest of the disc lies inside the body and gets no fringe). Each outline vertex is tagged `Edge::Rim { dir, radius }` (outward direction and distance from the centerline) and gets an `Edge::Outer(dir)` twin at the same place. Everything else is `Edge::Inside`.
- The egui side (`canvas/ink.rs`, `append`) moves a rim vertex up to half a device pixel inward (never past the centerline, so lines under one pixel wide do not invert) and an outer vertex half a pixel outward with transparent color. The result is a one-pixel ramp centered on the true edge. Half a device pixel is `0.5 / pixels_per_point` egui points; the page-to-screen map only scales and shifts, so directions carry over unchanged.
- The fringe is built in page units, so cached meshes do not depend on zoom or display scale; only the cap segment count does.
- It is correct for opaque strokes only: the fringe quads overlap the body and must hit the same color. A translucent stroke asks for no fringe (`TessParams::fringe`), and the mesh cache keys on it.

Why not egui's own feathering: epaint feathers filled convex paths and stroked polylines, but a variable-width ribbon with round joins is neither one convex path nor a constant-width polyline, so the stroke would need its outline polygon (a self-overlapping union) first. Tagging the mesh keeps the engine free of egui and the cost to one extra vertex per outline vertex.

### 10.3 Highlighter (PR 1.11)

OneNote's highlighter multiplies over the page. egui has no multiply blend in its painter, and a translucent mesh darkens wherever its own triangles overlap. The plan:

1. Draw highlighter strokes in a pass of their own, behind the text containers and above the paper, so dark text stays dark over the color (the same result as multiply for dark text on a light page). WordCraft also draws its highlighter behind text and its pens in front.
2. Draw each highlighter stroke as an opaque mesh in the color pre-blended with the paper color at the highlighter's alpha (about 0.5), so triangle overlap inside a stroke cannot show and the AA fringe stays valid. The pre-blend uses the theme's paper color at paint time, so it follows dark themes.
3. If overlapping highlighter strokes must darken each other (true multiply), or the highlighter must tint images, an `egui_wgpu` paint callback (`canvas/multiply.rs`, built 2026-10-17) does it: strokes go through a MIN-blend scratch layer and an accumulation layer, which is multiplied into the frame after the page text and images; the opaque pre-blend is the fallback. The stroke type and file format do not change.
4. The stored stroke keeps `tool: "highlighter"`, the picked color, and its width; the blend is a rendering choice (docs/printing.md specifies multiply at 50% opacity for PDF).

As built (PR 1.11): `draw.highlighter { color?, width? }` picks the tool (default yellow, 8 pt; it has its own style, so the pen is untouched, and `draw.color` and `draw.thickness` change whichever of the two is the tool). The canvas captures it like the pen and sends `ink.add_stroke`, which stamps `tool: highlighter`. `canvas/widget.rs` runs three steps each frame: capture, then the highlighter pass (`InkUi::paint_highlights`, after the paper and before the title and text), then the pen pass (`paint_pens`, after the text). The pass blends each stroke's color with `paper::paper_color` (the theme page color under the page's own color) at 0.5, or at the stroke's own alpha when the file stored one, and always asks for the fringe. Known gap: because the mesh is opaque, the rule lines under a highlighter stroke are covered, where true multiply would show them; the paint callback in step 3 fixes that without a format change.

### 10.3a Textured pens and the pencil (feat/textured-pens)

A stroke may carry a `texture` (`notecraft_core::InkTexture`; docs/markdown.md section 3.4). `notecraft_canvas::ink::texture` builds each texture's image procedurally and deterministically (hashes and wrapped value noise) and maps a vertex to image coordinates; `tessellate` records `along` (arc length of the smoothed centerline) and `across` (-1 to 1) for every vertex of `StrokeMesh`. The egui layer (`canvas/textures.rs`, `canvas/ink.rs` `Fill`) uploads an image on first use and appends the mesh with those coordinates, so a textured stroke is one mesh like a plain one. Strokes with the same image share a mesh and a change of image starts a new one, which keeps the paint order. The pencil is a page-pinned grain tile tinted by the stroke color; the other textures are drawn in white. A texture this version does not know is a plain stroke in its color. The stroke in progress continues the image across its cached chunks.

### 10.4 Erasers, lasso, and undo (erasers: PR 1.11; lasso: PR 3.3 design)

- Hit testing is `InkLayer::hit_test` and `topmost_at` over the `GridIndex` (distance from the point to each stroke segment, widened by half the stroke width plus a pointer reach in screen pixels). This is already better than a linear scan; keep it for both erasers.
- Stroke eraser: one drag is one undo step. The first stroke it removes starts a step and later ones join it (WordCraft does this with a `join_next_undo` call; PR 1.8's transactions should take a "merge with the previous step" flag for the same effect).
- Point eraser: remove the points under the eraser circle and split the stroke into the runs that remain, each keeping color, width, and pressure; runs shorter than two points are dropped.
- As built (PR 1.11): one command, `ink.erase { points, radius, mode?, join? }` (undoable), does both erasers; `draw.eraser { mode? }` only picks the tool (`stroke` or `point`, the last one kept). The canvas sends one `ink.erase` per frame of a drag with the path the pointer took (continuing from the last frame's end), and the radius in page units is the reach in screen pixels divided by zoom: 6 px for the stroke eraser (past the stroke edge), and 5, 10, or 20 px for the Small, Medium, and Large point erasers (`draw.eraser { size }`). `notecraft-canvas::ink::erase` samples the path (spacing at most half the radius, at most 512 centers) so a fast drag cannot step over a stroke, then either collects the touched stroke ids (`strokes_touched`, over `InkLayer::hit_test`) or cuts them (`split_stroke`: the circle is solved against each segment with the drawn half width, which varies with pressure, added to the radius, so a graze between points cuts; cut ends sit where the circle meets the outline, runs under two points are dropped, pressure is interpolated). The engine turns that into `DeleteStroke` and `InsertStroke` ops, working from the topmost stroke down so paint-order indexes stay right; a split needed no new op. New runs get fresh ids and sit where the stroke was. The first batch of a drag (`join: false`) is its own undo step; later batches (`join: true`) use `Transaction::merge_into_previous()` only while the step just before is an erase of the same drag (`History::erase_chain`, cleared by any other recorded step, undo, or redo), so a stray join can never swallow an earlier pen stroke. Touching nothing records nothing.
- Lasso (PR 3.3): a stroke is selected when at least 60 percent of its sampled points fall inside the loop polygon (WordCraft's rule, which beats "bounding box inside" and "any point inside" for loose loops); thin long loops are down-sampled to a point cap before testing. Selected ink moves, recolors, and deletes as one undo step each.
- As built (PR 3.3): the selection is session state (`InkState::objects`, `notecraft_engine::selection`), never an undo step, holds strokes, shapes, pictures, files, and containers, and is visible only while the Type or Lasso tool is in use. `notecraft_canvas::select::Region` (a loop or rectangle) picks by the 60 percent rule: a stroke by its sampled points (thinned to 256), a shape by points along its outline, a picture, file, or container by a 7 by 7 grid over its box. The engine knows strokes and shapes; the page layout measures pictures, files, and containers, so the canvas passes their boxes in `boxes` with `select.region`, `select.move`, and `space.insert`, and a flowing object gets a place of its own when moved. Commands: `select.region`, `select.set`, `select.clear`, `select.move`, `select.delete`, `space.insert`, `draw.lasso`, `insert.space` (picks the tool), and `draw.bring_to_front`, `draw.bring_forward`, `draw.send_backward`, `draw.send_to_back`. Every change is one `Transaction` of existing ops (a delete and an insert at the same index moves or recolors a stroke; `Op::EditShape`, `SetObjects`, `SetContainer`, `ReplaceText`), so one undo reverses a mixed selection. Delete removes a picture, file, or container from the page text. `draw.color`, `draw.thickness`, and `shape.set_style` also restyle the selection. Arrange reorders strokes among strokes and shapes among shapes (the `z` list is not written yet). Snapping (`notecraft_canvas::snap`) takes the dragged box, the other boxes, and the rule lines (`Grid::of(RuleLines)`), snaps each axis to the nearest line within 6 screen points, and returns guides; the settings `view.snap_to_grid` (default off) and `view.alignment_guides` (default on) live in `ViewState` and in the app settings `[snap]`; Alt (Command on macOS) disables snapping. Insert Space (`notecraft_canvas::space::plan`) moves objects wholly beyond the line and limits a pull to the empty gap. UI: `canvas/select_ui.rs`.

### 10.5 Ink to Shape (PR 3.2)

As built: `notecraft_canvas::ink::recognize` (L4) is a bounded, dependency-free geometric recognizer written for NoteCraft from the plan's description (no code was taken from another app). A stroke is dropped if its box diagonal is under 48 page units, then resampled to 128 evenly spaced points, so the cost never depends on the point count. Fits, in order: a line (the path stays within 6 percent of the chord, snapped level or plumb within 4 degrees); an arrow or double arrow (the two farthest points are the shaft ends; a straight shaft with a barb on each side of a tip, at one end or both; drawn either way round); an ellipse (the stroke goes once around its center, the RMS of the normalized radius in the ellipse's own frame is under 0.2; turned, nearly round becomes a circle, within 7 degrees of upright becomes upright); and a polygon of at most 8 corners (iterative Ramer-Douglas-Peucker at four tolerances, an overshoot trimmed, crowded corners merged, near-straight corners dropped, each corner put where its two fitted sides meet). A polygon is tried as every preset with that corner count (rectangle by the smallest turned box, diamond, parallelogram, trapezoid; triangle with each apex and right triangle at each right angle; pentagon; hexagon). Every candidate gets a confidence from the RMS distance between the stroke and the real outline (`notecraft_canvas::shape::paths`) and back (the worst 12 percent of the outline left out, for a gap), relative to the stroke's diagonal: 1 at no error, 0 at 7 percent, threshold 0.6. For a closed stroke the better of the ellipse and the polygon wins, because a hexagon is nearly round.

Engine: `draw.ink_to_shape { enabled? }` is the mode (session state, remembered in the app settings as `draw.ink_to_shape`); `ink.to_shape { id?, threshold? }` converts one stroke. `ink.add_stroke` adds the pen stroke as its own undo step and, with the mode on, converts it as the next step (`DeleteStroke` and `EditShape` in one transaction, label "Ink to shape"), so one undo brings the ink back and a second removes it. Highlighter strokes never convert.

Accuracy on synthetic strokes (`ink::recognize::tests::accuracy_table`; drawn either way round from different starting corners, closed with a gap or an overshoot, at three sizes, three rotations; cells are converted to the right shape, left as ink, wrong shape; 48 strokes per cell):

| Drawn | clean | noisy (1.2%) | rough (2.5%) |
|---|---|---|---|
| line | 48 / 0 / 0 | 48 / 0 / 0 | 48 / 0 / 0 |
| arrow | 48 / 0 / 0 | 48 / 0 / 0 | 40 / 8 / 0 |
| double arrow | 48 / 0 / 0 | 48 / 0 / 0 | 39 / 9 / 0 |
| circle | 48 / 0 / 0 | 48 / 0 / 0 | 48 / 0 / 0 |
| ellipse | 48 / 0 / 0 | 48 / 0 / 0 | 48 / 0 / 0 |
| square | 48 / 0 / 0 | 48 / 0 / 0 | 47 / 1 / 0 |
| rectangle | 48 / 0 / 0 | 47 / 1 / 0 | 43 / 5 / 0 |
| turned rectangle | 48 / 0 / 0 | 48 / 0 / 0 | 46 / 2 / 0 |
| triangle | 48 / 0 / 0 | 48 / 0 / 0 | 45 / 3 / 0 |
| right triangle | 48 / 0 / 0 | 48 / 0 / 0 | 47 / 1 / 0 |
| diamond | 48 / 0 / 0 | 48 / 0 / 0 | 48 / 0 / 0 |
| pentagon | 48 / 0 / 0 | 48 / 0 / 0 | 47 / 0 / 1 |
| hexagon | 48 / 0 / 0 | 48 / 0 / 0 | 46 / 0 / 2 |

Overall 1,839 of 1,872 (98.2 percent) are converted to the right shape and 3 to a wrong one; all 27 non-shapes (waves, S curves, open arcs, spirals, zigzags, stars, hearts, scribbles, bowed lines) stay ink. Strokes under the minimum size stay ink (`small_strokes_stay_ink`). Real hands are rougher than the synthetic wobble, so the threshold may need tuning after the hand check.

### 10.6 Other adoptable pieces

| Piece | Design |
|---|---|
| Custom pens (Add Pen) | A pen is `{ kind, color, width }`. The gallery keeps up to 24, saved through `craft-settings`; a hand-edited settings file loses the bad pens and never the rest (lenient deserializer). Built with the Draw tab parity work (the pen list, `draw.tool_add`, the textured pens; `prefs::tests::damaged_pen_entries_are_dropped_or_put_in_range`), so PR 3.1 added nothing here. |
| Ink Replay | Built in PR 3.2. `notecraft_canvas::ink::replay::ReplayPlan` gives each stroke (in paint order, which is drawing order) a start and a duration: its length at 400 units per second, at least 0.1 and at most 6 seconds, with 0.25 seconds between strokes; `visible(layer, time)` returns the strokes begun, each cut to the part drawn (`partial`). The engine keeps the replay (`InkState::replay`: page, plan, time, playing) as view state, never saved or undone; `draw.ink_replay { enabled? }` starts it (an error toast for a page with no ink) and `replay.play`, `replay.pause`, `replay.rewind`, `replay.skip_back`, `replay.skip_forward`, `replay.seek { time }`, `replay.advance { seconds }`, `replay.close` drive it. The shell passes each frame's time (at most 0.1 s) to `Session::replay_advance`; the canvas paints `Session::replay_strokes()` instead of the page ink, ignores the pen, eraser, shape tool, and ruler while it runs, and `replay_bar.rs` draws the transport bar (Esc closes). Leaving the page ends the replay. Needs no format change. |
| Caps | WordCraft caps a stroke at 5,000 points and a page at 2,000 strokes. NoteCraft keeps 20,000 points and 100,000 strokes (docs/markdown.md section 9) and simplifies with Ramer-Douglas-Peucker on import. |
| Live preview | WordCraft paints the live stroke as a constant-width polyline and the committed one later in a different path. NoteCraft paints both with the same tessellator, so a stroke does not change look on pen-up. |

### 10.7 Shapes and the ruler (PR 3.1)

- Model (L0): `notecraft_core::Shape` is a box (`x`, `y`, `w`, `h`), a rotation in degrees about the box center, an outline color and width, and an optional fill; `ShapeKind` has the 16 presets. `Shape::bounded` forces every number into range, so anything read from a file or a command is safe. The file form is the `shapes` list of the canvas block (docs/markdown.md section 3.4); `notecraft-storage` reads it leniently and writes it with a minimal diff (`write_canvas_full`).
- Geometry (L4, `notecraft_canvas::shape`): each preset is built in the box frame (origin at the center, axes unturned) as polylines with curves flattened (an ellipse is 64 segments, a corner of a rounded rectangle 8, the cloud 96 points), then turned and moved onto the page. The UI paints these exact points and the tests measure them. Fills are triangulated by ear clipping (bounded, at most 4,096 points). Hit testing is in the box frame: within half the outline width plus a reach of the outline, inside an arrow head, or inside a filled shape; an outline-only shape is not hit from its empty inside, as in OneNote. Handles: eight resize handles and a rotate knob for a box shape, two end point handles and a knob for a line. `resized` keeps the opposite corner fixed on the page (also for a turned shape), flips when the pointer crosses it, and with Shift keeps the proportions (a line snaps to 45 degrees); `rotation_for` gives the turn for the knob (Shift: multiples of 15 degrees); `constrained_corner` makes a Shift drag square, circular, or 45 degrees. A line has no rotation of its own: turning or dragging it moves its end points and leaves `rot` at 0.
- Engine (L5): shapes are kept per page in `InkState` beside the strokes (`ShapeLayer`, an ordered list with a bound of 10,000). One reversible op, `Op::EditShape { page, index, before, after }`, covers insert (`before` empty), delete (`after` empty), and change in place; each command is one undo step and marks the page unsaved. The canvas previews a drag and sends the command on release, so a drag is one step. Commands: `draw.shape { kind }` (the shape tool), `shape.insert`, `shape.move`, `shape.resize`, `shape.rotate`, `shape.delete`, `shape.set_style` (with no shape selected it sets what new shapes get: Shape Fill, Shape Outline, Shape Weight), `shape.select` (the selection is session state, not an undo step; selecting ends text editing), and `edit.delete` removes the selected shape before it touches text. A new shape takes its outline color and width from the current pen and its fill from the defaults. A `.md` page with a shape is promoted to `.notecraft` by the one save path.
- UI (L6): `ribbon/shapes.rs` draws the gallery under Draw > Shapes (16 cells drawn with the canvas geometry, then Shape Fill, Shape Outline, and Shape Weight submenus that reuse the color menus); `canvas/shape_ui.rs` paints shapes and handles and turns pointer input into commands. After one shape is drawn the tool goes back to selecting with the new shape selected.
- Ruler: `notecraft_canvas::ruler::Ruler` is a rectangle (center, angle, length 756 units = 20 cm, 72 thick) kept in the session (`InkState::ruler`, command `draw.ruler { enabled?, x?, y?, angle?, length? }`). It is never saved. The overlay (`canvas/ruler_ui.rs`) draws centimeter and millimeter ticks, moves when its body is dragged, and turns with the mouse wheel over it (1 degree per notch) and with a two-finger twist (egui's `rotation_delta`, from multi-touch or a trackpad gesture). `ink.add_stroke` takes an optional `snap` (page units; the canvas sends 14 screen pixels): while the ruler is shown, a stroke whose first point is within that reach of a long edge is replaced by the straight line along that edge from where the pen went down to where it came up, kept within the ruler's length. The stroke in progress is previewed the same way. A press on the ruler body moves the ruler instead of starting a stroke.

### 10.8 Touch and palm rejection (PR 3.10)

- Recognizer (L0, `notecraft_core::touch`): `GestureRecognizer` takes `TouchEvent`s (id, phase, position in screen points, time, optional force and contact radius, and a `claimed` flag for a finger the front end treats as a pointer) and returns `Gesture`s. A lone finger that moves past 8 points is a pan when `set_one_finger_pans(true)` (Draw with Touch off); a short still touch is a tap; two fingers report the midpoint pan, the pinch factor about the midpoint, and the twist, each as a per-event delta, so the output is the same for the same events. With `set_twist_wanted(true)` (the ruler is under the fingers) the gesture is held until it locks to a twist (then only the twist) or to pan and zoom. More than two fingers are tracked but only the first two steer. There is no clock and no UI type, so the tests are event lists.
- Palm rejection (L0): `PalmGuard` knows the pen is down (or in range, if a platform ever says so) and when it last lifted; `blocks(time)` is true while down and for `PALM_GRACE_SECS` (0.5) after. `TouchInput` joins the guard and the recognizer: a pen event (a touch with a force) feeds the guard and drops the fingers already down; a finger that lands while the guard blocks, or with a contact radius over `PALM_RADIUS` (30 points), is `Rejected` for its whole life and never reaches the recognizer.
- What the platforms report (winit 0.30, egui 0.36): touch events with id, phase, position, and an optional force on every OS that has touch; a force only from Windows pen and touch; no contact size; no hover range (a hovering Windows pen is a mouse move; macOS and Linux deliver no pen events as such). So only pen down plus the grace period is live today.
- Setting and command: `draw.touch { enabled? }` flips `InkState::draw_with_touch` (a setting, not an undo step); the app saves it as `[draw] draw_with_touch` through craft-settings and restores it at launch. Default off.
- Canvas (L6, `canvas/touch_ui.rs`): once per frame, before the page is laid out, `TouchUi::begin_frame` feeds the frame's `Event::Touch`s (only touches that landed inside the canvas) and applies `Pan` (`Viewport::pan_by`) and `Zoom` (`zoom_gesture`, which sends `view.zoom`). It returns one `EventRole` per touch event; `ink::pointer_events` uses them through a `TouchGate`: a finger draws only with Draw with Touch on, not as a palm, and not as one of two fingers (a second finger or a pen landing cancels the finger's stroke). While a gesture or a palm is down (`busy()`), text selection, shape drawing, and the rubber band are skipped. A finger that lands on the ruler body is claimed (it drags the ruler), and two fingers on it send their twist to `ruler_ui::interact`. egui's multi-touch zoom and rotation are not used, or they would apply twice; the trackpad events are.
- Known limit: egui emulates a mouse from the first touch before the canvas reads events, so a rejected palm that taps can still click the text under it.

## 11. Text editing design (PR 1.5)

- The page source text is the document. The caret and selection (`TextCursor`, byte offsets on character boundaries) live in the session, so typing, selecting, and clicking are all commands: `text.set_caret`, `text.move`, `text.insert`, `text.delete`, `text.enter`, `text.tab`, `edit.cut`, `edit.copy`, `edit.paste`, `edit.paste_text_only`, `edit.select_all`, `edit.delete`, and `container.new`, `container.move`, `container.resize`. The command handlers are in `notecraft-engine` (`cmd/text.rs`); the pure text logic (clusters, words, lines, Enter and Tab rules, the raw region) is in `notecraft-canvas::text`; egui only maps events to commands (`canvas/keymap.rs`, `canvas/editing.rs`).
- Every edit is one splice through `Session::edit_page_text`, or a `Transaction` when it also changes a container (new, remove empty, move, resize). That gives one undo path, word-sized typing steps, the dirty flag for auto-save (`Session::is_page_dirty`, `dirty_pages`, `mark_page_saved`), and a splice on the original bytes, so saving touches only what changed. A replacement of a whole block is not needed: a splice is smaller than the block spans of PR 1.4.
- Live rendering: the lines of the caret or selection, grown to whole blocks, are laid out as raw markdown; every other block stays styled. A click on a styled block lays the block out raw off screen to find the offset (`flow::probe`), so the caret lands where the click was.
- IME: the composition (`Ime::Preedit`) is kept in the canvas state, drawn underlined at the caret inside the raw galley, and never written to the page. `Ime::Commit` is one `text.insert`. The IME candidate window is placed from the caret rectangle.
- Guards: the caret never sits in the frontmatter or on a container marker line; an edit that would cut a marker in half or leave one off the start of a line is refused. A page with a read-only `PageNotice` or a disk page that was never read is not editable.
- Containers are marker lines (docs/markdown.md section 3.3) appended to the page; geometry is kept in the session (`SetContainer` op) until PR 1.9 stores it in the canvas block. A container the caret leaves with no text is removed, as in OneNote.

## 12. Equations (PR 2.7)

Equations are stored as LaTeX math in the page text (`$...$` inline, `$$...$$` display; docs/markdown.md section 3.2) and typeset on the canvas. The page file never holds anything but the source.

### 12.1 Renderer choice

NoteCraft needs more than a LaTeX parser: it needs glyph placement (fractions, radicals, scripts, large operators, delimiters, matrices) from a math font, in pure Rust, buildable for `wasm32`, under a license compatible with MIT OR Apache-2.0. Evaluated on 2026-10-24 from the published crates:

| Candidate | License | What it does | Verdict |
|---|---|---|---|
| `latex-rust` 2.1.1 | MIT OR Apache-2.0 | LaTeX math to AST, TeX-style box layout using the OpenType MATH table, SVG output; embeds STIX Two Math (SIL OFL). Only required dependency is `ttf-parser` (itself `forbid(unsafe_code)`, MIT OR Apache-2.0). Parser nesting depth is a parameter (default 32). Unsupported input is an `Err`, never a fake render. MSRV 1.76. | Chosen. |
| `latex-rust` 3.0.1 | MIT OR Apache-2.0 | Same project, newer. Requires Rust 1.99 (the workspace MSRV is 1.95) and swaps `ttf-parser` for `skrifa`. | Not chosen; revisit when the workspace MSRV passes 1.99. 2.1.1 is pinned exactly. |
| `mathtex` 0.0.3 (with `mathtex-engine`, `-font`, `-ir`, `-svg`) | MIT OR Apache-2.0 | A XeTeX engine port with baked formats and a renderer-neutral IR. | Not chosen: four more crates plus generated engine data and `miniz_oxide`, and a much larger surface than a note-taking app needs for `$...$`. |
| `pulldown-latex`, `latex2mathml`, `math-core`, `tex2math` | MIT | LaTeX to MathML. | Not chosen: they stop at MathML, so NoteCraft would still have to write the layout. |
| Write our own bounded layout | n/a | Fractions, scripts, and radicals only. | Not needed: a crate fits. |

Costs, accepted: the crate embeds STIX Two Math (about 1.7 MiB in the binary; ATTRIBUTION.md has a row); `ttf-parser` 0.25 carries an informational "unmaintained" advisory (RUSTSEC-2026-0192) and the crate keeps it on purpose; the layout uses exact rational arithmetic, so a hostile formula can be slow, which is why the canvas typesets on a helper thread with a time limit (12.2). The crate also bundles a dvips color-name table (LaTeX Project Public License data, recorded in its NOTICE); NoteCraft does not expose it separately.

### 12.2 How it fits the layers

- `notecraft-markdown::math` (L3) owns the limits (4 KiB per formula, nesting depth 32), `typeset` (formula to an SVG of paths and rectangles plus width, height, and depth in ems), and `wrap`. The parser turns comrak's dollar math into a `Run` with `math` set to `Inline` or `Display`; the run text is the LaTeX without the dollar signs, so the canonical writer reproduces the source. A formula over a limit stays a plain-text run including its dollar signs. The canonical writer escapes a literal `$` in text.
- `notecraft-canvas::math` (L4) rasterizes a typeset formula with `resvg` into a small RGBA bitmap on a helper thread with a time limit and a pixel cap, the same way SVG pictures are drawn. Typesetting failures and timeouts are results, not errors.
- `notecraft-engine` (L5): `insert.equation` (Alt+=) inserts `$...$` at the caret, or wraps the selection, and selects the placeholder so the next keystroke replaces it. Everything else is ordinary text editing.
- `notecraft-ui-egui` (L6): the flow layout draws inline formulas inside text (a zero-width placeholder character reserves the room in the line) and display formulas centered on their own line, as textures cached per page. The block holding the caret is shown as raw markdown like every other block, which is how the source appears while editing. A formula that fails to typeset is shown as its source. While the caret is inside a formula, `notecraft_markdown::math::formula_at` names it (it parses only the paragraph around the caret) and the layout draws a live preview card below the source block: the formula typeset through the same bounded path, held in a one-entry cache keyed by the exact source (so typing never grows the page cache), or the reason it cannot be typeset.

## 13. PDF export (PR 3.6)

`notecraft-engine::export` (L5) turns pages into PDF bytes with no window and no UI crate. It is one plain function, `export_pdf(&PdfInput) -> Result<PdfOutput, PdfError>`, so File > Export, printing (PR 3.7), and `notecraft-cli render` (PR 3.14) all call the same code. docs/printing.md has the pagination rules and the table of what each object becomes in the PDF.

### 13.1 Writer choice

Evaluated on 2026-11-07 from the published crates and by building each for `wasm32-unknown-unknown`:

| Candidate | License | What it is | Verdict |
|---|---|---|---|
| `krilla` 0.8.2 | MIT OR Apache-2.0 | A content-stream writer on `pdf-writer`: you place glyphs and paths, it embeds font subsets (with a `ToUnicode` map, so text stays selectable), writes blend modes, opacity, clip paths, images, and link annotations with URI or in-document destinations. Needs Rust 1.92. Pure Rust; its dependencies are `pdf-writer`, `subsetter`, `skrifa`, `flate2` (miniz_oxide), `tiny-skia-path`, and a few small crates. `cargo check -p notecraft-engine --target wasm32-unknown-unknown` passes with it. | Chosen. |
| `printpdf` 0.12.8 | MIT | A document model (a list of operations per page) with its own text shaping and layout helpers; subsets fonts through `allsorts`. Also builds for `wasm32` (checked), with a larger dependency tree (about 100 crates, `js-sys` and `wasm-bindgen` on wasm). | Not chosen: NoteCraft already breaks lines and places every glyph itself (it must match the canvas), so a layout layer on top is unused weight, and krilla's lower level maps directly onto the display list. |
| `pdf-writer` alone, `lopdf` | MIT OR Apache-2.0 / MIT | Object-level writers. | Not chosen: no font subsetting or `ToUnicode` generation, which would have to be written and tested here. |

Choices inside krilla: default features are off (`simple-text` is a shaper the engine does not use); `raster-images` is on because the image API sits behind it (the engine decodes pictures itself and passes RGBA pixels, so the PNG, JPEG, GIF, and WebP decoders it pulls in are not used). Every new crate is MIT, Apache-2.0, or both (ATTRIBUTION.md lists the ones that need a note). There is no deny configuration in the repo; the licenses were checked by hand against crates.io. Nothing is gated out of wasm: the export module builds for `wasm32` like the rest of L5, and only the OS font lookup (`PdfFonts::system`) and the `file.export_pdf` file write are native in practice (they use `std::fs` and `fc-match`, which fail at run time, not build time, in a browser).

`krilla` can panic on input it was not given correctly (for example a link to a page that does not exist), so `export_pdf` checks its inputs and also runs inside `catch_unwind`, returning `PdfError::Write` instead.

### 13.2 Pipeline

```text
PdfPage (plain data)  ->  layout  ->  Laid (display list, page units)  ->  paginate  ->  write (krilla)  ->  bytes
```

- `layout` (`export/layout.rs`, `export/text.rs`) follows the egui front end's flow layout rule for rule: the same margins, sizes, and spacing (title area, 11 pt body, heading scales, 24-unit list indent, table cells, code blocks, quote bars, rules), the same container placement (placed containers at their position, the rest stacked in the flow), pictures and file attachments in flow or at their placed position, equations as 288-dpi bitmaps from `notecraft_canvas::math`, and note tags through the same `notecraft_markdown` tag model (`export/tags.rs` keeps a copy of the canvas's `apply` and draws simpler icons). The front end's text is laid out by egui, which the engine cannot use, so the engine breaks lines itself: words measured with skrifa advance widths, greedy wrapping, no kerning or shaping. Whatever cannot be drawn (a picture that fails, an equation that is not valid) is a labeled box or the source text, never an error.
- `fonts` takes font bytes from the caller (`PdfFonts`): the OS UI font with its bold face (`PdfFonts::system`, the same fontconfig, Segoe UI, and macOS lookups the canvas uses), or the fonts egui ships, Ubuntu-Light and Hack (`PdfFonts::builtin`, from the `epaint_default_fonts` crate; the app already carries them through egui). A style with no face of its own is faked: bold with a thin stroke, italic with a shear, still real text. Characters missing from a font fall to the next font.
- `paginate` computes the bounds, the scale, and the tile cuts (docs/printing.md section 3). `write` draws each tile as a PDF page with one transform and a clip, so images and ink that straddle a cut appear on both pages while a line of text appears on exactly one.
- Ink (`export/ink.rs`) reuses the canvas's stroke tessellation (`notecraft_canvas::ink::tessellate`) so a stroke is the same variable-width shape as on screen, written as one filled path with every triangle wound the same way. The highlighter is that path under a Multiply blend mode at 50 percent (or the stroke's own alpha). Textured pens print as a plain stroke in the texture's swatch color.
- Shapes (`export/shapes.rs`): each shape is the canvas's own geometry (`notecraft_canvas::shape::paths` and `fill_area`, already turned by the shape's rotation), written as vector paths with the outline width and color, the fill, and arrow heads filled with the outline color. They are drawn after the text and before the ink, in the shape list's paint order, as on the canvas. A golden test reads the page content stream back and checks colors, order, and the first rotated corner.

### 13.3 From the session

`Session::pdf_job(PdfScope::Page | Section)` builds the pages (the page open in the session as it is now, other pages of the section read from disk), the link index for page links, and the picture resolver. `file.export_pdf { scope, path, paper?, orientation?, include_title?, paper_lines?, page_color? }` runs it and writes the file with `craft-atomic`. The shell asks the OS save dialog through `FilePicker::save_pdf` when the command arrives without a path.

### 13.4 Tests

The engine tests read the PDF back with `lopdf` (a dev-dependency only) and check text extraction, page counts, cut points (no line is on two pages and every cut falls in a gap), link annotations (URI and in-document destinations, including the page a link lands on), embedded images, the Multiply blend mode, paper size and orientation, and hostile input. The `file.export_pdf` command has its own tests, and the UI has kittest tests for the Export page. A rasterized comparison is not part of the tests: there is no pure-Rust PDF rasterizer practical to add as a dev-dependency; the maintainer checks the look by hand (docs/printing.md section 7).

### 13.5 Printing (PR 3.7)

`file.print` builds the same PDF as `file.export_pdf` (`Session::pdf_job_pages` for a range of section pages) and either writes it (`path`) or queues a `PrintJob` in the session outbox; the shell gives the job to a `PrintHost`, which the desktop app implements with `craft-print` on a worker thread (`apps/notecraft/src/printing.rs`). The print dialog (`notecraft-ui-egui/src/print_dialog.rs`) uses `craft_ui::printing::State` for the printer controls. `export::preview_sheets` returns the first sheets as drawing operations from the same plan as the writer (`export::plan`), which the dialog paints; the PDF is not read back. New dependency: `craft-print` (MIT OR Apache-2.0, craft-libs rev 457a0788) with `craft-winprint-gdi` (BSD-3-Clause) everywhere and `winprint` (BSD-3-Clause) on Windows. Tests: `cmd/print.rs` (arguments, ranges, queue, print to file), `export/tests.rs` (preview), `print_tests.rs` (dialog, fake host), and `printing.rs` in the app (job mapping, craft-print preview of the command, real print to file on every OS).

## 14. Tables and spell check (PR 3.4)

### 14.1 Table editing

A table is page text (docs/markdown.md section 3.2). While the caret is in it the canvas shows the pipe text, like every block under the caret, so typing already edits a cell and the cell keeps its inline markdown. `notecraft_markdown::table` (L3) finds the cells of a top-level table by byte range (`locate`, `TableText::cell_at`), and `Model` holds the cells as the markdown the user wrote: insert or delete rows and columns, alignment, the header toggle, and `render`, which writes the table with every column padded to a common width. Only a table that a command rewrites is padded; every other table keeps its bytes, and a rewrite splices only the part that changed (common start and end are kept).

`notecraft-engine` (L5, `cmd/table.rs`) has the commands: `insert.table`, `table.insert_above`, `table.insert_below`, `table.insert_left`, `table.insert_right`, `table.delete_rows`, `table.delete_columns`, `table.delete`, `table.select_cell`, `table.select_row`, `table.select_column`, `table.select`, `table.header_row`, and `table.align`. Each rewrite is one `edit_page_text` splice, so one undo step. A selection from one cell to another counts as the block of rows and columns between them. Tab and Shift+Tab (`text.tab`) go to the next and previous cell and select its text; Tab in the last cell adds a row. A GFM cell is one line, so Enter (`text.enter`, also with Shift) cannot break a line inside a cell: it goes to the same column of the next row, and adds a row after the last one. GFM needs a header row: a header with no text is not drawn, so a new table looks as it does in OneNote (no header), and Header Row on makes the first row the header (bold), off moves it down. Insert Above on a header with text adds the row below it. Deleting the header row clears it instead of promoting the next row. Tables inside a quote or list, and a table inside a table, are left to the plain text editor. Limits: 64 columns, 1000 rows.

`notecraft-ui-egui`: the Insert > Table grid (10 by 8) and the Insert Table dialog (`insert_table.rs`, 64 columns and 200 rows at most) run `insert.table { rows, columns }`; the Table Layout tab (`ribbon/spec.rs`, `CONTEXT_TABS`) is drawn after Help while the caret is in a table (the canvas publishes it each frame) and the ribbon returns to Home when it goes. Its icons are drawn in code (`icons/table.rs`).

### 14.2 Spell check approach

Decision: a pure-Rust checker with a bundled English (US) word list. The Windows spell checking API needs `unsafe` bindings, which are forbidden, and the macOS and Linux checkers (NSSpellChecker, Enchant, Hunspell) need platform crates and could not run in the browser build. A pure-Rust checker behaves the same everywhere and builds for `wasm32`.

- Word list: SCOWL (Spell Checker Oriented Word Lists, Kevin Atkinson), sizes 10 to 70, English and American, read from the `wordlist-english` 1.2.1 npm package (MIT). `assets/dictionaries/en_US/words.txt`: 111,372 lowercase words, 1.09 MB, most common first (the order ranks suggestions), included in the binary. License: the SCOWL license, a permissive notice license with no copyleft (parts public domain, Ispell BSD-style, a Princeton WordNet notice); the notice is kept in `SCOWL-Copyright.txt` and must travel with binary releases. ATTRIBUTION.md has the row. No new Rust dependency.
- `notecraft_markdown::spell` (L3): `Speller` (word list, user words, ignored words; `is_correct`, `suggestions`), `scan_text` and `scan_markdown` (the checkable words; markdown source skips code spans and blocks, links and images, page links, HTML and comments, equations, tags, URLs and addresses), and `word_at` for the menu. Suggestions are edits one or two letters away (a swapped pair costs least), a split into two words, and user words, ranked by cost then commonness. Words with digits, underscores, or non-ASCII letters, one-letter words, all-capital and mixed-case words, and capitalized words that do not start a sentence (probably names) are never flagged.
- `notecraft-engine` (L5): `Session::spelling_enabled`, `speller`, `misspelling_at`; commands `review.spelling` (F7, flips the setting), `spell.ignore`, `spell.add`, and `spell.replace` (one undo step).
- `notecraft-ui-egui` (L6, `canvas/spell_ui.rs`): only the text on screen is checked; results are cached by text (4096 entries, cleared when the dictionary changes) and at most 48 new pieces are checked per frame. Styled text is checked from the laid-out pieces with their code, link, and equation runs skipped; the raw block under the caret is checked from its source, except the word the caret is in. A red wavy line marks a word. Right click opens a menu with up to five suggestions, Ignore All (this session), and Add to Dictionary. The word list builds on first use (about 15 ms in a release build).
- Settings: `[spelling] enabled` in `config.toml` (default on); the user dictionary is `user-dictionary.txt` in the settings folder, one word per line, written when Add to Dictionary changes it (up to 10,000 words).

## 15. HTML export, notebook zip, and file printouts (PR 3.8)

### 15.1 HTML export

`notecraft-engine::export::export_html(&HtmlInput) -> Result<HtmlOutput, HtmlError>` returns one self-contained HTML string for pages built the same way as the PDF's (`Session::pdf_job`, the page open in the session as it is now, other pages read from disk). `file.export_html { scope, path, include_title?, page_style? }` writes it with `craft-atomic`; the CLI will call the same function.

- Self-contained and inert: the CSS is inline, there is no script, no `<link>`, no web font, and every `src` is a `data:` URI. Raw HTML in a page is shown as text. Only `http`, `https`, and `mailto` links become `href`s.
- Text: the markdown model (`notecraft_markdown::parse`, containers, alignment comments) is walked block by block: headings (page headings are `h2` to `h6`, the page title is the one `h1`), paragraphs, lists and task lists (a disabled checkbox), tables with column alignment, code, quotes, rules; runs carry bold, italic, strike, underline, code, sub and super script, text color, highlight, font size and family (the name is filtered to letters, digits, space, `-`, `_`).
- Page style: the page color and the rule lines, grid, or dots become CSS backgrounds (and a margin line); a dark page color switches the text color. Off with `page_style: false`.
- Layout: containers and pictures or files with a place of their own are absolutely positioned on a page-sized canvas, the rest flows in a column at the container's width.
- Pictures are the original PNG, JPEG, WebP, or SVG bytes as `data:` URIs (file type sniffed from the bytes, at most 16 MiB each), with the width the user chose. A missing or web picture is a labeled box. File attachments are an icon and name; the file is not embedded.
- Equations are PNGs (`notecraft_canvas::math`, 3 pixels per unit) with the LaTeX source as alt text; a formula that does not typeset stays as code. Note tag icons are inline SVG made from the same display items as the PDF's tag icons. Shapes are the PDF's shape paths as SVG paths. Ink is one SVG overlay: each stroke is its centerline with a round pen; a stroke whose pressure varies is split into pieces of six points, each at its own mean width, which keeps the file small (the PDF writes the canvas mesh). The highlighter uses `mix-blend-mode: multiply`.
- Links: `[[page]]` links to a page of the same export become `#page-N` anchors; a section export has a contents list. Links to pages outside the export stay plain text.
- Bounded: the whole file is capped at 64 MiB (`HtmlOptions::max_bytes`). Pictures that would pass the cap become a labeled box and are counted in `pictures_left_out`; if page text alone passes it the export stops, `truncated` is set, and the file ends with a note. The File tab toast says so.

### 15.2 Notebook zip

`export::zip_notebook(root, dest)` writes the folder as it is on disk to `dest` (atomically, streamed through `craft_atomic::atomic_write_with`), under one top-level folder named after the notebook folder. Left out: `.notecraft/index.sqlite` and its `-wal`, `-shm`, and `-journal` files, symbolic links (never followed), and unreadable files (reported in `skipped`). Bounds: 200,000 entries, 8 GiB of content, 64 levels. Already-compressed types (png, jpg, webp, pdf, zip, and so on) are stored, the rest deflated. The shell saves the open pages first (`io.flush`) so the zip holds what is on screen.

`zip` 9.5.0 (MIT) with `default-features = false, features = ["deflate-flate2"]`: pure Rust deflate through `flate2` and `miniz_oxide`, which krilla already brings. No AES, bzip2, zstd, xz, or time crates. It builds for `wasm32`, so nothing is gated out (the file walk uses `std::fs`, which fails at run time in a browser).

### 15.3 PDF rasterizer for File Printout

Evaluated on 2026-11-10 from crates.io and by building for `wasm32-unknown-unknown`:

| Candidate | License | What it is | Verdict |
|---|---|---|---|
| `hayro` 0.9.0 | Apache-2.0 OR MIT | A CPU PDF rasterizer in pure Rust (`forbid(unsafe_code)`), the most complete one available: fonts (embedded, standard 14, CID), images (JPEG, JPEG 2000, JBIG2, CCITT), shadings, patterns, soft masks. Known gaps: encrypted files, some blend modes and knockout groups. Needs Rust 1.92. Dependencies (`vello_cpu`, `kurbo`, `fearless_simd`, `pic-scale`, `skrifa`, and the `hayro-*` parsers) are MIT, Apache-2.0, BSD-3-Clause, or a mix of those. `cargo check -p notecraft-engine --target wasm32-unknown-unknown` passes with it. | Chosen. |
| `pdfium-render`, `mupdf` | Apache-2.0 / BSD (pdfium); AGPL (mupdf) | Bindings to C or C++ libraries. | Not chosen: not pure Rust, a native binary per OS, no wasm, and mupdf's license does not fit. |
| `pdf-render` 1.3.0 and others | | Newer, small rasterizers. | Not chosen: far less coverage than hayro on real files. |

Feature `embed-fonts` is on: hayro then bundles the 14 standard PDF fonts (Foxit fonts from PDFium, BSD-3-Clause, about 300 KB) so a PDF that does not embed Helvetica, Times, or Courier still draws text; ATTRIBUTION.md has the row. `embed-cmaps` (CJK code maps) is off. The rasterizer runs inside `catch_unwind` and the input is bounded (64 MB file, 50 pages, at most 2,000 pixels on a side; 144 dpi up to that).

`Session::insert_file_printout(path, at)` (command `insert.file_printout { path, x?, y? }`) copies the PDF into `attachments/`, stores each page as `<name> page <n>.png`, and appends one file paragraph and one picture paragraph per page (with a width comment, at most 760 units wide) as a single undo step. With a point the icon and the pages also get places of their own, stacked downward with a gap of 12 units; without one they flow with the text. Undo takes the text and the places out; the files stay in `attachments/`. Pages past 50 are left out and the result's `total_pages` says how many the PDF has. AT-06 stays P: the pages are pictures of the PDF, not live, and encrypted PDFs are refused.

## 16. Localization (PR 3.11)

- Table: `locales/en-US.ftl`, Fluent syntax, one file at the repository root (exempt from the plain-ASCII check). Ids are stable, kebab-case, and grouped by area (`ribbon-home-paste`, `bar-conflict`, `toast-export-pdf-done`, `print-sheet-of`). A count or a name is a Fluent variable, and plural forms are selectors, so no code joins translated pieces.
- Code: `notecraft-i18n` (L0, so the storage, engine, and UI crates all use it) embeds the table with `include_str!` and builds one `fluent-bundle` bundle. `t("id")` and `t_args("id", &[("count", 3.into())])` return a `String`; a missing id returns the id itself and logs once, so lookup never panics. The UI imports them as `tr` and `tr_args` (`crates/notecraft-ui-egui/src/i18n.rs`), because many UI functions have a local named `t` for the theme tokens.
- craft-libs: the pinned commit has no localization crate (its README leaves localization to each app), so NoteCraft uses `fluent-bundle` and `unic-langid` directly (Apache-2.0 OR MIT, pure Rust, build for wasm32). The ribbon data in `ribbon/spec.rs` holds message ids, not text: `Button::text`, `Item::text`, `Group::title`, and `Tab::title` look them up when they draw; a font, theme, or number item is built with `Item::literal` and shows as written.
- Engine text: the engine builds user-visible sentences (page notices, rename link toasts, print range errors, edit errors) with `notecraft_i18n::t` at the moment it creates them, in the locale of the process. It does not depend on egui. `CommandSpec` labels and descriptions stay as English metadata for the command line and the control channel; the UI shows the table's `cmd-<command id>-label` and `-desc` instead, and a test keeps the two equal. Engine enums that the command line prints (`SearchScope::label` and similar) keep their English labels, and the UI maps them with `i18n::label_text` to `<prefix>-<slug>` messages.
- Locale choice: the process locale is read once from `NOTECRAFT_LOCALE` (hidden; there is no setting). `en-XA` selects the pseudo-locale, anything else en-US. Tests use `with_locale(Locale::Pseudo, || ...)`, which only affects the calling thread.
- Pseudo-locale: built at run time from the en-US result (accented look-alike letters, about 35 percent more text, wrapped in brackets, newlines kept), so every string in the table, including ones with variables, is covered without a second file. `pseudo_tests.rs` renders each ribbon tab at 1280 points and reports labels that end past the window edge or overlap.
- Tests: the scan in `notecraft-i18n` (ids used in code exist in the table, ids in the table are used in code, the table parses without duplicates); `every_command_has_table_text_equal_to_its_spec`; `every_ribbon_label_is_in_the_string_table`; `engine_enum_labels_are_in_the_table`; the pseudo-locale layout test.
- Not yet localized: command argument error reasons (they are the control protocol's text), undo step labels (not shown anywhere yet), the built-in template names and categories, picture decode errors from the canvas crate, the About page's Copy text, and the PDF and HTML export content. Right-to-left layout and the first translations are Phase 4.

## 17. Performance (PR 3.12)

The targets are in SCRD section 11: cold start under 2 s, the sidebar under 500 ms at 1,000 pages, 60 FPS with 500 objects at 100% zoom, under 200 MB of memory in a typical session, and an installer under 50 MB (Windows MSI). The build machine for this work has no GPU, no display, and one OS, so only the parts of each target that run headless are measured here; the rest are listed under "Not measured yet", with the steps to measure them on a real laptop per OS.

### 17.1 Benches and tools

| What | Where | Run with |
|---|---|---|
| Sidebar: cold index build, warm refresh, open and list (storage level) | `crates/notecraft-storage/benches/sidebar.rs` | `cargo bench -p notecraft-storage` |
| `open_folder_for_navigation`, the full index passes, search, PDF export of a long page | `crates/notecraft-engine/benches/engine.rs` | `cargo bench -p notecraft-engine` |
| Ink tessellation (500 strokes; 250 strokes plus 250 shapes), ink layer build, view query, hit testing | `crates/notecraft-canvas/benches/canvas.rs` | `cargo bench -p notecraft-canvas` |
| One canvas frame without a GPU: ink painting and tessellation, flow layout and painting of 500 containers, markdown parse | `crates/notecraft-ui-egui/benches/canvas_frame.rs` (probes in `canvas/perf.rs`, hidden from the docs) | `cargo bench -p notecraft-ui-egui` |
| Open a generated 1,000-page notebook in a fresh process and report the time and peak memory | `crates/notecraft-engine/examples/perf_open.rs` | see below |
| Start-up and frame timing in the real app | `notecraft --perf-log` (`apps/notecraft/src/perf.rs`) | section 17.4 |

criterion is a dev-dependency of the four crates (MIT OR Apache-2.0, native only, so the wasm32 build never sees it). The notebook generator is `crates/notecraft-engine/benches/support/mod.rs` (20 sections of 50 pages, each about 2 KiB of markdown with headings, a list, a table, a code block, a link, and bold text); the example uses it through a `#[path]` module. Nothing here is shipped: benches and examples are built only by `cargo bench` and `cargo test`.

`perf_open`: `cargo run --release -p notecraft-engine --example perf_open -- generate <folder>` writes and indexes the notebook; `... -- open <folder>` runs `file.open_notebook` in a fresh process and prints the open time and, on Linux, the peak resident memory (`VmHWM`).

The frame bench is a floor for the frame time, not the frame time: it runs the canvas work of one frame in an egui context (layout, painting into shapes, and `Context::tessellate`, which turns shapes into the vertices the renderer uploads), and leaves out the GPU, the ribbon and panes, and window system work.

### 17.2 Numbers (2026-11-10)

Machine: 4-core Intel Xeon at 2.1 GHz (a cloud container), 16 GB RAM, Linux 6.18, no GPU, rustc 1.97, optimized builds (criterion's bench profile; the app binary uses the repository's release profile). A mid-range laptop is likely 1.5 to 3 times faster per core, so read these as conservative. criterion mean of the reported interval, 3 to 4 s per bench.

| Target | Measurement | Result | Verdict |
|---|---|---|---|
| Sidebar under 500 ms at 1,000 pages | `open_folder_for_navigation` on 1,000 pages (tree from the index) | 1.3 ms | met, about 380 times under |
| | the same through `file.open_notebook` in a fresh process (`perf_open`), with a usable index | 1.7 ms | met |
| | the same with no index (the folder reader fallback) | 2.1 ms | met |
| | storage level: `sidebar_open_and_list_1000_pages` (open the database and list) | 1.5 ms | met |
| | background refresh of an unchanged notebook: file scan only (storage), and all passes (text, links, tags) | 7.8 ms, 19.9 ms | off the UI thread |
| | cold index build of 1,000 pages: file scan only (storage), and all passes | 18.7 ms, 330 ms | off the UI thread |
| 60 FPS with 500 objects (frame budget 16.7 ms) | 500 strokes of 60 points each (225,000 vertices after tessellation), warm cache: paint plus tessellate | 9.7 ms (was 12.3 to 13.5 ms) | CPU part met; GPU and the rest of the frame not measured |
| | of which our painting (cache lookup, vertex build) | 1.25 ms (was 6.6 ms) | |
| | of which egui `tessellate` of the shapes | about 8.4 ms | egui, not ours |
| | 500 strokes, first frame (tessellate every stroke) | 21.2 ms | one frame per page open or zoom step that changes the cap quality |
| | 500 text containers, flow layout and paint, warm (galleys cached by egui) | 0.94 ms (500 in the flow), 1.0 ms (500 placed) | met |
| | the same, first frame (every galley laid out) | 41.6 ms | one frame per page open |
| | markdown parse and container split of the 500 containers | 1.7 ms | once per text edit, not per frame |
| | tessellating 500 strokes without the cache (the old per-frame cost if there were no cache) | 7.9 ms | why the cache exists |
| | 250 strokes plus 250 shapes, geometry only | 3.8 ms | |
| | ink hit test, 100 queries on 500 strokes | 0.2 ms | |
| | strokes in view query, 500 strokes | 17 microseconds | |
| Memory under 200 MB | peak resident memory after opening 1,000 pages, headless (`perf_open`) | 9.6 MiB (7.5 MiB with no index) | the notebook part is far under; the window and GPU part is not measured |
| Search | 1,000 pages, a common word | 2.7 ms | |
| | 1,000 pages, a two-word phrase | 6.5 ms | |
| PDF export | a page of 400 paragraphs and 200 list items (several sheets) | 24.8 ms | |
| Installer under 50 MB | `cargo build --release -p notecraft` binary on Linux x86_64 | 49.9 MB (47.6 MiB), uncompressed, debug info stripped | the MSI is built on Windows in CI and compresses the binary, but its size is not measurable here |

### 17.3 What was changed, and what was already fine

- Page bodies are already parsed lazily. Opening a notebook builds the tree from the index rows and reads no page; `perf_open` shows 1.7 ms and under 10 MiB for 1,000 pages. A page is parsed when it is shown (cached by the canvas per revision), and the background reindex parses pages off the UI thread. Nothing was changed here.
- The tessellated ink mesh cache existed (PR 1.10) but had two flaws, both fixed in `canvas/ink.rs`: it was unbounded (a page with very many strokes kept a mesh for every one, however long a session ran; it is now capped at 4,096 meshes and 1.5 million cached vertices, evicting meshes that the last 12 paint passes did not use), and it decided that a mesh was stale from the point count and the last point only (an edit in the middle of a stroke with the same last point drew the old shape; it now compares a hash of the width and every point). A mesh is also re-made when the cap quality (zoom) or the fringe changes, as before. Tests: `an_edit_in_the_middle_of_a_stroke_makes_its_mesh_stale`, `the_mesh_cache_is_bounded`, `strokes_drawn_this_frame_are_not_evicted`, and the existing reuse test.
- The frame's biggest avoidable cost was memory growth in the ink pass: each pass appended the vertices of every visible stroke to one mesh that grew by doubling (4.5 MB for 500 strokes). The pen and highlighter passes now collect the meshes of the visible strokes first and reserve the vertex and index counts once. That cut the painting cost from 6.6 ms to 1.25 ms for 500 strokes (the egui tessellation of the same vertices stayed at about 8 ms).
- Flow layout was left alone: warm layout and paint of 500 containers is under 1 ms because egui caches galleys, so there is no miss to fix. The first frame of a page (41.6 ms for 500 containers) is the galley layout itself.
- Not done: texture atlases (the plan names them). Ink and text are drawn with the egui font atlas and one-pixel white mesh coordinates, pictures with one texture each, and the frame bench shows nothing that an atlas would fix. A GPU vertex cache for ink (upload each stroke once instead of through `Context::tessellate` every frame, as the highlighter multiply callback already does) is the next step if a real laptop misses 60 FPS with a full page of ink: the egui tessellation of 225,000 vertices is now the largest CPU cost in the frame.

### 17.4 Measuring on a real laptop, per OS

Do each step on a Windows, a macOS, and a Linux machine that matches "mid-range laptop" (for example 4 cores, 8 to 16 GB, integrated graphics), with a release build: `cargo build --release -p notecraft`, or the installed release. Use a 1,000-page notebook: `cargo run --release -p notecraft-engine --example perf_open -- generate <folder>`.

1. Cold start (target under 2 s). Reboot or clear the file cache first (Linux: `sync; echo 3 | sudo tee /proc/sys/vm/drop_caches`; macOS: `sudo purge`; Windows: restart). Run `notecraft --perf-log <folder>` and read the log (`logs/notecraft.log` in the settings folder; also stderr, but the Windows release build has no console). `perf: window and renderer ready N ms after start` and `perf: first frame N ms after start` are measured from the first line of `main`; add about 100 to 300 ms for process creation and dynamic loading that happens before `main`, or time it with a stopwatch from launch to the window showing the notebook. Take the median of 5 runs after the first.
2. Sidebar at 1,000 pages (target under 500 ms). The same `--perf-log` run: the time from launch to the first frame includes opening the notebook. For the navigation alone, run `perf_open -- open <folder>` (it prints `open N ms`).
3. 60 FPS with 500 objects (target 60 FPS at 100% zoom). Make a page with 500 objects: draw or paste 500 strokes, or copy the strokes of a page (Select All, Copy, Paste, repeat). Run `notecraft --perf-log`, then scroll the page continuously for 10 s (hold the mouse wheel or drag the scroll bar). The log prints a line per second: `perf: frames N in 1.0 s (N per s); UI work ms mean .. p95 .. max ..; gap between frames ms mean .. p95 .. max ..`. Pass when the frames per second stay at 60 (or the display's refresh rate) and the UI work p95 stays under 16 ms. Windows with a vsync display cap frames at the refresh rate; a lower number with UI work under 16 ms means the GPU or the present is the limit. Repeat while drawing a stroke.
4. Memory (target under 200 MB). Open the 1,000-page notebook, open a page, scroll and draw for a minute, then read the resident memory: Task Manager "Memory" column (Windows), Activity Monitor "Real Memory" (macOS), or `grep VmHWM /proc/$(pgrep -x notecraft)/status` (Linux, the peak).
5. MSI size (target under 50 MB). The Windows CI job builds the MSI: read the size of the `.msi` artifact of a release run (or `(Get-Item notecraft-*.msi).Length / 1MB` on Windows after `packaging/windows/package.ps1`). The size of the release `notecraft` binary on this Linux machine is in the table above.

Record the results (machine, OS, numbers) as a new table in this section, and score CV-11 D when all five targets pass on all three systems.

### 17.5 Not measured yet

Cold start on any real OS, the frame rate on a real GPU, the memory of the whole app (window, wgpu, fonts), and the MSI size. CV-11 stays P until the steps in 17.4 are done.

## Revision history

| Date | Phase | Change |
|---|---|---|
| 2026-10-14 | -1 | Created. Target layers, crates, data flow, commands, undo, never-crash design, threads, gates. Same day: re-scoped to OneNote parity (no notecraft-mcp crate, no graph, palette, or plugin loader). |
| 2026-10-14 | -1 | Renamed the project from QNote 2.0 to NoteCraft (`.qnote` pages are now `.notecraft`); stated that NoteCraft is related to, but independent of, the ArtCraft apps. |
| 2026-10-14 | -1 | Section 9 marks which ci steps exist. |
| 2026-10-14 | -1 | Section 9: text, assets, and layers gates implemented. |
| 2026-10-14 | -1 | Section 9: every cargo xtask ci gate implemented. |
| 2026-10-14 | -1 | Section 8: logging implemented in apps/notecraft/src/logging.rs. |
| 2026-10-14 | 0 | Sections 4 and 6: command registry and panic guard implemented (PR 0.2). |
| 2026-10-14 | 0 | Section 4: canvas zoom and page style are session state; scroll position is front-end state (PR 0.7). |
| 2026-10-14 | 0 | Section 4: file commands without a path ask the front end picker; recents in the session (PR 0.8). |
| 2026-10-14 | 0 | Section 4: the default shortcut map lives in the engine; the shell matches and dispatches it (PR 0.9). |
| 2026-10-15 | 0 | CLI and MCP server are in the build plan, not post-parity. |
| 2026-10-15 | 1 | Section 4: ink capture, strokes, and pen commands (PR 1.10). |
| 2026-10-15 | 1 | Section 4: page text enters through `Session::set_page_source` (one page id and its source text; the folder reader calls it in PR 1.1); the canvas parses with `notecraft_markdown::parse`, caches the result per page and text revision, and lays blocks out in flow layout (PR 1.3). |
| 2026-10-15 | 1 | Section 4: page text is read from disk by `Session::load_current_page` (storage `read_page_file`), with a `PageNotice` for cut or unreadable pages. |
| 2026-10-15 | 1 | Index design (PR 1.2): rebuild on corruption, incremental refresh, background worker, native only. || 2026-10-16 | 1 | Section 4: ink is saved by `Session::save_page` into the canvas block (PR 1.9), and a markdown page with ink is promoted to `.notecraft`. |
| 2026-10-15 | 1 | Section 4: page writing is span replacements (`Editor`) plus `page_file::write_page_text` over craft-atomic (PR 1.4). |
| 2026-10-15 | 1 | Sections 5 and 6: transactions, stacks, merge, typing coalescing, notebook-level steps, and the guard restoring the history (PR 1.8). |
| 2026-10-15 | 1 | Section 10: ink and drawing design (anti-aliased edges, highlighter, erasers, lasso, Ink to Shape, custom pens), after a survey of the related WordCraft app. |
| 2026-10-16 | 1 | Sections 3.2 to 3.4 and 7: dirty tracking, timed and event saves, the recovery journal, the folder watcher, and page reads on a worker thread (PR 1.7). |
| 2026-10-16 | 1 | Sections 10.3 and 10.4: the highlighter pass, the pre-blended opaque meshes, `ink.erase`, the eraser reach, point-eraser splitting, and the drag-as-one-step rule as built (PR 1.11). |
| 2026-10-16 | 1 | PR 1.11 follow-ups: eraser sizes and exact point-eraser cutting as built. |
| 2026-10-16 | 1 | Section 5.1: structure editing as file operations in notebook transactions, undo and failure handling, trash decision (PR 1.13). |
| 2026-10-16 | 1 | PR 1.5: new section 11 records the text editing design (commands, one undo path, raw region, IME, guards). |
| 2026-10-16 | 1 | Ink section: the pen list in InkState and settings, Hermite curves in the mesh, chunked preview (Draw tab parity). |
| 2026-10-16 | 1 | Attachment storage (PR 1.12): attachments are copied under hash-prefixed names with percent-encoded links; the picture and open commands live in the engine, the OS calls in the app. |
| 2026-10-16 | 1 | Section 2: planned `notecraft-onenote` crate (L2) for OneNote import (PR 3.16). |
| 2026-10-17 | 1 | Highlighter true multiply built as an egui_wgpu paint callback (section 10.3 step 3), with the opaque pre-blend as the fallback. |
| 2026-10-17 | 1 | Section 3: the navigation reads the index; a background thread refreshes it and reads frontmatter titles; index schema version 2 adds fm_title. |
| 2026-10-18 | 1 | Section 10.3a: textured pens and the pencil (procedural images, per-vertex along and across, one mesh per stroke). |
| 2026-10-18 | 1 | Stage line: Phase 1 merged into main (#55); the v0.0.2 alpha is next. |
| 2026-10-18 | 1 | Section 8: Linux graphics backend choice (software-only Vulkan falls back to GL). |
| 2026-10-24 | 2 | Section 12 (new): equation renderer evaluation and choice (latex-rust 2.1.1), and how equations fit the layers (PR 2.7). |
| 2026-10-24 | 1 | Section 3.5: opening a page file finds its notebook or shows a loose page; a missing path is an error (fix/open-page-file). |
| 2026-10-25 | 1 | Section 3.5: loose pages are watched per file and offered crash recovery, closing one is undoable, new_notebook fails on a missing parent (fix/open-page-file). |
| 2026-10-24 | 2 | Section 3.2: auto-save 1.5 s after the last edit with a 30 s cap; save failures and conflicts shown in the status bar and a toast; bars stack; own-save echoes skip the index refresh (fix/save-feedback). |
| 2026-10-24 | 1 | Section 3.3: unsaved text follows renames, moves, and deletes; a vanished page file asks before it is recreated; late own-write reads are dropped. |
| 2026-10-24 | 1 | Section 3.3: pages that are not UTF-8 open read-only and decoded; `page.convert_encoding` converts them after keeping a backup. |
| 2026-11-05 | 1 | Section 3.4: the recovery journal hardened (stable FNV-1a names, canonical page paths, pruning); `write_page_text` reads the existing file once. |
| 2026-11-05 | 2 | Section 3: page links are indexed by the background refresh and resolved on the canvas from the open notebook tree (PR 2.2). |
| 2026-11-05 | 2 | Section 7a (new): note tags (PR 2.5). |
| 2026-11-05 | 2 | Section 12: live equation preview (formula_at, one-entry preview cache, preview card below the source block). |
| 2026-11-05 | 2 | Section 3.6 (new): the file safety guarantees for open, convert, and save, each with where it is kept and its tests (PR-G, the file safety review). |
| 2026-11-05 | 2 | Section 3: links are rewritten on rename and move in the same undo step, and outside renames are found by page id (PR 2.3). |
| 2026-11-05 | 2 | Section 7a: default tags editable, hidden, reordered; `tag.apply_nth` (feat/customize-default-tags). |
| 2026-11-05 | 2 | Section 3 notes page ids written on save (feat/page-ids). |
| 2026-11-05 | 2 | Phase 2 close: reviewed (Last reviewed bumped), stage line set to Phase 2 closed. |
| 2026-11-05 | 2 | Version numbering: v0.0.4 beta, v0.0.5 after beta hardening, 0.0.x through Phase 4, and v0.1.0 when the plan is complete (maintainer decision); replaces v0.9.0, v1.0.0, and 1.x. |
| 2026-11-06 | 2 | Section 3.5: a loose page is polled on the kqueue systems, where a folder watch misses edits to a file (FreeBSD CI failure). |
| 2026-11-06 | 2 | Section 3.3: notebook folders are polled on the kqueue systems, where notify's kqueue backend misses file edits and can lose a page's watch after a save. |
| 2026-11-07 | 3 | Section 5.2 added (PR 3.5, feat/trash-history): page versions, the Recycle Bin, page templates, the shared pane mechanism, and `Op::SetPageFile`; 5.1 trash slot names. |
| 2026-11-07 | 3 | Section 10.7 added (PR 3.1): shape model and geometry, the edit op and commands, the gallery and handles, the ruler; Add Pen in 10.6 noted as built earlier. |
| 2026-11-07 | 3 | Section 13 (new): the PDF export engine (PR 3.6): writer choice (krilla over printpdf), pipeline, fonts, ink, session glue, tests. |
| 2026-11-09 | 3 | Sections 10.5 and 10.6 rewritten as built (PR 3.2): the recognizer and its accuracy table, ink to shape commands and undo, Ink Replay. |
| 2026-11-09 | 3 | Section 10.4: selection, Arrange, snapping, and Insert Space as built in PR 3.3. |
| 2026-11-09 | 3 | Section 14 (new): table editing (model, commands, Tab and Enter, header row, Table Layout tab) and the spell check approach with its word list (PR 3.4). |
| 2026-11-10 | 3 | Section 13.5 (new): printing, the print outbox, the preview, and the craft-print dependency (PR 3.7). |
| 2026-11-10 | 3 | Section 15 (new): HTML export, notebook zip, hayro as the PDF rasterizer for File Printout (PR 3.8, feat/html-zip-printout); section 13.2 now describes how shapes are written to the PDF. |
| 2026-11-10 | 3 | Section 2: `notecraft-cli` row lists its subcommands and craft-print (PR 3.14). |
| 2026-11-10 | 3 | Section 10.8 (new): touch gestures, palm rejection, what each OS reports, and the canvas wiring (PR 3.10, feat/touch). |
| 2026-11-10 | 3 | PR 3.15: the MCP server lives in `notecraft-cli`, not in a new crate. |
| 2026-11-10 | 3 | Section 16 (new): localization, the `notecraft-i18n` crate, the Fluent table, the pseudo-locale, and what is not localized yet (PR 3.11, feat/i18n). |
| 2026-11-10 | 3 | Section 17 (new): performance targets, criterion benches, measured numbers, the bounded and hash-checked ink mesh cache, presized ink meshes, `--perf-log`, and the per-OS measuring steps (PR 3.12, perf/targets). |
