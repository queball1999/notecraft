#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! The fourteenth hand check (docs/onenote-write.md section 25): the sync mark on the batch 13
//! file notebook. The fixed notebook, one variant for each suspect, and a control, written by a
//! notebook conversion, by an edit in a session, and straight from the export. The plain test
//! writes the files and checks each with the strict check. The ignored test writes them for the
//! maintainer: `NOTECRAFT_WRITER_OUT=<folder> cargo test -p notecraft-engine --test
//! onenote_write_out14 -- --ignored`. Everything is synthetic.

use std::fs;
use std::path::Path;

use notecraft_engine::cmd::Registry;
use notecraft_engine::onenote_ops::{write_folder_toc, TocEntry};
use notecraft_engine::session::Session;
use notecraft_onenote::error::ReadOptions;
use notecraft_onenote::tree::{ElementContent, EmbeddedFile, OutlineChild, PageContent};
use notecraft_onenote::write::emit::write_section;
use notecraft_onenote::write::strict;
use notecraft_onenote::write::WriteOptions;
use notecraft_onenote::{read_section, NoFiles};
use notecraft_onenote_export::{export_section, ExportPage, ExportReport, ExportSection};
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

fn save(session: &mut Session) {
    for (_, outcome) in session.save_dirty() {
        assert!(
            matches!(outcome, notecraft_engine::session::SaveOutcome::Saved),
            "{outcome:?}"
        );
    }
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

/// The text file of the notebook.
const NOTES: &[u8] = b"These are the notes the text file holds.\nSecond line.\n";

/// The notebook folder of batch 13's A1, with its own section and page names. `name` is the
/// section name, `p` the prefix of the page titles.
fn files_notebook(dir: &Path, name: &str, p: &str) {
    put(
        dir,
        &format!("{name}/{p} Attached.md"),
        format!(
            "# {p} Attached\n\nOpen each file: double click it in OneNote.\n\n[budget.pdf](attachments/ab12cd-budget.pdf)\n\n[notes.txt](attachments/ef34ab-notes.txt)\n"
        )
        .as_bytes(),
    );
    put(dir, &format!("{name}/attachments/ab12cd-budget.pdf"), PDF);
    put(dir, &format!("{name}/attachments/ef34ab-notes.txt"), NOTES);
    put(
        dir,
        &format!("{name}/{p} Outside.md"),
        format!(
            "# {p} Outside\n\nLinks that are not files of the notebook: [a file on a drive](C:/Users/someone/missing.txt) and [a site](https://example.com).\n"
        )
        .as_bytes(),
    );
}

fn export_one(
    s: &ExportSection,
    media: &dyn notecraft_onenote_export::Media,
) -> notecraft_onenote::Section {
    let mut rep = ExportReport::default();
    export_section(s, media, &mut rep)
}

fn one_page(name: &str, md: &str) -> ExportSection {
    ExportSection {
        guid: None,
        name: name.into(),
        scope: String::new(),
        color: Some((0x4A, 0x90, 0xD9)),
        pages: vec![ExportPage {
            title: name.into(),
            level: 1,
            created: Some(1_760_000_000),
            modified: Some(1_760_003_600),
            source: md.into(),
            ..ExportPage::default()
        }],
        tags: None,
    }
}

fn finish(tree: &notecraft_onenote::Section) -> Vec<u8> {
    let w = write_section(tree, &WriteOptions::default()).unwrap();
    let p = strict::check(&w.bytes);
    assert!(p.is_empty(), "{p:#?}");
    w.bytes
}

/// A one page section written straight from the export, with the files `files` (target suffix
/// and bytes) as the media.
fn variant(name: &str, md: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
    let media = |_scope: &str, target: &str| -> Option<Vec<u8>> {
        files
            .iter()
            .find(|(n, _)| target.ends_with(n))
            .map(|(_, b)| b.to_vec())
    };
    finish(&export_one(&one_page(name, md), &media))
}

/// Run `f` on every embedded file of the outlines of the pages.
fn each_file(tree: &mut notecraft_onenote::Section, f: &mut dyn FnMut(&mut EmbeddedFile)) {
    fn walk(children: &mut [OutlineChild], f: &mut dyn FnMut(&mut EmbeddedFile)) {
        for c in children {
            match c {
                OutlineChild::Element(e) => {
                    for ec in &mut e.content {
                        if let ElementContent::File(file) = ec {
                            f(file);
                        }
                    }
                    walk(&mut e.children, f);
                }
                OutlineChild::Group(g) => walk(g, f),
            }
        }
    }
    for p in &mut tree.pages {
        for c in &mut p.content {
            if let PageContent::Outline(o) = c {
                walk(&mut o.children, f);
            }
        }
    }
}

/// The source path of each embedded file of the outlines of a section, in order.
fn source_paths(bytes: &[u8]) -> Vec<String> {
    let mut tree = read_section(bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    let mut out = Vec::new();
    each_file(&mut tree, &mut |f| {
        out.push(f.source_path.clone().unwrap_or_default());
    });
    out
}

/// A notebook with the files and the links, converted, with a file picked with Insert File.
fn a1(tmp: &Path, name: &str, p: &str, with_report: bool) -> std::path::PathBuf {
    let src = tmp.join(name);
    files_notebook(&src, name, p);
    let mut session = convert(&src);
    let extra = tmp.join(format!("{p}-picked.txt"));
    fs::write(&extra, b"A file picked with Insert File.\n").unwrap();
    let id = page_id(&session, &format!("{p} Attached"));
    show(&mut session, &id);
    session
        .insert_attachment(&extra, notecraft_engine::session::AttachKind::File)
        .unwrap();
    save(&mut session);
    drop(session);
    if !with_report {
        let entry = TocEntry {
            file_name: format!("{name}.one"),
            guid: None,
            color: None,
        };
        write_folder_toc(&src, "", &[entry], &["Conversion report.one".to_owned()]).unwrap();
        fs::remove_file(src.join("Conversion report.one")).unwrap();
    }
    src
}

const ITEMS: &[(&str, &str)] = &[
    (
        "B14-A1-files/",
        "The batch 13 notebook A1 with the fix (the source path of every file is now a full path). A notebook folder with the sections B14 A1 Files and Conversion report. The page A1 Attached has three files (budget.pdf, notes.txt, picked.txt); the page A1 Outside has a link to a file path on a drive and a web link. Open the .onetoc2, check that each file opens, then look at View Sync Status.",
    ),
    (
        "B14-V1-pdf.one",
        "One page, one PDF file only (budget.pdf).",
    ),
    (
        "B14-V2-txt.one",
        "One page, one text file only (notes.txt).",
    ),
    (
        "B14-V3-insert-file.one",
        "One page, one file made with the Insert File command (picked.txt), no other content.",
    ),
    (
        "B14-V4-drive-link.one",
        "One page with only the link to a file path on a drive (the file does not exist).",
    ),
    (
        "B14-V5-web-link.one",
        "One page with only a web link.",
    ),
    (
        "B14-V6-two-files.one",
        "One page with two files of different content (budget.pdf and notes.txt).",
    ),
    (
        "B14-V7-a1-no-report/",
        "The A1 notebook (three files, drive link, web link) as a notebook folder with no Conversion report section. Open the .onetoc2.",
    ),
    (
        "B14-V8-bare-source-path.one",
        "One page, one text file, written the way batch 13 wrote it: the source path is the bare file name. If only this one has a mark, the bare name was the cause.",
    ),
    (
        "B14-V9-same-bytes.one",
        "One page with two text files that hold the same bytes (the names differ).",
    ),
    (
        "B14-C1-control.one",
        "A plain line. Control: no mark expected.",
    ),
];

fn checklist() -> String {
    let mut s = String::from(
        "Batch 14: the sync mark of the batch 13 file notebook (docs/onenote-write.md section 25).\n\
Open each item in OneNote (desktop), one after the other, closing each before the next.\n\
For each item: (1) does it open, and do the attachments open when double clicked; (2) is there a red mark\n\
beside the section; (3) if there is a mark: File > Info > View Sync Status, and note the message, the error\n\
code, and which page it names (for a notebook folder, which section too).\n\n",
    );
    for (i, (name, what)) in ITEMS.iter().enumerate() {
        s.push_str(&format!(
            "{}. {name}\n   {what}\n   Result: ______\n\n",
            i + 1
        ));
    }
    s.push_str(
        "How to read the answers: A1 clean means the fix works. If A1 still has a mark, the variants that are clean\n\
name what is not the cause and the ones with a mark name what is. V8 marked with A1 clean confirms the source path.\n",
    );
    s
}

fn write_batch14(dir: &Path) -> Vec<String> {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir).unwrap();
    let mut names = Vec::new();

    // A1, fixed.
    let src = a1(tmp.path(), "B14 A1 Files", "A1", true);
    let n = copy_notebook(&src, &dir.join("B14-A1-files"));
    assert!(n >= 3, "{n}");
    names.push("B14-A1-files/".to_owned());

    let mut one = |file: &str, bytes: Vec<u8>| {
        fs::write(dir.join(file), bytes).unwrap();
        names.push(file.to_owned());
    };
    one(
        "B14-V1-pdf.one",
        variant(
            "B14 V1 Pdf",
            "A PDF file.\n\n[budget.pdf](attachments/ab12cd-budget.pdf)\n",
            &[("budget.pdf", PDF)],
        ),
    );
    one(
        "B14-V2-txt.one",
        variant(
            "B14 V2 Txt",
            "A text file.\n\n[notes.txt](attachments/ef34ab-notes.txt)\n",
            &[("notes.txt", NOTES)],
        ),
    );
    // V3 goes through a session, as Insert File does; only its section file is kept.
    {
        let src = tmp.path().join("B14 V3 Insert");
        put(
            &src,
            "B14 V3 Insert/V3 Insert.md",
            b"# V3 Insert\n\nA file made with Insert File.\n",
        );
        let mut session = convert(&src);
        let extra = tmp.path().join("picked.txt");
        fs::write(&extra, b"A file picked with Insert File.\n").unwrap();
        let id = page_id(&session, "V3 Insert");
        show(&mut session, &id);
        session
            .insert_attachment(&extra, notecraft_engine::session::AttachKind::File)
            .unwrap();
        save(&mut session);
        drop(session);
        let bytes = fs::read(src.join("B14 V3 Insert.one")).unwrap();
        let p = strict::check(&bytes);
        assert!(p.is_empty(), "{p:#?}");
        one("B14-V3-insert-file.one", bytes);
    }
    one(
        "B14-V4-drive-link.one",
        variant(
            "B14 V4 Drive link",
            "A link to a file on a drive: [a file on a drive](C:/Users/someone/missing.txt)\n",
            &[],
        ),
    );
    one(
        "B14-V5-web-link.one",
        variant(
            "B14 V5 Web link",
            "A web link: [a site](https://example.com)\n",
            &[],
        ),
    );
    one(
        "B14-V6-two-files.one",
        variant(
            "B14 V6 Two files",
            "Two files.\n\n[budget.pdf](attachments/ab12cd-budget.pdf)\n\n[notes.txt](attachments/ef34ab-notes.txt)\n",
            &[("budget.pdf", PDF), ("notes.txt", NOTES)],
        ),
    );
    // V8: the batch 13 form, the bare file name as the source path.
    {
        let s = one_page(
            "B14 V8 Bare path",
            "A text file with a bare source path.\n\n[notes.txt](attachments/ef34ab-notes.txt)\n",
        );
        let media = |_s: &str, t: &str| t.ends_with("notes.txt").then(|| NOTES.to_vec());
        let mut tree = export_one(&s, &media);
        each_file(&mut tree, &mut |f| f.source_path = f.name.clone());
        one("B14-V8-bare-source-path.one", finish(&tree));
    }
    one(
        "B14-V9-same-bytes.one",
        variant(
            "B14 V9 Same bytes",
            "Two files with the same bytes.\n\n[first.txt](attachments/aa11bb-first.txt)\n\n[second.txt](attachments/cc22dd-second.txt)\n",
            &[("first.txt", NOTES), ("second.txt", NOTES)],
        ),
    );
    one(
        "B14-C1-control.one",
        variant("B14 Control", "This is one line of plain text.\n", &[]),
    );
    // V7: the A1 notebook without its Conversion report section.
    let src = a1(tmp.path(), "B14 V7 Files", "V7", false);
    let n = copy_notebook(&src, &dir.join("B14-V7-a1-no-report"));
    assert!(n >= 2, "{n}");
    names.push("B14-V7-a1-no-report/".to_owned());
    fs::write(dir.join("CHECKLIST.txt"), checklist()).unwrap();
    names
}

#[test]
#[ignore = "writes files for the maintainer's hand check; set NOTECRAFT_WRITER_OUT"]
fn write_batch14_for_the_maintainer() {
    let Ok(dir) = std::env::var("NOTECRAFT_WRITER_OUT") else {
        return;
    };
    let names = write_batch14(Path::new(&dir));
    eprintln!("batch 14: {} items: {names:?}", names.len());
}

#[test]
fn every_file_of_batch14_is_strict_and_the_source_paths_are_full() {
    let dir = std::env::temp_dir().join(format!("nc-batch14-{}", std::process::id()));
    let names = write_batch14(&dir);
    assert_eq!(names.len(), ITEMS.len());
    let one = |rel: &str| fs::read(dir.join(rel)).unwrap();
    // The fixed notebook: three files, every source path a full path, the report present.
    let paths = source_paths(&one("B14-A1-files/B14 A1 Files.one"));
    assert_eq!(paths.len(), 3, "{paths:?}");
    assert!(paths.iter().all(|p| p.starts_with("C:\\")), "{paths:?}");
    assert!(dir.join("B14-A1-files/Conversion report.one").is_file());
    // V7 has no report section and no entry for it in the table of contents.
    assert!(!dir
        .join("B14-V7-a1-no-report/Conversion report.one")
        .exists());
    let toc = one("B14-V7-a1-no-report/Open Notebook.onetoc2");
    let toc = notecraft_onenote::read_toc(&toc, &ReadOptions::default())
        .unwrap()
        .value;
    assert_eq!(toc.sections.len(), 1, "{:?}", toc.sections);
    assert_eq!(
        source_paths(&one("B14-V7-a1-no-report/B14 V7 Files.one")).len(),
        3
    );
    // Variants: the file counts and full paths; V8 is the one with the bare path.
    for (f, n) in [
        ("B14-V1-pdf.one", 1),
        ("B14-V2-txt.one", 1),
        ("B14-V3-insert-file.one", 1),
        ("B14-V4-drive-link.one", 0),
        ("B14-V5-web-link.one", 0),
        ("B14-V6-two-files.one", 2),
        ("B14-V9-same-bytes.one", 2),
        ("B14-C1-control.one", 0),
    ] {
        let paths = source_paths(&one(f));
        assert_eq!(paths.len(), n, "{f}: {paths:?}");
        assert!(
            paths.iter().all(|p| p.starts_with("C:\\")),
            "{f}: {paths:?}"
        );
    }
    assert_eq!(
        source_paths(&one("B14-V8-bare-source-path.one")),
        vec!["notes.txt".to_owned()]
    );
    // The link variants carry their links.
    for (f, needle) in [
        (
            "B14-V4-drive-link.one",
            "file:///C:/Users/someone/missing.txt",
        ),
        ("B14-V5-web-link.one", "https://example.com"),
    ] {
        let tree = read_section(&one(f), &NoFiles, &ReadOptions::default())
            .unwrap()
            .value;
        assert!(format!("{:?}", tree.pages).contains(needle), "{f}");
    }
    let _ = fs::remove_dir_all(&dir);
}
