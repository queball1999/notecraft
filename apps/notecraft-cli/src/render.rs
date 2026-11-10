//! `render <page> --format pdf|html|png`: one page to a PDF, HTML, or PNG file.
//!
//! PDF and HTML run the same `file.export_pdf` and `file.export_html` commands as the File tab.
//! The desktop app paints with wgpu and has no headless painter, so PNG is the first page of
//! that same PDF drawn by the `hayro` rasterizer the engine already uses for File Printout.

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use notecraft_engine::cmd::pdf_options_from_args;
use notecraft_engine::export::{HtmlOptions, PdfFonts, PdfOptions};
use notecraft_engine::printout::rasterize_pdf;
use notecraft_engine::session::PdfScope;
use serde_json::json;

use crate::notebook::Failure;
use crate::pagejob::{self, bad, command_failure, field, run_cmd, LayoutOptions, Opened};
use crate::{bad_args, code, fail, out, Globals};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Pdf,
    Html,
    Png,
}

impl Format {
    fn name(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Html => "html",
            Self::Png => "png",
        }
    }
}

/// `render <page> --format pdf|html|png [--out <file>] [--paper <p>] [--orientation <o>]`.
pub fn render(globals: &Globals, rest: &[String]) -> ExitCode {
    let mut page = None;
    let mut format = None;
    let mut target: Option<String> = None;
    let mut layout = LayoutOptions::default();
    let mut args = rest.iter();
    while let Some(arg) = args.next() {
        let step: Result<(), Failure> = (|| {
            match arg.as_str() {
                "--format" => {
                    format = Some(match pagejob::value_of(arg, &mut args)? {
                        "pdf" => Format::Pdf,
                        "html" => Format::Html,
                        "png" => Format::Png,
                        other => {
                            return Err(bad(format!(
                                "--format must be pdf, html, or png, not `{other}`"
                            )))
                        }
                    });
                }
                "--out" => target = Some(pagejob::value_of(arg, &mut args)?.to_owned()),
                other if layout.take(other, &mut args)? => {}
                other if other.starts_with("--") => {
                    return Err(bad(format!("unknown option `{other}` for render")));
                }
                other => {
                    if page.replace(other).is_some() {
                        return Err(bad("render takes one <page>"));
                    }
                }
            }
            Ok(())
        })();
        if let Err(failure) = step {
            return usage_or_fail(globals, &failure);
        }
    }
    let Some(page) = page else {
        return bad_args("render needs a <page>");
    };
    let Some(format) = format else {
        return bad_args("render needs --format pdf, html, or png");
    };
    if target.is_none() && format != Format::Html {
        return bad_args(&format!(
            "--format {} needs --out <file>: only html can print to stdout",
            format.name()
        ));
    }
    if format == Format::Html && (layout.paper.is_some() || layout.orientation.is_some()) {
        return bad_args("--paper and --orientation apply to pdf and png, not html");
    }
    let (mut opened, title) = match pagejob::open_page(globals.notebook.as_deref(), page) {
        Ok(opened) => opened,
        Err(failure) => return fail(globals, &failure),
    };
    match render_page(&mut opened, format, target.as_deref(), &layout) {
        Ok(rendered) => {
            report(globals, format, &title, &rendered);
            ExitCode::SUCCESS
        }
        Err(failure) => fail(globals, &failure),
    }
}

/// A usage mistake (exit 2) prints the help; any other failure prints as an error.
fn usage_or_fail(globals: &Globals, failure: &Failure) -> ExitCode {
    if failure.code == code::BAD_ARGS {
        bad_args(&failure.message)
    } else {
        fail(globals, failure)
    }
}

struct Rendered {
    path: Option<String>,
    bytes: usize,
    /// The HTML, when it goes to stdout.
    html: Option<String>,
    /// Pages of the PDF (png: pages the PDF had; only the first is drawn).
    pdf_pages: Option<u64>,
    note: Option<String>,
}

fn render_page(
    opened: &mut Opened,
    format: Format,
    target: Option<&str>,
    layout: &LayoutOptions,
) -> Result<Rendered, Failure> {
    match (format, target) {
        (Format::Pdf, Some(path)) => {
            let mut args = layout.args();
            args.insert("scope".to_owned(), json!("page"));
            args.insert("path".to_owned(), json!(path));
            let value = run_cmd(opened, "file.export_pdf", args.into())?;
            Ok(Rendered {
                path: field(&value, "path").as_str().map(str::to_owned),
                bytes: field(&value, "bytes").as_u64().unwrap_or(0) as usize,
                html: None,
                pdf_pages: field(&value, "pdf_pages").as_u64(),
                note: None,
            })
        }
        (Format::Html, Some(path)) => {
            let value = run_cmd(
                opened,
                "file.export_html",
                json!({ "scope": "page", "path": path }),
            )?;
            Ok(Rendered {
                path: field(&value, "path").as_str().map(str::to_owned),
                bytes: field(&value, "bytes").as_u64().unwrap_or(0) as usize,
                html: None,
                pdf_pages: None,
                note: None,
            })
        }
        (Format::Html, None) => {
            let job = opened
                .session
                .pdf_job(PdfScope::Page)
                .map_err(|why| Failure::new(code::ERROR, why))?;
            let html = job
                .export_html(opened.session.tags(), &HtmlOptions::default())
                .map_err(|e| Failure::new(code::ERROR, e.to_string()))?;
            Ok(Rendered {
                path: None,
                bytes: html.html.len(),
                html: Some(html.html),
                pdf_pages: None,
                note: None,
            })
        }
        (Format::Png, Some(path)) => render_png(opened, path, layout),
        // Checked before this is called.
        (_, None) => Err(bad("--out is required")),
    }
}

/// The PDF of the page shown, as `file.export_pdf` would write it (also used by the MCP
/// `render_canvas` tool, which returns the bytes instead of a file).
pub fn page_pdf(opened: &Opened, options: &PdfOptions) -> Result<Vec<u8>, Failure> {
    let job = opened
        .session
        .pdf_job(PdfScope::Page)
        .map_err(|why| Failure::new(code::ERROR, why))?;
    let pdf = job
        .export(opened.session.tags(), &PdfFonts::system(), options)
        .map_err(|e| Failure::new(code::ERROR, e.to_string()))?;
    Ok(pdf.bytes)
}

/// The first page of a PDF drawn to PNG bytes, and how many pages the PDF has.
pub fn first_page_png(pdf: &[u8]) -> Result<(Vec<u8>, usize), Failure> {
    let printout = rasterize_pdf(pdf).map_err(|why| Failure::new(code::ERROR, why))?;
    let total = printout.total_pages;
    let first = printout
        .pages
        .into_iter()
        .next()
        .ok_or_else(|| Failure::new(code::ERROR, "the page drew no picture"))?;
    Ok((first.png, total))
}

/// The first page of the page's PDF, drawn to a PNG.
fn render_png(
    opened: &mut Opened,
    path: &str,
    layout: &LayoutOptions,
) -> Result<Rendered, Failure> {
    let options = pdf_options_from_args(&layout.args()).map_err(|e| command_failure(&e))?;
    let target = Path::new(path);
    if path.trim().is_empty() || path.chars().any(char::is_control) {
        return Err(bad("--out must be a file name with no control characters"));
    }
    if target.is_dir() {
        return Err(bad("--out is a folder; give a file name ending in .png"));
    }
    if !target
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("png"))
    {
        return Err(bad("--out must end in .png for --format png"));
    }
    let parent_ok = target
        .parent()
        .is_none_or(|p| p.as_os_str().is_empty() || p.is_dir());
    if !parent_ok {
        return Err(Failure::new(
            code::NOT_FOUND,
            format!("the folder for {path} was not found"),
        ));
    }
    let pdf = page_pdf(opened, &options)?;
    let (png, total_pages) = first_page_png(&pdf)?;
    craft_atomic::atomic_write(target, &png)
        .map_err(|e| Failure::new(code::ERROR, format!("cannot write {path}: {e}")))?;
    let note = (total_pages > 1)
        .then(|| format!("the page takes {total_pages} PDF pages; only the first is in the PNG"));
    Ok(Rendered {
        path: Some(path.to_owned()),
        bytes: png.len(),
        html: None,
        pdf_pages: Some(total_pages as u64),
        note,
    })
}

fn report(globals: &Globals, format: Format, title: &str, rendered: &Rendered) {
    if let (Some(html), false) = (&rendered.html, globals.json) {
        // The HTML is the output, so it is printed even with --quiet.
        let _ = std::io::stdout().write_all(html.as_bytes());
        return;
    }
    if globals.json {
        out(&json!({
            "ok": true,
            "format": format.name(),
            "page": title,
            "path": rendered.path,
            "bytes": rendered.bytes,
            "pdf_pages": rendered.pdf_pages,
            "html": rendered.html,
            "note": rendered.note,
        })
        .to_string());
        return;
    }
    if let Some(note) = &rendered.note {
        if !globals.quiet {
            crate::err(&format!("notecraft-cli: {note}"));
        }
    }
    if !globals.quiet {
        out(&format!(
            "Wrote {} ({} bytes) from {title}.",
            rendered.path.as_deref().unwrap_or("-"),
            rendered.bytes
        ));
    }
}
