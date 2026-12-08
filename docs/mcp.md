# MCP server

> Stage: pre-alpha (Phase 2 closed; v0.0.3 next). Last reviewed: 2026-11-05. Last updated: 2026-12-08. Change: `file.export_markdown` through `execute_command` and `file.save_as_markdown` blocked (feat/markdown-export-saveas); earlier: `get_backlinks` and tag search work on a notebook stored in OneNote format (feat/onenote-native-gaps-2); earlier: the server works on a notebook stored in OneNote format (feat/onenote-native-gaps-1); earlier: the headless MCP server landed (PR 3.15, feat/cli-mcp); As built section added; earlier: Phase 2 close review (stage line, review date); earlier: stage line: Phase 1 merged into main (#55); earlier: the headless server joins the build plan (PR 3.15).

NoteCraft includes a Model Context Protocol (MCP) server so AI agents can read and edit notebooks. It is a thin layer over the command registry: every tool either reads the model or runs commands by id, so anything a user can do from the ribbon, an agent can do too.

Status: the headless server (`notecraft-cli mcp` over stdio) landed in PR 3.15, by maintainer decision of 2026-10-15, because the related craft apps ship one. Section 6 says how it was built and where it differs from the tables above. The bridge to a running app (`--connect`) stays post-parity (docs/post-parity.md) because it needs the full control channel.

## 1. Transports

| Mode | Start it with | What it controls |
|---|---|---|
| Headless over stdio | `notecraft-cli mcp --notebook <path>` | A private session on the notebook folder, no window |
| Bridge to the running app | `notecraft-cli mcp --connect <port>` | The open desktop window, through the control channel (docs/control-protocol.md) |

Example client configuration:

```json
{
  "mcpServers": {
    "notecraft": {
      "command": "notecraft-cli",
      "args": ["mcp", "--notebook", "C:/Users/me/Notes/Work"]
    }
  }
}
```

## 2. Tools

| Tool | Arguments | Returns |
|---|---|---|
| `list_notebooks` | none | open notebooks with ids and paths |
| `list_pages` | `notebook`, optional `section` | page tree with ids, titles, paths |
| `read_page` | `page` (id or path), optional `format` (`markdown` or `json`) | page markdown, or blocks plus canvas objects |
| `create_note` | `section`, `title`, optional `markdown` | new page id |
| `edit_note` | `page`, `edits`: list of `{container, op, text, at}` with `op` in `insert`, `replace`, `append` | updated page revision |
| `draw_ink` | `page`, `strokes`: list of `{points, color, width, tool}` | stroke ids |
| `embed_attachment` | `page`, `path`, `x`, `y` | object id |
| `render_canvas` | `page`, optional `format` (`png` or `pdf`), `scale` | image or PDF as base64 |
| `search_notes` | `query`, optional `scope`, `tags`, `limit` | ranked hits with snippets |
| `get_links` | `page` | outgoing page links and their targets |
| `get_backlinks` | `page` | linked and unlinked mentions |
| `list_commands` | none | every command id, label, argument schema, status |
| `execute_command` | `id`, `args` | command result |

Page references accept a page id (`pg_...`), a notebook-relative path, or a page link target, resolved with the same rules as page links (docs/markdown.md section 5.3).

## 3. Resources

Each page is also an MCP resource at `notecraft://page/<page-id>` with MIME type `text/markdown`, so clients can attach pages as context without a tool call.

## 4. Safety rules

- Destructive commands (delete page, delete section, empty trash, overwrite on conflict) are refused unless the server was started with `--allow-destructive`. Deleted pages still go to the trash.
- Every edit is an undoable transaction labeled `MCP: <tool>`. In bridge mode the user sees it in the undo history and can revert it.
- The server never reads files outside the notebook folders it was given, and never follows attachment links that point outside them.
- Logs record tool names and timing, never page content.
- Input limits match the file parsers (docs/markdown.md section 9). Oversized requests get an error, not a crash.

## 5. Errors

Errors use MCP's standard error shape with a stable `code` string in `data`: `not_found`, `ambiguous`, `invalid_args`, `coming_soon`, `destructive_refused`, `conflict`, `limit_exceeded`, `internal`.

## 6. As built (PR 3.15)

`notecraft-cli mcp [--notebook <path>] [--allow-destructive]` serves one notebook folder over stdio. It is a module of the CLI (`apps/notecraft-cli/src/mcp/`), not a new crate: it needs nothing the CLI does not already link.

### Protocol

- Newline-delimited JSON-RPC 2.0 on stdin and stdout; stderr carries logs only. The server speaks protocol versions 2025-06-18, 2025-03-26, and 2024-11-05: it echoes the client's version if it knows it, else answers with the newest.
- Methods: `initialize` (capabilities: `tools` and `resources`, neither with `listChanged` or `subscribe`), `ping`, `tools/list`, `tools/call`, `resources/list`, `resources/templates/list`, and `resources/read`. Notifications are accepted and need no reply. Anything but `initialize` and `ping` before `initialize` is an error (-32600). A JSON array is a batch (at most 32 messages), answered with one array.
- Protocol errors: -32700 for text that is not JSON (or not UTF-8), -32600 for a message that is not a valid request, -32601 for an unknown method, -32602 for bad parameters or an unknown tool, -32002 for a resource that does not exist. Each carries the stable code in `error.data.code` where one applies.
- A tool that ran and failed returns a normal result with `isError: true`, and the body `{"error": {"code": ..., "message": ...}}` as text and as `structuredContent`, so the model sees why. The codes are those of section 5, plus `read_only` (the page cannot be edited: it was cut short at the size limit or is not UTF-8). A call with arguments of the wrong shape is a -32602 error with code `invalid_args`; an engine command that rejects its arguments is an `isError` result with the same code.
- No MCP crate is used. The protocol surface is small (about 400 lines on `serde_json`), and the crates found either need an async runtime or are much larger than this. No new dependency was added.

### Tools

All of section 2 is built except where noted. Every call opens a fresh headless session on the notebook folder (scanned again each time, so edits made by other programs are seen), runs registry commands or engine functions, saves what changed, and returns. A call is one self-contained step; nothing is written if any part fails, and a page file that changed on disk since it was read is never written over (code `conflict`).

| Tool | Built on | Differences from section 2 |
|---|---|---|
| `list_notebooks` | folder scan | Lists the one notebook the server was started on. |
| `list_pages` | folder scan | `section` is a section path. Extra arguments `limit` (at most 500, default 200) and `offset`; the result says `truncated`. |
| `read_page` | storage read | `markdown` returns the page text without its canvas block. `json` returns `markdown`, `plain_text`, the raw `canvas` block (cut at 64 KB), and `truncated`. Text over 256 KB is cut with a note. |
| `create_note` | `page.new`, `text.insert` | `section` is a section path; the new page's id and path are returned. |
| `edit_note` | `text.set_caret`, `text.insert`, `text.delete` | Edits are applied in order and offsets are byte offsets into the page markdown (the same offsets the editor's caret uses), counted after the earlier edits. `insert` needs `at`; `replace` needs `at` and `end` (empty text deletes the range); `append` adds at the end of the text. `container` is not supported yet (an error). At most 100 edits, 128 KB of text each. A place the editor would refuse (frontmatter, a container marker line) fails the whole call. |
| `draw_ink` | `draw.pen`, `draw.highlighter`, `ink.add_stroke` | `points` are `[x, y]` or `[x, y, pressure]` in page units; `tool` is `pen` or `highlighter`. A `.md` page that gets ink becomes a `.notecraft` page, so the result gives the new `page` id and the `previous_page`. At most 200 strokes. |
| `embed_attachment` | `insert.file_attachment` | `path` must be inside the notebook folder (absolute or relative to it). Also returns the new page id if the page was converted. |
| `render_canvas` | `PdfJob` and the `hayro` rasterizer, as `render` | `png` (default) is the first sheet of the page; `pdf` returns the whole PDF as an embedded resource blob. `scale` other than 1 is an error. `paper` and `orientation` are accepted. Over 4 MB of base64 is `limit_exceeded`. |
| `search_notes` | `search::run_search`, as `search` | Also takes `in` for the `page`, `section`, and `group` scopes. |
| `get_links` | `LinkIndex`, as `check` | Each link has `status` (`resolved`, `ambiguous`, `unresolved`) and the page it resolves to. |
| `get_backlinks` | the notebook index | Linked mentions only; unlinked mentions are not searched. |
| `list_commands` | the registry | Adds `destructive` and `available` (false for a refused command). |
| `execute_command` | the registry | Optional `page` shows that page first. Saves what changed. |
| `delete_page`, `delete_section` | `page.delete`, `section.delete` | Added: destructive tools, listed only with `--allow-destructive`. The files go to the notebook trash folder. |

Page references are the session's page id (`<notebook id>/<path>`, not `pg_...`), a notebook-relative path, or a link target (resolved with the rules of docs/markdown.md section 5.3, the same function as `text` and `check`), or a `notecraft://page/...` URI.

### Safety, as built

- Destructive: `page.delete`, `section.delete`, `page.move`, `section.move`, the recycle bin delete and empty commands, page version delete and restore, keep or use an outside version, discard unsaved changes, and the page conversions and repair that rewrite the file. Without `--allow-destructive` the tools above are not listed and the commands are refused with `destructive_refused`; with it they run. A deleted page goes to the notebook trash folder.
- Never available, even with the flag: commands that open other files or notebooks, print, open windows or links, or touch the recent list (`file.open`, `file.open_notebook`, `file.new_notebook`, `file.close_notebook`, `file.print`, `file.print_preview`, `file.recent.*`, `link.open_url`, `attachment.open`, `view.new_window`, `window.close`).
- `file.export_markdown` (a page, a section, or the notebook to Markdown) has no tool of its own; it runs through `execute_command` and its `path` must be inside the notebook folder, so a notebook export (which needs a new folder outside the notebook) is refused. `file.save_as_markdown` is never available.
- Every `path` argument of `execute_command`, and the `path` of `embed_attachment`, must resolve (after following links) to a place inside the notebook folder; `..` is refused. An export onto a file that exists is `destructive_refused` without the flag.
- Logs go to stderr at `--log-level info` or lower and hold only the method, tool name, outcome, and time, never arguments or page content.
- "Every edit is an undoable transaction labeled `MCP: <tool>`" is not built: each call runs in its own short-lived session, so there is no undo history to hold the label. The page files keep their usual history copies. This returns with the bridge to a running app.

### Limits

| What | Limit |
|---|---|
| One request line | 1 MB (a longer line is skipped and answered with `limit_exceeded`, and the server goes on) |
| Arguments of one call | 256 KB (`limit_exceeded`) |
| Text in one result | 256 KB, cut at a character boundary with a `[truncated: ...]` note |
| Image or PDF in one result | 4 MB of base64 (`limit_exceeded`) |
| Pages in one `list_pages` | 500 (use `offset`); resources are listed 100 at a time with a cursor |
| Edits, strokes, links | 100, 200, and 500 per call |
| Batch | 32 messages |

Time is not capped: every call works on a bounded amount of input and runs to completion, and there is no way to cancel one (`notifications/cancelled` is ignored). The one slow call is `render_canvas` on a very large page.

### Try it

A client configuration for any MCP client that starts a server over stdio:

```json
{
  "mcpServers": {
    "notecraft": {
      "command": "/path/to/notecraft-cli",
      "args": ["--notebook", "/path/to/Notebook", "mcp"]
    }
  }
}
```

Or by hand, one JSON message per line (pipe these into `notecraft-cli --notebook <folder> mcp`; add `--allow-destructive` to see the delete tools):

```sh
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"hand","version":"0"}}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' \
  '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_pages","arguments":{}}}' \
  '{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"search_notes","arguments":{"query":"budget"}}}' \
  | notecraft-cli --notebook ~/Notes/Work mcp
```

## Revision history

| Date | Phase | Change |
|---|---|---|
| 2026-10-14 | -1 | Created. Transports, tools, resources, safety rules, errors. Same day: marked post-parity optional; graph tool replaced by a links tool. |
| 2026-10-14 | -1 | Renamed the project from QNote 2.0 to NoteCraft (`.qnote` pages are now `.notecraft`); stated that NoteCraft is related to, but independent of, the ArtCraft apps. |
| 2026-10-15 | 0 | The headless stdio server moved into the build plan (PR 3.15); the `--connect` bridge stays post-parity. |
| 2026-10-18 | 1 | Stage line: Phase 1 merged into main (#55); the v0.0.2 alpha is next. |
| 2026-11-05 | 2 | Phase 2 close: reviewed (Last reviewed bumped), stage line set to Phase 2 closed. |
| 2026-11-10 | 3 | PR 3.15 landed: section 6 (As built): protocol, tools as built (page ids are session ids, `delete_page` and `delete_section` added, edit undo labels not built), safety rules, limits, and how to try it. |
| 2026-12-08 | 3 | The server opens a notebook stored in OneNote format: `list_pages`, `read_page`, `create_note`, `edit_note`, `search_notes`, `get_links`, `execute_command` and the delete tools work on it; `get_backlinks` returns none and tag search is not available there. Page ids are the session's, page paths are `<section>/<title>.md`. See docs/onenote-write.md section 22.7. |
| 2026-12-08 | 3 | `get_backlinks` returns the linked mentions of a page in a notebook stored in OneNote format, as it does for a Markdown folder; its index holds the page links there (feat/onenote-native-gaps-2, docs/onenote-write.md 23.3). |
| 2026-12-08 | 3 | `file.export_markdown` stays inside the notebook; `file.save_as_markdown` is blocked (feat/markdown-export-saveas). |
