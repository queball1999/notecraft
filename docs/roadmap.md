# Roadmap: focus, alpha plan, milestones

> Stage: pre-alpha (Phase 2 closed; v0.0.3 next). Last reviewed: 2026-11-05. Last updated: 2026-12-04. Change: hands-on checklist step 31 (more shapes for Ink to Shape and replay speed, fix/ink-shape-more); earlier: hands-on checklist step 30 (touch and palm rejection, PR 3.10); earlier: hands-on checklist steps 28 and 29 (shapes and the ruler, PR 3.1); earlier: release numbering stays on 0.0.x until the plan is complete (v0.1.0; maintainer decision); earlier: Phase 2 ships as v0.0.3 (maintainer decision); earlier: v0.0.3 ships before the Phase 2 hand checks (maintainer decision, 2026-11-05); earlier: Phase 2 close review (stage line, review date); earlier: opening a page file shows it (fix/open-page-file): the notebook it belongs to, else a loose page view; a missing path is an error with an offer to drop the recent entry; earlier: v0.0.2 ships before the hands-on pass (maintainer decision, 2026-10-19); pen pressure tracked on Windows only, macOS and Linux deferred until winit reports tablet pressure; code signing deferred, v0.0.2 ships unsigned (issue #5); maintainer decisions, 2026-10-19; earlier: Current focus: Phase 1 merged into main (#55), what is left before v0.0.2; stage line updated; earlier: OneNote import of every OneNote file type (`.one`, `.onex`, `.onetoc2`, `.onepkg`) moved into Phase 3 with full fidelity (PR 3.16, 3.17; maintainer decision, 2026-10-16); FM-03 scored D (pictures and files in the canvas block; no longer a P row after this pass); textured pens and the pencil built (IN-01 scored D, hands-on look added to step 9); earlier: PR 1.15 close-out: alpha gate evidence filled, hands-on checklist for the maintainer, open questions (version); PR 1.5 sits on top of PR 1.9 and PR 1.13: container runs are a view over the single marker reader (docs/markdown.md section 3.3); PR 1.7 landed (auto-save, crash recovery, outside edits); PR 1.1 landed (notebook folder reader); navigation alpha gate row updated; page text read from disk when a page is shown (FM-01 scored D); PR 1.2 landed (rebuildable notebook index); page text read from disk when a page is shown (FM-01 scored D). PR 1.8 landed (undo and redo); also: PR 1.4: markdown write library landed; PR 1.10 follow-ups (anti-aliased ink edges, marked current pen, WordCraft survey notes); Ink Replay scheduled in PR 3.2 (IN-13); PR 1.11 landed (highlighter and erasers); PR 1.13 landed (structure editing); PR 1.12 landed (pictures and attachments, AT-01 to AT-05 scored P).

The stage summary and progress log are in [ROADMAP.md](../ROADMAP.md). This doc says what we are doing now, what the alpha needs, and the milestones after it. The step-by-step execution plan is in [build_plan/](../build_plan/README.md). Optional features OneNote does not have are in [post-parity.md](post-parity.md) and are not on this roadmap.

## Current focus

Phase 2, page links, search, and note tags ([build_plan/04](../build_plan/04-phase-2-links-search-tags.md)), closed on 2026-11-05: every PR (2.1 to 2.9, 2.11) and the file safety branches are merged into `phase/2-links-search-tags`, which goes into main with the v0.0.3 release (maintainer decision, 2026-11-05: close and release before the hand checks). TX-09, LK-03, LK-06, and LK-07 stay P until steps 21 to 27 of the hands-on checklist below are done; LK-05 and LK-08 were scored D before a hands-on look and are re-scored if step 23 fails. Next: Phase 3, polish and parity ([build_plan/05](../build_plan/05-phase-3-polish-parity.md)).

Phase 1, core engine ([build_plan/03](../build_plan/03-phase-1-core-engine.md)): real notebooks, markdown read and write, text editing, ink, pictures, undo, and the v0.0.2 alpha. Every PR of the phase (1.1 to 1.14, 1.16) and the follow-ups (navigation from the index, container positions, SVG pictures and picture resize, highlighter multiply, subpage collapse) are built; PR 1.15 is docs done and waiting for the hands-on checklist below. The phase branch `phase/1-core-engine` merged into `main` on 2026-10-18 (#55, a merge commit, after #53 and #54 brought the 0.0.1 release commit into it); merged branches and agent worktrees were deleted. Before v0.0.2: the hands-on checklist below, the 30-minute fuzz runs (step 19), docs/gaps.md rank 1 (Linux llvmpipe startup crash) and rank 2 (page style not saved to the page file), Decided 2026-10-19: pen pressure does not block the release (IN-02 is tracked on Windows only; macOS and Linux are deferred, docs/gaps.md Deferred), and v0.0.2 ships unsigned like v0.0.1 (issue #5 stays open until before the beta). Keep `phase/1-core-engine` for fixes from the hands-on pass until v0.0.2 ships.

Phase 0 (UI shell) closed on 2026-10-15: the whole OneNote interface, clickable, on mock data (PR 0.1 to 0.11, 0.13, and the ribbon follow-ups 0.5c to 0.5f). Hands-on checks that agents cannot run (macOS launch and dark mode, Linux dark mode, physical keyboard key tips, Narrator and VoiceOver, Cmd shortcuts on a Mac, the real OS file dialogs) moved to one gap, docs/gaps.md rank 25, to do before the v0.0.2 alpha (maintainer decision, 2026-10-15). Internal release 0.0.1 is cut right after the Phase 0 PR merges into `main`.

Phase -1 closed on 2026-10-14 with every exit criterion met. The Release workflow dry run (0.0.0-test.2) built all 20 artifacts on free runners with NoteCraft's own release workflow. Signing secrets are not set yet; v0.0.1 and v0.0.2 ship unsigned, and issue #5 tracks adding them before the beta (maintainer decision, 2026-10-19).

## Phases and estimates

Hours are summed from every PR in the build plan. They assume one experienced Rust developer working with agent help, and include tests, docs, and review. Calendar weeks assume about 30 focused hours a week.

| Phase | Theme | Hours | Calendar | Plan |
|---|---|---|---|---|
| -1 | Scaffolding and CI/CD | 55-98 | 2-4 weeks | [01](../build_plan/01-phase-minus-1-scaffolding.md) |
| 0 | UI shell | 284-474 | 9-16 weeks | [02](../build_plan/02-phase-0-ui-shell.md) |
| 1 | Core engine | 456-776 | 15-26 weeks | [03](../build_plan/03-phase-1-core-engine.md) |
| 2 | Page links, search, note tags | 134-230 | 4-8 weeks | [04](../build_plan/04-phase-2-links-search-tags.md) |
| 3 | Polish and parity | 664-1,126 | 22-38 weeks | [05](../build_plan/05-phase-3-polish-parity.md) |
| Hardening | Beta hardening | 80-160 | 3-6 weeks | [05](../build_plan/05-phase-3-polish-parity.md#beta-hardening) |
| To v0.0.5 | | 1,673-2,864 | 56-95 weeks | |
| 4 | Remaining parity (post-1.0) | 508-952 | 17-32 weeks | [06](../build_plan/06-phase-4-advanced.md) |
| Full parity | | 2,181-3,816 | 73-127 weeks | |

### What changed in the 2026-10-14 re-assessment

- Before: dimension hours were top-down guesses carried over from the SCRD (about 1,030-1,800 hours, with no phase totals).
- Now: every PR has a range, phases are sums of PRs, dimensions are sums of PRs mapped to them.
- Scope removed (not OneNote features, now in post-parity.md): backlinks, graph view, command palette, full CLI, MCP, full control channel, plugins, code highlighting, footnotes, embeds. About 300-530 hours.
- Scope added (OneNote features that were missing): Find Tags summary, date and time stamps, audio and video recording, password-protected sections, OCR, ink search.
- Raised after review of risk: ribbon icon set, live markdown editor, minimal-diff writer, pen pressure without `unsafe`, `.one` import, video capture.

## Alpha gate

v0.0.2 ships when every row below works end to end on Windows, macOS, and Linux. Evidence is a test name or a PR link with screenshots. SCRD section 5 is updated to match.

| Workflow | Must work | Phase | Checklist rows | Evidence |
|---|---|---|---|---|
| UI shell | Full ribbon, every OneNote tab, every button clickable; unimplemented ones show "Coming Soon" | 0 | SH-02 to SH-05 | SH-02 to SH-05 scored D. Tests: every_tab_draws_in_every_preset, every_ribbon_button_maps_to_a_registered_command, coming_soon_command_shows_a_toast_for_three_seconds, key_tips_reach_tabs_and_buttons (PR 0.5a to 0.5f, #9, #10, #17 to #19, #21). Key tips seen on Windows 11 with OS keyboard input; the physical keyboard check is in gaps rank 25. A Windows UI Automation dump of the Home tab listed 54 controls (8 tabs, 40 invokable buttons, 2 value boxes), all named |
| Canvas | Pan and zoom on an empty page, rule lines and grid | 0 | CV-01 to CV-03 | CV-01 to CV-03 scored D (PR 0.7, #13; margin line and dotted paper #23; Rule Lines thumbnails #25). Tests: middle_drag_and_space_drag_pan_the_canvas, wheel_scrolls_the_canvas, zoom_buttons_zoom_the_canvas, ctrl_wheel_and_pinch_zoom_about_the_pointer, Viewport property tests. Pinch tested with synthetic zoom events only |
| Notebook navigation | Notebook list, section tabs, page list from a real folder | 0, 1 | SH-06 to SH-08, ST-01 | Phase 0 part: SH-06 to SH-08 scored D on mock notebooks (PR 0.6, #11; tests section_groups_collapse_in_the_notebook_pane, page_list_side_follows_the_preset, add_page_and_new_section_are_coming_soon). ST-01 scored D (PR 1.1): opening a folder shows its real sections and pages. ST-07 scored D: the navigation is built from the notebook index (about 27 ms for 1,000 pages, criterion bench `sidebar`), with the folder reader as the fallback (tests the_index_gives_the_same_tree_as_the_folder_reader, a_corrupt_index_falls_back_to_the_folder, a_collapsed_page_stays_collapsed_in_the_index_tree). ST-03 to ST-05 scored D (PR 1.13). Dragging pages and sections (ST-06) waits for the hands-on pass (steps 2 and 3) Tests: opening_a_real_folder_shows_its_real_sections_and_pages, an_empty_folder_opens_as_an_empty_notebook, a_folder_with_a_bad_settings_file_opens_with_a_toast, and the storage tests over testdata/notebooks/basic |
| Theme switching | All four presets switch live | 0 | TH-01 to TH-05 | TH-01 to TH-05 scored D (PR 0.3 and 0.4, #7, #8). Tests: palettes_match_the_themes_doc, presets_are_distinct, theme_commands_switch_the_theme_live, view_tab_switches_the_theme_with_no_toast, themes_switch_and_screenshot_over_tcp; ignored real-window test every_theme_screenshots_through_the_control_channel (PR 0.11, #22). WCAG AA contrast checked over all eight variants. All four presets in light and dark were switched through the control channel and screenshotted on Windows 11 with no errors in the log |
| Markdown read | Open a `.md` file, render it on the canvas | 1 | FM-01 | FM-01 scored D: the shown page of an opened folder is read from disk and rendered. Tests: opened_pages_show_their_text_from_disk, an_unreadable_page_shows_a_short_error_on_the_canvas |
| Markdown write | Type in a container, save to `.md` | 1 | TX-01, FM-02 | FM-02 scored D; TX-01 scored P, waits for the hands-on pass (steps 5 and 6: a real keyboard and IME). Typing: text.insert, text.delete, text.enter, and the clipboard commands undo as word-sized steps (engine cmd::text_tests, ui canvas::editing_tests). Writing: edits are span replacements saved with only their own bytes changed (property tests over 73 corpus pages and CRLF copies; session saving_tests; `session::save::tests::ink_is_saved_with_a_minimal_diff_and_reloads`). Formatting TX-02 to TX-06 scored D (PR 1.6) |
| Open dialog | Open a notebook folder, `.md`, or `.notecraft` | 0 | SH-12 | SH-12 scored D on the harness tests (PR 0.8, #14): file.new_notebook, file.open_notebook, and file.open are Ready and tested with a fake picker (maintainer decision, 2026-10-15). Trying the real OS dialogs on Windows, macOS, and Linux is in gaps rank 25. Phase 1 loads real ones: file.open finds the notebook of a page file (or shows it as a loose page), and a missing path is an error, never sample data (fix/open-page-file; tests in cmd::file::tests and app_shell::tests) |
| Auto-save | Every 30 seconds and on focus loss | 1 | FM-05 scored D (PR 1.7). Tests: io::tests::pages_load_on_the_worker_and_save_on_the_timer, losing_focus_and_switching_pages_save, flush_on_quit_saves_and_leaves_no_journal; crash recovery FM-06 and outside edits FM-07 scored D (a_crash_leaves_a_journal_that_the_next_run_offers_back, the_conflict_bar_offers_both_versions_and_runs_commands). Killing the real process and the 30-second timer on a real window wait for the hands-on pass (step 11) |
| Dark mode | Toggle light and dark | 0 | TH-01 to TH-05 | view.mode.toggle and view.mode.set (PR 0.3, #7); the View tab Dark Mode button; TH-05 and TH-06 scored D (tests theme_commands_switch_the_theme_live, installs_the_theme_from_the_session). System dark mode followed live on Windows 11; macOS and Linux follow checks in gaps rank 25; launched on Linux by the maintainer, reported working like Windows |
| Recent files | File backstage lists the last 10 | 0 | SH-11 | SH-11 scored D (PR 0.8, #14; About page #24). Tests: recent_rows_reopen_without_the_picker, backstage_open_page_lists_recents_and_opens_files |

### Gate status (2026-10-18)

Every row works in the code and is covered by tests that run in `cargo xtask ci` (the dev box is Windows; the CI workflow runs on Linux, and only the printing workflow runs on all three systems, so macOS and Linux behavior is covered by the per-OS steps below). The rows below that say "waits for the hands-on pass" are the ones whose last step needs a person at a real machine; no row is left empty. The pass is the numbered list in the next section.

## Hands-on checklist for the maintainer

One pass, about 8 to 13 hours (steps 21 to 27 are the Phase 2 checks, about 2 to 3 hours) with the three systems (the first 11 steps on Windows, then the per-OS steps on macOS and Linux). Agents cannot run these: they need a real pointer, keyboard, pen, clipboard, file manager, or screen reader. Use a copy of `testdata/notebooks/basic` for the notebook steps. After each step, write the result in the evidence cell of the rows it names (docs/parity-checklist.md) and score the row D when it passes; fix what fails before tagging. When the list is done, delete gaps rank 25 and the other hands-on parts of ranks 17, 21, and 22.

| Step | Do this | Rows it clears |
|---:|---|---|
| 1 | Open a notebook with about 1,000 pages (make one with a script). The navigation should list it at once; edit a page in another editor and see the page list follow. | ST-01, ST-07 |
| 2 | Drag pages in the page list: reorder, drop onto another section tab, drop a parent whose subpages are collapsed, drop on the trash edge. Undo each. | ST-06 |
| 3 | Drag section tabs to reorder them, drag a section into and out of a group in the notebook pane, drag a group. Undo each. | ST-06 |
| 4 | Double-click empty canvas to make a container, type, drag its top bar, drag its right edge, drag one far right and down so the page grows past the paper, close the notebook, reopen it: the positions must reload. | CV-04, CV-05, CV-06 |
| 5 | Type with a real keyboard: letters, Enter, Backspace, Delete, arrows, Home and End, word moves, Shift selection, Ctrl+B, Ctrl+I, Ctrl+U, Tab and Shift+Tab in lists, Ctrl+Z and Ctrl+Y. On macOS use the Cmd versions. | TX-01, SH-14 |
| 6 | Type with an IME (Japanese or Chinese on Windows, macOS, and Linux with ibus or fcitx): the composition shows at the caret and commits as text; cancel with Escape. | TX-01 |
| 7 | Insert Pictures with the real file dialog (PNG, JPEG, WebP, SVG). Click a picture, drag a corner handle to resize it, close and reopen the page: the width must stay. | AT-01, SH-12 |
| 8 | Insert File Attachment, then click it: the file must open in the OS default app. Drag a picture and a file from the file manager onto the window. Copy an image (a screenshot) and press Ctrl+V; also try Paste as Picture. | AT-02, AT-03, AT-04, AT-05 |
| 9 | Draw with a real pen or tablet on Windows (pressure should change the width; smoothing should feel right; pressure is tracked on Windows only; on macOS and Linux strokes use speed-based width, which is expected, docs/gaps.md Deferred). Also draw with the pencil and each textured pen (rainbow, galaxy, lava, ocean, gold, silver, bronze, rose gold) and look: the colors should run along the stroke without a seam, the metals should show a bright band, the pencil should look grainy, and the pen menu preview should match the page. Use the highlighter over text and rule lines and check it multiplies (crossing strokes darken); use the stroke eraser, the point eraser, and the eraser end of the pen. | IN-01, IN-02, IN-03, IN-04, IN-05, IN-06 |
| 10 | Subpages: make a page a subpage, collapse and expand it with the chevron and the page menu, move and delete a collapsed parent, close and reopen the notebook: the collapsed state must stay (also after the index refreshes). | ST-05, ST-06 |
| 11 | Auto-save and recovery: type, wait 30 seconds, check the file in a text editor; type again, end the process from the task manager, start the app: the recovery bar must offer the text. Edit the file in a text editor while the app has unsaved edits: the conflict bar must offer both versions. | FM-02, FM-05, FM-06, FM-07 |
| 12 | macOS: launch the window, follow system dark mode and the OS UI font (switch the system mode while the app runs). | SH-01, TH-06 |
| 13 | Linux: follow system dark mode while the app runs. | TH-06 |
| 14 | macOS: shortcuts that use Cmd (copy, paste, undo, save, ribbon shortcuts). | SH-14 |
| 15 | Windows, macOS, and Linux: ribbon key tips on a physical keyboard (Alt on Windows and Linux, the key tip key on macOS). | SH-05 |
| 16 | Narrator on Windows, VoiceOver on macOS: move through the ribbon, the page list, and the canvas and listen to the names. | SH-15 |
| 17 | The real OS folder and file dialogs on Windows, macOS, and Linux: New Notebook, Open Notebook, Open, Insert Picture, Insert File. | SH-12 |
| 18 | Pinch zoom on a real touchpad; type into the font and size boxes by hand. | CV-02, SH-02 |
| 19 | Run the 30-minute fuzz runs for each target (`cargo +nightly fuzz run <target> -- -max_total_time=1800` from `fuzz/` after `bash fuzz/seed.sh`, see CONTRIBUTING.md; targets: markdown, frontmatter, containers, canvas_block, notebook_toml, section_toml, recovery_journal). | FM-08 |
| 20 | Record the results, re-score the rows, run `cargo xtask parity`, and decide the version question below. | all |
| 21 | Page links (Phase 2): in a notebook with `Work/Plan`, `Work/Notes`, `Home/Notes`, and `Home/Groceries`, put `[[Notes]] [[Groceries]] [[Nope]]` on Plan. Check the solid, dotted (ambiguous, hover lists candidates), and dashed (missing) styles; click to follow across sections; click `[[Nope]]` to create it, Ctrl+Z removes it; type `[[` for the page picker (filter, arrows, Enter, Esc). | LK-01, LK-02 |
| 22 | Links through renames: rename a page that others link to (plain, piped, and `[[Section/Page]]` links), check the toast and the rewritten links, Ctrl+Z restores names and links; rename a section; turn off `links.update_on_rename` and rename again; save a `.notecraft` page, rename its file in the file manager, and answer the "renamed outside NoteCraft" bar. Check the first save adds `created`, `modified`, and `notecraft.id` with the local offset, and the caret does not jump. | LK-03 |
| 23 | Search: Ctrl+E with each scope and sort, snippets and highlights, an attachment by name and by `type:pdf`; if this fails, re-score LK-05 and LK-08. | LK-05, LK-08 |
| 24 | Note tags on each OS: Ctrl+1 to Ctrl+9 and Ctrl+0, the Home > Tags gallery and its More list, the icons in the margin and in lists; Customize Tags: edit a default tag and a new one (name, icon, colors), Move Up and Down (Ctrl+1 follows), Delete and Reset Tags, quit and reopen. Click New Tag with the pointer (the headless tests could only press it through accessibility). | LK-06 |
| 25 | Find Tags: Home > Find Tags, every grouping and scope, Show only unchecked items, click an item (the caret lands on the paragraph), Create Summary Page (icons and links back), Ctrl+Z. | LK-07 |
| 26 | Equations: Alt+=, type `\frac{a}{b} + \sqrt{x^2}` and watch the live preview card (and its error text while half typed), a `$$...$$` display formula, zoom 200%, the four themes in light and dark; the GPU paint has only been checked with stand-in textures. | TX-09 |
| 27 | Text highlight colors (pick a color, yellow, and No Color; check the page file), Alt+Shift+D, T, and F stamps in local time (on Linux, Alt+Shift may switch the keyboard layout first); open a Windows-1252 file: the bar names the encoding, ink and typing are refused, Convert to UTF-8 keeps a copy in `.notecraft/history/`. | TX-10, TX-13 |
| 28 | Shapes (Phase 3): Draw > Shapes opens the gallery of 16 presets. Draw each one by dragging (also with Shift held: square, circle, 45 degree lines), click one to get its handles, resize from each corner and edge, turn it with the knob (Shift for 15 degree steps), drag an arrow's end points, move one, Delete it, Ctrl+Z through every step; set Shape Fill, Shape Outline, and Shape Weight with a shape selected and with none; save, quit, reopen, and check the page file `shapes` list; with a pen, draw over a shape. | IN-07 |
| 29 | The ruler (Phase 3): Draw > Ruler; drag it, turn it with the mouse wheel over it, start a pen stroke just outside its edge and see it lay down straight (also at an angle, and with the highlighter); press on its body with the pen tool; on a touch screen try a two-finger twist over it and a pinch elsewhere. | IN-09 |
| 30 | Touch and palm rejection (Phase 3, IN-10). Windows touch screen with a pen: (a) Draw tab, Draw with Touch off (the default): one finger drag pans the page, two fingers pinch to zoom about the point between them, two fingers drag to pan, a quick tap puts the caret. (b) Turn Draw with Touch on and pick a pen: one finger draws; lay a second finger down mid-stroke and the stroke is dropped and the pair pans or zooms. (c) Draw > Ruler: lay two fingers on it and twist, it turns and the page neither zooms nor scrolls; pinch off the ruler and the page zooms. (d) Palm: with Draw with Touch on, rest the side of your hand on the screen while writing with the pen, and nothing but the pen draws or pans; lift the pen and touch within half a second, it is ignored; touch after a second, it draws. (e) Close and reopen: Draw with Touch keeps its state. Linux touch screen (X11 and Wayland): (a) to (c) and (e); a pen there arrives as a mouse or a touch with no force, so (d) is the driver's own palm rejection, note what you see. macOS: no touch screen; check that a trackpad pinch still zooms and a trackpad twist over the ruler still turns it (CV-02, IN-09). Record what each OS reports. | IN-10 |
| 31 | Ink to Shape and Ink Replay speed (Phase 3, IN-08 and IN-13). Draw > Ink to Shape on, then with a real pen draw each of these in one stroke at a comfortable size and see what replaces it: a rounded rectangle, a five-pointed star (once around its outline, and once as five straight chords), a cloud with about 6 to 10 bumps, a parallelogram and a trapezoid (turn the page or the pen hand to draw them slanted), and a triangle with its top off to one side. Each should become the matching shape in the pen color; Ctrl+Z brings the ink back. Then draw a heart, a plus sign, a six-pointed star, a letter D, and your handwriting: these must stay ink. If a shape you drew well is not taken, or a loose scribble is, say how rough you were so the threshold (0.6) can be tuned. Then Draw > Ink Replay on a page with several strokes: press 0.5x, 2x, and 4x and see the drawing slow down and speed up without the strokes changing order; drag the slider to a later stroke and press Play to replay from there. |

Rows that stay P after this pass for a reason that is not a hands-on check: none. ST-02 is D: OneNote has no delete-notebook command, so close is the delete. IN-01 is D: the textured pens and the pencil are built (feat/textured-pens). FM-03 is D: pictures and file attachments are placed freely in the canvas block (feat/canvas-pictures); shapes belong to IN-07.

## Open questions

- Version numbering: decided 2026-11-05. Every release stays on 0.0.x (Phase 3 beta v0.0.4, beta hardening v0.0.5, Phase 4 releases 0.0.x) until the build plan is complete, which is v0.1.0 (maintainer decision). This replaces the plan's v0.9.0, v1.0.0, and 1.x.
- Version for Phase 2: decided 2026-11-05. Phase 2 ships as v0.0.3 (maintainer decision), not v0.2.0 as build_plan/04 first said, continuing the 0.0.x alpha line after v0.0.2.
- Release timing for v0.0.3: decided 2026-11-05. v0.0.3 ships before the Phase 2 hand checks (steps 21 to 27 above, maintainer decision); fixes they turn up go into a 0.2.x patch release.
- Version: decided 2026-10-18. Phase 1 ships as v0.0.2 (maintainer decision), not v0.1.0 as the plan first said. v0.0.1 was promoted from pre-release to a full release on GitHub the same day.
- Release timing: decided 2026-10-19. v0.0.2 ships before the hands-on checklist and the 30-minute fuzz runs (maintainer decision); they stay open (docs/gaps.md ranks 17 to 25), and fixes they turn up go into a 0.0.x patch release.
- IN-02 and signing: decided 2026-10-19. Pen pressure is scored on Windows only; macOS and Linux pressure waits for eframe to adopt a winit with tablet pressure. Code signing (issue #5) waits; v0.0.2 ships unsigned. Both are in docs/gaps.md, Deferred.
- ST-02 and IN-01: decided 2026-10-18. ST-02 is D (OneNote has no delete-notebook command). IN-01 is D (textured pens and the pencil built). FM-03 is D (pictures and files placed freely in the canvas block).

## Milestones

| Milestone | Version | Contents | Ends with |
|---|---|---|---|
| M-1 | none | Scaffolding | Phase -1 exit criteria |
| M0 | 0.0.1 (internal test release) | UI shell on mock data | Phase 0 done; first `release` branch build |
| Alpha | 0.0.2 | Alpha gate plus ink, pictures, attachments, undo | Phase 1 done |
| M2 | 0.0.3 | Page links, search, note tags, equations | Phase 2 done |
| Beta | 0.0.4 | Shapes, selection tools, tables, recycle bin, page versions, print, PDF and HTML export, OneNote file import, signed macOS and Windows builds (issue #5) | Phase 3 done; parity about 70% |
| Hardened | 0.0.5 | Beta plus fixes, performance targets (SCRD section 11) | parity about 90% |
| Full parity | 0.0.x, then 0.1.0 when the plan is complete | Handwriting, ink search, recording, password sections, OCR, docked window, web, translations | Phase 4 done |
| Post-parity | later | Optional features from post-parity.md, by demand | maintainer decision |

## How this doc is maintained

- Change "Current focus" when a phase starts.
- Fill the Evidence column of the alpha gate as rows land.
- At the end of each phase, replace estimates with actual hours for finished work, re-estimate the remaining phases, and record the change in the revision history.

## Revision history

| Date | Phase | Change |
|---|---|---|
| 2026-10-14 | -1 | Created. Re-scoped the same day to OneNote parity; estimates re-assessed bottom-up (1,279-2,202 hours to 1.0, 1,923-3,430 to full parity); command palette removed from the alpha gate. |
| 2026-10-14 | -1 | Renamed the project from QNote 2.0 to NoteCraft (`.qnote` pages are now `.notecraft`); stated that NoteCraft is related to, but independent of, the ArtCraft apps. |
| 2026-10-14 | -1 | Current focus moved to Phase 0; Phase -1 close recorded. |
| 2026-10-15 | 0 | Phase 0 estimate raised to 278-464 hours for ribbon parity follow-ups (PR 0.5c to 0.5f); totals 1,343-2,306 to 1.0 and 1,987-3,534 to full parity. |
| 2026-10-15 | 0 | Command line PRs added (0.13, 1.16, 2.11, 3.14, 3.15) after the maintainer decision of 2026-10-15; totals 1,399-2,400 hours to 1.0 and 2,043-3,628 to full parity. |
| 2026-10-15 | 0 | Phase 0 closed (SH-12 now D on the harness tests; the Linux launch was checked by the maintainer). Alpha gate evidence filled for the Phase 0 rows. Current focus moved to Phase 1. No actual hours were recorded during Phase 0 (no time log exists), so Phases 1 to 4 keep their estimates, except PR 1.15 (+2-4 hours for the hands-on checks deferred from Phase 0, gaps rank 25): Phase 1 is 456-776 hours, 1,401-2,404 to 1.0, 2,045-3,632 to full parity (maintainer decisions, 2026-10-15). |
| 2026-10-15 | 1 | PR 1.1 landed: current focus moves to PR 1.2 and PR 1.3; the navigation alpha gate row has its ST-01 evidence. |
| 2026-10-15 | 1 | PR 1.2 landed (notebook index, ST-07 scored P): current focus moves to PR 1.4. |
| 2026-10-15 | 1 | PR 1.8 landed (undo and redo): current focus text and alpha gate unchanged; the remaining callers of the undo API are PR 1.5, 1.11, and 1.13. |
| 2026-10-15 | 1 | PR 1.4 landed: minimal-diff markdown write (library and atomic page writes); typing into containers and auto-save wire it to the UI. |
| 2026-10-15 | 1 | Ink Replay scheduled in PR 3.2 (maintainer decision, 2026-10-15): Phase 3 404-686 hours, 1,413-2,424 to v1.0, 2,057-3,652 to full parity; calendar ranges unchanged. |
| 2026-10-16 | 1 | PR 1.7 landed: auto-save, crash recovery, and outside edit handling; typing into containers (PR 1.5) and saving strokes (PR 1.9) are what remain before pages round trip fully. |
| 2026-10-16 | 1 | PR 1.11 landed (highlighter and erasers): the remaining callers of the undo API are PR 1.5 and 1.13. |
| 2026-10-16 | 1 | PR 1.13 landed (structure editing): current focus text and alpha gate unchanged; the remaining callers of the undo API are PR 1.5 and 1.11. |
| 2026-10-16 | 1 | PR 1.12 landed (pictures and attachments): current focus text unchanged; the remaining Phase 1 work is PR 1.5, 1.6, 1.7, 1.9, 1.11, 1.13, 1.14. |
| 2026-10-16 | 1 | OneNote import of `.one`, `.onex`, `.onetoc2`, and `.onepkg` moved to Phase 3 with full fidelity (maintainer decision); beta milestone updated; totals 1,673-2,864 hours to 1.0 and 2,181-3,816 to full parity. |
| 2026-10-18 | 1 | PR 1.15 close-out: alpha gate Evidence filled for Markdown write and Auto-save, Notebook navigation updated; hands-on checklist for the maintainer and open questions (the v0.1.0 or v0.0.2 version question) added. Hours unchanged. |
| 2026-10-18 | 1 | Textured pens and the pencil built: IN-01 removed from the rows that stay P and from the open questions; checklist step 9 also covers a hands-on look at the textures. Hours unchanged. |
| 2026-10-18 | 1 | FM-03 scored D (pictures and file attachments in the canvas block); the list of rows that stay P no longer names it. |
| 2026-10-18 | 1 | Current focus: Phase 1 merged into main (#55); lists what is left before v0.0.2 (hands-on checklist, fuzz runs, gaps ranks 1 and 2, the IN-02 decision). |
| 2026-10-19 | 1 | Maintainer decisions: IN-02 tracked on Windows only (macOS and Linux pressure deferred until winit); code signing deferred to before the beta, v0.0.2 ships unsigned (issue #5). Current focus, checklist step 9, open questions, and the beta milestone updated. Hours unchanged. |
| 2026-10-19 | 1 | Open questions: v0.0.2 ships before the hands-on checklist and the fuzz runs (maintainer decision). |
| 2026-10-24 | 1 | Open dialog row: opening a page file shows the page, in its notebook or as a loose page (fix/open-page-file). |
| 2026-11-05 | 2 | Phase 2 close: reviewed (Last reviewed bumped), stage line set to Phase 2 closed. |
| 2026-11-05 | 2 | Open questions: v0.0.3 ships before the Phase 2 hand checks (maintainer decision). |
| 2026-11-05 | 2 | Open questions: Phase 2 ships as v0.0.3, not v0.2.0 (maintainer decision). |
| 2026-11-05 | 2 | Version numbering: v0.0.4 beta, v0.0.5 after beta hardening, 0.0.x through Phase 4, and v0.1.0 when the plan is complete (maintainer decision); replaces v0.9.0, v1.0.0, and 1.x. |
| 2026-11-07 | 3 | Hands-on checklist steps 28 (shapes) and 29 (the ruler) added for PR 3.1. |
| 2026-11-10 | 3 | Hands-on checklist step 30 added (touch and palm rejection, PR 3.10). |
| 2026-12-04 | 3 | Hands-on checklist step 31 added (Ink to Shape and replay speed, fix/ink-shape-more). |
