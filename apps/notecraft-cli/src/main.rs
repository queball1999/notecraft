//! `notecraft-cli`: NoteCraft from the command line, as the related craft apps have one. It
//! runs the same engine and command registry as the desktop app, without a window, for
//! scripts, CI, and agents (docs/cli.md). The notebook subcommands (info, text, check, and run
//! with --page, search, index) read notebooks through the storage layer and the engine; render,
//! export, and print call the engine's export commands and `craft-print`.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![forbid(unsafe_code)]

use std::io::Write;
use std::process::ExitCode;

mod check;
mod convert;
mod export;
mod import;
mod index;
mod info;
mod mcp;
mod notebook;
mod pagejob;
mod print;
mod render;
mod run_page;
mod search;
mod tags_store;
mod text;

use notebook::Failure;

use notecraft_engine::cmd::{ArgKind, CommandError, Registry, Status, Value};
use notecraft_engine::Session;

const USAGE: &str = "\
notecraft-cli - NoteCraft from the command line

USAGE:
  notecraft-cli [options] <command> ...

OPTIONS (any command, before or after it):
  --notebook <path>   notebook folder (default: the current folder if it is a notebook)
  --json              machine-readable output
  --quiet             errors only
  --log-level <level> error, warn, info, debug, or trace (default warn)

COMMANDS:
  notecraft-cli info                        notebook, section, and page counts and format version
  notecraft-cli text <page>                 print a page's plain text (id, path, or link target)
  notecraft-cli check                       find unreadable pages, broken links, missing files
  notecraft-cli search <query> [--tag <t>]... [--limit <n>] [--scope <s> --in <path>] [<folder>]
                                            ranked hits (page path, title, snippet); with
                                            --tag <t> only pages carrying that note tag;
                                            with no query, the items tagged <t>; a bare
                                            --tag (no name) means any tag, so with no
                                            query it lists every tagged item
  notecraft-cli index [--rebuild] [<folder>]
                                            update (or delete and rebuild) the search index
  notecraft-cli render <page> --format pdf|html|png [--out <file>] [--paper <p>] [--orientation <o>]
                                            one page to a file (html prints to stdout without
                                            --out; pdf and png need --out; png is page one)
  notecraft-cli export [<folder>] --format zip|html|pdf|markdown|onenote-section|
                    onenote-package|onenote-notebook [--page <page>] [--section <path>]
                    [--out <path>] [--report <file>]
                                            the notebook as a zip, or html/pdf per section
                                            (a folder of files, or one file with --section), as
                                            Markdown, or as OneNote files (a section .one, a
                                            package .onepkg, or a folder); lists what the format
                                            cannot hold, and --report also writes that list to
                                            a text file
  notecraft-cli export-onenote [<folder>] [--format onenote-package] [--out <path>]
                                            the same as export, OneNote package by default
  notecraft-cli convert [<folder>] --to markdown|onenote [--yes] [--no-backup]
                                            [--no-report-page]
                                            switch a notebook between the Markdown folder and
                                            OneNote format; without --yes it prints what would be
                                            left out and exits 3
  notecraft-cli import-onenote <file> --out <folder>
                                            convert a OneNote file (.one, .onetoc2, .onepkg) to a
                                            new notebook folder, with an Import report page
  notecraft-cli print <page> --printer <name> [--copies <n>] [--scope page|section]
                    [--duplex default|off|long|short] [--grayscale] [--out <file.pdf>]
                                            print through craft-print (never the default
                                            printer); --out prints to a PDF file instead
  notecraft-cli print --list-printers       list the printers craft-print finds
  notecraft-cli commands                    list every command: id, label, status, arguments
  notecraft-cli run --page <page> --cmd 'id={json}' [--cmd ...]
                                            run commands against a page of the notebook, then
                                            save it (exit 5 if the file changed on disk)
  notecraft-cli run [--sample] --cmd 'id={json}' [--cmd ...]
                                            run commands headlessly, in order, on an empty
                                            session (or the sample notebooks with --sample);
                                            prints one JSON result per command; saves
                                            nothing, so in a notebook folder it exits 2
                                            and asks for --page
  notecraft-cli mcp [--allow-destructive]   serve a notebook to AI agents over stdio (Model Context
                                            Protocol, JSON-RPC lines on stdin and stdout);
                                            deleting and moving tools stay off unless
                                            --allow-destructive is given
  notecraft-cli [<command>] -h | --help     this help
  notecraft-cli --version

EXIT CODES:
  0 success, 1 error, 2 bad arguments (also a page name that matches more than one page),
  3 not found (notebook, section, page, or command id), 4 command is Coming Soon,
  5 the page file changed on disk (nothing was written), 6 input too large, 7 partial
  result (import-onenote wrote the notebook but could not read some pages or sections; each
  is named on stderr); convert also exits 3 when it needs --yes
";

/// The subcommands, in `USAGE` order.
const SUBCOMMANDS: &[&str] = &[
    "info",
    "text",
    "check",
    "search",
    "index",
    "render",
    "export",
    "export-onenote",
    "convert",
    "import-onenote",
    "print",
    "commands",
    "run",
    "mcp",
];

/// Longest `--cmd` value accepted, in bytes (Windows caps a whole command line near 32 KB).
const MAX_CMD_BYTES: usize = 16 * 1024;
/// Most `--cmd` values in one run.
const MAX_CMDS: usize = 1000;

/// Process exit codes (docs/cli.md).
mod code {
    pub const ERROR: u8 = 1;
    pub const BAD_ARGS: u8 = 2;
    pub const NOT_FOUND: u8 = 3;
    pub const COMING_SOON: u8 = 4;
    pub const CONFLICT: u8 = 5;
    pub const TOO_LARGE: u8 = 6;
    /// Done, but partly: `import-onenote` wrote the notebook while some pages or sections of
    /// the file could not be read (each named on stderr).
    pub const PARTIAL: u8 = 7;
}

/// "notecraft-cli <version> (<sha>, <date>)", as printed by --version.
fn version_line() -> String {
    format!(
        "notecraft-cli {} ({}, {})",
        env!("CARGO_PKG_VERSION"),
        env!("NOTECRAFT_BUILD_SHA"),
        env!("NOTECRAFT_BUILD_DATE")
    )
}

// Write errors (a closed pipe) are not worth crashing over; exit codes still tell the story.
fn out(text: &str) {
    let _ = writeln!(std::io::stdout(), "{text}");
}

fn err(text: &str) {
    let _ = writeln!(std::io::stderr(), "{text}");
}

/// Options every command accepts (docs/cli.md, "Global options").
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Globals {
    notebook: Option<String>,
    json: bool,
    quiet: bool,
    /// `--log-level`, if given (the MCP server logs tool names and timing at `info`).
    log_level: Option<String>,
}

const LOG_LEVELS: [&str; 5] = ["error", "warn", "info", "debug", "trace"];

/// Take the global options out of `raw`, wherever they stand, and return them with the rest.
/// `--cmd` and `--page` values are passed through untouched, so a value that looks like an
/// option is never taken for one.
fn extract_globals(raw: Vec<String>) -> Result<(Globals, Vec<String>), String> {
    let mut globals = Globals::default();
    let mut rest = Vec::new();
    let mut args = raw.into_iter();
    while let Some(arg) = args.next() {
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") && name != "--cmd" => {
                (name.to_owned(), Some(value.to_owned()))
            }
            _ => (arg.clone(), None),
        };
        match name.as_str() {
            "--json" if inline.is_none() => globals.json = true,
            "--quiet" if inline.is_none() => globals.quiet = true,
            "--notebook" | "--log-level" => {
                let Some(value) = inline.or_else(|| args.next()) else {
                    return Err(format!("{name} needs a value"));
                };
                if name == "--notebook" {
                    globals.notebook = Some(value);
                } else if !LOG_LEVELS.contains(&value.as_str()) {
                    return Err(format!(
                        "--log-level must be one of {}",
                        LOG_LEVELS.join(", ")
                    ));
                } else {
                    globals.log_level = Some(value);
                }
            }
            "--cmd" | "--page" => {
                rest.push(arg);
                if let Some(value) = args.next() {
                    rest.push(value);
                }
            }
            _ => rest.push(arg),
        }
    }
    Ok((globals, rest))
}

/// The error name printed with `--json` for an exit code.
fn code_name(code: u8) -> &'static str {
    match code {
        code::BAD_ARGS => "invalid_args",
        code::NOT_FOUND => "not_found",
        code::COMING_SOON => "coming_soon",
        code::CONFLICT => "conflict",
        code::TOO_LARGE => "limit_exceeded",
        code::PARTIAL => "partial",
        _ => "error",
    }
}

/// Report a failed command: JSON on stdout with `--json`, else one line on stderr.
fn fail(globals: &Globals, failure: &Failure) -> ExitCode {
    if globals.json {
        out(&serde_json::json!({
            "ok": false,
            "error": code_name(failure.code),
            "message": failure.message,
        })
        .to_string());
    } else {
        err(&format!("notecraft-cli: {}", failure.message));
    }
    ExitCode::from(failure.code)
}

/// A usage error: the message, then the help, and exit code 2.
fn bad_args(message: &str) -> ExitCode {
    err(&format!("notecraft-cli: {message}\n"));
    let _ = write!(std::io::stderr(), "{USAGE}");
    ExitCode::from(code::BAD_ARGS)
}

fn main() -> ExitCode {
    // Arguments that are not valid UTF-8 are reported, not a crash.
    let mut args = Vec::new();
    for arg in std::env::args_os().skip(1) {
        match arg.into_string() {
            Ok(arg) => args.push(arg),
            Err(arg) => return bad_args(&format!("argument is not valid text: {arg:?}")),
        }
    }
    let (globals, args) = match extract_globals(args) {
        Ok(parsed) => parsed,
        Err(message) => return bad_args(&message),
    };
    let Some((first, rest)) = args.split_first() else {
        let _ = write!(std::io::stdout(), "{USAGE}");
        return ExitCode::SUCCESS;
    };
    let wants_help = rest.iter().any(|a| a == "-h" || a == "--help");
    match first.as_str() {
        "--version" | "-V" => {
            out(&version_line());
            ExitCode::SUCCESS
        }
        "--help" | "-h" => {
            let _ = write!(std::io::stdout(), "{USAGE}");
            ExitCode::SUCCESS
        }
        cmd if SUBCOMMANDS.contains(&cmd) && wants_help => {
            let _ = write!(std::io::stdout(), "{USAGE}");
            ExitCode::SUCCESS
        }
        "info" => info::info(&globals, rest),
        "text" => text::text(&globals, rest),
        "check" => check::check(&globals, rest),
        "search" => search::search_command(&globals, rest),
        "index" => index::index(&globals, rest),
        "render" => render::render(&globals, rest),
        "export" => export::export(&globals, rest),
        "export-onenote" => export::export_onenote(&globals, rest),
        "convert" => convert::convert(&globals, rest),
        "import-onenote" => import::import_onenote(&globals, rest),
        "print" => print::print(&globals, rest),
        "commands" => commands(&globals, rest),
        "run" => run(&globals, rest),
        "mcp" => mcp::mcp(&globals, rest),
        other => bad_args(&format!("unknown command `{other}`")),
    }
}

fn kind_name(kind: ArgKind) -> &'static str {
    match kind {
        ArgKind::Bool => "bool",
        ArgKind::Integer => "integer",
        ArgKind::Number => "number",
        ArgKind::String => "string",
        ArgKind::Array => "array",
    }
}

fn status_name(status: Status) -> &'static str {
    match status {
        Status::Ready => "ready",
        Status::ComingSoon => "coming_soon",
    }
}

/// `commands [--json]`: every command, sorted by id.
fn commands(globals: &Globals, rest: &[String]) -> ExitCode {
    if let Some(other) = rest.first() {
        return bad_args(&format!("unknown option `{other}` for commands"));
    }
    let json = globals.json;
    let registry = Registry::builtin();
    if json {
        let list: Vec<Value> = registry
            .specs()
            .map(|spec| {
                let args: Vec<Value> = spec
                    .args_schema
                    .iter()
                    .map(|arg| {
                        serde_json::json!({
                            "name": arg.name,
                            "type": kind_name(arg.kind),
                            "required": arg.required,
                            "description": arg.description,
                        })
                    })
                    .collect();
                serde_json::json!({
                    "id": spec.id.as_str(),
                    "label": spec.label,
                    "description": spec.description,
                    "status": status_name(spec.status),
                    "shortcut": spec.default_shortcut,
                    "undoable": spec.undoable,
                    "args": args,
                })
            })
            .collect();
        out(&Value::Array(list).to_string());
    } else {
        for spec in registry.specs() {
            let args: Vec<String> = spec
                .args_schema
                .iter()
                .map(|arg| {
                    let name = format!("{}: {}", arg.name, kind_name(arg.kind));
                    if arg.required {
                        name
                    } else {
                        format!("[{name}]")
                    }
                })
                .collect();
            out(&format!(
                "{:<28} {:<12} {}{}",
                spec.id.as_str(),
                status_name(spec.status),
                spec.label,
                if args.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", args.join(", "))
                }
            ));
        }
    }
    ExitCode::SUCCESS
}

/// Split `id={json}` (or a bare `id`) into the id and its arguments.
fn parse_cmd(text: &str) -> Result<(String, Value), String> {
    let (id, args) = match text.split_once('=') {
        Some((id, json)) => {
            let args: Value = serde_json::from_str(json)
                .map_err(|e| format!("arguments of `{id}` are not JSON: {e}"))?;
            (id, args)
        }
        None => (text, Value::Null),
    };
    let id = id.trim();
    if id.is_empty() {
        return Err("a --cmd has no command id".to_owned());
    }
    Ok((id.to_owned(), args))
}

/// The exit code for a command that did not run.
fn error_code(error: &CommandError) -> u8 {
    match error {
        CommandError::NotFound { .. } => code::NOT_FOUND,
        CommandError::ComingSoon { .. } => code::COMING_SOON,
        CommandError::InvalidArgs { .. } => code::BAD_ARGS,
        CommandError::Internal { .. } => code::ERROR,
    }
}

/// `run [--sample | --page <page>] --cmd 'id={json}' ...`: run each command in order and
/// print its result as one JSON line. Stops at the first command that does not run. With
/// `--page`, the commands run against that page of the `--notebook` and the page is saved
/// afterwards (see `run_page`).
fn run(globals: &Globals, rest: &[String]) -> ExitCode {
    let mut sample = false;
    let mut page = None;
    let mut cmds = Vec::new();
    let mut args = rest.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--sample" => sample = true,
            "--page" => {
                let Some(value) = args.next() else {
                    return bad_args("--page needs a value: a page id, path, or link target");
                };
                page = Some(value.as_str());
            }
            "--cmd" => {
                let Some(value) = args.next() else {
                    return bad_args("--cmd needs a value: 'id={json}'");
                };
                if value.len() > MAX_CMD_BYTES {
                    err(&format!(
                        "notecraft-cli: a --cmd is over {MAX_CMD_BYTES} bytes"
                    ));
                    return ExitCode::from(code::TOO_LARGE);
                }
                if cmds.len() >= MAX_CMDS {
                    err(&format!("notecraft-cli: more than {MAX_CMDS} --cmd values"));
                    return ExitCode::from(code::TOO_LARGE);
                }
                match parse_cmd(value) {
                    Ok(cmd) => cmds.push(cmd),
                    Err(message) => return bad_args(&message),
                }
            }
            other => return bad_args(&format!("unknown option `{other}` for run")),
        }
    }
    if cmds.is_empty() {
        return bad_args("run needs at least one --cmd");
    }
    if let Some(page) = page {
        if sample {
            return bad_args("--sample and --page cannot be used together");
        }
        return run_page::run_on_page(globals, page, cmds);
    }
    if globals.notebook.is_some() {
        return bad_args(
            "--notebook needs --page: run without --page works on an empty session and saves nothing",
        );
    }
    // In a notebook folder a bare `run` would look like it edits that notebook, but it works
    // on an empty session and saves nothing: refuse rather than drop what was typed.
    if !sample && notebook::locate(None).is_ok() {
        return fail(
            globals,
            &Failure::new(
                code::BAD_ARGS,
                "run without --page works on an empty session and saves nothing; to edit this \
                 notebook, pass --page <page> (a page id, path, or link target)",
            ),
        );
    }
    let registry = Registry::builtin();
    let mut session = Session::new();
    if sample {
        session.set_notebooks(notecraft_engine::mock::notebooks());
    }
    // Custom note tags live in the settings file, as in the app: load them, and save them
    // again when a command changed the gallery (even if a later command failed).
    let tags = tags_store::load(&mut session);
    let result = run_commands(&registry, &mut session, cmds, globals.quiet);
    tags.save(&session);
    // A notebook opened by a command (file.open_notebook) and edited is still not saved here.
    if session.has_unsaved_changes() && !globals.quiet {
        err("notecraft-cli: pages were changed but not saved: run without --page saves nothing; use --page <page> to edit and save a page");
    }
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => ExitCode::from(code),
    }
}

/// Run `cmds` in order on `session`, printing one JSON line for each (successes are left out
/// with `--quiet`). Stops at the first one that does not run and returns its exit code.
fn run_commands(
    registry: &Registry,
    session: &mut Session,
    cmds: Vec<(String, Value)>,
    quiet: bool,
) -> Result<(), u8> {
    for (id, args) in cmds {
        match registry.run(session, &id, args) {
            Ok(output) => {
                if !quiet {
                    out(
                        &serde_json::json!({ "id": id, "ok": true, "value": output.value })
                            .to_string(),
                    );
                }
            }
            Err(error) => {
                out(&serde_json::json!({
                    "id": id,
                    "ok": false,
                    "error": error.code(),
                    "message": error.to_string(),
                })
                .to_string());
                return Err(error_code(&error));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cmd_values_split_into_id_and_json() {
        assert_eq!(
            parse_cmd(r#"view.zoom={"percent":150}"#),
            Ok((
                "view.zoom".to_owned(),
                serde_json::json!({ "percent": 150 })
            ))
        );
        assert_eq!(
            parse_cmd("view.zoom_in"),
            Ok(("view.zoom_in".to_owned(), Value::Null))
        );
        assert!(parse_cmd("view.zoom={").is_err());
        assert!(parse_cmd("={}").is_err());
    }
}
