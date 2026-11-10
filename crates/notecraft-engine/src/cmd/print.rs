//! `file.print` and `file.print_preview` (docs/printing.md, build_plan/05 PR 3.7).
//!
//! `file.print { scope?, pages?, paper?, orientation?, scale?, percent?, include_title?,
//! paper_lines?, page_color?, printer?, copies?, duplex?, grayscale?, path? }` builds the PDF of
//! the page or pages with the same `export_pdf` the File > Export command uses (no layout code
//! is repeated) and then does one of two things:
//!
//! - With `path`, it writes the PDF there ("print to file"), atomically. This works on every
//!   operating system and needs no printer.
//! - With `printer`, it parks the PDF in the session's print outbox
//!   ([`Session::take_print_job`]). The engine never talks to a printer; the app takes the job
//!   and gives it to the operating system through `craft-print`.
//!
//! With neither, the command fails with `invalid_args`: the app opens the print dialog when the
//! command arrives that way, and a script must name where the job goes (nothing is ever sent to
//! the default printer by accident).
//!
//! `file.print_preview` takes the same arguments (except the destination ones) and prints
//! nothing: it reports how many pages and sheets the job would take.

use std::path::Path;

use serde_json::json;

use super::export::{bad_for, bool_arg, options, string_arg};
use super::{ids, CommandError, CommandId, CommandOutput, Map, Value};
use crate::export::{Fit, PdfFonts, PdfOptions};
use crate::session::{parse_page_range, PdfJob, PdfScope, PrintDuplex, PrintJob, Session};

/// Most copies one job may ask for.
pub const MAX_COPIES: u32 = 999;

/// Scope, page range, and PDF options out of the arguments.
fn read_job(
    session: &Session,
    id: CommandId,
    args: &Map<String, Value>,
) -> Result<(PdfJob, PdfOptions), CommandError> {
    let scope = match string_arg(args, id, "scope")? {
        None => PdfScope::Page,
        Some(text) => {
            PdfScope::from_id(text).ok_or_else(|| bad_for(id, "scope must be page or section"))?
        }
    };
    let mut options = options(id, args)?;
    options.fit = match string_arg(args, id, "scale")? {
        None | Some("fit") => Fit::Width,
        Some("actual") => Fit::Actual,
        Some("percent") => {
            let percent = args
                .get("percent")
                .and_then(Value::as_f64)
                .filter(|p| p.is_finite() && (10.0..=400.0).contains(p))
                .ok_or_else(|| bad_for(id, "percent must be a number from 10 to 400"))?;
            Fit::Percent(percent as f32)
        }
        Some(_) => return Err(bad_for(id, "scale must be fit, actual, or percent")),
    };
    let range = string_arg(args, id, "pages")?;
    let picked = match (scope, range) {
        (PdfScope::Section, Some(text)) if !text.trim().is_empty() => Some(
            parse_page_range(text, session.section_page_count()).map_err(|why| bad_for(id, why))?,
        ),
        _ => None,
    };
    let job = session
        .pdf_job_pages(scope, picked.as_deref())
        .map_err(|why| bad_for(id, why))?;
    Ok((job, options))
}

/// The job's PDF, or an invalid-arguments error with the writer's reason.
fn make_pdf(
    session: &Session,
    id: CommandId,
    job: &PdfJob,
    options: &PdfOptions,
) -> Result<crate::export::PdfOutput, CommandError> {
    job.export(session.tags(), &PdfFonts::system(), options)
        .map_err(|err| bad_for(id, err.to_string()))
}

pub(super) fn print(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::FILE_PRINT;
    let printer = string_arg(args, id, "printer")?.filter(|p| !p.trim().is_empty());
    let path = string_arg(args, id, "path")?.filter(|p| !p.trim().is_empty());
    if printer.is_none() && path.is_none() {
        return Err(bad_for(
            id,
            "name a printer or a path; the app opens the print dialog when both are omitted",
        ));
    }
    if printer.is_some() && path.is_some() {
        return Err(bad_for(id, "give a printer or a path, not both"));
    }
    let copies = match args.get("copies") {
        None | Some(Value::Null) => 1,
        Some(value) => value
            .as_u64()
            .filter(|n| (1..=u64::from(MAX_COPIES)).contains(n))
            .ok_or_else(|| bad_for(id, "copies must be a whole number from 1 to 999"))?
            as u32,
    };
    let duplex = match string_arg(args, id, "duplex")? {
        None => PrintDuplex::PrinterDefault,
        Some(text) => PrintDuplex::from_id(text)
            .ok_or_else(|| bad_for(id, "duplex must be default, off, long, or short"))?,
    };
    let grayscale = bool_arg(args, id, "grayscale", false)?;
    let (job, options) = read_job(session, id, args)?;
    if let Some(path) = path {
        validate_target(id, path)?;
    }
    let out = make_pdf(session, id, &job, &options)?;
    let pages = job.pages.len();
    let sheets = out.page_count;
    if let Some(path) = path {
        craft_atomic::atomic_write(Path::new(path), &out.bytes)
            .map_err(|err| bad_for(id, format!("the PDF could not be saved: {err}")))?;
        tracing::info!(path = %path, sheets, "printed to a file");
        return Ok(CommandOutput {
            value: json!({
                "destination": "file",
                "path": path,
                "pages": pages,
                "sheets": sheets,
                "bytes": out.bytes.len(),
            }),
        });
    }
    let printer = printer.unwrap_or_default().to_owned();
    let bytes = out.bytes.len();
    session.queue_print(PrintJob {
        pdf: out.bytes,
        title: job.title.clone(),
        printer: printer.clone(),
        copies,
        duplex,
        grayscale,
        pages,
        sheets,
    });
    tracing::info!(printer = %printer, sheets, copies, "queued a print job");
    Ok(CommandOutput {
        value: json!({
            "destination": "printer",
            "printer": printer,
            "copies": copies,
            "pages": pages,
            "sheets": sheets,
            "bytes": bytes,
        }),
    })
}

/// A print-to-file path: a `.pdf` file name in a folder that exists.
fn validate_target(id: CommandId, path: &str) -> Result<(), CommandError> {
    if path.len() > 4096 || path.chars().any(char::is_control) {
        return Err(bad_for(
            id,
            "path must be 1 to 4096 characters with no control characters",
        ));
    }
    let target = Path::new(path);
    let ext_ok = target
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    if !ext_ok {
        return Err(bad_for(id, "the file name must end in .pdf"));
    }
    if target.is_dir() {
        return Err(bad_for(id, "that path is a folder; choose a file name"));
    }
    let parent_ok = target
        .parent()
        .is_none_or(|parent| parent.as_os_str().is_empty() || parent.is_dir());
    if !parent_ok {
        return Err(bad_for(
            id,
            format!("the folder for the PDF was not found: {path}. Choose a folder that exists."),
        ));
    }
    Ok(())
}

pub(super) fn print_preview(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::FILE_PRINT_PREVIEW;
    let (job, options) = read_job(session, id, args)?;
    let out = make_pdf(session, id, &job, &options)?;
    Ok(CommandOutput {
        value: json!({
            "pages": job.pages.len(),
            "sheets": out.page_count,
        }),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::{Registry, Value};
    use crate::session::{PrintDuplex, Session};

    fn page_session(dir: &std::path::Path) -> Session {
        std::fs::create_dir_all(dir.join("Sec")).expect("section folder");
        for (name, text) in [
            ("A", "# One\n\nFirst page text.\n"),
            ("B", "# Two\n\nSecond page text.\n"),
            ("C", "# Three\n\nThird page text.\n"),
        ] {
            std::fs::write(dir.join(format!("Sec/{name}.md")), text).expect("page");
        }
        let mut session = Session::new();
        Registry::builtin()
            .run(
                &mut session,
                "file.open_notebook",
                json!({ "path": dir.to_string_lossy() }),
            )
            .expect("open notebook");
        session
    }

    fn run(session: &mut Session, id: &str, args: Value) -> Result<Value, String> {
        Registry::builtin()
            .run(session, id, args)
            .map(|out| out.value)
            .map_err(|err| err.to_string())
    }

    fn pdf_text(bytes: &[u8], pages: &[u32]) -> String {
        let doc = lopdf::Document::load_mem(bytes).expect("valid pdf");
        let text = doc.extract_text(pages).unwrap_or_default();
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn print_to_file_writes_the_pdf_and_queues_nothing() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let mut session = page_session(&dir.path().join("nb"));
        let out = dir.path().join("printed.pdf");
        let value = run(
            &mut session,
            "file.print",
            json!({ "scope": "section", "path": out.to_string_lossy() }),
        )
        .expect("print to file");
        assert_eq!(value["destination"], json!("file"));
        assert_eq!(value["pages"], json!(3));
        let bytes = std::fs::read(&out).expect("pdf file");
        assert!(bytes.starts_with(b"%PDF-"));
        let text = pdf_text(&bytes, &[1, 2, 3]);
        assert!(text.contains("First page text"), "{text}");
        assert!(text.contains("Third page text"), "{text}");
        assert!(!session.has_print_job());
    }

    #[test]
    fn a_page_range_prints_only_those_pages() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let mut session = page_session(&dir.path().join("nb"));
        let out = dir.path().join("range.pdf");
        let value = run(
            &mut session,
            "file.print",
            json!({ "scope": "section", "pages": "1, 3", "path": out.to_string_lossy() }),
        )
        .expect("print a range");
        assert_eq!(value["pages"], json!(2));
        let text = pdf_text(&std::fs::read(&out).expect("pdf"), &[1, 2]);
        assert!(text.contains("First page text"), "{text}");
        assert!(text.contains("Third page text"), "{text}");
        assert!(!text.contains("Second page text"), "{text}");
    }

    #[test]
    fn a_printer_job_is_queued_for_the_app_with_its_settings() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let mut session = page_session(&dir.path().join("nb"));
        let value = run(
            &mut session,
            "file.print",
            json!({
                "printer": "Office",
                "copies": 3,
                "duplex": "long",
                "grayscale": true,
                "orientation": "landscape",
                "paper": "a4",
                "scale": "percent",
                "percent": 80,
            }),
        )
        .expect("queue the job");
        assert_eq!(value["destination"], json!("printer"));
        assert_eq!(value["copies"], json!(3));
        assert!(session.has_print_job());
        let job = session.take_print_job().expect("a job");
        assert!(!session.has_print_job());
        assert_eq!(job.printer, "Office");
        assert_eq!(job.copies, 3);
        assert_eq!(job.duplex, PrintDuplex::LongEdge);
        assert!(job.grayscale);
        assert_eq!(job.pages, 1);
        assert!(job.pdf.starts_with(b"%PDF-"));
        // A4 landscape is 841.89 by 595.28 points.
        let doc = lopdf::Document::load_mem(&job.pdf).expect("valid pdf");
        let page_id = *doc.get_pages().values().next().expect("a page");
        let media = doc
            .get_object(page_id)
            .and_then(|o| o.as_dict())
            .and_then(|d| d.get(b"MediaBox"))
            .and_then(|m| m.as_array())
            .expect("media box");
        let width = media.get(2).and_then(|n| n.as_float().ok()).unwrap_or(0.0);
        assert!((width - 841.89).abs() < 0.5, "{width}");
    }

    #[test]
    fn bad_arguments_are_refused_and_queue_nothing() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let mut session = page_session(&dir.path().join("nb"));
        let out = dir.path().join("x.pdf");
        let out = out.to_string_lossy().into_owned();
        for args in [
            // No destination: only the app's dialog may choose one.
            json!({}),
            json!({ "printer": "" }),
            json!({ "printer": "A", "path": out }),
            json!({ "printer": "A", "copies": 0 }),
            json!({ "printer": "A", "copies": 1000 }),
            json!({ "printer": "A", "copies": "two" }),
            json!({ "printer": "A", "duplex": "sideways" }),
            json!({ "printer": "A", "grayscale": "yes" }),
            json!({ "printer": "A", "scale": "huge" }),
            json!({ "printer": "A", "scale": "percent" }),
            json!({ "printer": "A", "scale": "percent", "percent": 5 }),
            json!({ "printer": "A", "scope": "notebook" }),
            json!({ "printer": "A", "scope": "section", "pages": "9" }),
            json!({ "printer": "A", "scope": "section", "pages": "3-1" }),
            json!({ "printer": "A", "scope": "section", "pages": "x" }),
            json!({ "path": dir.path().join("x.txt").to_string_lossy() }),
            json!({ "path": dir.path().join("missing/x.pdf").to_string_lossy() }),
            json!({ "path": dir.path().to_string_lossy() }),
            json!({ "printer": "A", "orientation": "diagonal" }),
        ] {
            assert!(
                run(&mut session, "file.print", args.clone()).is_err(),
                "{args}"
            );
        }
        assert!(!session.has_print_job());
        assert!(!std::path::Path::new(&out).exists());
    }

    #[test]
    fn print_preview_counts_pages_and_sheets_and_prints_nothing() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let mut session = page_session(&dir.path().join("nb"));
        let value = run(
            &mut session,
            "file.print_preview",
            json!({ "scope": "section", "pages": "2-" }),
        )
        .expect("preview");
        assert_eq!(value["pages"], json!(2));
        assert_eq!(value["sheets"], json!(2));
        assert!(!session.has_print_job());
        assert!(run(
            &mut session,
            "file.print_preview",
            json!({ "pages": "x", "scope": "section" })
        )
        .is_err());
    }

    #[test]
    fn page_ranges_parse_leniently_and_within_bounds() {
        use crate::session::parse_page_range;
        assert_eq!(parse_page_range("1-3, 5", 5), Ok(vec![0, 1, 2, 4]));
        assert_eq!(parse_page_range(" 2 ", 3), Ok(vec![1]));
        assert_eq!(parse_page_range("-2", 4), Ok(vec![0, 1]));
        assert_eq!(parse_page_range("3-", 4), Ok(vec![2, 3]));
        assert_eq!(parse_page_range("2,2,1-2", 4), Ok(vec![0, 1]));
        assert_eq!(parse_page_range("1,,2", 4), Ok(vec![0, 1]));
        for bad in [
            "",
            " , ",
            "0",
            "5",
            "2-1",
            "a",
            "1-b",
            "1--2",
            &"9".repeat(300),
        ] {
            assert!(parse_page_range(bad, 4).is_err(), "{bad:?}");
        }
        assert!(parse_page_range("1", 0).is_err());
    }
}
