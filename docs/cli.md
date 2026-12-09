# notecraft-cli reference

> Stage: pre-alpha (Phase 2 closed; v0.0.3 next). Last reviewed: 2026-11-05. Last updated: 2026-12-09. Change: `mcp --connect HOST:PORT` and the auto mode moved into the build plan (PR 3.23, docs/mcp.md section 7); `find_commands` tool; earlier: exit code 7 (partial result): `import-onenote` names each page or section it could not read on stderr and exits 7, `unread` and `partial` in its JSON (fix/onenote-saved-page-reference); earlier: search snippets are plain text; exit code 3 is "not found" in the help as in the table; `run` without `--page` refuses in a notebook folder; `section.new` and its blank page documented (fix/cli-handcheck); earlier: a bare `search --tag` lists every tagged item, `export --report <file>` (fix/handcheck-minor); earlier: `export --format markdown [--page <page>|--section <path>]` (feat/markdown-export-saveas); earlier: `search --tag` and a search without a query work on a notebook stored in OneNote format (feat/onenote-native-gaps-2); earlier: the subcommands work on a notebook stored in OneNote format (feat/onenote-native-gaps-1); earlier: `run` loads and saves custom note tags in the app's settings file, an in-session search refreshes a stale index, and the session clock is local time (fix/hands-on-report-1); earlier: `convert` adds a Conversion report page (`--no-report-page` leaves it out), falls back for the backup zip, and repairs an interrupted conversion on open (feat/notebook-properties); earlier: `export --format onenote-*`, `export-onenote`, and `convert` landed (PR 3.20); earlier: `import-onenote` landed (PR 3.17); earlier: `mcp` landed (PR 3.15); earlier: `render`, `export`, and `print` landed (PR 3.14); earlier: Phase 2 close review (stage line, review date); earlier: `search` and `index` landed (PR 2.11) and `check` resolves page links with the app's LinkIndex; earlier: opening a page file shows it (fix/open-page-file): the notebook it belongs to, else a loose page view; a missing path is an error with an offer to drop the recent entry; earlier: PR 1.16 landed (info, text, check, run --page); the CLI follows the related craft apps; `commands` and `run` landed (PR 0.13); the other subcommands are scheduled in Phases 1 to 3; the desktop app's arguments are documented.

`notecraft-cli` is the command-line companion to the desktop app. It runs the same engine without a window, so it is good for scripts, CI, and agents.

Status: the `notecraft-cli` binary and `--version` landed in Phase -1; `info`, `text`, `check`, and `run --page` landed in PR 1.16. OneNote has no command line, but the CLI now follows the related craft apps (WordCraft's wordcraft-cli has convert, info, text, inspect, render, run, commands, and mcp): a deliberate exception to the OneNote-only scope rule, for the CLI and its MCP server only (maintainer decision, 2026-10-15). `commands` and `run` landed in Phase 0 (PR 0.13); the rest arrive with the engine work they use, as the Phase column says. `mcp` landed in PR 3.15. `mcp --connect` and the auto mode are in the build plan since the agent-drivable request of 2026-12-08 (PR 3.23, docs/mcp.md section 7).

## Desktop app arguments

The desktop app takes a notebook or page to open, as OneNote opens a file handed to it by the OS (file associations and "Open with"):

```sh
notecraft [--help] [--version] [<notebook folder or page file>]
```

- A folder opens as a notebook (`file.open_notebook`). A `.md` or `.notecraft` file opens as a page (`file.open`): the app looks for the notebook it belongs to (the nearest folder above the file that has a `.notecraft/` folder), opens that notebook (or switches to it if it is open already), and shows the page. A file outside any notebook opens on its own as a loose page: it is shown and editable and saves in place, with no notebook around it, and no `.notecraft/` folder is created next to it. A relative path resolves against the current directory.
- With no path, or if the path cannot be opened (missing, wrong file type, or not valid UTF-8), the app starts anyway, shows an error toast for a bad path, and reopens the last recent item. A recent item whose notebook or file no longer exists shows a "Not Found" message with a choice to remove it from the recent list (`file.recent.remove`); sample notebooks are never shown in its place.
- `--help` and `--version` print to stdout and exit 0. An unknown option or a second path prints the error and usage to stderr and exits 2. `--` ends the options.

## Global options

| Option | Meaning |
|---|---|
| `--notebook <path>` | Notebook folder to use (default: current directory if it is a notebook) |
| `--json` | Machine-readable output |
| `--quiet` | Errors only |
| `--log-level <level>` | `error`, `warn`, `info`, `debug`, `trace` (default `warn`) |
| `--version` | Print version and build info |

## Subcommands

| Command | What it does | Phase |
|---|---|---|
| `notecraft [<notebook folder or page file>]` | Open a notebook or page in the desktop app at launch (the desktop binary, not the CLI) | Phase 0, PR 0.13 |
| `notecraft-cli commands [--json]` | List every command id, label, status, and arguments | Phase 0, PR 0.13 (landed) |
| `notecraft-cli run [--sample] --cmd 'id={json}' ...` | Run commands headlessly on an empty session (or the sample notebooks) | Phase 0, PR 0.13 (landed) |
| `notecraft-cli info` | Notebook, section, and page counts and format version | Phase 1, PR 1.16 (landed) |
| `notecraft-cli text <page>` | Print a page's plain text | Phase 1, PR 1.16 (landed) |
| `notecraft-cli check` | Validate a notebook: unparseable pages, broken links, missing attachments | Phase 1, PR 1.16 (landed) |
| `notecraft-cli run --page <page> --cmd <id> ...` | Run commands against a page of a notebook and save it | Phase 1, PR 1.16 (landed) |
| `notecraft-cli search <query> [--tag <t>]... [--limit <n>] [--scope <s> --in <path>] [<folder>]` | Ranked full-text search, or tagged items | Phase 2, PR 2.11 (landed) |
| `notecraft-cli index [--rebuild] [<folder>]` | Update or rebuild `index.sqlite` | Phase 2, PR 2.11 (landed) |
| `notecraft-cli render <page> --format pdf\|html\|png [--out <file>] [--paper <p>] [--orientation <o>]` | Render a page | Phase 3, PR 3.14 (landed) |
| `notecraft-cli export [<notebook>] --format zip\|html\|pdf\|markdown [--page <page>] [--section <path>] [--out <path>] [--report <file>]` | Export a whole notebook | Phase 3, PR 3.14 (landed) |
| `notecraft-cli import-onenote <file> --out <folder>` | Convert a OneNote file into a new notebook folder | Phase 3, PR 3.17 (landed) |
| `notecraft-cli print <page> --printer <name> [--copies <n>]`, `print --list-printers` | Print through craft-print | Phase 3, PR 3.14 (landed) |
| `notecraft-cli mcp [--notebook <path>] [--allow-destructive]` | MCP server over stdio, headless | Phase 3, PR 3.15 (landed) |
| `notecraft-cli mcp --connect HOST:PORT` | MCP bridge to a running app started with `--control PORT`; with no flag, auto mode | Phase 3, PR 3.23 (specified) |

### `commands`

`notecraft-cli commands` prints one line per registered command, sorted by id: id, status (`ready` or `coming_soon`), label, and arguments. With `--json` it prints one JSON array; each entry has `id`, `label`, `description`, `status`, `shortcut`, `undoable`, and `args` (each with `name`, `type`, `required`, `description`).

### `mcp`

`notecraft-cli [--notebook <path>] mcp [--allow-destructive]` runs a Model Context Protocol server on stdin and stdout, so an AI agent can read and edit a notebook. It serves the `--notebook` folder (or the current folder if it is a notebook) and runs until stdin closes. Without `--allow-destructive`, the tools that delete or move notes are not offered and the matching commands are refused. `--connect` (the bridge to a running app) is refused with exit code 2 until PR 3.23 step e lands (docs/mcp.md section 7). `--log-level info` writes one line per request (method, tool name, outcome, time) to stderr. The protocol, tools, resources, limits, and safety rules are in docs/mcp.md, section 6.

### `run`

`notecraft-cli run [--sample] --cmd 'id={json}' [--cmd ...]` runs each command in order through the same registry the desktop app uses, on an empty session. `--sample` loads the built-in sample notebooks instead. Each `--cmd` is a command id, optionally followed by `=` and a JSON value for its arguments; `--cmd` is repeatable and a bare id passes no arguments. Each command prints one JSON line: `{"id":..., "ok":true, "value":...}` on success, or `{"id":..., "ok":false, "error":..., "message":...}` on failure. The run stops at the first command that fails and exits with that failure's code. Limits: each `--cmd` is at most 16 KB and a run takes at most 1000 of them (exit code 6 beyond that). With `--page <page>` (PR 1.16) the commands run against that page of the `--notebook` instead, and the page is saved afterwards; nothing is saved if a command fails, and exit code 5 means the file changed on disk. Without `--page` nothing is ever saved, so `run` refuses to start (exit 2, the message says to pass `--page`) when `--notebook` is given or the current folder is a notebook, rather than run typing commands that would be dropped; `--sample` still runs anywhere. If commands open a notebook themselves (`file.open_notebook`) and change pages, the run ends with a note on stderr that the changes were not saved. To add a page and type on it, run `page.new` and the typing commands with `--page` naming a page in the section that should get it: `page.new` shows the new page, the typing lands there, and the result line `{"ok":true,"saved":[{"page":...,"outcome":"saved"}]}` names the page that was written. `section.new` makes the section with one blank page, `Untitled Page.md`, as OneNote does when a section is added; the page stays empty until something is typed on it. `info` prints the notebook name, id, path, format version, and section, group, and page counts; `text` prints the page without markdown syntax; `check` prints one line per problem (`path: kind: message`) and ends with a summary unless `--quiet`.

Custom note tags made with `tag.custom_add` are saved to the `[tags]` section of the app's `config.toml` (other keys are kept; `NOTECRAFT_NO_PREFS=1` turns it off), so the next `run`, and the app, show them by name. Insert Date and Time, and the created time of a new page, use the machine's local time (the OS zone; UTC where it cannot be read); files record the time with its offset.

```sh
notecraft-cli run --sample --cmd 'view.zoom={"percent":150}' --cmd view.zoom_in
```

### `search`

`notecraft-cli search <query> [--tag <t>]... [--limit <n>] [--scope <s> --in <path>] [<notebook folder>]` calls the same `notecraft_engine::search::search` the desktop app uses, on the notebook's `.notecraft/index.sqlite`, which it brings up to date first (the same refresh as `index`). The notebook folder is the trailing argument or `--notebook`, not both.

- Text output is two lines per hit: `<page path>  <title>`, then the snippet indented by four spaces. Hits are best match first. No hits prints `No matches.` (exit 0).
- `--limit <n>` is 1 to 500 (the engine's `MAX_RESULTS`), default 20. When more matched, `truncated` is true in JSON and a note goes to stderr.
- `--tag <t>` (repeatable, `#` optional, case-insensitive) keeps only pages that carry any of the note tags. Each JSON hit then has a `tags` list. Attachment hits are left out when `--tag` is used. The engine caps a search at 500 hits before the tag filter runs.
- With `--tag` and an empty query (leave the query out when no notebook folder is given, or pass `""`), it lists the tagged items instead, in notebook order: `<path>  <title>  #<tag> [x] <text>`.
- A bare `--tag` (no tag name: last on the line, or followed by another option) means any note tag. `notecraft-cli search --tag --notebook <folder>` lists every tagged item, the same list as OneNote's tag summary; with a query it keeps the hits on pages that carry any tag. `--tag=` and `--tag "#"` are still errors. Put the notebook folder before a bare `--tag` or pass it with `--notebook`, since a word after `--tag` is read as the tag name.
- `--scope notebook` (default), `section`, `group`, or `page`, with `--in <path>`: a section folder path for `section` and `group` (`group` searches the section group that holds that section), a page id, path, or link target for `page`. A missing section is exit 3.
- `--json` prints `{"ok", "query", "tags", "scope", "count", "truncated", "hits": [{"kind", "path", "page_id", "title", "section", "rank", "modified", "snippet", "highlights": [[start, end]], "tags"?}]}`. The tagged-item form has `items` instead of `hits`: `{"path", "page_id", "title", "section", "tag", "text", "checked", "modified"}`.

### `index`

`notecraft-cli index [--rebuild] [<notebook folder>]` runs the full index refresh plus the text, link, and tag passes the app runs. With `--rebuild` the index file is deleted first and everything is read again. It prints one line (`Updated|Rebuilt the index of <name>: N pages, N links (N unresolved), N tagged items in N tags.`); with `--json`: `{"ok", "rebuilt", "pages", "indexed_text", "links", "unresolved_links", "tagged_items", "tags"}`. The index is only a cache: deleting it loses nothing.

### `render`

`notecraft-cli render <page> --format pdf|html|png [--out <file>] [--paper auto|letter|legal|a4|a5] [--orientation portrait|landscape]` writes one page. `<page>` is a page id, a notebook-relative path, a link target, or the path of a page file (it opens in its own notebook, or on its own as a loose page). It runs the engine's `file.export_pdf` and `file.export_html`, the same code as File > Export.

- `pdf` and `png` need `--out`. `html` without `--out` prints the document to stdout (also with `--quiet`); with `--json` it is in the `html` field.
- `png` is the first page of the page's PDF, drawn by the `hayro` rasterizer the engine uses for File Printout (the desktop app paints with wgpu and has no headless painter). A page that spans several PDF sheets prints a note and only the first sheet is written. `--out` must end in `.png`.
- `--paper` and `--orientation` apply to `pdf` and `png`. A bad value is exit 2; a missing page is exit 3.
- Text output is `Wrote <file> (<n> bytes) from <page>.`; `--json` prints `{"ok", "format", "page", "path", "bytes", "pdf_pages", "html", "note"}`.

### `export`

`notecraft-cli export [<notebook folder>] --format zip|html|pdf|markdown [--page <page>] [--section <path>] [--out <path>] [--report <file>]` exports the notebook (the folder is the trailing argument or `--notebook`, not both).

- `zip` runs `file.export_zip`: the notebook folder minus the search index, nested under one folder named after the notebook. `--out` is the file (default `<notebook name>.zip` in the current folder).
- `html` and `pdf` write one file per section that has pages, into the folder `--out` (default `<notebook name>-html` or `<notebook name>-pdf`, created if needed). Files are named after the section path (`Projects/Alpha` becomes `Projects - Alpha.pdf`). With `--section <path>` (a section folder path relative to the notebook), one section is written to the file `--out` (default `<section>.html` or `.pdf` in the current folder). An unknown section is exit 3. Empty sections are skipped and named on stderr. `--paper` and `--orientation` apply to `pdf`.
- `--json` prints `{"ok", "format", "notebook", "target", "count", "files": [...], "skipped": [...]}`; each file entry is the engine command's result plus `section`.

#### OneNote formats

`--format onenote-section|onenote-package|onenote-notebook` writes OneNote files (`file.export_onenote_section`, `file.export_onenote_package`, `file.export_onenote_notebook`). `--out` is the `.one` file, the `.onepkg` file, or a new or empty folder (defaults: `<notebook name>.one`, `.onepkg`, `<notebook name>-onenote`). `--section <path>` picks the section for `onenote-section` (a bad combination with the other formats is exit 2). The result lists what OneNote cannot hold per page (`report` in `--json`). `notecraft-cli export-onenote` is `export` with `onenote-package` as the default format.

#### Markdown

`--format markdown` runs `file.export_markdown`: the notebook (default `--out` `<name>-markdown`), one section (`--section`, default `<section>-markdown`), or one page (`--page`, a page id, title, or path; default `<page>.md`, or a folder of that name when the page has attachments). It works on a Markdown notebook (a copy) and on one stored in OneNote format (through the import mapping). Text output prints `Wrote ...` and the lines Markdown has no form for; `--json` has the same in `files[0]` (`findings`, `report`, `report_path`). `--page` is for markdown only and cannot be combined with `--section` (exit 2); an unknown section or page is exit 3. See docs/onenote-write.md section 26.

#### The report file

`--report <file>` (markdown and the OneNote formats; exit 2 with the others) passes the command's `report` argument: the report is also written to that text file, always, with the line `Nothing was left out.` when the export lost nothing, and `report_path` in the result names it. Without `--report` no file is written and `report_path` is `null`; the lines are still printed (and are in `report` with `--json`). The app works the same way: its export shows the lines in the report dialog when there are any and writes no file (docs/onenote-write.md 28.7).

### `convert`

`notecraft-cli convert [<notebook folder>] --to markdown|onenote [--yes] [--no-backup] [--no-report-page]` switches a notebook between the Markdown folder and OneNote format (`notebook.convert`). Without `--yes` it prints what would be left out and exits 3 without changing anything. With `--yes` it makes a backup zip next to the notebook (when that cannot be written it falls back to `.notecraft/history/convert/` and says so; it stops only when neither works; `--no-backup` skips it), keeps the old files in `.notecraft/history/convert/`, switches, and adds a "Conversion report" page to the notebook (`--no-report-page` leaves it out). The file moves are journaled (`.notecraft/convert.journal`), so a crash in the middle is repaired the next time the notebook is opened by the app or any subcommand. `info` shows the storage format.

#### Notebooks stored in OneNote format

Every subcommand that reads a notebook works on one stored in OneNote format: `info`, `text`, `check`, `search`, `index`, `render`, `export`, and `run --page`. The notebook is opened through the engine (`file.open_notebook`), so page ids are the session's own and the page paths shown are `<section>/<title>.md` (a name, not a file). Write commands go through the engine commands that the app uses (`text.insert`, `page.new`, `page.rename`, `page.move`, `page.delete`, `section.*`, `tag.apply`, and the rest of `commands`), then the save writes the `.one` file. `search --tag`, a search without a query, and `type:pdf` style filters work too: the OneNote search index holds note tags, page links, and attachments as well as text (docs/onenote-write.md 23.3), and the hits show `<section>/<title>.md` paths. Not available: a page that would lose something in OneNote format is not saved until `notebook.onenote_confirm_save` is run for it (the error says so). See docs/onenote-write.md sections 22.7 and 23.3.

### `import-onenote`

`notecraft-cli import-onenote <file> --out <folder>` converts a OneNote file (`.one`, `.onetoc2`, or `.onepkg`; the type is read from the content) into a new notebook folder. It runs the engine's `file.import_onenote` on an empty session, the same code as File > Open.

- `--out` is required. The folder must not exist or must be empty; a folder with files in it is refused and left alone (exit 2).
- The new notebook starts with an `Import report` section. It lists everything that was left out and why (ink, shapes, page color, rule lines, merged cells, crop, rotation, and printouts are not imported; text link targets are kept as text).
- `.onex` is refused with a message. A password protected section is named in the report.
- Text output is `Imported <n> pages in <n> sections to <folder>.` plus a pointer to the report when something was left out; `--json` prints the command result (`path`, `out`, `sections`, `pages`, `groups`, `deleted_pages`, `skipped_sections`, `failed_pages`, `unread`, `custom_tags`, `report_page`, `has_findings`, `failed_attachments`, `warnings`) plus `ok` and `partial`.
- A page or section the file holds but the import could not read (password protected, damaged, or a page OneNote lists whose content is not in the file, docs/onenote-write.md section 30) is not imported. The notebook is still written, and the import is not a success: each one is named on stderr (`notecraft-cli: warning: the page <section> / <title> could not be read and is not imported: <reason>`, also with `--quiet` and `--json`), `unread` lists them (`what`, `kind` page or section, `reason`), `partial` is true, and the exit code is 7.
- The MCP server does not offer the command (it writes a new folder).

### `print`

`notecraft-cli print <page> --printer <name> [--copies <n>] [--scope page|section] [--duplex default|off|long|short] [--grayscale] [--paper <p>] [--orientation <o>]` builds the PDF with the engine's `file.print` and sends it through `craft-print`, as the desktop app does. A printer must be named: with no `--printer` the command exits 2, and nothing is ever sent to the default printer. `--copies` is 1 to 999.

- `--out <file.pdf>` prints to a PDF file instead of a printer (no printer is touched); give `--printer` or `--out`, not both.
- `notecraft-cli print --list-printers` lists the printers `craft-print` finds, the default marked `(default)` (`--json`: `{"ok", "count", "printers": [{"name", "default"}]}`). It takes no page.
- `--json` prints the engine result (`destination`, `printer` or `path`, `pages`, `sheets`, `bytes`) plus `ok`, `page`, and the printer's `receipt`. A printer error is exit 1.

### `check` and page links

`check` resolves `[[links]]` with `notecraft_markdown::LinkIndex`, the resolver the app uses (path, then path from the linking page's folder, base name, case and Unicode folding, frontmatter aliases). A link that matches nothing is a `broken_link` problem (exit 1); a link that matches several pages is only a warning naming the candidates.

`<page>` accepts a page id, a notebook-relative path, or a page link target.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success |
| 1 | General error |
| 2 | Bad arguments |
| 3 | Not found (notebook, section, page, command id); `convert` without `--yes` (needs confirmation) |
| 4 | Command is "Coming Soon" |
| 5 | Conflict (file changed on disk); nothing is written |
| 6 | Limit exceeded (input too large) |
| 7 | Partial result: done, but not all of it (`import-onenote` wrote the notebook while some pages or sections of the file could not be read; each is named on stderr) |

In use today: all of them. 3 is for anything a name or path does not find: a missing notebook folder, an unknown page (`no page matches ...`) or section, and an unknown command id in `run`; an unknown subcommand or option is 2. 2 also covers a page name that matches more than one page; `check` exits 1 when it finds problems. 7 is used by `import-onenote` only; with `--json` its output is the normal result with `"ok": true` and `"partial": true`, not an error object. With `--json` the error names are `invalid_args` (2), `not_found` (3), `coming_soon` (4), `conflict` (5), `limit_exceeded` (6), and `error` (1). `--help` prints the same table.

## Examples

```sh
notecraft-cli --notebook ~/Notes/Work render "Meeting notes" --format pdf --out meeting.pdf
notecraft-cli --notebook ~/Notes/Work search "budget" --tag q3 --json
notecraft-cli --notebook ~/Notes/Work run --page "Meeting notes" --cmd page.add_tag --args '{"tag":"done"}'
```

## Revision history

| Date | Phase | Change |
|---|---|---|
| 2026-10-14 | -1 | Created. Global options, subcommands, exit codes. Same day: everything but `--version` marked post-parity; graph subcommand dropped. |
| 2026-10-14 | -1 | Renamed the project from QNote 2.0 to NoteCraft (`.qnote` pages are now `.notecraft`); stated that NoteCraft is related to, but independent of, the ArtCraft apps. |
| 2026-10-14 | -1 | The release workflow, not the shared one, packages the CLI. |
| 2026-10-15 | 0 | Documented the desktop app's arguments: `notecraft [<notebook folder or page file>]`, `--help`, `--version`. |
| 2026-10-15 | 0 | The CLI now follows the related craft apps (maintainer decision). `commands` and `run` landed (PR 0.13); `run --sample`, the `--cmd 'id={json}'` format, and the exit codes in use documented; the other subcommands scheduled in PR 1.16, 2.11, 3.14, and 3.15; only `mcp --connect` stays post-parity. |
| 2026-10-17 | 1 | PR 1.16 landed: global options, `info`, `text`, `check`, and `run --page`; exit code 5 in use. |
| 2026-10-24 | 1 | Desktop app arguments: a page file opens in its notebook, or as a loose page when it has none (fix/open-page-file). |
| 2026-11-05 | 2 | PR 2.11 landed: `search` (ranked hits, `--tag`, `--limit`, `--scope`, `--json`) and `index [--rebuild]`; `check` resolves page links with `LinkIndex` (ambiguous is a warning, missing is a problem). No MCP server exists yet (PR 3.15), so search is not exposed there. |
| 2026-11-05 | 2 | Phase 2 close: reviewed (Last reviewed bumped), stage line set to Phase 2 closed. |
| 2026-11-10 | 3 | PR 3.14 landed: `render` (pdf, html, png), `export` (zip, html and pdf per section), and `print` (`--printer` required, `--out`, `--list-printers`). |
| 2026-11-10 | 3 | PR 3.15 landed: `mcp [--allow-destructive]` (MCP server over stdio, see docs/mcp.md section 6). |
| 2026-12-04 | 3 | PR 3.17 landed: `import-onenote <file> --out <folder>`. |
| 2026-12-05 | 3 | PR 3.20 landed: `export --format onenote-section\|onenote-package\|onenote-notebook`, `export-onenote`, and `convert --to markdown\|onenote [--yes] [--no-backup]`; `info` shows the storage format. |
| 2026-12-05 | 3 | `convert`: `--no-report-page`, the backup fallback to `.notecraft/history/convert/`, the Conversion report page, and the conversion journal (feat/notebook-properties). |
| 2026-12-08 | 3 | `run` and `run --page` keep custom note tags in `config.toml` (`[tags]`, shared with the app); a search inside a session re-reads changed pages first; stamps and created times use local time; a notebook opened for a session follows the folder when the index is behind (fix/hands-on-report-1). |
| 2026-12-08 | 3 | `info`, `text`, `check`, `search`, `index`, `render`, `export`, and `run --page` (and so the MCP server) work on a notebook stored in OneNote format; tag search does not (feat/onenote-native-gaps-1). |
| 2026-12-08 | 3 | `search --tag` and a search without a query work on a notebook stored in OneNote format; the index holds note tags, links, and attachments there (feat/onenote-native-gaps-2). |
| 2026-12-08 | 3 | `export --format markdown` with `--page` and `--section` (feat/markdown-export-saveas). |
| 2026-12-08 | 3 | A bare `search --tag` (no tag name) means any tag, as the help said; `export --report <file>` for markdown and the OneNote formats, and the report file rule (fix/handcheck-minor). |
| 2026-12-08 | 3 | Hand check fixes (fix/cli-handcheck): search snippets leave out NoteCraft markers and HTML; `--help` lists exit 3 as not found (notebook, section, page, command id), matching the table; `run` without `--page` exits 2 in a notebook folder instead of dropping typed text, and warns when commands changed pages it will not save; how to add a page and type on it; `section.new` adds one blank Untitled Page, as OneNote does. |
| 2026-12-09 | 3 | Exit code 7, partial result: `import-onenote` names unread pages and sections on stderr and exits 7; `unread` and `partial` in its JSON (fix/onenote-saved-page-reference, docs/onenote-write.md section 30). |
| 2026-12-09 | 3 | `mcp --connect HOST:PORT` and auto mode in the build plan (PR 3.23, specified in docs/mcp.md section 7). |
