//! `import-onenote <file> --out <folder>`: convert a OneNote file (.one, .onetoc2, or .onepkg)
//! into a new notebook folder.
//!
//! This runs the engine's `file.import_onenote` command on an empty session, so the app, the
//! control channel, and the command line share one code path. The new folder gets an "Import
//! report" page that lists everything left out.

use std::process::ExitCode;

use serde_json::{json, Value};

use crate::pagejob::{self, bad, field, run_cmd, Opened};
use crate::{bad_args, code, fail, out, Globals};
use notecraft_engine::cmd::Registry;
use notecraft_engine::session::Session;

use crate::notebook::Failure;

/// `import-onenote <file> --out <folder>`.
pub fn import_onenote(globals: &Globals, rest: &[String]) -> ExitCode {
    let mut file: Option<&str> = None;
    let mut target: Option<String> = None;
    let mut args = rest.iter();
    while let Some(arg) = args.next() {
        let step: Result<(), Failure> = (|| {
            match arg.as_str() {
                "--out" => target = Some(pagejob::value_of(arg, &mut args)?.to_owned()),
                other if other.starts_with("--") => {
                    return Err(bad(format!("unknown option `{other}` for import-onenote")));
                }
                other => {
                    if file.replace(other).is_some() {
                        return Err(bad("import-onenote takes one OneNote file"));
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
    let Some(file) = file else {
        return bad_args("import-onenote needs a OneNote file (.one, .onetoc2, or .onepkg)");
    };
    let Some(target) = target else {
        return bad_args("import-onenote needs --out <new notebook folder>");
    };
    let mut opened = Opened {
        registry: Registry::builtin(),
        session: Session::new(),
    };
    let result = run_cmd(
        &mut opened,
        "file.import_onenote",
        json!({ "path": file, "out": target, "open": false }),
    );
    match result {
        Ok(value) => {
            print_report(globals, &value);
            ExitCode::SUCCESS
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
    let n = |key: &str| field(value, key).as_u64().unwrap_or(0);
    out(&format!(
        "Imported {} pages in {} sections to {}.",
        n("pages"),
        n("sections"),
        field(value, "out").as_str().unwrap_or_default()
    ));
    let failed = n("failed_attachments");
    if failed > 0 {
        out(&format!("{failed} pictures or files were not imported."));
    }
    if field(value, "has_findings").as_bool().unwrap_or(false) {
        out(&format!(
            "Some content was not imported. See {}.",
            field(value, "report_page").as_str().unwrap_or_default()
        ));
    }
}
