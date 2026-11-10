//! Runs the built `notecraft-cli` binary for `render`, `export`, and `print` (PR 3.14) on small
//! temp notebooks. Printing is tested to a file and by listing only: no real printer is used.
// Test code: clippy only exempts #[test] functions, not their helpers.
#![allow(clippy::unwrap_used)]

use std::io::Read;
use std::path::Path;
use std::process::{Command, Output};

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_notecraft-cli"))
        .args(args)
        .output()
        .unwrap()
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn json(output: &Output) -> serde_json::Value {
    serde_json::from_str(&stdout(output)).unwrap()
}

fn code(output: &Output) -> i32 {
    output.status.code().unwrap()
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn notebook() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "Work/Kayak.md",
        "# Kayak trip\n\nPacking list for the kayak trip.\n",
    );
    write(root, "Work/Notes.md", "# Notes\n\nSecond work page text.\n");
    write(root, "Home/Garden.md", "# Garden\n\nShed storage ideas.\n");
    dir
}

fn path(dir: &tempfile::TempDir) -> String {
    dir.path().to_str().unwrap().to_owned()
}

fn out_path(dir: &tempfile::TempDir, name: &str) -> String {
    dir.path().join(name).to_str().unwrap().to_owned()
}

fn pdf_text(file: &Path) -> String {
    let doc = lopdf::Document::load_mem(&std::fs::read(file).unwrap()).unwrap();
    let pages: Vec<u32> = doc.get_pages().keys().copied().collect();
    let text = doc.extract_text(&pages).unwrap_or_default();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn render_pdf_writes_a_readable_pdf_of_the_page() {
    let nb = notebook();
    let scratch = tempfile::tempdir().unwrap();
    let file = out_path(&scratch, "kayak.pdf");
    let output = cli(&[
        "--notebook",
        &path(&nb),
        "render",
        "Work/Kayak",
        "--format",
        "pdf",
        "--out",
        &file,
        "--paper",
        "a4",
        "--json",
    ]);
    assert_eq!(code(&output), 0, "{}", stderr(&output));
    let value = json(&output);
    assert_eq!(value["ok"], true);
    assert_eq!(value["format"], "pdf");
    assert_eq!(value["path"], file.as_str());
    assert!(value["bytes"].as_u64().unwrap() > 100);
    let text = pdf_text(Path::new(&file));
    assert!(text.contains("Packing list"), "{text}");
    assert!(!text.contains("Second work page"), "{text}");
}

#[test]
fn render_html_prints_to_stdout_or_writes_a_file() {
    let nb = notebook();
    let output = cli(&[
        "--notebook",
        &path(&nb),
        "render",
        "Garden",
        "--format",
        "html",
    ]);
    assert_eq!(code(&output), 0, "{}", stderr(&output));
    let html = stdout(&output);
    assert!(html.contains("<html"), "{html}");
    assert!(html.contains("Shed storage ideas"), "{html}");
    assert!(html.trim_end().ends_with("</html>"), "{html}");

    let scratch = tempfile::tempdir().unwrap();
    let file = out_path(&scratch, "garden.html");
    let output = cli(&[
        "--notebook",
        &path(&nb),
        "render",
        "Garden",
        "--format",
        "html",
        "--out",
        &file,
        "--json",
    ]);
    assert_eq!(code(&output), 0, "{}", stderr(&output));
    assert_eq!(json(&output)["path"], file.as_str());
    assert!(std::fs::read_to_string(&file)
        .unwrap()
        .contains("Shed storage ideas"));

    let output = cli(&[
        "--notebook",
        &path(&nb),
        "render",
        "Garden",
        "--format",
        "html",
        "--json",
    ]);
    let value = json(&output);
    assert_eq!(value["ok"], true);
    assert!(value["html"].as_str().unwrap().contains("<html"));
}

#[test]
fn render_png_decodes_and_says_it_is_the_first_pdf_page() {
    let nb = notebook();
    let scratch = tempfile::tempdir().unwrap();
    let file = out_path(&scratch, "page.png");
    let output = cli(&[
        "--notebook",
        &path(&nb),
        "render",
        "Work/Notes.md",
        "--format",
        "png",
        "--out",
        &file,
        "--json",
    ]);
    assert_eq!(code(&output), 0, "{}", stderr(&output));
    let value = json(&output);
    assert_eq!(value["format"], "png");
    let mut bytes = Vec::new();
    std::fs::File::open(&file)
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    assert!(bytes.starts_with(&[0x89, b'P', b'N', b'G']));
    let image = image::load_from_memory(&bytes).unwrap().to_rgba8();
    assert!(image.width() > 200 && image.height() > 200);
    // The page has black text on white: not a blank picture.
    assert!(image.pixels().any(|p| p.0[0] < 100), "no dark pixels");
    assert!(image.pixels().any(|p| p.0[0] > 240), "no white pixels");
}

#[test]
fn render_takes_a_page_file_path_with_no_notebook_option() {
    let nb = notebook();
    let scratch = tempfile::tempdir().unwrap();
    let file = out_path(&scratch, "by-file.pdf");
    let page = nb.path().join("Work/Notes.md");
    let output = cli(&[
        "render",
        page.to_str().unwrap(),
        "--format",
        "pdf",
        "--out",
        &file,
    ]);
    assert_eq!(code(&output), 0, "{}", stderr(&output));
    assert!(pdf_text(Path::new(&file)).contains("Second work page"));
}

#[test]
fn render_errors_have_exit_codes_and_json_shapes() {
    let nb = notebook();
    let root = path(&nb);
    let scratch = tempfile::tempdir().unwrap();
    let file = out_path(&scratch, "x.pdf");
    // Bad arguments: exit 2.
    for args in [
        vec!["render"],
        vec!["render", "Garden"],
        vec!["render", "Garden", "--format", "gif", "--out", &file],
        // pdf and png need --out; only html prints to stdout.
        vec!["render", "Garden", "--format", "pdf"],
        vec!["render", "Garden", "--format", "png"],
        vec!["render", "Garden", "--format", "html", "--paper", "a4"],
        vec!["render", "Garden", "--bogus"],
        vec!["render", "Garden", "Notes", "--format", "html"],
    ] {
        let mut full = vec!["--notebook", root.as_str()];
        full.extend(args.iter().copied());
        assert_eq!(code(&cli(&full)), 2, "{args:?}");
    }
    // A bad paper is the engine's invalid-arguments error, still exit 2.
    let output = cli(&[
        "--notebook",
        &root,
        "render",
        "Garden",
        "--format",
        "pdf",
        "--out",
        &file,
        "--paper",
        "tabloid",
    ]);
    assert_eq!(code(&output), 2);
    assert!(!Path::new(&file).exists());
    // Missing page: exit 3, with the JSON error shape.
    let output = cli(&[
        "--notebook",
        &root,
        "render",
        "Nope",
        "--format",
        "html",
        "--json",
    ]);
    assert_eq!(code(&output), 3);
    let value = json(&output);
    assert_eq!(value["ok"], false);
    assert_eq!(value["error"], "not_found");
    // A wrong extension for png is refused before anything is written.
    let output = cli(&[
        "--notebook",
        &root,
        "render",
        "Garden",
        "--format",
        "png",
        "--out",
        &file,
    ]);
    assert_eq!(code(&output), 2);
    assert!(!Path::new(&file).exists());
    // Missing notebook folder: exit 3.
    let output = cli(&[
        "--notebook",
        "/no/such/notebook",
        "render",
        "Garden",
        "--format",
        "html",
    ]);
    assert_eq!(code(&output), 3);
}

#[test]
fn export_zip_holds_the_notebook_without_the_index() {
    let nb = notebook();
    let scratch = tempfile::tempdir().unwrap();
    let file = out_path(&scratch, "nb.zip");
    let output = cli(&[
        "export",
        &path(&nb),
        "--format",
        "zip",
        "--out",
        &file,
        "--json",
    ]);
    assert_eq!(code(&output), 0, "{}", stderr(&output));
    let value = json(&output);
    assert_eq!(value["ok"], true);
    assert_eq!(value["format"], "zip");
    assert_eq!(value["count"], 1);
    assert_eq!(value["files"][0]["files"], 3);
    let bytes = std::fs::read(&file).unwrap();
    assert!(bytes.starts_with(b"PK"));
    let archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let names: Vec<String> = archive
        .file_names()
        .map(|n| n.unwrap().into_owned())
        .collect();
    assert!(
        names.iter().any(|n| n.ends_with("Work/Kayak.md")),
        "{names:?}"
    );
    assert!(
        names.iter().any(|n| n.ends_with("Home/Garden.md")),
        "{names:?}"
    );
}

#[test]
fn export_html_and_pdf_make_one_file_per_section() {
    let nb = notebook();
    let scratch = tempfile::tempdir().unwrap();
    for (format, ext) in [("html", "html"), ("pdf", "pdf")] {
        let dir = out_path(&scratch, &format!("out-{format}"));
        let output = cli(&[
            "export",
            "--notebook",
            &path(&nb),
            "--format",
            format,
            "--out",
            &dir,
            "--json",
        ]);
        assert_eq!(code(&output), 0, "{}", stderr(&output));
        let value = json(&output);
        assert_eq!(value["count"], 2, "{value}");
        let work = Path::new(&dir).join(format!("Work.{ext}"));
        let home = Path::new(&dir).join(format!("Home.{ext}"));
        assert!(work.is_file() && home.is_file(), "{value}");
        if format == "pdf" {
            let text = pdf_text(&work);
            assert!(text.contains("Packing list"), "{text}");
            assert!(text.contains("Second work page"), "{text}");
            assert!(!text.contains("Shed storage"), "{text}");
        } else {
            let html = std::fs::read_to_string(&work).unwrap();
            assert!(html.contains("<html"), "{html}");
            assert!(html.contains("Packing list"), "{html}");
            assert!(html.contains("Second work page"), "{html}");
        }
    }
}

#[test]
fn export_one_section_with_section_writes_a_single_file() {
    let nb = notebook();
    let scratch = tempfile::tempdir().unwrap();
    let file = out_path(&scratch, "home.pdf");
    let output = cli(&[
        "--notebook",
        &path(&nb),
        "export",
        "--format",
        "pdf",
        "--section",
        "Home",
        "--out",
        &file,
    ]);
    assert_eq!(code(&output), 0, "{}", stderr(&output));
    let text = pdf_text(Path::new(&file));
    assert!(text.contains("Shed storage"), "{text}");
    assert!(!text.contains("Packing list"), "{text}");
}

#[test]
fn export_errors_have_exit_codes() {
    let nb = notebook();
    let root = path(&nb);
    let scratch = tempfile::tempdir().unwrap();
    let file = out_path(&scratch, "x.zip");
    assert_eq!(code(&cli(&["export", &root])), 2);
    assert_eq!(code(&cli(&["export", &root, "--format", "docx"])), 2);
    assert_eq!(
        code(&cli(&[
            "export",
            &root,
            "--format",
            "zip",
            "--section",
            "Work"
        ])),
        2
    );
    assert_eq!(
        code(&cli(&[
            "export", &root, "--format", "html", "--paper", "a4"
        ])),
        2
    );
    // Two notebook folders.
    assert_eq!(
        code(&cli(&[
            "--notebook",
            &root,
            "export",
            &root,
            "--format",
            "zip"
        ])),
        2
    );
    let output = cli(&[
        "export",
        &root,
        "--format",
        "html",
        "--section",
        "Missing",
        "--out",
        &file,
        "--json",
    ]);
    assert_eq!(code(&output), 3);
    assert_eq!(json(&output)["error"], "not_found");
    let output = cli(&["export", "/no/such/notebook", "--format", "zip", "--json"]);
    assert_eq!(code(&output), 3);
    assert!(!Path::new(&file).exists());
}

#[test]
fn print_to_file_writes_the_pdf_and_never_needs_a_printer() {
    let nb = notebook();
    let scratch = tempfile::tempdir().unwrap();
    let file = out_path(&scratch, "printed.pdf");
    let output = cli(&[
        "--notebook",
        &path(&nb),
        "print",
        "Work/Kayak",
        "--out",
        &file,
        "--json",
    ]);
    assert_eq!(code(&output), 0, "{}", stderr(&output));
    let value = json(&output);
    assert_eq!(value["ok"], true);
    assert_eq!(value["destination"], "file");
    assert_eq!(value["sheets"], 1);
    assert!(pdf_text(Path::new(&file)).contains("Packing list"));
}

#[test]
fn print_without_a_printer_is_refused_and_the_default_printer_is_never_used() {
    let nb = notebook();
    let root = path(&nb);
    let output = cli(&["--notebook", &root, "print", "Garden"]);
    assert_eq!(code(&output), 2);
    assert!(stderr(&output).contains("--printer"), "{}", stderr(&output));
    for args in [
        vec!["print", "Garden", "--printer", ""],
        vec!["print", "Garden", "--printer", "A", "--copies", "0"],
        vec!["print", "Garden", "--printer", "A", "--copies", "1000"],
        vec!["print", "Garden", "--printer", "A", "--copies", "two"],
        vec!["print", "Garden", "--printer", "A", "--out", "x.pdf"],
        vec!["print", "--printer", "A"],
        vec!["print", "--list-printers", "Garden"],
        vec!["print", "Garden", "--printer", "A", "--duplex", "sideways"],
    ] {
        let mut full = vec!["--notebook", root.as_str()];
        full.extend(args.iter().copied());
        assert_eq!(code(&cli(&full)), 2, "{args:?}");
    }
}

#[test]
fn print_lists_printers_in_text_and_json() {
    let output = cli(&["print", "--list-printers", "--json"]);
    assert_eq!(code(&output), 0, "{}", stderr(&output));
    let value = json(&output);
    assert_eq!(value["ok"], true);
    let printers = value["printers"].as_array().unwrap();
    assert_eq!(value["count"].as_u64().unwrap() as usize, printers.len());
    assert!(printers.iter().filter(|p| p["default"] == true).count() <= 1);
    assert_eq!(code(&cli(&["print", "--list-printers"])), 0);
}

#[test]
fn help_lists_the_new_subcommands() {
    let output = cli(&["render", "--help"]);
    assert_eq!(code(&output), 0);
    let help = stdout(&output);
    for word in [
        "render <page>",
        "export [<folder>]",
        "print <page>",
        "--list-printers",
    ] {
        assert!(help.contains(word), "{word}");
    }
}
