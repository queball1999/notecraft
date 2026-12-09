# Control channel protocol

> Stage: pre-alpha (Phase 2 closed; v0.0.3 next). Last reviewed: 2026-11-05. Last updated: 2026-12-09. Change: the channel is the agent control surface (PR 3.23, maintainer request of 2026-12-08): `help`, `command.list`, `command.find`, `state.get`, and the `dialog.close` and `dialog.answer` commands landed (feat/agent-drivable); input methods, `batch`, `pending`, and `subscribe` specified; earlier: Phase 2 close review (stage line, review date); earlier: stage line: Phase 1 merged into main (#55); earlier: the minimal subset (`auth`, `command.run`, `screenshot`, `wait.idle`) is implemented (PR 0.11); earlier changes are in the revision history.

The control channel lets tests, scripts, and AI agents drive a running NoteCraft window: discover and run commands, read state, answer dialogs, simulate input, and take screenshots. It follows the same pattern as the related craft apps. Every action goes through the same command registry as the ribbon, so an agent works the window the way a person does.

Status: by the maintainer request of 2026-12-08, NoteCraft is agent-drivable (SCRD.md section 4.10, build_plan/05 PR 3.23), so this channel is in the build plan, not post-parity. Built: `auth`, `help`, `command.list`, `command.find`, `command.run`, `state.get`, `screenshot`, `wait.idle`, and the dialog commands (section 3.2). Specified for the next PRs: the `input.*` methods (Now), `batch` and `job.*` (Next), and `subscribe` (section 3.4). The MCP bridge on top of this channel is docs/mcp.md section 7.

Built, in `apps/notecraft/src/control/`:

- `command.run` goes through the same dispatcher as ribbon buttons and shortcuts (`AppShell::run_command`). A file command sent without a `path` asks the OS picker, as a button does, so clients should always pass a `path`; if the picker is canceled the result is `{"canceled":true}`.
- `help`, `command.list`, and `command.find` are answered on the connection thread from the built-in registry; they never wait for a frame. `state.get` and `command.run` run on the UI thread.
- `screenshot` captures the next rendered frame and returns `{"png": "<base64>"}`. The optional `region` parameter is not implemented; crop on the client.
- `wait.idle` answers `{"ok":true}` at the end of the first frame with no immediate repaint pending. `timeout_ms` defaults to 5000 and is capped at 60000. On timeout the error is `-32002` with `data.code` `limit_exceeded`. It is not a promise that nothing changes later (a delayed repaint, such as a toast timer, does not count as pending).
- At most 8 clients at once. A client that does not finish its first line within 10 seconds is dropped.
- An unknown method gets `-32601`.

## 1. Starting it

```sh
notecraft --control 47830
```

`notecraft --help` prints this handshake and the method list.

- Listens on `127.0.0.1` only, never on other interfaces.
- On start, writes a random 32-byte token (64 hex characters, from the OS random source) to `control.token` in the settings folder (the folder that holds `config.toml`, so `NOTECRAFT_CONFIG_DIR` applies). Clients send it in the first message. The file is deleted on a normal exit.
- Reading the token is the only access control, so on Unix the file is created with mode 0600. On Windows no ACL is changed: the file inherits the permissions of the settings folder (`%APPDATA%\NoteCraft`), which only the current user, administrators, and SYSTEM can read by default. The token is compared in constant time.
- With no settings folder (`NOTECRAFT_NO_PREFS` set, or an empty `NOTECRAFT_CONFIG_DIR`) there is nowhere to put the token, so `--control` exits with an error instead of listening.
- The port is 1 to 65535; a bad port is a usage error (exit code 2).
- Off unless `--control` is given. The Preferences toggle "Let AI agents connect" (PR 3.23 Next, step k) will start it without the flag; it is not built.

## 2. Framing and the auth handshake

Newline-delimited JSON over TCP, one object per line, UTF-8, at most 16 MiB per line. Requests and responses follow JSON-RPC 2.0. The first request on a connection must be `auth` with the token:

```json
{"jsonrpc":"2.0","id":1,"method":"auth","params":{"token":"9f2c..."}}
{"jsonrpc":"2.0","id":1,"result":{"ok":true,"version":"0.3.0","protocol":1}}
```

Any request before a successful `auth` gets error `-32001` and the connection is closed; so does a wrong token or a line that is not valid JSON. A line over 16 MiB gets an error (`data.code` `limit_exceeded`) and the connection is closed; the line is never buffered whole.

A session with an agent usually goes: `auth`, `help`, `command.find` for what it wants to do, `state.get`, `command.run`, `wait.idle`, `state.get` (or `screenshot`) to check.

## 3. Methods

| Method | Aliases | Params | Result | Status |
|---|---|---|---|---|
| `auth` | | `token` | `ok`, app `version`, `protocol` number | built |
| `help` | `methods` | none | `protocol`, `version`, `framing`, `auth`, `methods` (each with `name`, `aliases`, `params`, `result`, `description`) | built |
| `command.list` | | none | `count`, `commands`: every command with `id`, `label`, `description`, `status` (`ready`, `coming_soon`), `shortcut`, `undoable`, `destructive`, `input_schema` | built |
| `command.find` | `find_commands` | optional `query`, `limit` (default 20, at most 200), `include_coming_soon` (default false) | `count`, `commands` as in `command.list`, best match first | built |
| `command.run` | | `id`, `args` | the command's result, or an error | built |
| `state.get` | `state` | optional `path`, dotted (`page.id`, `dialogs.0.buttons`) | the state object (section 3.1), or the value at `path` | built |
| `screenshot` | | optional `region` (not built) | PNG as base64 | built |
| `wait.idle` | | optional `timeout_ms` | `ok` once no repaint is pending | built |
| `input.pointer` | | `kind` (`down`, `move`, `up`), `x`, `y` (window points), `button` (`primary`, `secondary`, `middle`), optional `pressure`, `pointer` (`mouse`, `pen`, `touch`) | `ok` | Now (PR 3.23 g) |
| `input.key` | | `key` (egui key name), `modifiers` (list of `ctrl`, `shift`, `alt`, `command`), `kind` (`down`, `up`, `press`) | `ok` | Now (PR 3.23 g) |
| `input.text` | | `text` (at most 64 KB) | `ok` | Now (PR 3.23 g) |
| `batch` | | `steps`: list of `{id, args}`, at most 100 | `results`, one per step; on failure nothing is kept and the error has `data.step` and `data.code` | Next (PR 3.23 h) |
| `job.status`, `job.wait` | | `job` | `state` (`running`, `done`, `failed`), the result when done | Next (PR 3.23 i) |
| `subscribe` | | `events` list, for example `["page.changed","command.ran","dialog.opened"]` | `ok`; events then arrive as notifications | later |

`input_schema` is JSON Schema: `{"type":"object","properties":{<arg>:{"type":..,"description":..}},"required":[..],"additionalProperties":false}`. Types are `boolean`, `integer`, `number`, `string`, and `array`. The registry refuses unknown arguments, which is why `additionalProperties` is false. The same function builds the schema for the MCP server's `find_commands` tool (`notecraft_engine::cmd::discover`).

`command.find` needs every query word (any case) in the id, label, or description. A word in the id ranks first (whole id, then prefix, then anywhere), then the label, then the description; ties keep id order. At most 8 words and 200 characters of the query are read.

### 3.1 State

`state.get` reports what an agent needs without a screenshot:

```json
{
  "notebook": {"id": "nb1", "name": "Work"},
  "section": {"id": "Meetings", "name": "Meetings", "pages": 4},
  "page": {"id": "nb1/Meetings/Plan.md", "title": "Plan", "path": "/home/me/Notes/Work/Meetings/Plan.md",
           "dirty": false, "read_only": false, "editable": true, "notice": null},
  "notebooks": [{"id": "nb1", "name": "Work"}],
  "caret": {"anchor": 12, "head": 18, "collapsed": false, "units": "bytes"},
  "selected_objects": [{"kind": "stroke", "id": "s3"}, {"kind": "picture", "src": "a.png", "nth": 0}],
  "tool": "type",
  "dialogs": [{"id": "insert_table", "title": "Insert Table", "buttons": ["ok", "cancel"],
               "detail": {"columns": "2", "rows": "2", "max_columns": 64, "max_rows": 200}}],
  "backstage": false,
  "toasts": ["Saved."],
  "unsaved": {"pages": 0, "conflicts": 0},
  "view": {"theme": "m365", "zoom_percent": 100}
}
```

- Page ids are the session's ids, `<notebook id>/<path in the notebook>`, the same ids `nav.page.select` and the MCP server take.
- Caret offsets are byte offsets into the page's markdown text (the same offsets `text.set_caret` takes); `null` when the page is not being edited.
- `dialogs` lists the open dialogs, the one in front first. A `path` that does not exist is `-32000` with `data.code` `not_found`; a `path` over 256 bytes is `-32602`.

### 3.2 Dialogs

Every dialog button is a command, so an agent never has to click. Both are ordinary registry commands (listed, schema-checked), run with `command.run`; the shell runs them against the dialog in front, or the one `dialog` names:

| Command | Args | Does |
|---|---|---|
| `dialog.close` | optional `dialog` | What Close, Cancel, or Esc does |
| `dialog.answer` | `button`, optional `dialog`, and the fields below | Presses the button: the same commands a click runs, with the same toasts on failure |

| Dialog id | Buttons | Fields for `dialog.answer` |
|---|---|---|
| `insert_table` | `ok`, `cancel` | `rows`, `columns` |
| `notebook_properties` | `ok`, `cancel`, `open_folder` (when the folder exists), `convert` (Markdown or OneNote storage) | `name`, `color` (`#RRGGBB`) |
| `convert_notebook` | `convert`, `cancel` | |
| `export_report`, `conversion_report` | `close` | |
| `missing_item` | `remove`, `keep` | |
| `print` | `cancel` (print with `file.print` and its arguments) | |
| `customize_tags` | `close` (edit tags with the `tag.*` commands) | |
| `whats_new` | `close` | |

The result is `{"dialog", "button", "commands": [{"command", "ok"}], "open"}`, where `open` is the dialog in front afterwards (or null). With no dialog open, a `dialog` that is not open, or a button the dialog does not have, the error is `invalid_args` and the message lists what is open or the buttons there are. Without a window (the command line, the headless MCP server) both commands fail with "no dialog is open".

### 3.3 Input (specified, PR 3.23 step g)

`input.pointer`, `input.key`, and `input.text` are queued and given to egui as raw events at the start of the next frame, as if the OS had sent them, so double-click, drag, and other mouse-only behaviors can be tested. Coordinates are window points (the same as screenshots divided by the pixel scale). A `down` without an `up` is released when the client disconnects. They are for tests; agents should prefer commands.

### 3.4 Events (later)

Events are JSON-RPC notifications (no `id`):

```json
{"jsonrpc":"2.0","method":"event","params":{"type":"page.changed","page":"nb1/Meetings/Plan.md"}}
```

## 4. Errors

JSON-RPC error codes, with NoteCraft's string code in `data.code` (same set as docs/mcp.md section 5). `-32001` means not authenticated. Standard JSON-RPC codes apply (`-32700` bad JSON, `-32600` bad request, `-32601` unknown method, `-32602` bad params, `-32603` internal). A command that does not run (`not_found`, `coming_soon`, `internal`, `invalid_args`) keeps its string code in `data.code`; `invalid_args` and `internal` use `-32602` and `-32603`, the rest use `-32000`.

## 5. Versioning

`protocol` starts at 1. New methods and new optional params do not change it. Removing or changing a method does, and the old version keeps working for at least one minor release.

## Revision history

| Date | Phase | Change |
|---|---|---|
| 2026-10-14 | -1 | Created. Transport, token auth, framing, methods, events, errors. Same day: full protocol marked post-parity; minimal Phase 0 subset kept. |
| 2026-10-14 | -1 | Renamed the project from QNote 2.0 to NoteCraft (`.qnote` pages are now `.notecraft`); stated that NoteCraft is related to, but independent of, the ArtCraft apps. |
| 2026-10-15 | 0 | PR 0.11: minimal subset implemented (`auth`, `command.run`, `screenshot` without `region`, `wait.idle`); documented the token file protections, limits, and error codes. |
| 2026-10-18 | 1 | Stage line: Phase 1 merged into main (#55); the v0.0.2 alpha is next. |
| 2026-11-05 | 2 | Phase 2 close: reviewed (Last reviewed bumped), stage line set to Phase 2 closed. |
| 2026-12-09 | 3 | Agent-drivable (maintainer request, 2026-12-08; PR 3.23): the channel moves into the build plan. Built: `help`, `command.list` and `command.find` with JSON Schema, `state.get` (section 3.1), the dialog commands (section 3.2), the handshake in `--help`. `state.get` path replaces the old free-form path; `input.*` (section 3.3), `batch`, `job.*` specified; `subscribe` stays later. |
