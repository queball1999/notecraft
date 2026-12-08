//! `export <notebook> --format zip|html|pdf|markdown`: a whole notebook, or one section, to
//! files.
//!
//! The zip is `file.export_zip` (the engine's `zip_notebook`); HTML and PDF run the same
//! `file.export_html` and `file.export_pdf` commands as the File tab with the section scope,
//! once per section, so no rendering code is repeated here. Markdown is `file.export_markdown`
//! for a page, a section, or the notebook (docs/onenote-write.md section 26).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{json, Value};

use crate::notebook::{self, Failure, Notebook};
use crate::pagejob::{
    self, bad, field, file_stem, open_notebook_page, run_cmd, set, LayoutOptions,
};
use crate::{bad_args, code, fail, out, Globals};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Zip,
    Html,
    Pdf,
    OneSection,
    OnePackage,
    OneNotebook,
    Markdown,
}

impl Format {
    fn name(self) -> &'static str {
        match self {
            Self::Zip => "zip",
            Self::Html => "html",
            Self::Pdf => "pdf",
            Self::OneSection => "onenote-section",
            Self::OnePackage => "onenote-package",
            Self::OneNotebook => "onenote-notebook",
            Self::Markdown => "markdown",
        }
    }

    fn is_onenote(self) -> bool {
        matches!(
            self,
            Self::OneSection | Self::OnePackage | Self::OneNotebook
        )
    }
}

/// `export-onenote [<folder>] [--format ...] [--out <path>]`: `export` with a OneNote package
/// as the default format.
pub fn export_onenote(globals: &Globals, rest: &[String]) -> ExitCode {
    let mut args: Vec<String> = Vec::new();
    if !rest.iter().any(|a| a == "--format") {
        args.push("--format".to_owned());
        args.push("onenote-package".to_owned());
    }
    args.extend(rest.iter().cloned());
    export(globals, &args)
}

/// `export [<notebook folder>] --format zip|html|pdf [--section <path>] [--out <path>]`.
pub fn export(globals: &Globals, rest: &[String]) -> ExitCode {
    let mut folder = None;
    let mut format = None;
    let mut section: Option<String> = None;
    let mut page: Option<String> = None;
    let mut target: Option<String> = None;
    let mut report_file: Option<String> = None;
    let mut layout = LayoutOptions::default();
    let mut args = rest.iter();
    while let Some(arg) = args.next() {
        let step: Result<(), Failure> = (|| {
            match arg.as_str() {
                "--format" => {
                    format = Some(match pagejob::value_of(arg, &mut args)? {
                        "zip" => Format::Zip,
                        "html" => Format::Html,
                        "pdf" => Format::Pdf,
                        "onenote-section" => Format::OneSection,
                        "onenote-package" => Format::OnePackage,
                        "onenote-notebook" => Format::OneNotebook,
                        "markdown" => Format::Markdown,
                        other => {
                            return Err(bad(format!(
                                "--format must be zip, html, pdf, markdown, onenote-section, onenote-package, or onenote-notebook, not `{other}`"
                            )))
                        }
                    });
                }
                "--section" => section = Some(pagejob::value_of(arg, &mut args)?.to_owned()),
                "--page" => page = Some(pagejob::value_of(arg, &mut args)?.to_owned()),
                "--out" => target = Some(pagejob::value_of(arg, &mut args)?.to_owned()),
                "--report" => {
                    report_file = Some(pagejob::value_of(arg, &mut args)?.to_owned());
                }
                other if layout.take(other, &mut args)? => {}
                other if other.starts_with("--") => {
                    return Err(bad(format!("unknown option `{other}` for export")));
                }
                other => {
                    if folder.replace(other).is_some() {
                        return Err(bad("export takes at most one notebook folder"));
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
    let Some(format) = format else {
        return bad_args(
            "export needs --format zip, html, pdf, markdown, onenote-section, onenote-package, or onenote-notebook",
        );
    };
    if page.is_some() && format != Format::Markdown {
        return bad_args("--page applies to markdown only");
    }
    if page.is_some() && section.is_some() {
        return bad_args("--page and --section cannot be used together");
    }
    if matches!(
        format,
        Format::Zip | Format::OnePackage | Format::OneNotebook
    ) && section.is_some()
    {
        return bad_args("--section applies to html, pdf, and onenote-section only");
    }
    if report_file.is_some() && !(format == Format::Markdown || format.is_onenote()) {
        return bad_args("--report applies to markdown and the onenote formats only");
    }
    if format != Format::Pdf && (layout.paper.is_some() || layout.orientation.is_some()) {
        return bad_args("--paper and --orientation apply to pdf only");
    }
    let explicit = match notebook::folder_arg(globals.notebook.as_deref(), folder) {
        Ok(explicit) => explicit,
        Err(failure) => return fail(globals, &failure),
    };
    let notebook = match notebook::open(explicit.as_deref()) {
        Ok(notebook) => notebook,
        Err(failure) => return fail(globals, &failure),
    };
    match run(
        &notebook,
        format,
        Request {
            section: section.as_deref(),
            page: page.as_deref(),
            target: target.as_deref(),
            report: report_file.as_deref(),
        },
        &layout,
    ) {
        Ok(report) => {
            print_report(globals, format, &notebook, &report);
            ExitCode::SUCCESS
        }
        Err(failure) => fail(globals, &failure),
    }
}

/// What one export wrote.
struct Report {
    /// The folder or file named by the user, or the default.
    target: String,
    files: Vec<Value>,
    skipped: Vec<String>,
}

/// What the command line asked to export.
struct Request<'a> {
    section: Option<&'a str>,
    page: Option<&'a str>,
    target: Option<&'a str>,
    /// `--report <file>`: the report is also written to this text file (always, even when
    /// nothing was left out), and the result names it in `report_path`.
    report: Option<&'a str>,
}

/// `file.export_markdown` for a page (`--page`), a section (`--section`), or the notebook.
fn run_markdown(notebook: &Notebook, request: &Request<'_>) -> Result<Report, Failure> {
    let name = file_stem(&notebook.tree.name);
    let mut opened = pagejob::fresh(notebook);
    let (scope, default, extra) = if let Some(query) = request.page {
        let pages = notebook.pages();
        let found = crate::notebook::resolve(&pages, query)?;
        (
            "page",
            format!("{}.md", file_stem(found.stem())),
            ("page", json!(found.id)),
        )
    } else if let Some(section) = request.section {
        let rel = section.trim().trim_matches('/').replace('\\', "/");
        if !notebook.tree.sections().iter().any(|s| s.rel_path == rel) {
            return Err(Failure::new(
                code::NOT_FOUND,
                format!("no section `{rel}` in the notebook"),
            ));
        }
        (
            "section",
            format!("{}-markdown", file_stem(&rel.replace('/', " - "))),
            ("section", json!(rel)),
        )
    } else {
        (
            "notebook",
            format!("{name}-markdown"),
            ("scope", json!("notebook")),
        )
    };
    let path = request.target.map_or(default, str::to_owned);
    let mut args = json!({ "scope": scope, "path": path });
    set(&mut args, extra.0, extra.1);
    if let Some(report) = request.report {
        set(&mut args, "report", json!(report));
    }
    let value = run_cmd(&mut opened, "file.export_markdown", args)?;
    // A page with attachments is a folder named like the file; say where it really went.
    let wrote = field(&value, "path").as_str().unwrap_or(&path).to_owned();
    Ok(Report {
        target: wrote,
        files: vec![value],
        skipped: Vec::new(),
    })
}

fn run(
    notebook: &Notebook,
    format: Format,
    request: Request<'_>,
    layout: &LayoutOptions,
) -> Result<Report, Failure> {
    let Request {
        section,
        target,
        report,
        ..
    } = request;
    if format == Format::Markdown {
        return run_markdown(notebook, &request);
    }
    let name = file_stem(&notebook.tree.name);
    if format.is_onenote() {
        let (id, default) = match format {
            Format::OneSection => ("file.export_onenote_section", format!("{name}.one")),
            Format::OnePackage => ("file.export_onenote_package", format!("{name}.onepkg")),
            _ => ("file.export_onenote_notebook", format!("{name}-onenote")),
        };
        let path = target.map_or(default, str::to_owned);
        let mut opened = pagejob::fresh(notebook);
        let mut args = json!({ "path": path });
        if let Some(section) = section {
            set(&mut args, "section", json!(section));
        }
        if let Some(report) = report {
            set(&mut args, "report", json!(report));
        }
        let value = run_cmd(&mut opened, id, args)?;
        return Ok(Report {
            target: path,
            files: vec![value],
            skipped: Vec::new(),
        });
    }
    if format == Format::Zip {
        let path = target.map_or_else(|| format!("{name}.zip"), str::to_owned);
        let first = notebook.pages().first().map(|p| p.id.clone());
        // A notebook with no pages still zips: any session on it will do.
        let mut opened = match first {
            Some(id) => open_notebook_page(notebook, &id)?,
            None => pagejob::fresh(notebook),
        };
        let value = run_cmd(&mut opened, "file.export_zip", json!({ "path": path }))?;
        return Ok(Report {
            target: path,
            files: vec![value],
            skipped: Vec::new(),
        });
    }
    let ext = format.name();
    // Sections with pages, in notebook order; --section picks one.
    let mut chosen: Vec<(String, String)> = Vec::new();
    let mut skipped = Vec::new();
    let wanted = section.map(|s| s.trim().trim_matches('/').replace('\\', "/"));
    for sec in notebook.tree.sections() {
        if let Some(wanted) = &wanted {
            if sec.rel_path != *wanted {
                continue;
            }
        }
        match sec.pages.first() {
            Some(page) => chosen.push((
                sec.rel_path.clone(),
                format!("{}/{}", notebook.tree.id, page.rel_path),
            )),
            None => skipped.push(format!("{} (no pages)", sec.rel_path)),
        }
    }
    if let Some(wanted) = &wanted {
        if chosen.is_empty() && skipped.is_empty() {
            return Err(Failure::new(
                code::NOT_FOUND,
                format!("no section `{wanted}` in the notebook"),
            ));
        }
        if chosen.is_empty() {
            return Err(Failure::new(
                code::ERROR,
                format!("section `{wanted}` has no pages to export"),
            ));
        }
    }
    if chosen.is_empty() {
        return Err(Failure::new(
            code::ERROR,
            "the notebook has no pages to export",
        ));
    }
    let single = wanted.is_some();
    let dir = if single {
        None
    } else {
        let dir = PathBuf::from(target.map_or_else(|| format!("{name}-{ext}"), str::to_owned));
        if dir.is_file() {
            return Err(bad(
                "--out is a file; a whole-notebook export needs a folder",
            ));
        }
        std::fs::create_dir_all(&dir).map_err(|e| {
            Failure::new(code::ERROR, format!("cannot create {}: {e}", dir.display()))
        })?;
        Some(dir)
    };
    let mut files = Vec::new();
    for (rel_path, page_id) in &chosen {
        let path: String = match &dir {
            Some(dir) => dir
                .join(format!(
                    "{}.{ext}",
                    file_stem(&rel_path.replace('/', " - "))
                ))
                .to_string_lossy()
                .into_owned(),
            None => target.map_or_else(
                || format!("{}.{ext}", file_stem(&rel_path.replace('/', " - "))),
                str::to_owned,
            ),
        };
        let mut opened = open_notebook_page(notebook, page_id)?;
        let value = if format == Format::Pdf {
            let mut args = layout.args();
            args.insert("scope".to_owned(), json!("section"));
            args.insert("path".to_owned(), json!(path));
            run_cmd(&mut opened, "file.export_pdf", args.into())?
        } else {
            run_cmd(
                &mut opened,
                "file.export_html",
                json!({ "scope": "section", "path": path }),
            )?
        };
        let mut entry = value;
        set(&mut entry, "section", json!(rel_path));
        files.push(entry);
    }
    Ok(Report {
        target: dir.as_deref().map_or_else(
            || {
                files
                    .first()
                    .and_then(|f| field(f, "path").as_str())
                    .unwrap_or_default()
                    .to_owned()
            },
            |d| d.to_string_lossy().into_owned(),
        ),
        files,
        skipped,
    })
}

fn print_report(globals: &Globals, format: Format, notebook: &Notebook, report: &Report) {
    if globals.json {
        out(&json!({
            "ok": true,
            "format": format.name(),
            "notebook": notebook.tree.name,
            "target": report.target,
            "count": report.files.len(),
            "files": report.files,
            "skipped": report.skipped,
        })
        .to_string());
        return;
    }
    if globals.quiet {
        return;
    }
    for skipped in &report.skipped {
        crate::err(&format!("notecraft-cli: skipped section {skipped}"));
    }
    if format == Format::Markdown {
        let value = report.files.first().unwrap_or(&Value::Null);
        out(&format!(
            "Wrote {} ({} sections, {} pages).",
            report.target,
            field(value, "sections").as_u64().unwrap_or(0),
            field(value, "pages").as_u64().unwrap_or(0)
        ));
        let lines: Vec<&str> = field(value, "report")
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        if lines.is_empty() {
            out("Nothing was left out.");
        } else {
            out("Markdown has no form for everything on these pages:");
            for line in lines {
                out(&format!("  {line}"));
            }
        }
        return;
    }
    if format.is_onenote() {
        let value = report.files.first().unwrap_or(&Value::Null);
        out(&format!(
            "Wrote {} ({} sections, {} pages).",
            report.target,
            field(value, "sections").as_u64().unwrap_or(0),
            field(value, "pages").as_u64().unwrap_or(0)
        ));
        let lines: Vec<&str> = field(value, "report")
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        if lines.is_empty() {
            out("Nothing was left out.");
        } else {
            out("OneNote cannot hold everything on these pages:");
            for line in lines {
                out(&format!("  {line}"));
            }
        }
        return;
    }
    if format == Format::Zip {
        let value = report.files.first().unwrap_or(&Value::Null);
        out(&format!(
            "Wrote {} ({} files, {} bytes).",
            report.target,
            field(value, "files").as_u64().unwrap_or(0),
            field(value, "zip_bytes").as_u64().unwrap_or(0)
        ));
    } else if Path::new(&report.target).is_dir() {
        out(&format!(
            "Wrote {} {} files to {}.",
            report.files.len(),
            format.name(),
            report.target
        ));
    } else {
        out(&format!("Wrote {}.", report.target));
    }
}
