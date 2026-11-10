//! `file.export_pdf { scope?, path, paper?, orientation?, include_title?, paper_lines?,
//! page_color? }`: write the page shown, or every page of the section shown, to a PDF file
//! (docs/printing.md, build_plan/05 PR 3.6).
//!
//! The `path` argument is optional in the schema so the File > Export buttons can send the
//! command without one; the front end then asks with the OS save dialog and sends it again with
//! the path. Run without a path (from the control channel), the command fails with
//! `invalid_args`. The file is written atomically, so a failed export never leaves half a PDF.

use std::path::Path;

use serde_json::json;

use super::{ids, CommandError, CommandId, CommandOutput, Map, Value};
use crate::export::{Orientation, PdfFonts, PdfOptions};
use crate::session::{PdfScope, Session};
use notecraft_canvas::PaperSize;

fn bad(reason: impl Into<String>) -> CommandError {
    bad_for(ids::FILE_EXPORT_PDF, reason)
}

/// An invalid-arguments error for command `id`.
pub(super) fn bad_for(id: CommandId, reason: impl Into<String>) -> CommandError {
    CommandError::InvalidArgs {
        id,
        reason: reason.into(),
    }
}

pub(super) fn string_arg<'a>(
    args: &'a Map<String, Value>,
    id: CommandId,
    name: &str,
) -> Result<Option<&'a str>, CommandError> {
    match args.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.as_str())),
        Some(_) => Err(bad_for(id, format!("{name} must be text"))),
    }
}

pub(super) fn bool_arg(
    args: &Map<String, Value>,
    id: CommandId,
    name: &str,
    default: bool,
) -> Result<bool, CommandError> {
    match args.get(name) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Bool(value)) => Ok(*value),
        Some(_) => Err(bad_for(id, format!("{name} must be true or false"))),
    }
}

/// The options the arguments ask for, on top of the defaults. `id` is the command named in an
/// error.
pub(super) fn options(
    id: CommandId,
    args: &Map<String, Value>,
) -> Result<PdfOptions, CommandError> {
    let mut options = PdfOptions::default();
    if let Some(paper) = string_arg(args, id, "paper")? {
        let size = PaperSize::from_id(paper)
            .ok_or_else(|| bad_for(id, "paper must be auto, letter, legal, a4, or a5"))?;
        // Auto means each page's own paper.
        options.paper = (size != PaperSize::Auto).then_some(size);
    }
    options.orientation = match string_arg(args, id, "orientation")? {
        None | Some("portrait") => Orientation::Portrait,
        Some("landscape") => Orientation::Landscape,
        Some(_) => return Err(bad_for(id, "orientation must be portrait or landscape")),
    };
    options.include_title = bool_arg(args, id, "include_title", true)?;
    options.paper_lines = bool_arg(args, id, "paper_lines", false)?;
    options.page_color = bool_arg(args, id, "page_color", false)?;
    Ok(options)
}

/// `path` with `.pdf` added when it has no extension; another extension is refused.
fn pdf_path(path: &str) -> Result<String, CommandError> {
    if path.trim().is_empty() || path.len() > 4096 || path.chars().any(char::is_control) {
        return Err(bad(
            "path must be 1 to 4096 characters with no control characters",
        ));
    }
    let file = Path::new(path);
    match file.extension().and_then(|e| e.to_str()) {
        None => Ok(format!("{path}.pdf")),
        Some(ext) if ext.eq_ignore_ascii_case("pdf") => Ok(path.to_owned()),
        Some(_) => Err(bad("the file name must end in .pdf")),
    }
}

pub(super) fn export_pdf(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let scope = match string_arg(args, ids::FILE_EXPORT_PDF, "scope")? {
        None => PdfScope::Page,
        Some(text) => {
            PdfScope::from_id(text).ok_or_else(|| bad("scope must be page or section"))?
        }
    };
    let path = string_arg(args, ids::FILE_EXPORT_PDF, "path")?.ok_or_else(|| {
        bad("path is required; the app asks with a save dialog when it is omitted")
    })?;
    let path = pdf_path(path)?;
    let options = options(ids::FILE_EXPORT_PDF, args)?;
    let target = Path::new(&path);
    let parent_ok = target
        .parent()
        .is_none_or(|parent| parent.as_os_str().is_empty() || parent.is_dir());
    if !parent_ok {
        return Err(bad(format!(
            "the folder for the PDF was not found: {path}. Choose a folder that exists."
        )));
    }
    if target.is_dir() {
        return Err(bad("that path is a folder; choose a file name"));
    }
    let job = session.pdf_job(scope).map_err(bad)?;
    let out = job
        .export(session.tags(), &PdfFonts::system(), &options)
        .map_err(|err| bad(err.to_string()))?;
    craft_atomic::atomic_write(target, &out.bytes)
        .map_err(|err| bad(format!("the PDF could not be saved: {err}")))?;
    tracing::info!(path = %path, pages = out.page_count, "exported a PDF");
    Ok(CommandOutput {
        value: json!({
            "path": path,
            "scope": scope.id(),
            "pages": job.pages.len(),
            "pdf_pages": out.page_count,
            "bytes": out.bytes.len(),
        }),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::{Registry, Value};
    use crate::session::Session;

    fn page_session(dir: &std::path::Path) -> Session {
        std::fs::create_dir_all(dir.join("Sec")).expect("section folder");
        std::fs::write(
            dir.join("Sec/One.md"),
            "# One\n\nFirst page text with a [link](https://example.com).\n",
        )
        .expect("page one");
        std::fs::write(dir.join("Sec/Two.md"), "# Two\n\nSecond page text.\n").expect("page two");
        let mut session = Session::new();
        let registry = Registry::builtin();
        registry
            .run(
                &mut session,
                "file.open_notebook",
                json!({ "path": dir.to_string_lossy() }),
            )
            .expect("open notebook");
        session
    }

    fn run(session: &mut Session, args: Value) -> Result<Value, String> {
        Registry::builtin()
            .run(session, "file.export_pdf", args)
            .map(|out| out.value)
            .map_err(|err| err.to_string())
    }

    #[test]
    fn exports_the_page_and_the_section_to_pdf_files() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let notebook = dir.path().join("nb");
        let mut session = page_session(&notebook);
        let page = dir.path().join("page");
        let out = run(
            &mut session,
            json!({ "scope": "page", "path": page.to_string_lossy() }),
        )
        .expect("page export");
        // A name with no extension gets .pdf.
        let written = dir.path().join("page.pdf");
        assert_eq!(out["path"], json!(written.to_string_lossy()));
        assert_eq!(out["pages"], json!(1));
        let bytes = std::fs::read(&written).expect("pdf file");
        assert!(bytes.starts_with(b"%PDF-"));
        let section = dir.path().join("section.pdf");
        let out = run(
            &mut session,
            json!({ "scope": "section", "path": section.to_string_lossy() }),
        )
        .expect("section export");
        assert_eq!(out["pages"], json!(2));
        let doc = lopdf::Document::load_mem(&std::fs::read(&section).expect("pdf")).expect("valid");
        let text = doc.extract_text(&[1, 2]).unwrap_or_default();
        let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(text.contains("First page text"), "{text}");
        assert!(text.contains("Second page text"), "{text}");
    }

    #[test]
    fn bad_arguments_are_refused_and_write_nothing() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let mut session = page_session(&dir.path().join("nb"));
        let out = dir.path().join("x.pdf");
        for args in [
            json!({}),
            json!({ "path": out.to_string_lossy(), "scope": "notebook" }),
            json!({ "path": dir.path().join("x.txt").to_string_lossy() }),
            json!({ "path": dir.path().join("missing/x.pdf").to_string_lossy() }),
            json!({ "path": out.to_string_lossy(), "paper": "tabloid" }),
            json!({ "path": out.to_string_lossy(), "orientation": "diagonal" }),
            json!({ "path": out.to_string_lossy(), "include_title": "yes" }),
        ] {
            assert!(run(&mut session, args.clone()).is_err(), "{args}");
        }
        assert!(!out.exists());
        // Nothing open: no page to export.
        let mut empty = Session::new();
        empty.open_notebook(notecraft_model::Notebook {
            id: "e".into(),
            name: "E".into(),
            color: 0,
            sections: Vec::new(),
        });
        assert!(run(&mut empty, json!({ "path": out.to_string_lossy() })).is_err());
    }
}
