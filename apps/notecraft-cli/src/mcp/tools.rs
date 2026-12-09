//! The tools and resources of docs/mcp.md, mapped onto the command registry and the engine.
//! Nothing here reimplements notebook logic: reading goes through the storage layer, editing
//! runs registry commands (`page.new`, `text.insert`, `ink.add_stroke`, ...), search and
//! rendering call the same functions the `search` and `render` subcommands call.
//!
//! Every call works on a fresh headless session opened on the notebook folder and saves what it
//! changed before it returns, so a call is one self-contained transaction: when anything fails,
//! nothing is written. The folder is scanned again on each call, so changes made on disk by
//! other programs are seen.

use std::path::PathBuf;

use notecraft_engine::cmd::{pdf_options_from_args, CommandError, Map, Registry};
use notecraft_markdown::{page_links_of, LinkIndex, LinkPage, Resolved};
use notecraft_storage::index::Index;
use notecraft_storage::{find_canvas_block, index_path};
use serde_json::{json, Value};

use super::guard::{self, PathProblem};
use crate::notebook::{self, Failure, Found, Notebook, PageInfo};
use crate::pagejob::{self, Opened};
use crate::search::{self, Outcome};
use crate::{code, render, run_page, text};

/// Most bytes of text one result holds; longer text is cut with a note.
pub const MAX_RESULT_BYTES: usize = 256 * 1024;
/// Most bytes of arguments one call may carry.
pub const MAX_ARGS_BYTES: usize = 256 * 1024;
/// Most base64 bytes of a rendered image or PDF returned in one result.
pub const MAX_BINARY_BASE64: usize = 4 * 1024 * 1024;
/// Most pages `list_pages` returns in one call (use `offset` for more).
pub const MAX_LIST_PAGES: usize = 500;
/// Pages `list_pages` returns when `limit` is not given.
const DEFAULT_LIST_PAGES: usize = 200;
/// Resources listed per `resources/list` page.
const RESOURCES_PER_PAGE: usize = 100;
/// Most edits in one `edit_note` call.
const MAX_EDITS: usize = 100;
/// Most strokes in one `draw_ink` call.
const MAX_STROKES: usize = 200;
/// Most links `get_links` and `get_backlinks` return.
const MAX_LINKS: usize = 500;
/// Most bytes of one edit's text.
const MAX_EDIT_TEXT: usize = 128 * 1024;
/// Most bytes of a page's canvas block `read_page` returns in `json` format.
const MAX_CANVAS_BYTES: usize = 64 * 1024;
/// The prefix of a page resource URI.
pub const PAGE_URI: &str = "notecraft://page/";

/// A tool that did not do its job: the stable code of docs/mcp.md section 5 and a plain reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolError {
    pub code: &'static str,
    pub message: String,
}

impl ToolError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    fn invalid(message: impl Into<String>) -> Self {
        Self::new("invalid_args", message)
    }
}

/// Why a tool call did not produce a result.
pub enum CallError {
    /// No tool has this name (a protocol error).
    Unknown,
    /// The arguments do not fit the tool's schema (a protocol error).
    Args(ToolError),
    /// The tool ran and failed (a result with `isError`).
    Tool(ToolError),
}

impl From<ToolError> for CallError {
    fn from(error: ToolError) -> Self {
        Self::Tool(error)
    }
}

fn bad_args(message: impl Into<String>) -> CallError {
    CallError::Args(ToolError::invalid(message))
}

/// What a tool returns: MCP content blocks.
pub struct ToolOutput {
    pub content: Vec<Value>,
}

impl ToolOutput {
    fn text_block(text: String) -> Value {
        json!({ "type": "text", "text": text })
    }

    /// A JSON value as one text block, cut at [`MAX_RESULT_BYTES`] with a note.
    fn json(value: &Value) -> Self {
        Self {
            content: vec![Self::text_block(bounded(value.to_string()))],
        }
    }
}

/// The longest prefix of `text` that is at most `max` bytes and ends on a character boundary.
fn prefix(text: &str, max: usize) -> &str {
    let mut end = max.min(text.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text.get(..end).unwrap_or_default()
}

/// `text`, or its first [`MAX_RESULT_BYTES`] with a note saying it was cut.
fn bounded(text: String) -> String {
    if text.len() <= MAX_RESULT_BYTES {
        return text;
    }
    let total = text.len();
    let kept = prefix(&text, MAX_RESULT_BYTES);
    format!(
        "{kept}\n[truncated: the result was {total} bytes; the first {} are shown]",
        kept.len()
    )
}

/// The arguments of a call.
struct Args<'a>(&'a Map<String, Value>);

impl<'a> Args<'a> {
    fn get(&self, key: &str) -> Option<&'a Value> {
        self.0.get(key).filter(|v| !v.is_null())
    }

    fn text(&self, key: &str) -> Result<&'a str, CallError> {
        match self.get(key) {
            Some(Value::String(s)) => Ok(s.as_str()),
            Some(_) => Err(bad_args(format!("`{key}` must be a string"))),
            None => Err(bad_args(format!("`{key}` is required"))),
        }
    }

    fn opt_text(&self, key: &str) -> Result<Option<&'a str>, CallError> {
        match self.get(key) {
            Some(Value::String(s)) => Ok(Some(s.as_str())),
            Some(_) => Err(bad_args(format!("`{key}` must be a string"))),
            None => Ok(None),
        }
    }

    fn opt_uint(&self, key: &str) -> Result<Option<usize>, CallError> {
        match self.get(key) {
            Some(v) => v
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .map(Some)
                .ok_or_else(|| bad_args(format!("`{key}` must be a whole number, 0 or more"))),
            None => Ok(None),
        }
    }

    fn opt_number(&self, key: &str) -> Result<Option<f64>, CallError> {
        match self.get(key) {
            Some(v) => v
                .as_f64()
                .filter(|n| n.is_finite())
                .map(Some)
                .ok_or_else(|| bad_args(format!("`{key}` must be a number"))),
            None => Ok(None),
        }
    }

    fn array(&self, key: &str) -> Result<&'a [Value], CallError> {
        match self.get(key) {
            Some(Value::Array(items)) => Ok(items.as_slice()),
            Some(_) => Err(bad_args(format!("`{key}` must be an array"))),
            None => Err(bad_args(format!("`{key}` is required"))),
        }
    }
}

/// One page, as the tools name it.
struct PageRef {
    id: String,
    path: String,
    title: String,
    section: String,
}

impl PageRef {
    fn of(info: &PageInfo<'_>) -> Self {
        Self {
            id: info.id.clone(),
            path: info.entry.rel_path.clone(),
            title: info.entry.title.clone(),
            section: info.section.to_owned(),
        }
    }
}

/// A headless session on the notebook, with the scan it was built from.
struct Ctx {
    nb: Notebook,
    opened: Opened,
}

fn failure(f: &Failure) -> ToolError {
    let code = match f.code {
        code::NOT_FOUND => "not_found",
        code::CONFLICT => "conflict",
        code::TOO_LARGE => "limit_exceeded",
        code::BAD_ARGS => "invalid_args",
        _ => "internal",
    };
    ToolError::new(code, f.message.clone())
}

fn command_error(error: &CommandError) -> ToolError {
    ToolError::new(error.code(), error.to_string())
}

/// Run one registry command on the session.
fn run(opened: &mut Opened, id: &str, args: Value) -> Result<Value, ToolError> {
    opened
        .registry
        .run(&mut opened.session, id, args)
        .map(|output| output.value)
        .map_err(|e| command_error(&e))
}

/// The page `query` names: an id, a notebook path, a link target, or a page resource URI.
fn find_page<'a, 'b>(
    pages: &'b [PageInfo<'a>],
    query: &str,
) -> Result<&'b PageInfo<'a>, ToolError> {
    let decoded;
    let query = match query.strip_prefix(PAGE_URI) {
        Some(rest) => {
            decoded = percent_decode(rest)
                .ok_or_else(|| ToolError::invalid("the page URI is not valid text"))?;
            decoded.as_str()
        }
        None => query,
    };
    match notebook::resolve_page(pages, query, None) {
        Found::One(page) => Ok(page),
        Found::None => Err(ToolError::new(
            "not_found",
            format!("no page matches `{}`", prefix(query.trim(), 200)),
        )),
        Found::Many(list) => {
            let names: Vec<&str> = list
                .iter()
                .take(10)
                .map(|p| p.entry.rel_path.as_str())
                .collect();
            Err(ToolError::new(
                "ambiguous",
                format!(
                    "`{}` matches more than one page: {}",
                    prefix(query.trim(), 200),
                    names.join(", ")
                ),
            ))
        }
    }
}

/// The section `query` names (`<notebook id>/<path>` or the path in the notebook), as the
/// session's section id.
fn find_section(nb: &Notebook, query: &str) -> Result<String, ToolError> {
    let trimmed = query.trim().trim_matches('/').replace('\\', "/");
    let bare = trimmed
        .strip_prefix(&format!("{}/", nb.tree.id))
        .unwrap_or(&trimmed);
    if let Some(id) = nb.onenote.as_ref().and_then(|o| o.section_ids.get(bare)) {
        return Ok(id.clone());
    }
    if nb.onenote.is_none() && nb.tree.sections().iter().any(|s| s.rel_path == bare) {
        Ok(format!("{}/{bare}", nb.tree.id))
    } else {
        Err(ToolError::new(
            "not_found",
            format!("no section `{}` in the notebook", prefix(query.trim(), 200)),
        ))
    }
}

/// Where the editable text of a page ends: the start of its canvas block, or the end.
fn visible_len(text: &str) -> usize {
    find_canvas_block(text).map_or(text.len(), |b| b.block.start.min(text.len()))
}

/// The tool server: the notebook folder it serves and whether destructive tools are on.
pub struct Server {
    root: PathBuf,
    root_text: String,
    allow_destructive: bool,
}

/// A tool definition for `tools/list`.
struct Def {
    name: &'static str,
    description: &'static str,
    schema: Value,
    read_only: bool,
    destructive: bool,
}

fn object(properties: &Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": properties, "required": required })
}

fn definitions() -> Vec<Def> {
    let page = json!({ "type": "string", "description": "Page id, notebook-relative path, or link target." });
    let def = |name, description, schema, read_only| Def {
        name,
        description,
        schema,
        read_only,
        destructive: false,
    };
    vec![
        def(
            "list_notebooks",
            "List the notebook this server serves, with its id and path.",
            object(&json!({}), &[]),
            true,
        ),
        def(
            "list_pages",
            "List pages with ids, titles, and paths, optionally for one section.",
            object(
                &json!({
                    "notebook": { "type": "string", "description": "Notebook id, name, or path (optional: there is one)." },
                    "section": { "type": "string", "description": "Section path in the notebook." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": MAX_LIST_PAGES },
                    "offset": { "type": "integer", "minimum": 0 },
                }),
                &[],
            ),
            true,
        ),
        def(
            "read_page",
            "Read a page as markdown, or as JSON with plain text and the canvas block.",
            object(
                &json!({ "page": page, "format": { "type": "string", "enum": ["markdown", "json"] } }),
                &["page"],
            ),
            true,
        ),
        def(
            "create_note",
            "Add a page to a section, optionally with markdown text, and save it.",
            object(
                &json!({
                    "section": { "type": "string", "description": "Section path in the notebook." },
                    "title": { "type": "string" },
                    "markdown": { "type": "string" },
                }),
                &["section", "title"],
            ),
            false,
        ),
        def(
            "edit_note",
            "Edit a page text and save it. Offsets are byte offsets in the page markdown.",
            object(
                &json!({
                    "page": page,
                    "edits": { "type": "array", "maxItems": MAX_EDITS, "items": {
                        "type": "object",
                        "properties": {
                            "op": { "type": "string", "enum": ["insert", "replace", "append"] },
                            "text": { "type": "string" },
                            "at": { "type": "integer", "minimum": 0, "description": "insert: where; replace: start." },
                            "end": { "type": "integer", "minimum": 0, "description": "replace: end of the range." },
                        },
                        "required": ["op", "text"],
                    } },
                }),
                &["page", "edits"],
            ),
            false,
        ),
        def(
            "draw_ink",
            "Add ink strokes to a page and save it (the page becomes a .notecraft page).",
            object(
                &json!({ "page": page, "strokes": { "type": "array", "maxItems": MAX_STROKES, "items": {
                    "type": "object",
                    "properties": {
                        "points": { "type": "array", "items": { "type": "array", "items": { "type": "number" } },
                            "description": "[x, y] or [x, y, pressure] in page units." },
                        "color": { "type": "string", "description": "#RRGGBB or #RRGGBBAA." },
                        "width": { "type": "number" },
                        "tool": { "type": "string", "enum": ["pen", "highlighter"] },
                    },
                    "required": ["points"],
                } } }),
                &["page", "strokes"],
            ),
            false,
        ),
        def(
            "embed_attachment",
            "Attach a file from inside the notebook folder to a page and save it.",
            object(
                &json!({
                    "page": page,
                    "path": { "type": "string", "description": "File inside the notebook folder." },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                }),
                &["page", "path"],
            ),
            false,
        ),
        def(
            "render_canvas",
            "Render a page as a PNG image (first sheet) or as a PDF, returned as base64.",
            object(
                &json!({
                    "page": page,
                    "format": { "type": "string", "enum": ["png", "pdf"] },
                    "scale": { "type": "number", "description": "Only 1 is supported." },
                    "paper": { "type": "string" },
                    "orientation": { "type": "string" },
                }),
                &["page"],
            ),
            true,
        ),
        def(
            "search_notes",
            "Full-text search, or tagged items when only tags are given.",
            object(
                &json!({
                    "query": { "type": "string" },
                    "scope": { "type": "string", "enum": ["notebook", "section", "group", "page"] },
                    "in": { "type": "string", "description": "Page or section path for scope page, section, or group." },
                    "tags": { "type": "array", "items": { "type": "string" } },
                    "limit": { "type": "integer", "minimum": 1, "maximum": notecraft_engine::search::MAX_RESULTS },
                }),
                &[],
            ),
            true,
        ),
        def(
            "get_links",
            "The page links written on a page and the pages they point to.",
            object(&json!({ "page": page }), &["page"]),
            true,
        ),
        def(
            "get_backlinks",
            "The pages whose page links point at this page (linked mentions).",
            object(&json!({ "page": page }), &["page"]),
            true,
        ),
        def(
            "list_commands",
            "Every command id with label, status, argument schema, and whether it is destructive.",
            object(&json!({}), &[]),
            true,
        ),
        def(
            "find_commands",
            "Search the commands by words in their id, label, or description, best match first, each with the JSON Schema of its args (input_schema).",
            object(
                &json!({
                    "query": { "type": "string", "description": "Words to match; empty lists every command." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": notecraft_engine::cmd::discover::MAX_FIND },
                    "include_coming_soon": { "type": "boolean", "description": "Also list commands that are not built yet." },
                }),
                &[],
            ),
            true,
        ),
        def(
            "execute_command",
            "Run a registry command by id, optionally on a page, and save what it changed.",
            object(
                &json!({
                    "id": { "type": "string" },
                    "args": { "type": "object" },
                    "page": page,
                }),
                &["id"],
            ),
            false,
        ),
        Def {
            name: "delete_page",
            description: "Move a page to the notebook trash folder.",
            schema: object(&json!({ "page": page }), &["page"]),
            read_only: false,
            destructive: true,
        },
        Def {
            name: "delete_section",
            description: "Move a section and its pages to the notebook trash folder.",
            schema: object(
                &json!({ "section": { "type": "string", "description": "Section path in the notebook." } }),
                &["section"],
            ),
            read_only: false,
            destructive: true,
        },
    ]
}

impl Server {
    pub fn new(root: PathBuf, allow_destructive: bool) -> Self {
        let root_text = root.to_string_lossy().into_owned();
        Self {
            root,
            root_text,
            allow_destructive,
        }
    }

    /// The tools to list: destructive ones only when they are allowed.
    pub fn tool_list(&self) -> Vec<Value> {
        definitions()
            .into_iter()
            .filter(|d| self.allow_destructive || !d.destructive)
            .map(|d| {
                json!({
                    "name": d.name,
                    "description": d.description,
                    "inputSchema": d.schema,
                    "annotations": {
                        "readOnlyHint": d.read_only,
                        "destructiveHint": d.destructive,
                    },
                })
            })
            .collect()
    }

    pub fn call_tool(&self, name: &str, arguments: &Value) -> Result<ToolOutput, CallError> {
        let Some(def) = definitions().into_iter().find(|d| d.name == name) else {
            return Err(CallError::Unknown);
        };
        let Some(map) = arguments.as_object() else {
            return Err(bad_args("`arguments` must be an object"));
        };
        if arguments.to_string().len() > MAX_ARGS_BYTES {
            return Err(ToolError::new(
                "limit_exceeded",
                format!("the arguments are over {MAX_ARGS_BYTES} bytes"),
            )
            .into());
        }
        if def.destructive && !self.allow_destructive {
            return Err(self.refused(name).into());
        }
        let args = Args(map);
        match name {
            "list_notebooks" => self.list_notebooks(),
            "list_pages" => self.list_pages(&args),
            "read_page" => self.read_page(&args),
            "create_note" => self.create_note(&args),
            "edit_note" => self.edit_note(&args),
            "draw_ink" => self.draw_ink(&args),
            "embed_attachment" => self.embed_attachment(&args),
            "render_canvas" => self.render_canvas(&args),
            "search_notes" => self.search_notes(&args),
            "get_links" => self.get_links(&args),
            "get_backlinks" => self.get_backlinks(&args),
            "list_commands" => Ok(self.list_commands()),
            "find_commands" => self.find_commands(&args),
            "execute_command" => self.execute_command(&args),
            "delete_page" => self.delete_page(&args),
            "delete_section" => self.delete_section(&args),
            _ => Err(CallError::Unknown),
        }
    }

    fn refused(&self, what: &str) -> ToolError {
        ToolError::new(
            "destructive_refused",
            format!("`{what}` deletes, overwrites, or moves notes; start the server with --allow-destructive to allow it"),
        )
    }

    fn scan(&self) -> Result<Notebook, ToolError> {
        notebook::open(Some(&self.root_text)).map_err(|f| failure(&f))
    }

    /// A session on a fresh scan, with nothing shown.
    fn open_ctx(&self) -> Result<Ctx, ToolError> {
        let nb = self.scan()?;
        let opened = pagejob::fresh(&nb);
        Ok(Ctx { nb, opened })
    }

    /// A session with `query`'s page shown, and that page. The page must be editable when
    /// `editable` says so.
    fn open_page_ctx(&self, query: &str, editable: bool) -> Result<(Ctx, PageRef), ToolError> {
        let nb = self.scan()?;
        let pages = nb.pages();
        let page = PageRef::of(find_page(&pages, query)?);
        let opened = pagejob::open_notebook_page(&nb, &page.id).map_err(|f| failure(&f))?;
        if editable {
            if let Some(notice) = opened.session.current_page_notice() {
                if notice.read_only {
                    return Err(ToolError::new(
                        "read_only",
                        format!("cannot edit {}: {}", page.path, notice.text),
                    ));
                }
            }
        }
        drop(pages);
        Ok((Ctx { nb, opened }, page))
    }

    /// The id of the page shown, which differs from `was` after a `.md` page got ink and was
    /// saved as a `.notecraft` page.
    fn shown_id(ctx: &Ctx, was: &str) -> String {
        ctx.opened
            .session
            .selection()
            .page
            .clone()
            .unwrap_or_else(|| was.to_owned())
    }

    /// Save what changed. A file that changed on disk since it was read is never written over.
    fn save(&self, ctx: &mut Ctx) -> Result<Vec<Value>, ToolError> {
        run_page::save_all(&mut ctx.opened.session)
            .map(|saved| {
                saved
                    .iter()
                    .map(|s| json!({ "page": s.page, "outcome": s.outcome }))
                    .collect()
            })
            .map_err(|f| failure(&f))
    }

    // ---- reading ----

    fn list_notebooks(&self) -> Result<ToolOutput, CallError> {
        let nb = self.scan()?;
        Ok(ToolOutput::json(&json!({ "notebooks": [{
            "id": nb.tree.id,
            "name": nb.tree.name,
            "path": nb.root.to_string_lossy(),
            "pages": nb.tree.page_count(),
        }] })))
    }

    /// Checks the optional `notebook` argument names the served notebook.
    fn check_notebook(&self, nb: &Notebook, args: &Args<'_>) -> Result<(), CallError> {
        if let Some(wanted) = args.opt_text("notebook")? {
            let wanted = wanted.trim();
            let same_path = std::path::Path::new(wanted) == nb.root;
            if wanted != nb.tree.id && wanted != nb.tree.name && !same_path {
                return Err(ToolError::new(
                    "not_found",
                    format!("this server serves `{}` only", nb.tree.id),
                )
                .into());
            }
        }
        Ok(())
    }

    fn list_pages(&self, args: &Args<'_>) -> Result<ToolOutput, CallError> {
        let nb = self.scan()?;
        self.check_notebook(&nb, args)?;
        let limit = args
            .opt_uint("limit")?
            .unwrap_or(DEFAULT_LIST_PAGES)
            .clamp(1, MAX_LIST_PAGES);
        let offset = args.opt_uint("offset")?.unwrap_or(0);
        let section = match args.opt_text("section")? {
            Some(query) => Some(find_section(&nb, query)?),
            None => None,
        };
        let all = nb.pages();
        let wanted: Vec<&PageInfo<'_>> = all
            .iter()
            .filter(|p| {
                section
                    .as_deref()
                    .is_none_or(|s| s == format!("{}/{}", nb.tree.id, p.section))
            })
            .collect();
        let total = wanted.len();
        let list: Vec<Value> = wanted
            .iter()
            .skip(offset)
            .take(limit)
            .map(|p| {
                json!({
                    "id": p.id,
                    "title": p.entry.title,
                    "path": p.entry.rel_path,
                    "section": p.section,
                    "level": p.entry.level,
                })
            })
            .collect();
        Ok(ToolOutput::json(&json!({
            "notebook": nb.tree.id,
            "total": total,
            "count": list.len(),
            "offset": offset,
            "truncated": offset + list.len() < total,
            "pages": list,
        })))
    }

    fn read_page(&self, args: &Args<'_>) -> Result<ToolOutput, CallError> {
        let query = args.text("page")?;
        let as_json = match args.opt_text("format")? {
            None | Some("markdown") => false,
            Some("json") => true,
            Some(_) => return Err(bad_args("`format` must be markdown or json")),
        };
        let nb = self.scan()?;
        let pages = nb.pages();
        let info = find_page(&pages, query)?;
        let read = text::read_page(&nb, info).map_err(|f| failure(&f))?;
        let visible = read.text.get(..visible_len(&read.text)).unwrap_or_default();
        if !as_json {
            let shown = bounded(visible.to_owned());
            return Ok(ToolOutput {
                content: vec![ToolOutput::text_block(shown)],
            });
        }
        let cut = prefix(visible, MAX_RESULT_BYTES / 2);
        let canvas = find_canvas_block(&read.text)
            .and_then(|b| {
                read.text
                    .get(b.block.start..b.block.end.min(read.text.len()))
            })
            .map(|c| prefix(c, MAX_CANVAS_BYTES));
        Ok(ToolOutput::json(&json!({
            "id": info.id,
            "path": info.entry.rel_path,
            "title": info.entry.title,
            "markdown": cut,
            "plain_text": prefix(&text::plain_text(&read.text), MAX_RESULT_BYTES / 4),
            "canvas": canvas,
            "truncated": cut.len() < visible.len() || read.truncated,
            "warning": read.warning(),
        })))
    }

    // ---- writing ----

    fn create_note(&self, args: &Args<'_>) -> Result<ToolOutput, CallError> {
        let section = args.text("section")?;
        let title = args.text("title")?;
        let markdown = args.opt_text("markdown")?;
        if let Some(md) = markdown {
            if md.len() > MAX_EDIT_TEXT * 4 {
                return Err(ToolError::new(
                    "limit_exceeded",
                    format!("`markdown` is over {} bytes", MAX_EDIT_TEXT * 4),
                )
                .into());
            }
        }
        let mut ctx = self.open_ctx()?;
        let section_id = find_section(&ctx.nb, section)?;
        let created = run(
            &mut ctx.opened,
            "page.new",
            json!({ "section": section_id, "title": title }),
        )?;
        let id = created
            .get("id")
            .and_then(Value::as_str)
            .or_else(|| ctx.opened.session.selection().page.as_deref())
            .map(str::to_owned)
            .ok_or_else(|| ToolError::new("internal", "the page was not created"))?;
        if let Some(md) = markdown.filter(|m| !m.is_empty()) {
            run(&mut ctx.opened, "nav.page.select", json!({ "id": id }))?;
            ctx.opened.session.load_current_page();
            let end = ctx.opened.session.page_text(&id).map_or(0, visible_len);
            run(&mut ctx.opened, "text.set_caret", json!({ "at": end }))?;
            let done = run(&mut ctx.opened, "text.insert", json!({ "text": md }))?;
            if done.get("applied") == Some(&Value::Bool(false)) {
                return Err(ToolError::new("internal", "the text could not be inserted").into());
            }
        }
        let saved = self.save(&mut ctx)?;
        let path = id
            .strip_prefix(&format!("{}/", ctx.nb.tree.id))
            .unwrap_or(&id);
        Ok(ToolOutput::json(
            &json!({ "id": id, "path": path, "saved": saved }),
        ))
    }

    fn edit_note(&self, args: &Args<'_>) -> Result<ToolOutput, CallError> {
        let query = args.text("page")?;
        let edits = args.array("edits")?;
        if edits.is_empty() || edits.len() > MAX_EDITS {
            return Err(bad_args(format!(
                "`edits` must hold 1 to {MAX_EDITS} edits"
            )));
        }
        let (mut ctx, page) = self.open_page_ctx(query, true)?;
        for (n, edit) in edits.iter().enumerate() {
            let Some(edit) = edit.as_object() else {
                return Err(bad_args(format!("edit {n} must be an object")));
            };
            let edit = Args(edit);
            if edit.get("container").is_some() {
                return Err(bad_args(format!(
                    "edit {n}: `container` is not supported; give a byte offset `at`"
                )));
            }
            let op = edit.text("op")?;
            let body = edit.text("text")?;
            if body.len() > MAX_EDIT_TEXT {
                return Err(ToolError::new(
                    "limit_exceeded",
                    format!("edit {n}: `text` is over {MAX_EDIT_TEXT} bytes"),
                )
                .into());
            }
            let len = ctx
                .opened
                .session
                .page_text(&page.id)
                .map_or(0, visible_len);
            let (from, to) = match op {
                "append" => (len, len),
                "insert" => {
                    let at = edit
                        .opt_uint("at")?
                        .ok_or_else(|| bad_args(format!("edit {n}: insert needs `at`")))?;
                    (at, at)
                }
                "replace" => {
                    let at = edit
                        .opt_uint("at")?
                        .ok_or_else(|| bad_args(format!("edit {n}: replace needs `at`")))?;
                    let end = edit
                        .opt_uint("end")?
                        .ok_or_else(|| bad_args(format!("edit {n}: replace needs `end`")))?;
                    (at, end)
                }
                _ => {
                    return Err(bad_args(format!(
                        "edit {n}: `op` must be insert, replace, or append"
                    )))
                }
            };
            if from > to || to > len {
                return Err(ToolError::invalid(format!(
                    "edit {n}: the range {from}-{to} is outside the text (0-{len})"
                ))
                .into());
            }
            if body.is_empty() && from == to {
                continue;
            }
            let refused = |why: &str| ToolError::invalid(format!("edit {n} was refused: {why}"));
            run(&mut ctx.opened, "text.set_caret", json!({ "at": from }))?;
            if to > from {
                run(
                    &mut ctx.opened,
                    "text.set_caret",
                    json!({ "at": to, "extend": true }),
                )?;
            }
            let done = if body.is_empty() {
                run(
                    &mut ctx.opened,
                    "text.delete",
                    json!({ "direction": "forward" }),
                )?
            } else {
                run(&mut ctx.opened, "text.insert", json!({ "text": body }))?
            };
            if done.get("applied") == Some(&Value::Bool(false)) {
                return Err(refused(
                    "the place is not editable (frontmatter, a container marker line, or not on a character boundary)",
                )
                .into());
            }
        }
        let saved = self.save(&mut ctx)?;
        Ok(ToolOutput::json(
            &json!({ "id": page.id, "path": page.path, "saved": saved }),
        ))
    }

    fn draw_ink(&self, args: &Args<'_>) -> Result<ToolOutput, CallError> {
        let query = args.text("page")?;
        let strokes = args.array("strokes")?;
        if strokes.is_empty() || strokes.len() > MAX_STROKES {
            return Err(bad_args(format!(
                "`strokes` must hold 1 to {MAX_STROKES} strokes"
            )));
        }
        let (mut ctx, page) = self.open_page_ctx(query, true)?;
        let mut ids = Vec::new();
        for (n, stroke) in strokes.iter().enumerate() {
            let Some(stroke) = stroke.as_object() else {
                return Err(bad_args(format!("stroke {n} must be an object")));
            };
            let stroke = Args(stroke);
            let points = stroke.array("points")?;
            let tool = match stroke.opt_text("tool")? {
                None | Some("pen") => "draw.pen",
                Some("highlighter") => "draw.highlighter",
                Some(_) => {
                    return Err(bad_args(format!(
                        "stroke {n}: `tool` must be pen or highlighter"
                    )))
                }
            };
            let mut pen = Map::new();
            if let Some(color) = stroke.opt_text("color")? {
                pen.insert("color".to_owned(), json!(color));
            }
            if let Some(width) = stroke.opt_number("width")? {
                pen.insert("width".to_owned(), json!(width));
            }
            run(&mut ctx.opened, tool, Value::Object(pen))?;
            let added = run(
                &mut ctx.opened,
                "ink.add_stroke",
                json!({ "points": points }),
            )?;
            match added.get("id") {
                Some(id) => ids.push(id.clone()),
                None => return Err(ToolError::new("internal", "the stroke was not added").into()),
            }
        }
        let saved = self.save(&mut ctx)?;
        let now = Self::shown_id(&ctx, &page.id);
        Ok(ToolOutput::json(&json!({
            "page": now,
            "previous_page": (now != page.id).then_some(&page.id),
            "strokes": ids,
            "saved": saved,
        })))
    }

    fn embed_attachment(&self, args: &Args<'_>) -> Result<ToolOutput, CallError> {
        let query = args.text("page")?;
        let path = args.text("path")?;
        let file = self.inside(path)?;
        let mut command = Map::new();
        command.insert("path".to_owned(), json!(file.to_string_lossy()));
        for key in ["x", "y"] {
            if let Some(n) = args.opt_number(key)? {
                command.insert(key.to_owned(), json!(n));
            }
        }
        let (mut ctx, page) = self.open_page_ctx(query, true)?;
        let value = run(
            &mut ctx.opened,
            "insert.file_attachment",
            Value::Object(command),
        )?;
        let saved = self.save(&mut ctx)?;
        let now = Self::shown_id(&ctx, &page.id);
        Ok(ToolOutput::json(&json!({
            "page": now,
            "previous_page": (now != page.id).then_some(&page.id),
            "result": value,
            "saved": saved,
        })))
    }

    /// `path` as a path inside the notebook folder, or the error to return.
    fn inside(&self, path: &str) -> Result<PathBuf, ToolError> {
        guard::inside(&self.root, path).map_err(|problem| match problem {
            PathProblem::Outside => ToolError::invalid(format!(
                "`{}` is not inside the notebook folder",
                prefix(path, 200)
            )),
            PathProblem::NoFolder => ToolError::new(
                "not_found",
                format!("the folder for `{}` does not exist", prefix(path, 200)),
            ),
        })
    }

    fn render_canvas(&self, args: &Args<'_>) -> Result<ToolOutput, CallError> {
        let query = args.text("page")?;
        let format = args.opt_text("format")?.unwrap_or("png");
        if !matches!(format, "png" | "pdf") {
            return Err(bad_args("`format` must be png or pdf"));
        }
        if let Some(scale) = args.opt_number("scale")? {
            if (scale - 1.0).abs() > f64::EPSILON {
                return Err(bad_args("`scale` other than 1 is not supported"));
            }
        }
        let mut layout = Map::new();
        for key in ["paper", "orientation"] {
            if let Some(value) = args.opt_text(key)? {
                layout.insert(key.to_owned(), json!(value));
            }
        }
        let options = pdf_options_from_args(&layout).map_err(|e| command_error(&e))?;
        let (ctx, page) = self.open_page_ctx(query, false)?;
        let pdf = render::page_pdf(&ctx.opened, &options).map_err(|f| failure(&f))?;
        let (block, pages) = if format == "pdf" {
            let data = base64(&pdf);
            let block = json!({ "type": "resource", "resource": {
                "uri": format!("{PAGE_URI}{}.pdf", percent_encode(&page.id)),
                "mimeType": "application/pdf",
                "blob": data,
            } });
            (block, None)
        } else {
            let (png, total) = render::first_page_png(&pdf).map_err(|f| failure(&f))?;
            let block = json!({ "type": "image", "data": base64(&png), "mimeType": "image/png" });
            (block, Some(total))
        };
        let size = block
            .get("data")
            .or_else(|| block.pointer("/resource/blob"))
            .and_then(Value::as_str)
            .map_or(0, str::len);
        if size > MAX_BINARY_BASE64 {
            return Err(ToolError::new(
                "limit_exceeded",
                format!(
                    "the rendering is over {MAX_BINARY_BASE64} bytes as base64; try a smaller page"
                ),
            )
            .into());
        }
        let note = json!({ "page": page.id, "format": format, "pdf_pages": pages });
        Ok(ToolOutput {
            content: vec![block, ToolOutput::text_block(note.to_string())],
        })
    }

    // ---- search and links ----

    fn search_notes(&self, args: &Args<'_>) -> Result<ToolOutput, CallError> {
        let query = args.opt_text("query")?.unwrap_or_default();
        let mut request = search::Request {
            query: query.to_owned(),
            limit: search::DEFAULT_LIMIT,
            scope: args.opt_text("scope")?.map(str::to_owned),
            within: args.opt_text("in")?.map(str::to_owned),
            ..search::Request::default()
        };
        if let Some(limit) = args.opt_uint("limit")? {
            request.limit = limit.clamp(1, notecraft_engine::search::MAX_RESULTS);
        }
        if let Some(Value::Array(tags)) = args.get("tags") {
            for tag in tags {
                let Some(tag) = tag.as_str() else {
                    return Err(bad_args("`tags` must be an array of strings"));
                };
                let tag = search::clean_tag(tag);
                if tag.is_empty() || request.tags.len() >= search::MAX_TAGS {
                    continue;
                }
                if !request.tags.contains(&tag) {
                    request.tags.push(tag);
                }
            }
        } else if args.get("tags").is_some() {
            return Err(bad_args("`tags` must be an array of strings"));
        }
        if request.query.trim().is_empty() && request.tags.is_empty() {
            return Err(bad_args("give a `query` or at least one tag"));
        }
        let nb = self.scan()?;
        let found = search::run_search(&request, &nb, &mut |_| {}).map_err(|f| failure(&f))?;
        let value = match &found {
            Outcome::Ranked(r) => search::ranked_json(&request, &nb, r),
            Outcome::Tagged(t) => search::tagged_json(&request, &nb, t),
        };
        Ok(ToolOutput::json(&value))
    }

    fn get_links(&self, args: &Args<'_>) -> Result<ToolOutput, CallError> {
        let query = args.text("page")?;
        let nb = self.scan()?;
        let pages = nb.pages();
        let info = find_page(&pages, query)?;
        let read = text::read_page(&nb, info).map_err(|f| failure(&f))?;
        let visible = read.text.get(..visible_len(&read.text)).unwrap_or_default();
        let resolver = LinkIndex::new(
            pages
                .iter()
                .map(|p| {
                    LinkPage::new(p.id.clone(), p.entry.rel_path.clone())
                        .with_aliases(crate::check::aliases_of(&nb.root.join(&p.entry.rel_path)))
                })
                .collect::<Vec<_>>(),
        );
        let mut links = Vec::new();
        for link in page_links_of(visible).into_iter().take(MAX_LINKS) {
            let (status, target, candidates) = match resolver
                .resolve(&link.target, &info.entry.rel_path)
            {
                Resolved::Page(p) => ("resolved", Some((p.id.clone(), p.path.clone())), Vec::new()),
                Resolved::Ambiguous { chosen, candidates } => (
                    "ambiguous",
                    Some((chosen.id.clone(), chosen.path.clone())),
                    candidates.iter().map(|c| c.path.clone()).collect(),
                ),
                Resolved::Unresolved => ("unresolved", None, Vec::new()),
            };
            links.push(json!({
                "target": link.target,
                "display": link.display,
                "status": status,
                "page": target.as_ref().map(|t| &t.0),
                "path": target.as_ref().map(|t| &t.1),
                "candidates": candidates,
            }));
        }
        Ok(ToolOutput::json(
            &json!({ "page": info.id, "count": links.len(), "links": links }),
        ))
    }

    fn get_backlinks(&self, args: &Args<'_>) -> Result<ToolOutput, CallError> {
        let query = args.text("page")?;
        let nb = self.scan()?;
        let pages = nb.pages();
        let info = find_page(&pages, query)?;
        notecraft_engine::search::index_notebook(&nb.root, false)
            .map_err(|m| ToolError::new("internal", format!("cannot update the index: {m}")))?;
        let index = Index::open(&index_path(&nb.root))
            .map_err(|e| ToolError::new("internal", format!("cannot read the index: {e}")))?;
        let stored = index
            .links_to(&info.id)
            .map_err(|e| ToolError::new("internal", format!("cannot read links: {e}")))?;
        let total = stored.len();
        let list: Vec<Value> = stored
            .iter()
            .take(MAX_LINKS)
            .map(|link| {
                let from = pages.iter().find(|p| p.id == link.source_page);
                json!({
                    "page": link.source_page,
                    "path": from.map(|p| p.entry.rel_path.as_str()),
                    "title": from.map(|p| p.entry.title.as_str()),
                    "link": link.target_text,
                })
            })
            .collect();
        Ok(ToolOutput::json(&json!({
            "page": info.id,
            "count": list.len(),
            "truncated": total > list.len(),
            "note": "linked mentions only; unlinked mentions are not searched",
            "backlinks": list,
        })))
    }

    // ---- commands ----

    fn list_commands(&self) -> ToolOutput {
        let registry = Registry::builtin();
        let list: Vec<Value> = registry
            .specs()
            .map(|spec| {
                let args: Vec<Value> = spec
                    .args_schema
                    .iter()
                    .map(|arg| {
                        json!({
                            "name": arg.name,
                            "type": crate::kind_name(arg.kind),
                            "required": arg.required,
                            "description": arg.description,
                        })
                    })
                    .collect();
                let id = spec.id.as_str();
                let refused =
                    guard::is_blocked(id) || (guard::is_destructive(id) && !self.allow_destructive);
                json!({
                    "id": id,
                    "label": spec.label,
                    "description": spec.description,
                    "status": crate::status_name(spec.status),
                    "args": args,
                    "destructive": guard::is_destructive(id),
                    "available": !refused && spec.status == notecraft_engine::cmd::Status::Ready,
                })
            })
            .collect();
        ToolOutput::json(&json!({ "count": list.len(), "commands": list }))
    }

    fn find_commands(&self, args: &Args<'_>) -> Result<ToolOutput, CallError> {
        use notecraft_engine::cmd::discover;
        let query = args.opt_text("query")?.unwrap_or_default();
        let limit = args
            .opt_uint("limit")?
            .unwrap_or(discover::DEFAULT_FIND)
            .max(1);
        let coming_soon = match args.get("include_coming_soon") {
            Some(Value::Bool(b)) => *b,
            Some(_) => return Err(bad_args("`include_coming_soon` must be true or false")),
            None => false,
        };
        let registry = Registry::builtin();
        let list: Vec<Value> = discover::find(&registry, query, limit, coming_soon)
            .into_iter()
            .map(|spec| {
                let id = spec.id.as_str();
                let refused =
                    guard::is_blocked(id) || (guard::is_destructive(id) && !self.allow_destructive);
                let mut entry = discover::spec_json(spec);
                if let Some(map) = entry.as_object_mut() {
                    map.insert(
                        "destructive".to_owned(),
                        Value::from(guard::is_destructive(id)),
                    );
                    map.insert(
                        "available".to_owned(),
                        Value::from(
                            !refused && spec.status == notecraft_engine::cmd::Status::Ready,
                        ),
                    );
                }
                entry
            })
            .collect();
        Ok(ToolOutput::json(
            &json!({ "count": list.len(), "commands": list }),
        ))
    }

    fn execute_command(&self, args: &Args<'_>) -> Result<ToolOutput, CallError> {
        let id = args.text("id")?;
        let mut command_args = match args.get("args") {
            None => Value::Object(Map::new()),
            Some(v @ Value::Object(_)) => v.clone(),
            Some(_) => return Err(bad_args("`args` must be an object")),
        };
        if guard::is_blocked(id) {
            return Err(ToolError::invalid(format!(
                "`{}` is not available over MCP: it reaches outside the notebook folder",
                prefix(id, 100)
            ))
            .into());
        }
        if guard::is_destructive(id) && !self.allow_destructive {
            return Err(self.refused(id).into());
        }
        // Any file path stays inside the notebook folder; an export never overwrites a file
        // unless destructive tools are on.
        if let Some(Value::String(path)) = command_args.get("path") {
            let file = self.inside(path)?;
            if guard::writes_path(id) && file.exists() && !self.allow_destructive {
                return Err(self.refused(id).into());
            }
            if let Some(map) = command_args.as_object_mut() {
                map.insert("path".to_owned(), json!(file.to_string_lossy()));
            }
        }
        // An export report is a file too: it stays inside the notebook folder.
        if let Some(Value::String(report)) = command_args.get("report") {
            let file = self.inside(report)?;
            if let Some(map) = command_args.as_object_mut() {
                map.insert("report".to_owned(), json!(file.to_string_lossy()));
            }
        }
        let (mut ctx, _) = match args.opt_text("page")? {
            Some(page) => {
                let (ctx, page) = self.open_page_ctx(page, false)?;
                (ctx, Some(page))
            }
            None => (self.open_ctx()?, None),
        };
        let value = run(&mut ctx.opened, id, command_args)?;
        let saved = self.save(&mut ctx)?;
        Ok(ToolOutput::json(
            &json!({ "id": id, "ok": true, "value": value, "saved": saved }),
        ))
    }

    fn delete_page(&self, args: &Args<'_>) -> Result<ToolOutput, CallError> {
        let query = args.text("page")?;
        let (mut ctx, page) = self.open_page_ctx(query, false)?;
        run(&mut ctx.opened, "page.delete", json!({ "id": page.id }))?;
        Ok(ToolOutput::json(&json!({
            "deleted": page.id,
            "path": page.path,
            "title": page.title,
            "section": page.section,
            "note": "the page file is in the notebook trash folder",
        })))
    }

    fn delete_section(&self, args: &Args<'_>) -> Result<ToolOutput, CallError> {
        let query = args.text("section")?;
        let mut ctx = self.open_ctx()?;
        let id = find_section(&ctx.nb, query)?;
        run(&mut ctx.opened, "section.delete", json!({ "id": id }))?;
        Ok(ToolOutput::json(&json!({
            "deleted": id,
            "note": "the section folder is in the notebook trash folder",
        })))
    }

    // ---- resources ----

    /// One page of the resource list, and the cursor for the next, if there is one.
    pub fn list_resources(
        &self,
        cursor: Option<&str>,
    ) -> Result<(Vec<Value>, Option<String>), ToolError> {
        let start = match cursor {
            None => 0,
            Some(text) => text
                .parse::<usize>()
                .map_err(|_| ToolError::invalid("the cursor is not one this server gave"))?,
        };
        let nb = self.scan()?;
        let pages = nb.pages();
        let capped = pages.len().min(MAX_LIST_PAGES * 20);
        let end = (start + RESOURCES_PER_PAGE).min(capped);
        let list = pages
            .iter()
            .take(end)
            .skip(start)
            .map(|p| {
                json!({
                    "uri": format!("{PAGE_URI}{}", percent_encode(&p.id)),
                    "name": p.entry.title,
                    "description": p.entry.rel_path,
                    "mimeType": "text/markdown",
                })
            })
            .collect();
        Ok((list, (end < capped).then(|| end.to_string())))
    }

    pub fn read_resource(&self, uri: &str) -> Result<Value, ToolError> {
        let Some(rest) = uri.strip_prefix(PAGE_URI) else {
            return Err(ToolError::new(
                "not_found",
                format!("unknown resource `{}`", prefix(uri, 200)),
            ));
        };
        let id =
            percent_decode(rest).ok_or_else(|| ToolError::invalid("the URI is not valid text"))?;
        let nb = self.scan()?;
        let pages = nb.pages();
        let info = pages.iter().find(|p| p.id == id).ok_or_else(|| {
            ToolError::new("not_found", format!("no page `{}`", prefix(&id, 200)))
        })?;
        let read = text::read_page(&nb, info).map_err(|f| failure(&f))?;
        let visible = read.text.get(..visible_len(&read.text)).unwrap_or_default();
        Ok(json!({
            "uri": uri,
            "mimeType": "text/markdown",
            "text": bounded(visible.to_owned()),
        }))
    }
}

/// Percent-encode `text` for a URI path: letters, digits, `-._~`, and `/` stay.
pub fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Undo [`percent_encode`]; `None` when the result is not UTF-8 or an escape is cut short.
pub fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&byte) = bytes.get(i) {
        if byte == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(byte);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Standard base64 with padding.
pub fn base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk.first().copied().unwrap_or(0),
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        let at = |shift: u32| {
            char::from(
                TABLE
                    .get(((n >> shift) & 63) as usize)
                    .copied()
                    .unwrap_or(b'='),
            )
        };
        out.push(at(18));
        out.push(at(12));
        out.push(if chunk.len() > 1 { at(6) } else { '=' });
        out.push(if chunk.len() > 2 { at(0) } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard_vectors() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foob"), "Zm9vYg==");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn percent_encoding_round_trips() {
        let text = "dir-1/My Notes/a\u{e9} b#.md";
        let encoded = percent_encode(text);
        assert!(encoded.is_ascii());
        assert!(!encoded.contains(' '));
        assert_eq!(percent_decode(&encoded).as_deref(), Some(text));
        assert_eq!(percent_decode("%4"), None);
        assert_eq!(percent_decode("%FF"), None);
    }

    #[test]
    fn long_text_is_cut_on_a_character_boundary_with_a_note() {
        let text = "\u{e9}".repeat(MAX_RESULT_BYTES);
        let cut = bounded(text);
        assert!(cut.contains("[truncated:"));
        assert!(cut.len() < MAX_RESULT_BYTES + 200);
    }
}
