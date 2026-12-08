#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! The thirteenth hand check (docs/onenote-write.md section 24): page links, section links, a
//! link to a page that does not exist, and file attachments, written by a notebook conversion
//! and by an edit in a session. The plain test writes the files and checks each with the strict
//! check. The ignored test writes them for the maintainer: `NOTECRAFT_WRITER_OUT=<folder> cargo
//! test -p notecraft-engine --test onenote_write_out13 -- --ignored`. Everything is synthetic.

use std::fs;
use std::path::Path;

use notecraft_engine::cmd::Registry;
use notecraft_engine::session::Session;
use notecraft_onenote::error::ReadOptions;
use notecraft_onenote::write::emit::write_section;
use notecraft_onenote::write::strict;
use notecraft_onenote::write::WriteOptions;
use notecraft_onenote::{read_section, NoFiles};
use notecraft_onenote_export::{export_section, ExportPage, ExportReport, ExportSection, NoMedia};
use notecraft_storage::meta::override_data_dir;
use serde_json::{json, Value};

fn run(session: &mut Session, id: &str, args: Value) -> Result<Value, String> {
    Registry::builtin()
        .run(session, id, args)
        .map(|o| o.value)
        .map_err(|e| e.to_string())
}

fn open(dir: &Path) -> Session {
    let mut session = Session::new();
    run(
        &mut session,
        "file.open_notebook",
        json!({ "path": dir.to_string_lossy() }),
    )
    .unwrap();
    session
}

fn put(dir: &Path, rel: &str, bytes: &[u8]) {
    let p = dir.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}

/// A tiny PDF that opens as a blank page.
const PDF: &[u8] = b"%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 100]>>endobj\ntrailer<</Root 1 0 R/Size 4>>\n%%EOF\n";

fn convert(dir: &Path) -> Session {
    let mut session = open(dir);
    run(
        &mut session,
        "notebook.convert",
        json!({ "to": "onenote", "yes": true }),
    )
    .unwrap();
    open(dir)
}

fn page_id(session: &Session, title: &str) -> String {
    session.notebooks()[0]
        .all_sections()
        .into_iter()
        .flat_map(|s| s.pages.iter())
        .find(|p| p.title == title)
        .map(|p| p.id.clone())
        .unwrap_or_else(|| panic!("no page {title}"))
}

fn show(session: &mut Session, id: &str) {
    session.select_page_by_id(id);
    session.load_current_page();
}

/// Add `text` at the end of the page text, before the canvas block.
fn append(session: &mut Session, title: &str, text: &str) {
    let id = page_id(session, title);
    show(session, &id);
    let now = session.page_text(&id).unwrap().to_owned();
    let at = now.find("```notecraft-canvas").unwrap_or(now.len());
    assert!(session.edit_page_text(&id, at, 0, text, false));
}

fn save(session: &mut Session) {
    for (_, outcome) in session.save_dirty() {
        assert!(
            matches!(outcome, notecraft_engine::session::SaveOutcome::Saved),
            "{outcome:?}"
        );
    }
}

/// The GUID of the section file `file` of notebook folder `dir`, in braces.
fn section_guid(dir: &Path, file: &str) -> String {
    let bytes = fs::read(dir.join(file)).unwrap();
    let tree = read_section(&bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    format!("{{{}}}", tree.guid.trim_matches(['{', '}']).to_uppercase())
}

/// The notebook of two sections the links are tried in.
fn links_notebook(dir: &Path) {
    put(
        dir,
        "B13 Alpha/Target.md",
        b"# Target\n\nThis is the page the links go to. Come back with the link at the bottom.\n\n[[B13 Beta/Other]]\n",
    );
    put(
        dir,
        "B13 Alpha/Same section.md",
        b"# Same section\n\nPlain link: [[Target]]\n\nPiped link: [[Target|go to the target page]]\n\nWith the section: [[B13 Alpha/Target]]\n",
    );
    put(
        dir,
        "B13 Alpha/Cross section.md",
        b"# Cross section\n\nTo the other section: [[B13 Beta/Other]]\n\nPiped: [[B13 Beta/Other|the page in Beta]]\n",
    );
    put(
        dir,
        "B13 Alpha/Section link.md",
        b"# Section link\n\nThe link below is a link to a section.\n",
    );
    put(
        dir,
        "B13 Alpha/Missing link.md",
        b"# Missing link\n\nA link to a page that does not exist: [[No such page]]\n\nWith text: [[No such page|shown text]]\n",
    );
    put(
        dir,
        "B13 Beta/Other.md",
        b"# Other\n\nA page of the second section. Link back: [[B13 Alpha/Target]]\n",
    );
}

/// The notebook with the files.
fn files_notebook(dir: &Path) {
    put(
        dir,
        "B13 Files/Attached.md",
        b"# Attached\n\nOpen each file: double click it in OneNote.\n\n[budget.pdf](attachments/ab12cd-budget.pdf)\n\n[notes.txt](attachments/ef34ab-notes.txt)\n",
    );
    put(dir, "B13 Files/attachments/ab12cd-budget.pdf", PDF);
    put(
        dir,
        "B13 Files/attachments/ef34ab-notes.txt",
        b"These are the notes the text file holds.\nSecond line.\n",
    );
    put(
        dir,
        "B13 Files/Outside.md",
        b"# Outside\n\nLinks that are not files of the notebook: [a file on a drive](C:/Users/someone/missing.txt) and [a site](https://example.com).\n",
    );
}

/// A section of one page with a link to itself and to a page that is not there.
fn missing_section() -> ExportSection {
    ExportSection {
        guid: None,
        name: "B13 Missing".into(),
        scope: String::new(),
        color: Some((0x4A, 0x90, 0xD9)),
        pages: vec![ExportPage {
            title: "B13 Missing".into(),
            level: 0,
            created: Some(1_760_000_000),
            modified: Some(1_760_003_600),
            source: "A link to nothing: [[Not a page]]\n\nWith text: [[Not a page|shown text]]\n"
                .into(),
            ..ExportPage::default()
        }],
        tags: None,
    }
}

fn control_section() -> ExportSection {
    let mut s = missing_section();
    s.name = "B13 Control".into();
    s.pages[0].title = "B13 Control".into();
    s.pages[0].source = "This is one line of plain text.\n".into();
    s
}

fn single(section: &ExportSection) -> Vec<u8> {
    let mut rep = ExportReport::default();
    let tree = export_section(section, &NoMedia, &mut rep);
    let w = write_section(&tree, &WriteOptions::default()).unwrap();
    let p = strict::check(&w.bytes);
    assert!(p.is_empty(), "{p:#?}");
    w.bytes
}

/// Copy the files OneNote opens of a converted notebook folder.
fn copy_notebook(from: &Path, to: &Path) -> usize {
    fs::create_dir_all(to).unwrap();
    let mut n = 0;
    for e in fs::read_dir(from).unwrap().filter_map(Result::ok) {
        let name = e.file_name().to_string_lossy().into_owned();
        let keep = name.ends_with(".one") || name.ends_with(".onetoc2");
        if keep && e.path().is_file() {
            let bytes = fs::read(e.path()).unwrap();
            if name.ends_with(".one") {
                let p = strict::check(&bytes);
                assert!(p.is_empty(), "{name}: {p:#?}");
            }
            fs::write(to.join(&name), bytes).unwrap();
            n += 1;
        }
    }
    n
}

const FILES: &[(&str, &str)] = &[
    (
        "B13-L1-links/",
        "A notebook folder with two sections (B13 Alpha, B13 Beta). Open the .onetoc2 or either .one. In B13 Alpha, click each link: 'Same section' (plain, piped, with the section name) must go to the page Target; 'Cross section' must go to the page Other in B13 Beta; Other has a link back to Target. 'Section link' has a link to the section B13 Beta: does it open that section? Say, for each click, whether it jumped, or showed an error, or asked something. Does Target show a link to Other at the bottom?",
    ),
    (
        "B13-L2-missing.one",
        "One page with two links to a page that does not exist. They are kept as the typed text [[Not a page]] and [[Not a page|shown text]] (plain text, not links). Is that what you see?",
    ),
    (
        "B13-A1-files/",
        "A notebook folder with one section (B13 Files). The page Attached has two files: budget.pdf and notes.txt. Each must show as an attachment icon with its name. Double click each: does it open (in the PDF reader, in Notepad)? Does the content match (the text file says 'These are the notes the text file holds.')? The page Outside has a link to a file path on a drive (it does not exist) and a web link: both should be ordinary links.",
    ),
    (
        "B13-C1-control.one",
        "A plain line. If it opens, the files above that fail are about their content.",
    ),
];

fn checklist() -> String {
    let mut s = String::from(
        "Batch 13: page links, section links, missing links, and file attachments (docs/onenote-write.md section 24).\n\
Open each item in OneNote (desktop). For each, say: opens or not, and what you see.\n\n",
    );
    for (i, (name, want)) in FILES.iter().enumerate() {
        s.push_str(&format!("{}. {name}\n   Expected: {want}\n\n", i + 1));
    }
    s.push_str(
        "Also say: does the address of a link show anything when you hover it, or in Edit Link (right click, Edit Link)? Copy it if it does (it helps to know whether a relative link with no notebook address is accepted).\n",
    );
    s
}

fn write_batch13(dir: &Path) -> Vec<String> {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir).unwrap();
    let mut names = Vec::new();

    let src = tmp.path().join("links");
    links_notebook(&src);
    let mut session = convert(&src);
    let beta = section_guid(&src, "B13 Beta.one");
    append(
        &mut session,
        "Section link",
        &format!("\n[Open the section B13 Beta](onenote:B13%20Beta.one#section-id={beta}&end)\n"),
    );
    save(&mut session);
    drop(session);
    let n = copy_notebook(&src, &dir.join("B13-L1-links"));
    assert!(n >= 3, "{n}");
    names.push("B13-L1-links/".to_owned());

    fs::write(dir.join("B13-L2-missing.one"), single(&missing_section())).unwrap();
    names.push("B13-L2-missing.one".to_owned());

    let src = tmp.path().join("files");
    files_notebook(&src);
    let mut session = convert(&src);
    // A file picked with the insert command is an attachment too.
    let extra = tmp.path().join("picked.txt");
    fs::write(&extra, b"A file picked with Insert File.\n").unwrap();
    let id = page_id(&session, "Attached");
    show(&mut session, &id);
    session
        .insert_attachment(&extra, notecraft_engine::session::AttachKind::File)
        .unwrap();
    save(&mut session);
    drop(session);
    let n = copy_notebook(&src, &dir.join("B13-A1-files"));
    assert!(n >= 2, "{n}");
    names.push("B13-A1-files/".to_owned());

    fs::write(dir.join("B13-C1-control.one"), single(&control_section())).unwrap();
    names.push("B13-C1-control.one".to_owned());

    fs::write(dir.join("CHECKLIST.txt"), checklist()).unwrap();
    names
}

#[test]
#[ignore = "writes files for the maintainer's hand check; set NOTECRAFT_WRITER_OUT"]
fn write_batch13_for_the_maintainer() {
    let Ok(dir) = std::env::var("NOTECRAFT_WRITER_OUT") else {
        return;
    };
    let names = write_batch13(Path::new(&dir));
    eprintln!("batch 13: {} items: {names:?}", names.len());
}

#[test]
fn every_file_of_batch13_is_strict_and_reads_back() {
    let dir = std::env::temp_dir().join(format!("nc-batch13-{}", std::process::id()));
    let names = write_batch13(&dir);
    assert_eq!(names.len(), FILES.len());
    let mut ones = 0;
    let mut dirs: Vec<std::path::PathBuf> = vec![dir.clone()];
    dirs.push(dir.join("B13-L1-links"));
    dirs.push(dir.join("B13-A1-files"));
    for d in dirs {
        for e in fs::read_dir(&d).unwrap().filter_map(Result::ok) {
            if e.path().extension().is_some_and(|x| x == "one") {
                let bytes = fs::read(e.path()).unwrap();
                read_section(&bytes, &NoFiles, &ReadOptions::default()).unwrap();
                ones += 1;
            }
        }
    }
    assert!(ones >= 6, "{ones}");
    // The links page has real page links and the section link.
    let bytes = fs::read(dir.join("B13-L1-links/B13 Alpha.one")).unwrap();
    let tree = read_section(&bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    let all = format!("{:?}", tree.pages);
    assert!(all.contains("page-id="), "no page link");
    assert!(all.contains("#section-id="), "no section link");
    // The files page has embedded files.
    let bytes = fs::read(dir.join("B13-A1-files/B13 Files.one")).unwrap();
    let tree = read_section(&bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    let all = format!("{:?}", tree.pages);
    assert_eq!(all.matches("File(EmbeddedFile").count(), 3, "files");
    let _ = fs::remove_dir_all(&dir);
}
