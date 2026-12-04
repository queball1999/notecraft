# notecraft-onenote-import tests

Status: PR 3.17, written 2026-12-04. The maintainer's OneNote corpus
(`crates/notecraft-onenote/tests/corpus/`, docs/onenote-import.md section 7) does not exist yet.
Every test here maps a hand built OneNote tree (the reader's types), not a file read from disk.

## What is covered now

`map.rs` builds trees from the reader's types and checks the page text, one test per mapping
row of docs/onenote-import.md section 11.3. The engine (`crates/notecraft-engine/tests/onenote_import.rs`),
the CLI (`apps/notecraft-cli/tests/import.rs`), and the UI (`crates/notecraft-ui-egui/src/onenote_import_tests.rs`)
run the reader's byte level builders through the whole import.

## Goldens to add once `tests/corpus/` exists

`corpus_goldens.rs` is the marked place: it skips itself while the corpus folder is missing. For
each corpus file below, import it, and compare the page text (and the report page) with a checked
in golden under `tests/golden/<name>/`. A real file that disagrees with the mapping wins; change
the mapping and record it in docs/onenote-import.md section 11.

| Golden | Corpus file | What to check |
|---|---|---|
| `nb-groups` | the notebook with section groups | group order and names; the report line |
| `sec-basic`, `page-basic` | a section with a page and subpages | names, levels, dates (`created`, `modified`) |
| `page-style` | the Layout page | paper size; page color and rule lines in the report |
| `outline-layout`, `outline-nesting` | outlines | container x, y, width; indent without a list |
| `text-format`, `text-styles` | formatted text and styles | marks, heading levels, the real style names |
| `lists` | bullets and numbers | number styles and restarts |
| `links`, `links-onenote` | hyperlinks and page links | where text link targets are stored; the `onenote:` syntax (decision 9) |
| `tags-default`, `tags-custom` | note tags | label and shape to slug; custom tags; checked state |
| `tables` | tables | widths, shading, merged cells, multi-paragraph cells |
| `equations` | equations | what the math run text looks like |
| `ink-canvas`, `ink-inline`, `shapes` | ink and shapes | expected output is the report counts only |
| `pictures`, `pictures-bg` | pictures and a background picture | formats, crop and rotation report lines |
| `attachments`, `printouts` | files, audio, video, printouts | the file and report lines |
| `versions`, `recycle`, `conflict` | history, deleted and conflict pages | skipped pages are counted |
| `encrypted` | a password protected section | the plain message and nothing else from the section |

Also re-check: `Taken` name collisions on real names, the GUID layout `links.rs` scans for in
`onenote:` URLs (unverified against real files), and the section names (the reader does not
expose the file name or the section color).
