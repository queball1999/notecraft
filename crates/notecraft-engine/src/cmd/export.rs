//! `file.export_pdf { scope?, path, paper?, orientation?, include_title?, paper_lines?,
//! page_color? }`: write the page shown, or every page of the section shown, to a PDF file
//! (docs/printing.md, build_plan/05 PR 3.6).
//!
//! `file.export_html { scope?, path, include_title?, page_style? }` writes the same pages to one
//! self-contained HTML file, and `file.export_zip { path }` zips the notebook folder without its
//! search index (build_plan/05 PR 3.8).
//!
//! The `path` argument is optional in the schema so the File > Export buttons can send the
//! command without one; the front end then asks with the OS save dialog and sends it again with
//! the path. Run without a path (from the control channel), the command fails with
//! `invalid_args`. The file is written atomically, so a failed export never leaves half a PDF.

use std::path::Path;

use serde_json::json;

use super::{ids, CommandError, CommandId, CommandOutput, Map, Value};
use crate::export::{zip_notebook, HtmlOptions, Orientation, PdfFonts, PdfOptions};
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

fn invalid(id: CommandId, reason: impl Into<String>) -> CommandError {
    bad_for(id, reason)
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

fn string_arg_of<'a>(
    id: CommandId,
    args: &'a Map<String, Value>,
    name: &str,
) -> Result<Option<&'a str>, CommandError> {
    string_arg(args, id, name)
}

fn bool_arg_of(
    id: CommandId,
    args: &Map<String, Value>,
    name: &str,
    default: bool,
) -> Result<bool, CommandError> {
    bool_arg(args, id, name, default)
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

/// The PDF options a `file.export_pdf` argument map asks for (`paper`, `orientation`,
/// `include_title`, `paper_lines`, `page_color`), for callers that need the PDF bytes without
/// writing a file (the CLI's PNG render).
pub fn pdf_options_from_args(args: &Map<String, Value>) -> Result<PdfOptions, CommandError> {
    options(ids::FILE_EXPORT_PDF, args)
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
            "files_embedded": out.files_embedded,
            "files_left_out": out.files_left_out,
        }),
    })
}

/// The target path of an export: 1 to 4096 characters with no control characters, a folder
/// that exists, not a folder itself, and one of `extensions` (the first is added when the name
/// has none).
pub(super) fn target_path(
    id: CommandId,
    path: &str,
    extensions: &[&str],
    what: &str,
) -> Result<String, CommandError> {
    if path.trim().is_empty() || path.len() > 4096 || path.chars().any(char::is_control) {
        return Err(invalid(
            id,
            "path must be 1 to 4096 characters with no control characters",
        ));
    }
    let file = Path::new(path);
    let path = match file.extension().and_then(|e| e.to_str()) {
        None => format!("{path}.{}", extensions.first().copied().unwrap_or("out")),
        Some(ext) if extensions.iter().any(|e| ext.eq_ignore_ascii_case(e)) => path.to_owned(),
        Some(_) => {
            return Err(invalid(
                id,
                format!("the file name must end in .{}", extensions.join(" or .")),
            ))
        }
    };
    let target = Path::new(&path);
    let parent_ok = target
        .parent()
        .is_none_or(|parent| parent.as_os_str().is_empty() || parent.is_dir());
    if !parent_ok {
        return Err(invalid(
            id,
            format!(
                "the folder for the {what} was not found: {path}. Choose a folder that exists."
            ),
        ));
    }
    if target.is_dir() {
        return Err(invalid(id, "that path is a folder; choose a file name"));
    }
    Ok(path)
}

fn scope_of(id: CommandId, args: &Map<String, Value>) -> Result<PdfScope, CommandError> {
    match string_arg_of(id, args, "scope")? {
        None => Ok(PdfScope::Page),
        Some(text) => {
            PdfScope::from_id(text).ok_or_else(|| invalid(id, "scope must be page or section"))
        }
    }
}

/// `file.export_html { scope?, path, include_title?, page_style? }`: write the page shown, or
/// every page of the section shown, to one self-contained HTML file. Returns `{ path, scope,
/// pages, bytes, max_bytes, pictures_left_out, files_embedded, files_left_out, truncated }`.
pub(super) fn export_html(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::FILE_EXPORT_HTML;
    let scope = scope_of(id, args)?;
    let path = string_arg_of(id, args, "path")?.ok_or_else(|| {
        invalid(
            id,
            "path is required; the app asks with a save dialog when it is omitted",
        )
    })?;
    let path = target_path(id, path, &["html", "htm"], "HTML file")?;
    let options = HtmlOptions {
        include_title: bool_arg_of(id, args, "include_title", true)?,
        page_style: bool_arg_of(id, args, "page_style", true)?,
        ..HtmlOptions::default()
    };
    let job = session.pdf_job(scope).map_err(|why| invalid(id, why))?;
    let out = job
        .export_html(session.tags(), &options)
        .map_err(|err| invalid(id, err.to_string()))?;
    craft_atomic::atomic_write(Path::new(&path), out.html.as_bytes())
        .map_err(|err| invalid(id, format!("the HTML file could not be saved: {err}")))?;
    tracing::info!(path = %path, pages = out.pages, "exported an HTML file");
    Ok(CommandOutput {
        value: json!({
            "path": path,
            "scope": scope.id(),
            "pages": out.pages,
            "bytes": out.html.len(),
            "max_bytes": options.max_bytes,
            "pictures_left_out": out.pictures_left_out,
            "files_embedded": out.files_embedded,
            "files_left_out": out.files_left_out,
            "truncated": out.truncated,
        }),
    })
}

/// `file.export_zip { path }`: zip the notebook shown, as its folder is on disk, minus the
/// search index. Returns `{ path, files, folders, bytes, zip_bytes, skipped }`.
pub(super) fn export_zip(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::FILE_EXPORT_ZIP;
    let path = string_arg_of(id, args, "path")?.ok_or_else(|| {
        invalid(
            id,
            "path is required; the app asks with a save dialog when it is omitted",
        )
    })?;
    let path = target_path(id, path, &["zip"], "zip file")?;
    let notebook = session
        .current_notebook()
        .map(|nb| nb.id.clone())
        .ok_or_else(|| invalid(id, "There is no notebook open."))?;
    let root = session
        .notebook_root(&notebook)
        .map(Path::to_path_buf)
        .ok_or_else(|| invalid(id, "This notebook has no folder on disk to zip."))?;
    let report =
        zip_notebook(&root, Path::new(&path)).map_err(|err| invalid(id, err.to_string()))?;
    tracing::info!(path = %path, files = report.files, "exported a notebook zip");
    Ok(CommandOutput {
        value: json!({
            "path": path,
            "files": report.files,
            "folders": report.folders,
            "bytes": report.bytes,
            "zip_bytes": report.zip_bytes,
            "skipped": report.skipped,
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
    fn file_attachments_travel_inside_the_pdf_and_the_html_file() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let notebook = dir.path().join("nb");
        std::fs::create_dir_all(notebook.join("Sec/attachments")).expect("folders");
        std::fs::write(
            notebook.join("Sec/Files.md"),
            "# Files\n\n[data.csv](attachments/data.csv)\n\n[gone.csv](attachments/gone.csv)\n",
        )
        .expect("page");
        std::fs::write(notebook.join("Sec/attachments/data.csv"), b"a,b\n1,2\n").expect("file");
        let mut session = Session::new();
        Registry::builtin()
            .run(
                &mut session,
                "file.open_notebook",
                json!({ "path": notebook.to_string_lossy() }),
            )
            .expect("open");
        let pdf = dir.path().join("files.pdf");
        let out = run(&mut session, json!({ "path": pdf.to_string_lossy() })).expect("pdf");
        assert_eq!(out["files_embedded"], json!(1));
        assert_eq!(out["files_left_out"], json!(1));
        let doc = lopdf::Document::load_mem(&std::fs::read(&pdf).expect("pdf")).expect("valid");
        let has_file = doc.objects.values().any(|o| {
            matches!(o, lopdf::Object::Stream(s)
                if s.dict.get(b"Type").and_then(lopdf::Object::as_name).is_ok_and(|n| n == b"EmbeddedFile")
                    && s.decompressed_content().is_ok_and(|c| c == b"a,b\n1,2\n"))
        });
        assert!(has_file, "the csv is inside the PDF");
        let html_path = dir.path().join("files.html");
        let out = run_id(
            &mut session,
            "file.export_html",
            json!({ "path": html_path.to_string_lossy() }),
        )
        .expect("html");
        assert_eq!(out["files_embedded"], json!(1));
        assert_eq!(out["files_left_out"], json!(1));
        let html = std::fs::read_to_string(&html_path).expect("html");
        // "a,b\n1,2\n" in base64.
        assert!(
            html.contains("download=\"data.csv\" href=\"data:text/csv;base64,YSxiCjEsMgo=\""),
            "{html}"
        );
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

    fn run_id(session: &mut Session, id: &str, args: Value) -> Result<Value, String> {
        Registry::builtin()
            .run(session, id, args)
            .map(|out| out.value)
            .map_err(|err| err.to_string())
    }

    #[test]
    fn exports_the_page_and_the_section_to_html_files() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let mut session = page_session(&dir.path().join("nb"));
        let page = dir.path().join("page");
        let out = run_id(
            &mut session,
            "file.export_html",
            json!({ "scope": "page", "path": page.to_string_lossy() }),
        )
        .expect("page export");
        // A name with no extension gets .html.
        let written = dir.path().join("page.html");
        assert_eq!(out["path"], json!(written.to_string_lossy()));
        assert_eq!(out["pages"], json!(1));
        assert_eq!(out["truncated"], json!(false));
        let html = std::fs::read_to_string(&written).expect("html file");
        assert!(html.starts_with("<!doctype html>"));
        assert!(html.contains("First page text with a"));
        assert!(html.contains("<a href=\"https://example.com\""));
        assert_eq!(out["bytes"], json!(html.len()));
        let section = dir.path().join("section.html");
        let out = run_id(
            &mut session,
            "file.export_html",
            json!({ "scope": "section", "path": section.to_string_lossy(), "include_title": false }),
        )
        .expect("section export");
        assert_eq!(out["pages"], json!(2));
        let html = std::fs::read_to_string(&section).expect("html");
        assert!(html.contains("Second page text."));
        assert!(html.contains("id=\"page-2\""));
        assert!(!html.contains("<header class=\"title\">"));
    }

    #[test]
    fn html_export_refuses_bad_arguments_and_writes_nothing() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let mut session = page_session(&dir.path().join("nb"));
        let out = dir.path().join("x.html");
        for args in [
            json!({}),
            json!({ "path": out.to_string_lossy(), "scope": "notebook" }),
            json!({ "path": dir.path().join("x.txt").to_string_lossy() }),
            json!({ "path": dir.path().join("missing/x.html").to_string_lossy() }),
            json!({ "path": out.to_string_lossy(), "page_style": "yes" }),
        ] {
            assert!(
                run_id(&mut session, "file.export_html", args.clone()).is_err(),
                "{args}"
            );
        }
        assert!(!out.exists());
    }

    #[test]
    fn exports_the_notebook_as_a_zip_without_the_index() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let notebook = dir.path().join("nb");
        let mut session = page_session(&notebook);
        std::fs::create_dir_all(notebook.join(".notecraft")).expect("dir");
        std::fs::write(notebook.join(".notecraft/index.sqlite"), b"index").expect("index");
        std::fs::write(notebook.join(".notecraft/index.sqlite-wal"), b"wal").expect("wal");
        let target = dir.path().join("backup");
        let out = run_id(
            &mut session,
            "file.export_zip",
            json!({ "path": target.to_string_lossy() }),
        )
        .expect("zip export");
        let written = dir.path().join("backup.zip");
        assert_eq!(out["path"], json!(written.to_string_lossy()));
        let archive =
            zip::ZipArchive::new(std::fs::File::open(&written).expect("file")).expect("zip");
        let names: Vec<String> = archive
            .file_names()
            .filter_map(|n| n.ok().map(|n| n.into_owned()))
            .collect();
        assert!(names.contains(&"nb/Sec/One.md".to_owned()), "{names:?}");
        assert!(names.contains(&"nb/Sec/Two.md".to_owned()));
        assert!(
            names.iter().all(|n| !n.contains("index.sqlite")),
            "{names:?}"
        );
        assert_eq!(out["skipped"], json!([]));
        // Bad arguments write nothing.
        for args in [
            json!({}),
            json!({ "path": dir.path().join("x.rar").to_string_lossy() }),
            json!({ "path": dir.path().join("missing/x.zip").to_string_lossy() }),
        ] {
            assert!(
                run_id(&mut session, "file.export_zip", args.clone()).is_err(),
                "{args}"
            );
        }
        let mut empty = Session::new();
        assert!(run_id(
            &mut empty,
            "file.export_zip",
            json!({ "path": dir.path().join("e.zip").to_string_lossy() })
        )
        .is_err());
    }
}
