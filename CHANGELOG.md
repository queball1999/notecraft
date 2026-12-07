# Changelog

All notable changes to NoteCraft are listed here. Versions follow [Semantic Versioning](https://semver.org/). Pre-1.0 releases may change anything.

## Unreleased (v0.0.4, beta)

Phase 3 (polish and parity), not released. The version number has not been bumped and no tag exists; the maintainer has not approved cutting v0.0.4. This section lists what is on the Phase 3 branch.

### Added

- Shapes: Draw > Shapes opens a gallery of 16 presets. Draw, resize, turn, and move them; set Shape Fill, Shape Outline, and Shape Weight; shapes are saved in the page file. Draw > Ruler draws straight pen and highlighter lines along its edge, and turns with the mouse wheel or a two-finger twist.
- Ink to Shape turns a drawn outline into the matching shape (rectangles, rounded rectangles, ellipses, triangles, diamonds, parallelograms, trapezoids, pentagons, hexagons, stars, clouds, and more), and undo brings the ink back. Ink Replay plays a page's strokes back in drawing order, with a speed control (0.5x to 4x), a slider, and Replay from Here on a right click.
- Selection tools: lasso and rectangle selection across strokes, shapes, pictures, files, and containers; move, delete, recolor, Arrange (bring forward and send backward), snapping to a grid and guides, and Insert Space.
- Table editing (add, delete, and move rows and columns, Header Row, cell-aware Tab and Enter, and a Table Layout tab) and spell check with a bundled US English word list.
- Notebook Recycle Bin with restore, empty, and a 60 day purge; page versions (History > Page Versions) with a read-only view and restore; page templates (Insert > Page Templates) with built-in categories and your own `.md` templates.
- Export and print: export a page or section to PDF (shapes, textured pens, pictures from the original files, and attachments are included); export a page or section as a single-file HTML page; export a notebook as a zip; File > Print (Ctrl+P) with a preview, through the OS print system; File Printout inserts the pages of a PDF as pictures.
- `notecraft://` links with Copy Link to Page, a second window (New Window), a single running app that a second launch hands its path or link to, and a Quick Access Toolbar that can sit above or below the ribbon, with reorderable items, Font, Font Size, Text Highlight Color, Font Color, and Pen Color boxes.
- Touch: one finger pans and two fingers zoom and pan, Draw with Touch, and palm rejection while a pen is in use.
- Localization plumbing: every user-facing string is in a string table, with a pseudo-locale (`NOTECRAFT_LOCALE=en-XA`) to test layout. No translations ship yet.
- Performance work on ink drawing (a bounded mesh cache), a `--perf-log` option, and benchmarks for the performance targets.
- Command line: `notecraft-cli render` (PDF, HTML, or PNG), `export`, `print`, `import-onenote`, `export-onenote`, `convert`, and `mcp`, an MCP server over stdio that runs the same commands as the app.

### OneNote import

- Open OneNote `.one` sections, `.onepkg` packages, and notebook folders (`.onetoc2`) with File > Open or by dropping them on the window, or with `notecraft-cli import-onenote`. The result is a new notebook with an Import report page that lists what was approximated or left out.
- Imported: text and formatting, styles (built-in heading, quote, and code styles), lists and levels, tables (merged cells are counted and reported, the cells stay single), pictures, attached files, file printouts, note tags, equations (as LaTeX), page links and link targets, page color, rule lines (presets 1, 2, and 7), section colors, and section groups.
- Ink is imported with its pen look (color, width, and the highlighter), and shapes are imported as shape objects.

### Saving and storing in OneNote format

- File > Export writes a section (`.one`), a package (`.onepkg`), or a notebook folder of OneNote files, each with an export report that names what OneNote cannot hold. File > Save As copies a notebook to another format. `notecraft-cli export --format onenote-section|onenote-package|onenote-notebook` does the same.
- A notebook can be stored in OneNote format and switched back at any time, from the Notebook Properties dialog (name, color, folder, and storage format) or `notecraft-cli convert`. A conversion shows a report first, keeps a backup zip, is journaled so a crash is rolled back or finished on the next open, and adds a Conversion report page.
- Opened in OneNote desktop (Microsoft 365, Windows) by the maintainer, the files made by NoteCraft open with no error and no sync mark for: text, lists and nesting, tables, pictures, attachments, links, non-ASCII text, note tags (including custom tags with their icon shape and colors), ink, shapes, page color, rule lines, and ink drawn over text.
- Drawing and editing work in a notebook stored in OneNote format: strokes and shapes are written when the page is saved. A page that has shapes OneNote cannot keep as shapes (turned, filled, or of a kind OneNote does not have) asks first, then writes them as ink outlines.
- Structure changes (add, rename, move, indent, and delete pages, sections, and groups), search, and the Recycle Bin work in a notebook stored in OneNote format. Pages and sections you did not change stay byte for byte as they were.
- Edits made in OneNote reload in NoteCraft; if you have unsaved text, a conflict bar offers both versions.

### Changed

- User-facing messages come from the string table instead of being written in the code.

### Known limitations

- Builds are not code signed (Windows) or notarized (macOS); see issue #5.
- The Phase 3 hand checks (steps 21 to 32 of the hands-on checklist in docs/roadmap.md) have not been done in the app: links, search, tags, Find Tags, equations, highlight colors, shapes, the ruler, touch, Ink to Shape, Ink Replay speed, the Quick Access Toolbar, and the string table.
- In a notebook stored in OneNote format: page versions are not shown (the reader does not expose older revisions of a page), OneNote's own recycle bin is not used (NoteCraft keeps a bin of its own, so a page deleted in OneNote is not in it), attachments, links, and tags are not in the search index, structure changes cannot be undone with Ctrl+Z, and collapsed subpages are not remembered across restarts.
- OneNote shapes are written without fill and rotation, so a turned or filled shape becomes an ink outline (with a warning). Textured pens are written as plain pens. The icon color of a gallery tag is not written (OneNote draws each icon itself), and the marker tag has no icon of its own in OneNote.
- OneNote import does not keep the pen tip and height, header rows, table widths, shading, hidden borders, follow-up due dates, or rule line presets other than 1, 2, and 7. `.onex` files are refused, and password protected sections and recordings are reported, not imported (Phase 4).
- Pen pressure is only read on Windows; macOS and Linux use speed-based width.
- Complex scripts are not shaped in PDF and HTML export, and the text of exports is still English.
- Performance targets are measured headless only; the real laptop measurements per OS are open.
- Linux X11 with only a software renderer: the startup fix is built but unverified on a real machine.

## 0.0.3 - 2026-11-05

Release at the end of Phase 2: page links, search, and note tags, plus file safety work.

### Added

- Page links: type `[[` to pick a page, or write `[[Page]]`, `[[Page|shown text]]`, or `[[Section/Page]]`. Links resolve in OneNote's order, show as ambiguous (dotted) or missing (dashed), follow on click, and create a missing page on click.
- Links keep working when a page or section is renamed or moved in NoteCraft (one undo step, setting `links.update_on_rename`), and NoteCraft offers to fix links after a page is renamed outside it.
- `.notecraft` pages get a stable `notecraft.id`, `created`, and `modified` in their frontmatter on first save.
- Search across notebooks (Ctrl+E) with OneNote's scopes (page, section, section group, notebook, all notebooks), snippets, sorting, and attachment search by name and `type:`.
- Note tags: the full default gallery with original icons, Home > Tags, Ctrl+1 to Ctrl+9 and Ctrl+0, and Customize Tags (edit, add, hide, reset, and reorder tags).
- Find Tags: the Tags Summary pane, grouped by tag, section, title, or date, with the search scopes, and Create Summary Page.
- Equations (Insert > Equation, Alt+=) stored as LaTeX math, with a live preview while you edit a formula.
- Text highlight colors (yellow is `==text==`, other colors are `<mark>`), and Insert Date, Time, and Date and Time (Alt+Shift+D, T, F).
- Find on page (Ctrl+F, F3, Shift+F3).
- `notecraft-cli search` (with `--tag`, `--limit`, `--scope`, `--json`) and `notecraft-cli index [--rebuild]`.

### Changed

- Saving follows typing: 1.5 seconds after the last edit, at most 30 seconds while typing goes on.
- `notecraft-cli check` resolves links the same way the app does.

### Fixed

- A page that is not UTF-8 text (UTF-16 or Windows-1252) opens read-only and correctly decoded, instead of with replacement characters; Convert to UTF-8 keeps a copy of the original first. Edits to read-only pages are refused instead of being lost.
- A failed save is shown (toast and status bar) instead of being silent.
- Unsaved edits follow a page through rename, move, and delete; a page deleted or moved outside NoteCraft is never recreated silently.
- The crash recovery journal keeps its entries across updates and different spellings of a path.

### Known limitations

- Builds are not code signed (Windows) or notarized (macOS); see issue #5.
- Equations, links through renames, Customize Tags, and Find Tags have not yet had the maintainer's hands-on check; see steps 21 to 27 of the hands-on checklist in docs/roadmap.md.
- Find Tags groups by the page's modified date, not the day each tag was added.
- Date and time stamps use US format.

## 0.0.2 - 2026-10-19

Alpha release at the end of Phase 1. NoteCraft now opens, edits, and saves real notebooks on disk in its markdown-first format.

### Added

- Notebook folders read from disk, with a rebuildable index that keeps the navigation fast and current; frontmatter titles shown in the page list.
- Create, rename, move, color, and delete notebooks, section groups, sections, and pages; deleted items go to the notebook trash; collapse and expand subpages.
- Markdown read and minimal-diff write: saving changes only the bytes you edited. `.notecraft` pages with a canvas block for ink, container positions, pictures, and files; a `.md` page is promoted when it gets canvas content, and can be converted back.
- Text editing in containers (caret, selection, IME, clipboard, move, resize) and formatting commands (bold, italic, strikethrough, underline, sub and superscript, highlight, color, size, family, headings, lists, indent, tasks, quote, code, alignment).
- Ink: pen, highlighter with a true multiply blend, pencil and textured pens, stroke and point erasers, smoothing, an editable pen list, the Eyedropper, and pen pressure on Windows.
- Pictures (PNG, JPEG, WebP, SVG) and file attachments: insert, paste, drag and drop, place freely, resize, and open.
- Undo and redo for typing, ink, page style, and notebook changes.
- Auto-save every 30 seconds and on focus loss, crash recovery, and a conflict bar when a page changes on disk.
- Page style (rule lines, rule line color, page color, paper size) saved in the page frontmatter.
- What's New dialog on the first launch after an update.
- `notecraft-cli` `info`, `text`, `check`, and `run --page` on notebooks.
- Fuzz targets and property tests for every page parser.

### Changed

- Bold text is drawn with the OS bold face when one is found, instead of overstriking.

### Fixed

- Linux: when the only Vulkan adapter is a software renderer (llvmpipe), NoteCraft uses the GL backend instead of aborting at startup in winit. `WGPU_BACKEND` still wins.

### Known limitations

- Builds are not code signed (Windows) or notarized (macOS); see issue #5.
- Pen pressure is only read on Windows; macOS and Linux use speed-based width.
- Several checks that need a person at a real machine (real pen, IME, OS dialogs, screen readers, macOS and Linux dark mode) are still open; see the hands-on checklist in docs/roadmap.md.

## 0.0.1 - 2026-10-15

Internal test release at the end of Phase 0. It proves the release pipeline end to end with the real interface. The app shows mock notebooks only: it does not read or write notes yet (that is Phase 1).

### Added

- Main window on wgpu with saved size and position, logging, and `--version`.
- Command registry: every button and shortcut runs a command with a stable id; commands that are not built yet show a "Coming Soon" tooltip and toast.
- Four theme presets after OneNote 2016, 2019, 2021, and Microsoft 365, each in light and dark, following the system dark mode by default, with the OS UI font.
- Ribbon with the File, Home, Insert, Draw, History, Review, View, and Help tabs and original icons; collapse (Ctrl+F1), key tips, Ribbon Display Options, and the simplified ribbon.
- Font and size boxes listing the installed fonts, Office-style color menus with Recent Colors and a Colors dialog, and Styles and Tags galleries.
- Notebook list, colored section tabs, and page list with subpages, placed as each preset places them.
- Canvas with pan, zoom, rule lines and grids, dotted paper, the ruled margin line, paper sizes, and a Rule Lines menu of paper thumbnails.
- Start page with recent notebooks and pages, open dialogs for notebooks, `.md`, and `.notecraft` files, and opening a path passed at launch.
- Status bar with page and zoom, full page view (F11), and the OneNote default shortcut map.
- Keyboard navigation, focus rings, and screen reader names for every control.
- File backstage About page with version and build details, licenses, and a Copy button for bug reports.
- `notecraft-cli` with `commands` and `run`, and a minimal local control channel for UI tests (`notecraft --control <port>`).
