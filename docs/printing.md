# Printing and PDF

> Stage: pre-alpha (Phase 2 closed; v0.0.3 next). Last reviewed: 2026-11-05. Last updated: 2026-11-10. Change: section 8 (new): File > Print through craft-print, the dialog, and hand-check steps (PR 3.7); earlier: PDF export engine landed, writer choice recorded (PR 3.6, section 7); earlier: Phase 2 close review (stage line, review date); earlier: stage line: Phase 1 merged into main (#55); earlier: project renamed to NoteCraft; earlier changes are in the revision history.

NoteCraft prints the same way the other craft apps do: render to PDF, then hand the PDF to `craft-print`, which talks to the operating system. One renderer serves Print, Export to PDF, and `notecraft-cli render --format pdf`.

Status: Export to PDF (PR 3.6, section 7) and File > Print with a preview (PR 3.7, section 8) are implemented; the hand check on real printers is still to do.

## 1. Pipeline

```text
page or section
  -> notecraft-engine::export::pdf   (L5)  lays out pages, draws text, ink, shapes, images
  -> PDF bytes
  -> Print:   notecraft (L7) -> craft-print -> winprint (Windows) or CUPS (macOS, Linux)
  -> Export:  craft-atomic write to the chosen path
```

- The PDF writer is `krilla`, chosen over `printpdf` (docs/architecture.md section 13.1). It lives in `notecraft-engine` so PDFs can be produced without a window (tests, and any future automation). It must not depend on egui.
- Printing lives in the desktop app (`notecraft`), because `craft-print` talks to the OS.
- Never depend on `winprint` directly; `craft-print` wraps it (AGENTS.md section 6).

## 2. Print dialog

The desktop app uses the print settings dialog from `craft-ui`, so it looks and behaves like the other craft apps:

| Setting | Values |
|---|---|
| Printer | from `craft-print`'s printer list |
| Pages | current page, current section, page selection |
| Paper size | Letter (default in the US locale), A4, Legal, others from the printer |
| Orientation | portrait, landscape |
| Scale | fit to page width (default), actual size (100%), custom percent |
| Include | page title and date (on by default), background paper lines (off by default), page color (off by default) |
| Copies | 1 to 999 |

Print Preview shows the paginated PDF in the dialog before printing.

## 3. Paginating an infinite canvas

OneNote pages have no fixed size, so NoteCraft cuts the canvas into paper-sized tiles:

1. Compute the page bounds: the union of all containers, ink, shapes, and images, plus a 0.5 inch margin.
2. Scale: in "fit to page width", scale so the bounds' width fits the printable width. In "actual size", 96 canvas units = 1 inch.
3. Cut into tiles top to bottom. Avoid cutting through a line of text: move a cut up to the nearest gap between text lines if one exists within 15% of the tile height. Ink and images may be cut.
4. Repeat the page title on the first tile only. Put "Page n of m" in the footer.

## 4. PDF content

| Object | How it is written |
|---|---|
| Text | Real text with embedded font subsets, so PDFs are searchable and copyable |
| Ink | Vector paths; pressure becomes variable-width outlines |
| Highlighter | Paths with multiply blend and 50% opacity |
| Shapes | Vector paths |
| Images | Embedded at original resolution, downsampled above 300 DPI at print size |
| File attachments | Icon and file name; optionally embedded as PDF file attachments (setting) |
| Links | Page links and URLs become PDF link annotations; page links to pages in the same export jump inside the PDF |

Color management through `craft-cms` is an optional feature (`color-managed`), off by default.

## 5. Implementation steps (Phase 3)

Full detail in build_plan/05-phase-3-polish-parity.md, PRs 3.6 to 3.8.

1. `notecraft-engine::export` (done, PR 3.6): page bounds, pagination, text, ink, images, links. Golden tests compare PDF text extraction, page counts, cut points, and link annotations; no rasterized comparison (no practical pure-Rust rasterizer for tests). Shapes wait for PR 3.1.
2. `notecraft`: File > Print with the `craft-ui` dialog and `craft-print`; Export > PDF.
3. The Printing workflow (`.github/workflows/printing.yml`) runs app and UI tests on Windows, macOS, and Linux for any change that touches printing.

## 6. Testing without a printer

`craft-print` can target a file or a virtual printer on CI. Tests assert that the print job is created with the expected PDF bytes and settings; they never require physical paper.

## 7. What the PDF engine does today (PR 3.6)

Written: `notecraft-engine::export` and `file.export_pdf` (File > Export > Export Page or Export Section). Print and Print Preview (PR 3.7, section 8) call the same `export_pdf` function. Writer: `krilla` (docs/architecture.md section 13).

How sections 3 and 4 are met:

- Pagination is as section 3 says, with these details. The 0.5 inch paper margin is the margin of the bounds. Fit to width shrinks and never enlarges, so a normal page (a 7.5 inch text column) prints at 100 percent on Letter and a little smaller on A4. The paper is the page style's size (an automatic size prints on Letter) unless the options name one. "Page n of m" counts the pages of the whole PDF, so a section export numbers straight through. A cut moves up to the nearest gap between text lines within 15 percent of the tile, else down into the bottom margin by at most 24 units, else up within 60 percent; only a page where text fills the whole range with no gap cuts through a line (side-by-side containers that overlap everywhere).
- The title is drawn only on the first PDF page of a page because it is the first thing on the canvas. The date under it is the page's `created` time when its frontmatter has one.
- Text is real text in font subsets with a `ToUnicode` map. Line breaking uses glyph advances only (no kerning, ligatures, or complex script shaping); a font that lacks a character falls to the next font.
- Links: a page link that resolves to a page in the same export is an in-document link to that page's first PDF page; a link to a page outside the export is shown as a link but has no target; `http`, `https`, and `mailto` links are URI annotations. Links on a single page export have only URI targets.
- Not done yet: shapes (the page model has none; `layout.rs` has a marked hook), embedding file attachments (the icon and name are drawn), pictures above the canvas texture size (pictures are drawn from the canvas's decoded copy, at most 2048 pixels on a side, so a very large picture is not at original resolution), text shaping, and the print dialog options Scale as a custom percent and Copies (the engine has `Fit::Percent`; the dialog is PR 3.7).

### 7.1 Trying it by hand

On each of Windows, macOS, and Linux:

1. Open a notebook with a page that has a heading, formatted text (bold, italic, a highlight, a link to a web address, a page link `[[Other Page]]`), a list, a table, a picture, an equation, a tagged paragraph (Ctrl+1), and some ink including a highlighter stroke over text.
2. File > Export, then Export Page. The save dialog starts with the page title and the PDF filter. Save it to the Desktop. A toast says how many pages were saved.
3. Open the PDF in a viewer (Edge or Acrobat on Windows, Preview on macOS, Evince or Okular on Linux, and once in a browser). Check the title and date, the layout against the canvas, the ink, and the highlighter (text under it stays readable).
4. Select text with the mouse and copy it into a text editor: it is real text, in reading order. Search the PDF for a word.
5. Click the web link: the browser opens. Export the section (File > Export > Export Section) with two pages that link to each other: clicking `[[Other Page]]` jumps to that page.
6. Make a long page (30 or more paragraphs): the PDF has several pages, no line of text is cut in half at the bottom of a page, and the footer reads Page n of m.
7. Try an empty page, a page with only ink, and a section with 20 pages: each exports without an error toast.

## 8. What printing does today (PR 3.7)

File > Print (Ctrl+P) and File > Print Preview open one dialog. Print sends the PDF that `export_pdf` writes through `craft-print`; "PDF file" saves the same PDF without a printer.

- Commands: `file.print` (with `printer` or `path` it prints, with neither the app opens the dialog), `file.print_preview` (with arguments it reports pages and sheets). Arguments: `scope` (page or section), `pages` (`1-3, 5`, section scope), `paper`, `orientation`, `scale` (fit, actual, percent with `percent`), `include_title`, `paper_lines`, `page_color`, `printer`, `copies`, `duplex`, `grayscale`, `path`.
- The engine queues the job (`Session::take_print_job`); the app's `PrintHost` (`apps/notecraft/src/printing.rs`) gives it to `craft_print::submit` on a worker thread. craft-print uses `lp` on macOS and Linux and the Windows print API on Windows.
- The preview is drawn from the same layout and cut points as the PDF, not read back from it (no practical pure-Rust PDF rasterizer), so it uses the window font and shows pictures as boxes.
- Not offered: collate, printer driver options, the printer's own paper list, per-locale default paper.

### 8.1 Trying it by hand

Do steps 1 to 8 on each of Windows, macOS, and Linux. Use a real printer, and also a "print to PDF" or virtual printer where the system has one.

1. Open a notebook whose section has at least three pages, one of them long (over a page of text) with a picture and ink.
2. Press Ctrl+P (or File > Print). The dialog opens with a preview on the right and the default printer chosen. No "Coming Soon" toast.
3. Check the preview: title and date, text, picture box, ink, "Page 1 of n". Use Next and Previous. Switch to Landscape, Legal, 50% custom scale, Rule lines: the preview changes each time.
4. Choose Current section: the sheet count grows. Choose Pages and type `2-3`: only those pages. Type `9`: a message says the page is not in the section and Print is disabled.
5. Pick the printer, set Copies to 2, Two-sided to long edge, Black and white, and click Print. A toast says it was sent. Check the print queue (Windows: Settings > Printers; macOS: the printer's queue window; Linux: `lpstat -o`) and the paper: two copies, two-sided, gray.
6. Click Print with a printer that is offline or removed (or unplug the network printer): the dialog stays open and says why. Nothing crashes.
7. Choose "PDF file", click Save as PDF..., save it. A toast gives the path. Open the PDF: text selectable, same pages as the preview. Cancel the save dialog once: the Print dialog stays open.
8. Press Esc: the dialog closes. Ctrl+P again remembers nothing from before except the printer list (it is looked up again).
9. Linux only: with no CUPS (`lp` missing) the dialog says no printers were found and Save as PDF still works.

## Revision history

| Date | Phase | Change |
|---|---|---|
| 2026-10-14 | -1 | Created. Pipeline, dialog, pagination, PDF content, Phase 3 steps. Same day: CLI print path moved to post-parity. |
| 2026-10-14 | -1 | Renamed the project from QNote 2.0 to NoteCraft (`.qnote` pages are now `.notecraft`); stated that NoteCraft is related to, but independent of, the ArtCraft apps. |
| 2026-10-18 | 1 | Stage line: Phase 1 merged into main (#55); the v0.0.2 alpha is next. |
| 2026-11-05 | 2 | Phase 2 close: reviewed (Last reviewed bumped), stage line set to Phase 2 closed. |
| 2026-11-07 | 3 | Section 7 (new): what the PDF engine does today and how to try it by hand; writer choice recorded (PR 3.6). |
| 2026-11-10 | 3 | Section 8 (new): what printing does today and how to try it by hand (PR 3.7). |
