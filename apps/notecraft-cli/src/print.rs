//! `print <page> --printer <name>`: a page to a printer through `craft-print`, as the desktop
//! app does. The engine's `file.print` builds the PDF and queues a `PrintJob`; this file hands
//! the job to `craft-print`. A printer must always be named: nothing is ever sent to the
//! default printer. `--out <file.pdf>` prints to a file instead (no printer is touched), and
//! `--list-printers` lists what `craft-print` finds.

use std::process::ExitCode;

use notecraft_engine::session::{PrintDuplex, PrintJob};
use serde_json::json;

use crate::notebook::Failure;
use crate::pagejob::{self, bad, field, run_cmd, set, LayoutOptions};
use crate::{bad_args, code, fail, out, Globals};

/// The `craft-print` job for a job the engine queued. The PDF is already cut for its paper, so
/// it is sent at its own size. This is the same mapping as `apps/notecraft/src/printing.rs`:
/// the desktop app and this binary are both L7, the engine (L5) must not depend on
/// `craft-print` (it builds for wasm32), so each binary holds these few lines.
fn craft_job(job: &PrintJob) -> craft_print::Job {
    craft_print::Job {
        printer: Some(job.printer.clone()),
        copies: job.copies.clamp(1, 999),
        collate: true,
        duplex: match job.duplex {
            PrintDuplex::PrinterDefault => None,
            PrintDuplex::Off => Some(craft_print::Duplex::Off),
            PrintDuplex::LongEdge => Some(craft_print::Duplex::LongEdge),
            PrintDuplex::ShortEdge => Some(craft_print::Duplex::ShortEdge),
        },
        scaling: craft_print::Scaling::Exact,
        grayscale: job.grayscale,
        title: format!("NoteCraft: {}", job.title),
        options: Vec::new(),
    }
}

/// `print <page> [--printer <name>] [--copies <n>] [--out <file.pdf>] [--list-printers]
/// [--scope page|section] [--duplex default|off|long|short] [--grayscale]
/// [--paper <p>] [--orientation <o>]`.
pub fn print(globals: &Globals, rest: &[String]) -> ExitCode {
    let mut page = None;
    let mut printer: Option<String> = None;
    let mut copies: Option<u64> = None;
    let mut to_file: Option<String> = None;
    let mut list = false;
    let mut scope: Option<String> = None;
    let mut duplex: Option<String> = None;
    let mut grayscale = false;
    let mut layout = LayoutOptions::default();
    let mut args = rest.iter();
    while let Some(arg) = args.next() {
        let step: Result<(), Failure> = (|| {
            match arg.as_str() {
                "--list-printers" => list = true,
                "--grayscale" => grayscale = true,
                "--printer" => printer = Some(pagejob::value_of(arg, &mut args)?.to_owned()),
                "--out" => to_file = Some(pagejob::value_of(arg, &mut args)?.to_owned()),
                "--scope" => scope = Some(pagejob::value_of(arg, &mut args)?.to_owned()),
                "--duplex" => duplex = Some(pagejob::value_of(arg, &mut args)?.to_owned()),
                "--copies" => {
                    let text = pagejob::value_of(arg, &mut args)?;
                    copies = Some(
                        text.parse::<u64>()
                            .ok()
                            .filter(|n| (1..=999).contains(n))
                            .ok_or_else(|| bad("--copies must be a whole number from 1 to 999"))?,
                    );
                }
                other if layout.take(other, &mut args)? => {}
                other if other.starts_with("--") => {
                    return Err(bad(format!("unknown option `{other}` for print")));
                }
                other => {
                    if page.replace(other).is_some() {
                        return Err(bad("print takes one <page>"));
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
    if list {
        if page.is_some() || printer.is_some() || to_file.is_some() {
            return bad_args("--list-printers takes no page, --printer, or --out");
        }
        return list_printers(globals);
    }
    let Some(page) = page else {
        return bad_args("print needs a <page> (or --list-printers)");
    };
    match (&printer, &to_file) {
        (None, None) => {
            return bad_args(
                "print needs --printer <name> (see --list-printers); it never uses the default printer. Use --out <file.pdf> to print to a file",
            )
        }
        (Some(_), Some(_)) => return bad_args("give --printer or --out, not both"),
        (Some(name), None) if name.trim().is_empty() => {
            return bad_args("--printer needs a printer name")
        }
        _ => {}
    }
    let (mut opened, title) = match pagejob::open_page(globals.notebook.as_deref(), page) {
        Ok(opened) => opened,
        Err(failure) => return fail(globals, &failure),
    };
    let mut cmd_args = layout.args();
    cmd_args.insert(
        "scope".to_owned(),
        json!(scope.as_deref().unwrap_or("page")),
    );
    if let Some(duplex) = &duplex {
        cmd_args.insert("duplex".to_owned(), json!(duplex));
    }
    if grayscale {
        cmd_args.insert("grayscale".to_owned(), json!(true));
    }
    if let Some(copies) = copies {
        cmd_args.insert("copies".to_owned(), json!(copies));
    }
    match (&printer, &to_file) {
        (Some(name), _) => cmd_args.insert("printer".to_owned(), json!(name)),
        (_, Some(path)) => cmd_args.insert("path".to_owned(), json!(path)),
        _ => None,
    };
    let value = match run_cmd(&mut opened, "file.print", cmd_args.into()) {
        Ok(value) => value,
        Err(failure) => return fail(globals, &failure),
    };
    let mut receipt = None;
    if let Some(job) = opened.session.take_print_job() {
        match craft_print::submit(&job.pdf, &craft_job(&job)) {
            Ok(done) => receipt = Some(done.to_string()),
            Err(why) => {
                return fail(
                    globals,
                    &Failure::new(
                        code::ERROR,
                        format!("printing to {} failed: {why}", job.printer),
                    ),
                )
            }
        }
    }
    if globals.json {
        let mut result = value;
        set(&mut result, "ok", json!(true));
        set(&mut result, "page", json!(title));
        set(&mut result, "receipt", json!(receipt));
        out(&result.to_string());
    } else if !globals.quiet {
        match (&printer, &to_file) {
            (Some(name), _) => out(&format!(
                "Sent {title} to {name} ({} sheets, {} copies){}.",
                field(&value, "sheets").as_u64().unwrap_or(0),
                field(&value, "copies").as_u64().unwrap_or(1),
                receipt.map(|r| format!(": {r}")).unwrap_or_default()
            )),
            (_, Some(path)) => out(&format!(
                "Printed {title} to {path} ({} sheets).",
                field(&value, "sheets").as_u64().unwrap_or(0)
            )),
            _ => {}
        }
    }
    ExitCode::SUCCESS
}

/// `print --list-printers`: one line per printer, the default marked.
fn list_printers(globals: &Globals) -> ExitCode {
    let printers = craft_print::printers();
    if globals.json {
        let list: Vec<_> = printers
            .iter()
            .map(|p| json!({ "name": p.name, "default": p.default }))
            .collect();
        out(&json!({ "ok": true, "count": list.len(), "printers": list }).to_string());
    } else if printers.is_empty() {
        if !globals.quiet {
            out("No printers found.");
        }
    } else {
        for p in &printers {
            out(&format!(
                "{}{}",
                p.name,
                if p.default { "  (default)" } else { "" }
            ));
        }
    }
    ExitCode::SUCCESS
}
