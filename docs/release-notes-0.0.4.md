# Release notes: v0.0.4 (beta), DRAFT

> Stage: pre-alpha (Phase 2 closed; v0.0.3 next). Last reviewed: 2026-12-07. Last updated: 2026-12-07. Change: draft of the v0.0.4 release notes for the end of Phase 3; unreleased.

**Status: draft, unreleased.** v0.0.4 has not been cut. The maintainer has not approved the release, the version number is still 0.0.3, and no tag exists. Nothing here may be published until the maintainer says so. When the release is approved, move the text to the draft GitHub Release (docs/releasing.md section 2, step 5) and keep it in step with the 0.0.4 section of [CHANGELOG.md](../CHANGELOG.md), which is the full list.

## Highlights

- Shapes and the ruler: 16 shape presets you can draw, resize, turn, and fill, Ink to Shape, and Ink Replay.
- Selection tools: lasso and rectangle selection, Arrange, snapping, and Insert Space.
- Table editing, spell check, the Recycle Bin, page versions, and page templates.
- Print, PDF, single-file HTML, and notebook zip export.
- OneNote files in and out: open `.one`, `.onepkg`, and OneNote notebooks, and save or export your pages as OneNote sections and packages. A notebook can even be stored in OneNote format and switched back.
- `notecraft://` links, a second window, a Quick Access Toolbar, touch with palm rejection, and a string table ready for translations.
- A fuller `notecraft-cli`: render, export, print, import-onenote, convert, and an MCP server.

## OneNote format

Import (File > Open, drop a file on the window, or `notecraft-cli import-onenote`):

- `.one` sections, `.onepkg` packages, and notebook folders. The result is a new notebook with an Import report page.
- Text and formatting, styles, lists and levels, tables, pictures, attached files, file printouts, note tags, equations (as LaTeX), page links, page color, rule lines, section colors, and section groups.
- Ink with its pen look (color, width, and the highlighter), and shapes as shape objects.

Saving, exporting, and storing:

- File > Export writes a `.one` section, a `.onepkg` package, or a folder of OneNote files, with an export report that names what OneNote cannot hold. File > Save As copies a notebook to another format.
- A notebook can be stored in OneNote format and switched back from the Notebook Properties dialog or with `notecraft-cli convert`. A conversion shows a report first, keeps a backup zip, can be rolled back after a crash, and adds a Conversion report page.
- Checked by the maintainer in OneNote desktop (Microsoft 365, Windows): files made by NoteCraft open with no error and no sync mark for text, lists and nesting, tables, pictures, attachments, links, non-ASCII text, note tags (including custom tags with their icon and colors), ink, shapes, page color, rule lines, and ink drawn over text. Drawing and editing in a OneNote-format notebook were checked as well.
- Drawing works in a notebook stored in OneNote format. A page with shapes OneNote cannot keep as shapes asks first, then writes them as ink outlines.
- Structure changes, search, and the Recycle Bin work in such a notebook.

## Other changes

- Touch: one finger pans, two fingers zoom and pan, Draw with Touch, and palm rejection while a pen is in use.
- A second launch with a path or a `notecraft://` link hands it to the running app.
- User-facing text comes from a string table; `NOTECRAFT_LOCALE=en-XA` shows a pseudo-locale for layout checks. No translations ship yet.
- Ink drawing keeps a bounded mesh cache; `--perf-log` records frame times.
- `notecraft-cli`: `render` (PDF, HTML, PNG), `export`, `print`, `import-onenote`, `export-onenote`, `convert`, and `mcp`.

## Known limitations

OneNote-format notebooks (docs/gaps.md, File formats):

- Page versions are not shown; the reader does not expose older revisions of a page.
- Tags, attachments, and links are not in the search index of such a notebook.
- Shape fill and rotation are not written as OneNote shapes; a turned or filled shape becomes an ink outline, with a warning. Textured pens are written as plain pens.
- OneNote's own recycle bin is not used. NoteCraft keeps a bin of its own, so a page deleted in OneNote is not in it.
- The icon color of a gallery tag is not written, and the marker tag has no icon of its own in OneNote (it is written with its highlight color).
- Structure changes cannot be undone, and collapsed subpages are not remembered across restarts.
- A notebook changed in NoteCraft (a section moved into a group, a page moved, a section renamed) has not been opened in OneNote yet.

OneNote import:

- Not kept: the pen tip and height, header rows, table widths, shading and hidden borders, follow-up due dates, and rule line presets other than 1, 2, and 7. Merged table cells are counted and reported, and the cells stay single.
- `.onex` files are refused. Password protected sections, recordings, and recognized text wait for Phase 4.
- The notebook color, group colors, and some table of contents details have no sample yet.

Everything else (docs/gaps.md):

- Builds are not code signed (Windows) or notarized (macOS); see issue #5.
- Pen pressure is read on Windows only.
- PDF and HTML export do not shape complex scripts, and the text of exports is still English.
- Performance targets are measured headless only. Real laptop numbers per OS are open.
- Linux X11 with only a software renderer: the startup fix is built, not verified on a real machine.
- On macOS, clicking a `notecraft://` link starts NoteCraft but does not open the page yet.

Not yet verified in the app. These hand checks (docs/roadmap.md, hands-on checklist) are still open, so each feature below passes its tests but has not had the maintainer's hands-on look:

- Step 21: page links (styles, following, the page picker).
- Step 22: links through renames and the "renamed outside NoteCraft" bar.
- Step 23: search scopes, sorting, snippets, and attachment search.
- Step 24: note tags on each OS and Customize Tags.
- Step 25: Find Tags and Create Summary Page.
- Step 26: equations and the live preview.
- Step 27: highlight colors, date and time stamps, and the not-UTF-8 bar.
- Step 28: shapes.
- Step 29: the ruler.
- Step 30: touch and palm rejection, on Windows, Linux, and macOS.
- Step 31: Ink to Shape and Ink Replay speed.
- Step 32: the Quick Access Toolbar, Replay from Here, and the string table.

The Phase 1 hand checks (steps 1 to 20) are also still open. Step 20 records results and re-scores rows. PDF, HTML, and print output have not been looked at in viewers, browsers, and print dialogs on each OS.

## Upgrade notes

- No notebook is changed when you open it. Converting a notebook to OneNote format is opt-in per notebook, writes a backup zip next to it first, and can be undone by converting back.
- A notebook stored in OneNote format is edited in its `.one` files, so its pages are no longer plain files you can edit in a text editor. Convert it back to Markdown to get plain files again.
- Shapes are saved in a `shapes` list of the canvas block of a `.notecraft` page (docs/markdown.md section 3.4), so a page with a shape is a `.notecraft` page, not a `.md` page.
- New settings: `[history]` keys `keep`, `interval_minutes`, and `author`; your own page templates go in the `templates` folder of the settings folder; the Quick Access Toolbar items and place are remembered.
- The installers register the `notecraft://` URL scheme.
- Builds are unsigned: Windows builds are not code signed, and macOS builds are ad-hoc signed and not notarized (issue #5).

## Revision history

| Date | Change |
|---|---|
| 2026-12-07 | Created as a draft for v0.0.4 (unreleased). |
