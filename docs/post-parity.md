# Post-parity optional features

> Stage: pre-alpha (Phase 2 closed; v0.0.3 next). Last reviewed: 2026-11-05. Last updated: 2026-12-09. Change: the full control channel and the MCP bridge moved into the build plan (PR 3.23, agent-drivable, maintainer request of 2026-12-08); the in-app Agent chat panel added as a maintainer-requested item; earlier: release numbering stays on 0.0.x until the plan is complete (v0.1.0; maintainer decision); earlier: Phase 2 close review (stage line, review date); earlier: search `type:` words recorded as a kept extra (PR 2.4); earlier: stage line: Phase 1 merged into main (#55); earlier: OneNote import of every OneNote file type (`.one`, `.onex`, `.onetoc2`, `.onepkg`) moved into Phase 3 with full fidelity (PR 3.16, 3.17; maintainer decision, 2026-10-16); review markup (comments, tracked changes) recorded from the WordCraft survey; Loose page view row notes watching and recovery; earlier: Loose page view recorded as a kept extra (maintainer decision, 2026-10-24).


The build plan covers OneNote parity only. Everything in this doc is something OneNote does not do. None of it is scheduled. Each item is optional and is considered only after full parity (v0.1.0: beta hardening and the parity items in Phase 4) is reached, and only if users ask for it.

The architecture keeps these possible without rework: every action is already a command with a stable id, the file format is plain markdown, and the index already stores links (needed for OneNote-style link updates on rename).

## Candidates

| Feature | What it would add | Depends on | Hours (rough) |
|---|---|---|---|
| Backlinks pane | List of pages that link to the current page, with context | link index (Phase 2) | 14-24 |
| Unlinked mentions | Plain-text mentions of the page title, with one-click linking | backlinks pane | 10-18 |
| Graph view | Force-directed graph of pages and links, with a Graph ribbon tab | link index | 44-74 |
| Graph filters and local graph | Filter by section, tag, date; neighbors of one page | graph view | 14-24 |
| Heading links and embeds | `[[Page#Heading]]`, `![[Page]]`, `![[image.png]]` | page links (Phase 2) | 10-18 |
| Page tag pane | Frontmatter `tags:` and inline `#tags` listed with counts | note tags (Phase 2) | 8-14 |
| Code syntax highlighting | Colored fenced code blocks | none | 10-16 |
| Footnotes | `[^1]` footnotes | none | 6-10 |
| Command palette | Ctrl+Shift+P search over every command | command registry | 10-16 |
| Color alpha | Transparency (A) in the custom color editor; OneNote colors are opaque. Kept by maintainer decision (PR 0.5e) | none | 0 (built) |
| Dotted paper | Dot grid in Rule Lines (`view.rule_lines` style `dotted`, `paper: dotted`); OneNote has rule lines and grids only. Kept by maintainer decision (2026-10-15) | none | 0 (built) |
| Search `type:` words | In the search box, `type:` followed by a file extension (`type:pdf`), a major type (`type:image`), or a mime type (`type:application/pdf`) limits the results to attachments of that type; an attachment must match every `type:` word given (at most four), and the other words still match the file name. OneNote has no such syntax. Kept by maintainer decision (2026-10-24, PR 2.4) | search (Phase 2) | 0 (built) |
| Loose page view | A single `.md` or `.notecraft` file outside any notebook opens on its own, shown and editable, saved in place, watched for outside edits and offered crash recovery, with no `.notecraft/` folder created (`file.open`, docs/architecture.md section 3.5); OneNote has no such view. Kept by maintainer decision (2026-10-24) | none | 0 (built) |
| Agent chat panel | A docked Agent chat in the side bar or top bar: page and selection context (selection pills), per-message undo, and Ask, Edits, and All approval modes; it drives the window through the same commands as the MCP bridge. Requested by the maintainer (2026-12-08) as the Later part of the agent-drivable work (SCRD.md section 4.10); recorded here as a maintainer decision because OneNote has no agent chat | MCP bridge and Preferences toggle (PR 3.23) | 60-110 |
| Control channel events | `subscribe` and event notifications (docs/control-protocol.md section 3.4) | control channel | 6-10 |
| Review markup | Comments anchored to text ranges, balloons, and tracked changes with accept and reject, as a word processor has; OneNote has none (the related WordCraft app does: `crates/engine/src/cmd/review.rs`, `crates/formats/src/comments.rs`) | none | 60-100 |
| Plugins | Manifest, lifecycle, macro commands, Plugins ribbon tab | command registry | 50-90 |
| WASM plugins | Sandboxed plugins with a host API | plugins | 50-90 |
| OneNote file export | Write `.one` and `.onex` sections and `.onepkg` packages that OneNote opens without repair. Optional (maintainer decision, 2026-10-16). Writing is much harder than reading: OneNote checks ids, file node lists, the transaction log, and checksums, and there is no published writer to compare against | OneNote reader (PR 3.16) | 200-360 |
| Total | | | 492-874 |

The full CLI and the MCP server moved into the build plan on 2026-10-15 (maintainer decision; PR 0.13, 1.16, 2.11, 3.14, and 3.15), so they are no longer candidates here. The MCP bridge and the rest of the control channel (input, state, dialogs, batch, pending) moved into the build plan on 2026-12-08 (maintainer request, PR 3.23); only events and the Agent chat panel stay here.

Hour ranges come from the PRs these features had in the build plan before it was narrowed to OneNote parity. Re-estimate before starting any of them.

## How an item gets picked up

1. Full parity is reached (docs/roadmap.md).
2. The maintainer picks an item and writes a short scope note.
3. The item gets checklist rows in a new "Post-parity" area of docs/parity-checklist.md and a new build plan file (`build_plan/07-...`), following 00-conventions.md.

## Revision history

| Date | Phase | Change |
|---|---|---|
| 2026-10-14 | -1 | Created. Backlinks, graph, embeds, tag pane, code highlighting, footnotes, command palette, control channel, MCP, CLI, and plugins moved here from the build plan. |
| 2026-10-14 | -1 | Renamed the project from QNote 2.0 to NoteCraft (`.qnote` pages are now `.notecraft`); stated that NoteCraft is related to, but independent of, the ArtCraft apps. |
| 2026-10-15 | 0 | Color alpha in the custom color editor recorded as a kept extra (PR 0.5e). |
| 2026-10-15 | 0 | Full CLI and MCP server rows removed: both are in the build plan now (maintainer decision, 2026-10-15). MCP bridge and full control channel kept. |
| 2026-10-15 | 0 | Dotted paper recorded as a kept extra (maintainer decision, 2026-10-15). |
| 2026-10-15 | 1 | Review markup row added (comments and tracked changes, a WordCraft feature OneNote lacks); total 312-540. |
| 2026-10-16 | 1 | OneNote file export (`.one`, `.onex`, `.onepkg`) added as an optional item; import is in the build plan (PR 3.16, 3.17). |
| 2026-10-18 | 1 | Stage line: Phase 1 merged into main (#55); the v0.0.2 alpha is next. |
| 2026-10-24 | 2 | Search `type:` words for attachments recorded as a kept extra (maintainer decision, PR 2.4). |
| 2026-10-24 | 1 | Loose page view recorded as a kept extra (maintainer decision, 2026-10-24). |
| 2026-10-25 | 1 | Loose page view: watched per file and offered crash recovery (fix/open-page-file). |
| 2026-11-05 | 2 | Phase 2 close: reviewed (Last reviewed bumped), stage line set to Phase 2 closed. |
| 2026-11-05 | 2 | Version numbering: v0.0.4 beta, v0.0.5 after beta hardening, 0.0.x through Phase 4, and v0.1.0 when the plan is complete (maintainer decision); replaces v0.9.0, v1.0.0, and 1.x. |
| 2026-12-09 | 3 | Full control channel and MCP bridge rows removed: in the build plan as PR 3.23 (agent-drivable, maintainer request 2026-12-08). Agent chat panel added (maintainer request, Later; post-parity because OneNote has none) and control channel events kept; total 492-874. |
