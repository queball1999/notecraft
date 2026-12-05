//! `convert [<folder>] --to markdown|onenote [--yes] [--no-backup] [--no-report-page]`: switch a notebook between
//! the Markdown folder and OneNote format (docs/onenote-write.md section 3.5).
//!
//! This runs the engine's `notebook.convert` command, so the app and the command line share one
//! code path. Without `--yes` it prints the report of what the switch would leave out and exits
//! 3 ("needs confirmation"), changing nothing.

use std::process::ExitCode;

use serde_json::{json, Value};

use crate::notebook::{self, Failure};
use crate::pagejob::{self, bad, field, run_cmd, Opened};
use crate::{bad_args, code, fail, out, Globals};
use notecraft_engine::cmd::Registry;
use notecraft_engine::session::Session;

/// The exit code of a conversion that needs `--yes`.
pub const NEEDS_CONFIRMATION: u8 = 3;

/// `convert [<folder>] --to markdown|onenote [--yes] [--no-backup] [--no-report-page]`.
pub fn convert(globals: &Globals, rest: &[String]) -> ExitCode {
    let mut folder: Option<&str> = None;
    let mut to: Option<String> = None;
    let mut yes = false;
    let mut backup = true;
    let mut report_page = true;
    let mut args = rest.iter();
    while let Some(arg) = args.next() {
        let step: Result<(), Failure> = (|| {
            match arg.as_str() {
                "--to" => match pagejob::value_of(arg, &mut args)? {
                    kind @ ("markdown" | "onenote") => to = Some(kind.to_owned()),
                    other => {
                        return Err(bad(format!(
                            "--to must be markdown or onenote, not `{other}`"
                        )))
                    }
                },
                "--yes" => yes = true,
                "--no-backup" => backup = false,
                "--no-report-page" => report_page = false,
                other if other.starts_with("--") => {
                    return Err(bad(format!("unknown option `{other}` for convert")));
                }
                other => {
                    if folder.replace(other).is_some() {
                        return Err(bad("convert takes at most one notebook folder"));
                    }
                }
            }
            Ok(())
        })();
        if let Err(failure) = step {
            return if failure.code == code::BAD_ARGS {
                bad_args(&failure.message)
            } else {
                fail(globals, &failure)
            };
        }
    }
    let Some(to) = to else {
        return bad_args("convert needs --to markdown or --to onenote");
    };
    let explicit = match notebook::folder_arg(globals.notebook.as_deref(), folder) {
        Ok(explicit) => explicit,
        Err(failure) => return fail(globals, &failure),
    };
    let root = match notebook::locate(explicit.as_deref()) {
        Ok(root) => root,
        Err(failure) => return fail(globals, &failure),
    };
    let mut opened = Opened {
        registry: Registry::builtin(),
        session: Session::new(),
    };
    let result = run_cmd(
        &mut opened,
        "file.open_notebook",
        json!({ "path": root.to_string_lossy() }),
    )
    .and_then(|_| {
        run_cmd(
            &mut opened,
            "notebook.convert",
            json!({ "to": to, "yes": yes, "backup": backup, "report_page": report_page }),
        )
    });
    match result {
        Ok(value) => {
            print_report(globals, &value);
            if field(&value, "converted").as_bool().unwrap_or(false) {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(NEEDS_CONFIRMATION)
            }
        }
        Err(failure) => fail(globals, &failure),
    }
}

fn print_report(globals: &Globals, value: &Value) {
    if globals.json {
        let mut v = value.clone();
        pagejob::set(&mut v, "ok", json!(true));
        out(&v.to_string());
        return;
    }
    if globals.quiet {
        return;
    }
    let converted = field(value, "converted").as_bool().unwrap_or(false);
    let lines: Vec<&str> = field(value, "report")
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if converted {
        out(&format!(
            "Converted the notebook to {} format.",
            field(value, "format").as_str().unwrap_or_default()
        ));
        if let Some(backup) = field(value, "backup").as_str() {
            out(&format!("Backup: {backup}"));
        }
        if let Some(note) = field(value, "backup_note").as_str() {
            out(note);
        }
        if field(value, "report_page").as_bool().unwrap_or(false) {
            out("A \"Conversion report\" page was added to the notebook.");
        }
        if let Some(aside) = field(value, "kept_aside").as_str() {
            out(&format!("The old files are kept in {aside}."));
        }
    } else {
        out(&format!(
            "Converting to {} would change {} pages in {} sections.",
            field(value, "to").as_str().unwrap_or_default(),
            field(value, "pages").as_u64().unwrap_or(0),
            field(value, "sections").as_u64().unwrap_or(0)
        ));
    }
    for line in lines {
        out(line);
    }
    if !converted {
        out("Nothing was changed. Run again with --yes to convert.");
    }
}
