#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! The files of the eleventh hand check (docs/onenote-write.md section 21): a notebook in
//! OneNote format keeps no `.notecraft` folder. Run with
//! `NOTECRAFT_WRITER_OUT=<folder> cargo test -p notecraft-engine --test onenote_write_out11 --
//! --ignored`. Nothing else is needed: the notebooks are made here from synthetic text, and
//! NoteCraft's data goes to a temporary data folder, not the real one.

use std::fs;
use std::path::Path;

use notecraft_engine::cmd::Registry;
use notecraft_engine::onenote_ops::{read_folder_toc, write_folder_toc, TocEntry};
use notecraft_engine::session::Session;
use notecraft_storage::meta::{marker_path, meta_dir, override_data_dir, read_marker};
use serde_json::{json, Value};

fn run(session: &mut Session, id: &str, args: Value) -> Value {
    Registry::builtin()
        .run(session, id, args)
        .map(|o| o.value)
        .unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn open(dir: &Path) -> (Session, Vec<String>) {
    let mut session = Session::new();
    let out = run(
        &mut session,
        "file.open_notebook",
        json!({ "path": dir.to_string_lossy() }),
    );
    let warnings = out["warnings"]
        .as_array()
        .map(|w| {
            w.iter()
                .filter_map(|t| t.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    (session, warnings)
}

fn write(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn page(dir: &Path, section: &str, title: &str, body: &str) {
    write(
        dir,
        &format!("{section}/{title}.md"),
        &format!("# {title}\n\n{body}\n"),
    );
}

/// A synthetic Markdown notebook: two sections and a group.
fn make_notebook(dir: &Path, name: &str) {
    write(
        dir,
        ".notecraft/notebook.toml",
        &format!(
            "format = 1\nname = \"{name}\"\nsections = [\"Alpha\", \"Beta\", \"Group One\"]\n"
        ),
    );
    page(dir, "Alpha", "Alpha One", "The first page of Alpha.");
    page(dir, "Alpha", "Alpha Two", "The second page of Alpha.");
    write(
        dir,
        "Alpha/.section.toml",
        "color = \"#E71225\"\npages = [\"Alpha One.md\", \"Alpha Two.md\"]\n",
    );
    page(dir, "Beta", "Beta One", "The only page of Beta.");
    write(
        dir,
        "Beta/.section.toml",
        "color = \"#004F8B\"\npages = [\"Beta One.md\"]\n",
    );
    write(dir, "Group One/.section.toml", "kind = \"group\"\n");
    page(dir, "Group One/Delta", "Delta One", "In Group One.");
    write(
        dir,
        "Group One/Delta/.section.toml",
        "color = \"#FF8C00\"\npages = [\"Delta One.md\"]\n",
    );
}

/// Copy a folder as it is (every file and folder), so the copy is what OneNote would see.
fn copy_all(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap().flatten() {
        let p = e.path();
        let target = to.join(e.file_name());
        if p.is_dir() {
            copy_all(&p, &target);
        } else {
            fs::copy(&p, target).unwrap();
        }
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn everything(dir: &Path, prefix: &str, out: &mut Vec<String>) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        let name = format!("{prefix}{}", e.file_name().to_string_lossy());
        out.push(name.clone());
        if e.path().is_dir() {
            everything(&e.path(), &format!("{name}/"), out);
        }
    }
}

fn convert(session: &mut Session) {
    run(
        session,
        "notebook.convert",
        json!({ "to": "onenote", "yes": true }),
    );
}

#[test]
#[ignore = "writes files for the maintainer's hand check; set NOTECRAFT_WRITER_OUT"]
fn write_batch11() {
    let Some(out) = std::env::var_os("NOTECRAFT_WRITER_OUT") else {
        return;
    };
    let out = Path::new(&out);
    fs::create_dir_all(out).unwrap();
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let work = tempfile::tempdir().unwrap();

    // 1. A notebook converted through the engine: no `.notecraft` folder.
    let converted = work.path().join("B11 Converted");
    make_notebook(&converted, "B11 Converted");
    let (mut session, _) = open(&converted);
    convert(&mut session);
    drop(session);
    let mut all = Vec::new();
    everything(&converted, "", &mut all);
    assert!(
        !all.iter().any(|n| n.contains(".notecraft")),
        "no .notecraft: {all:#?}"
    );
    assert!(marker_path(&converted).is_file());
    copy_all(&converted, &out.join("B11-converted-notebook"));

    // 2. An old-layout notebook, as the maintainer saw it: `.notecraft` inside, a table of
    //    contents OneNote wrote into it and into its subfolders, and the root table of contents
    //    listing it. This is the control: OneNote shows a ".notecraft" section group for it.
    let old = work.path().join("B11 Old Layout");
    make_notebook(&old, "B11 Old Layout");
    let (mut session, _) = open(&old);
    convert(&mut session);
    drop(session);
    let side = meta_dir(&old);
    let dot = old.join(".notecraft");
    copy_all(&side, &dot);
    fs::remove_file(dot.join("location.toml")).unwrap();
    fs::remove_file(marker_path(&old)).unwrap();
    fs::remove_dir_all(&side).unwrap();
    let toc = fs::read(read_folder_toc(&old, "").unwrap().0).unwrap();
    for rel in [
        "Open Notebook.onetoc2",
        "history/Open Notebook.onetoc2",
        "history/convert/Open Notebook.onetoc2",
    ] {
        write(&dot, rel, "");
        fs::write(dot.join(rel), &toc).unwrap();
    }
    write_folder_toc(
        &old,
        "",
        &[TocEntry {
            file_name: ".notecraft".to_owned(),
            guid: None,
            color: None,
        }],
        &[],
    )
    .unwrap();
    copy_all(&old, &out.join("B11-old-layout-control"));

    // 3. The same old-layout notebook, opened by NoteCraft: it is migrated.
    let (session, warnings) = open(&old);
    drop(session);
    assert!(
        warnings.iter().any(|w| w.contains(".notecraft")),
        "{warnings:?}"
    );
    assert!(!old.join(".notecraft").exists());
    assert!(read_marker(&old).is_some());
    let mut all = Vec::new();
    everything(&old, "", &mut all);
    assert!(
        !all.iter().any(|n| n.contains(".notecraft")),
        "no .notecraft: {all:#?}"
    );
    let listed: Vec<String> = read_folder_toc(&old, "")
        .unwrap()
        .1
        .sections
        .into_iter()
        .map(|s| s.file_name)
        .collect();
    assert!(listed.iter().all(|n| n != ".notecraft"), "{listed:?}");
    copy_all(&old, &out.join("B11-migrated-notebook"));

    let mut text = String::from("B11-converted-notebook (top level):\n");
    for n in names(&out.join("B11-converted-notebook")) {
        text.push_str(&format!("  {n}\n"));
    }
    text.push_str("B11-migrated-notebook (top level):\n");
    for n in names(&out.join("B11-migrated-notebook")) {
        text.push_str(&format!("  {n}\n"));
    }
    fs::write(out.join("expected-files.txt"), text).unwrap();
}
