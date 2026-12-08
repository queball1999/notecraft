//! Shared by `render`, `export`, and `print`: opening a notebook (or a loose page file) in a
//! headless session, running one engine command, and reading the options all three take.
//! Rendering itself stays in the engine; these subcommands only call it.

use std::path::Path;

use notecraft_engine::cmd::{CommandError, Map, Registry, Value};
use notecraft_engine::open::notebook_from_tree;
use notecraft_engine::Session;

use crate::notebook::{self, Failure, Notebook};
use crate::{code, error_code};

/// A session with a notebook open, ready for export commands.
pub struct Opened {
    pub registry: Registry,
    pub session: Session,
}

/// The longest option value taken, in bytes.
const MAX_VALUE_BYTES: usize = 4096;

/// A failure for a bad option value (exit code 2).
pub fn bad(message: impl Into<String>) -> Failure {
    Failure::new(code::BAD_ARGS, message)
}

/// The value of option `name`, taken from `args`.
pub fn value_of<'a>(
    name: &str,
    args: &mut std::slice::Iter<'a, String>,
) -> Result<&'a str, Failure> {
    let value = args
        .next()
        .ok_or_else(|| bad(format!("{name} needs a value")))?;
    if value.len() > MAX_VALUE_BYTES {
        return Err(Failure::new(
            code::TOO_LARGE,
            format!("the value of {name} is over {MAX_VALUE_BYTES} bytes"),
        ));
    }
    Ok(value.as_str())
}

/// Paper, orientation, and the other PDF options, as `file.export_pdf` and `file.print`
/// take them. Values are checked by the engine command, so the messages are the app's.
#[derive(Debug, Default)]
pub struct LayoutOptions {
    pub paper: Option<String>,
    pub orientation: Option<String>,
}

impl LayoutOptions {
    /// Take `arg` if it is one of the layout options; returns whether it was.
    pub fn take<'a>(
        &mut self,
        arg: &str,
        args: &mut std::slice::Iter<'a, String>,
    ) -> Result<bool, Failure> {
        match arg {
            "--paper" => self.paper = Some(value_of(arg, args)?.to_owned()),
            "--orientation" => self.orientation = Some(value_of(arg, args)?.to_owned()),
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// The arguments map of an export command.
    pub fn args(&self) -> Map<String, Value> {
        let mut map = Map::new();
        if let Some(paper) = &self.paper {
            map.insert("paper".to_owned(), Value::from(paper.as_str()));
        }
        if let Some(orientation) = &self.orientation {
            map.insert("orientation".to_owned(), Value::from(orientation.as_str()));
        }
        map
    }
}

/// Failure for a command that did not run.
pub fn command_failure(error: &CommandError) -> Failure {
    Failure::new(error_code(error), error.to_string())
}

/// Run one command and return its value.
pub fn run_cmd(opened: &mut Opened, id: &str, args: Value) -> Result<Value, Failure> {
    opened
        .registry
        .run(&mut opened.session, id, args)
        .map(|output| output.value)
        .map_err(|e| command_failure(&e))
}

pub fn fresh(notebook: &Notebook) -> Opened {
    let mut session = Session::new();
    if notebook.onenote.is_some() {
        // The session opens the folder itself: its page ids are the ones the tree shows.
        if let Ok(opened) = notecraft_engine::onenote_view::open_session(&notebook.root) {
            session = opened;
        }
        // The saved note tags, so a page shows custom tags by name (nothing is written back).
        let _ = crate::tags_store::load(&mut session);
    } else {
        // The saved note tags, so a page shows custom tags by name (nothing is written back).
        let _ = crate::tags_store::load(&mut session);
        session.open_notebook(notebook_from_tree(&notebook.tree));
        session.set_notebook_root(&notebook.tree.id, &notebook.root);
    }
    Opened {
        registry: Registry::builtin(),
        session,
    }
}

/// Open `notebook` and show the page with session id `page_id`.
pub fn open_notebook_page(notebook: &Notebook, page_id: &str) -> Result<Opened, Failure> {
    let mut opened = fresh(notebook);
    run_cmd(
        &mut opened,
        "nav.page.select",
        serde_json::json!({ "id": page_id }),
    )?;
    opened.session.load_current_page();
    Ok(opened)
}

/// Open `query` as a page: a page of the notebook (`--notebook`, or the current folder when it
/// is one), or else a page file given by path, which opens in its own notebook or on its own.
/// Returns the session and the page's title for reports.
pub fn open_page(notebook_arg: Option<&str>, query: &str) -> Result<(Opened, String), Failure> {
    let file = Path::new(query);
    let is_file = file.is_file();
    match notebook::open(notebook_arg) {
        Ok(nb) => {
            let pages = nb.pages();
            match notebook::resolve(&pages, query) {
                Ok(page) => {
                    let opened = open_notebook_page(&nb, &page.id)?;
                    return Ok((opened, page.entry.rel_path.clone()));
                }
                Err(failure) if !(is_file && failure.code == code::NOT_FOUND) => {
                    return Err(failure)
                }
                Err(_) => {}
            }
        }
        // No notebook around: only a page file can be named.
        Err(failure) if !(is_file && notebook_arg.is_none()) => return Err(failure),
        Err(_) => {}
    }
    let mut opened = Opened {
        registry: Registry::builtin(),
        session: Session::new(),
    };
    run_cmd(
        &mut opened,
        "file.open",
        serde_json::json!({ "path": query }),
    )?;
    opened.session.load_current_page();
    Ok((opened, query.to_owned()))
}

/// The file name to use for a section or notebook name: path separators and characters
/// Windows refuses become `-`.
pub fn file_stem(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').to_owned();
    if cleaned.is_empty() {
        "export".to_owned()
    } else {
        cleaned
    }
}

/// Field `key` of a JSON object, or null.
pub fn field<'a>(value: &'a Value, key: &str) -> &'a Value {
    static NULL: Value = Value::Null;
    value.get(key).unwrap_or(&NULL)
}

/// Set `key` on a JSON object (nothing happens for other values).
pub fn set(value: &mut Value, key: &str, new: Value) {
    if let Some(object) = value.as_object_mut() {
        object.insert(key.to_owned(), new);
    }
}
