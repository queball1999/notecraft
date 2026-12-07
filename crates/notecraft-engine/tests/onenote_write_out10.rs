#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! The files of the tenth hand check (docs/onenote-write.md section 20): structure changes
//! made through the commands in a notebook stored in OneNote format. Run with
//! `NOTECRAFT_WRITER_OUT=<folder> cargo test -p notecraft-engine --test onenote_write_out10 --
//! --ignored`. Nothing else is needed: the notebook is made here from synthetic text.

use std::fs;
use std::path::Path;

use notecraft_engine::cmd::Registry;
use notecraft_engine::session::{SaveOutcome, Session};
use notecraft_model::SectionNode;
use serde_json::{json, Value};

fn run(session: &mut Session, id: &str, args: Value) -> Value {
    Registry::builtin()
        .run(session, id, args)
        .map(|o| o.value)
        .unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn open(dir: &Path) -> Session {
    let mut session = Session::new();
    run(
        &mut session,
        "file.open_notebook",
        json!({ "path": dir.to_string_lossy() }),
    );
    session
}

fn section_id(session: &Session, name: &str) -> String {
    let nb = &session.notebooks()[0];
    nb.all_sections()
        .into_iter()
        .find(|s| s.name == name)
        .map(|s| s.id.clone())
        .unwrap_or_else(|| panic!("no section {name}"))
}

fn group_id(session: &Session, name: &str) -> String {
    fn find(nodes: &[SectionNode], name: &str) -> Option<String> {
        for n in nodes {
            if let SectionNode::Group(g) = n {
                if g.name == name {
                    return Some(g.id.clone());
                }
                if let Some(id) = find(&g.children, name) {
                    return Some(id);
                }
            }
        }
        None
    }
    find(&session.notebooks()[0].sections, name).unwrap_or_else(|| panic!("no group {name}"))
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

fn save(session: &mut Session, id: &str) {
    match session.save_page(id) {
        SaveOutcome::Saved | SaveOutcome::Promoted { .. } => {}
        SaveOutcome::NeedsConfirm => {
            run(
                session,
                "notebook.onenote_confirm_save",
                json!({ "page": id }),
            );
        }
        other => panic!("save of {id}: {other:?}"),
    }
}

/// The tree as plain lines: groups, sections with their colors, pages with their levels.
fn lines(nodes: &[SectionNode], depth: usize, out: &mut Vec<String>) {
    let pad = "  ".repeat(depth);
    for node in nodes {
        match node {
            SectionNode::Section(s) => {
                out.push(format!(
                    "{pad}Section \"{}\" color #{:06X}",
                    s.name, s.color
                ));
                for p in &s.pages {
                    let kind = if p.level == 0 { "page" } else { "subpage" };
                    out.push(format!("{pad}  {kind} \"{}\" (level {})", p.title, p.level));
                }
            }
            SectionNode::Group(g) => {
                out.push(format!("{pad}Section group \"{}\"", g.name));
                lines(&g.children, depth + 1, out);
            }
        }
    }
}

fn tree(session: &Session) -> Vec<String> {
    let mut out = Vec::new();
    lines(&session.notebooks()[0].sections, 0, &mut out);
    out
}

/// Copy the OneNote files and the folders that hold them. The `.notecraft` working folder
/// (index, Recycle Bin, caches) and the `notebook.toml` marker are left out: OneNote ignores
/// them.
fn copy_notebook(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap().flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        if p.is_dir() {
            copy_notebook(&p, &to.join(&name));
        } else if matches!(
            p.extension().and_then(|x| x.to_str()),
            Some("one" | "onetoc2")
        ) {
            fs::copy(&p, to.join(&name)).unwrap();
        }
    }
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

/// The markdown notebook: Alpha, Beta, Gamma, and a group holding Delta.
fn make_notebook(dir: &Path) {
    write(
        dir,
        "notebook.toml",
        "format = 1\nname = \"B10 Structure\"\nsections = [\"Alpha\", \"Beta\", \"Gamma\", \"Group One\"]\n",
    );
    page(
        dir,
        "Alpha",
        "Alpha Plain",
        "A plain page: the first page of Alpha.",
    );
    page(
        dir,
        "Alpha",
        "Alpha Parent",
        "The parent page; Alpha Child sits under it.",
    );
    page(dir, "Alpha", "Alpha Child", "The subpage of Alpha Parent.");
    page(
        dir,
        "Alpha",
        "Alpha Ink",
        "Ink strokes and a rectangle are drawn below.",
    );
    write(
        dir,
        "Alpha/.section.toml",
        "color = \"#E71225\"\npages = [\n  \"Alpha Plain.md\",\n  \"Alpha Parent.md\",\n  { file = \"Alpha Child.md\", level = 1 },\n  \"Alpha Ink.md\",\n]\n",
    );
    page(dir, "Beta", "Beta One", "The first page of Beta.");
    page(dir, "Beta", "Beta Two", "The second page of Beta.");
    write(
        dir,
        "Beta/.section.toml",
        "color = \"#004F8B\"\npages = [\"Beta One.md\", \"Beta Two.md\"]\n",
    );
    page(dir, "Gamma", "Gamma One", "The only page of Gamma.");
    write(
        dir,
        "Gamma/.section.toml",
        "color = \"#3A8C00\"\npages = [\"Gamma One.md\"]\n",
    );
    write(dir, "Group One/.section.toml", "kind = \"group\"\n");
    page(
        dir,
        "Group One/Delta",
        "Delta One",
        "The only page of Delta, in Group One.",
    );
    write(
        dir,
        "Group One/Delta/.section.toml",
        "color = \"#FF8C00\"\npages = [\"Delta One.md\"]\n",
    );
}

#[test]
#[ignore = "writes files for the maintainer's hand check; set NOTECRAFT_WRITER_OUT"]
fn write_batch10() {
    let Some(out) = std::env::var_os("NOTECRAFT_WRITER_OUT") else {
        return;
    };
    let out = Path::new(&out).to_path_buf();
    let work = tempfile::tempdir().unwrap();
    let nb = work.path().join("B10 Structure");
    make_notebook(&nb);
    let mut s = open(&nb);

    // Ink and a shape on the last page of Alpha, saved in Markdown format.
    let ink = page_id(&s, "Alpha Ink");
    s.select_page_by_id(&ink);
    s.load_current_page();
    run(&mut s, "draw.color", json!({ "color": "#E71225" }));
    run(
        &mut s,
        "ink.add_stroke",
        json!({ "points": [[120.0, 300.0], [180.0, 330.0], [260.0, 300.0], [340.0, 335.0]] }),
    );
    run(&mut s, "draw.color", json!({ "color": "#004F8B" }));
    run(
        &mut s,
        "ink.add_stroke",
        json!({ "points": [[120.0, 380.0], [220.0, 420.0], [320.0, 380.0]] }),
    );
    run(
        &mut s,
        "shape.insert",
        json!({ "kind": "rectangle", "x": 420.0, "y": 300.0, "w": 150.0, "h": 90.0 }),
    );
    save(&mut s, &ink);

    // Convert to OneNote format with the real command (the first call asks, the second does it).
    run(&mut s, "notebook.convert", json!({ "to": "onenote" }));
    run(
        &mut s,
        "notebook.convert",
        json!({ "to": "onenote", "yes": true }),
    );
    let before = tree(&s);
    assert_eq!(before.len(), 15, "{before:#?}");
    assert_eq!(tree(&open(&nb)), before, "before: disk and memory differ");
    let before_dir = out.join("B10-before-notebook");
    let _ = fs::remove_dir_all(&before_dir);
    copy_notebook(&nb, &before_dir);

    // 1. Move section Beta into Group One.
    let beta = section_id(&s, "Beta");
    let group = group_id(&s, "Group One");
    run(
        &mut s,
        "section.move",
        json!({ "id": beta, "parent": group }),
    );
    assert_eq!(
        tree(&open(&nb)),
        tree(&s),
        "after step 1: disk and memory differ"
    );
    // 2. Move the second page of Alpha (with its subpage) to Gamma.
    let parent = page_id(&s, "Alpha Parent");
    let gamma = section_id(&s, "Gamma");
    run(
        &mut s,
        "page.move",
        json!({ "id": parent, "section": gamma }),
    );
    // 3. Rename Gamma.
    let gamma = section_id(&s, "Gamma");
    run(
        &mut s,
        "section.rename",
        json!({ "id": gamma, "name": "Gamma Renamed" }),
    );
    // 4. Rename a page.
    let b2 = page_id(&s, "Beta Two");
    run(
        &mut s,
        "page.rename",
        json!({ "id": b2, "name": "Beta Two Renamed" }),
    );
    // 5. Indent a page to subpage level.
    let ink = page_id(&s, "Alpha Ink");
    run(&mut s, "page.set_level", json!({ "id": ink, "level": 1 }));
    assert_eq!(
        tree(&open(&nb)),
        tree(&s),
        "after step 5: disk and memory differ"
    );
    // 6. A new section with a new page.
    let made = run(&mut s, "section.new", json!({ "name": "Epsilon" }));
    let eps = made["id"].as_str().unwrap().to_owned();
    let newp = run(
        &mut s,
        "page.new",
        json!({ "section": eps, "title": "Epsilon One" }),
    );
    let newp = newp["id"].as_str().unwrap().to_owned();
    let now = s.page_text(&newp).unwrap_or_default().to_owned();
    assert!(s.edit_page_text(
        &newp,
        now.len(),
        0,
        "\nThe only page of Epsilon, made after the conversion.\n",
        false
    ));
    save(&mut s, &newp);
    assert_eq!(
        tree(&open(&nb)),
        tree(&s),
        "after step 6: disk and memory differ"
    );
    // 7. Delete a page: it goes to the NoteCraft Recycle Bin.
    let g1 = page_id(&s, "Gamma One");
    run(&mut s, "page.delete", json!({ "id": g1 }));
    let bin = run(&mut s, "history.recycle_bin", Value::Null);
    assert_eq!(bin["items"].as_array().unwrap().len(), 1, "{bin}");
    assert_eq!(
        tree(&open(&nb)),
        tree(&s),
        "after step 7: disk and memory differ"
    );
    // 8. Change a section color.
    let alpha = section_id(&s, "Alpha");
    run(
        &mut s,
        "section.set_color",
        json!({ "id": alpha, "color": "#7030A0" }),
    );

    let after = tree(&s);
    let out_dir = out.join("B10-structure-notebook");
    let _ = fs::remove_dir_all(&out_dir);
    copy_notebook(&nb, &out_dir);
    // What the files say, read back from disk, must be what the session shows.
    let again = open(&nb);
    assert_eq!(tree(&again), after, "disk and memory differ");
    let expected = [
        "Section \"Alpha\" color #7030A0",
        "  page \"Alpha Plain\" (level 0)",
        "  subpage \"Alpha Ink\" (level 1)",
        "Section group \"Group One\"",
        "  Section \"Delta\" color #FF8C00",
        "    page \"Delta One\" (level 0)",
        "  Section \"Beta\" color #004F8B",
        "    page \"Beta One\" (level 0)",
        "    page \"Beta Two Renamed\" (level 0)",
        "Section \"Gamma Renamed\" color #3A8C00",
        "  page \"Alpha Parent\" (level 0)",
        "  subpage \"Alpha Child\" (level 1)",
        "Section \"Epsilon\" color #",
    ];
    for want in expected {
        assert!(
            after.iter().any(|l| l.starts_with(want)),
            "missing {want}: {after:#?}"
        );
    }
    assert!(!after.iter().any(|l| l.contains("Gamma One")), "{after:#?}");

    let mut list = String::new();
    for l in &after {
        list.push_str(l);
        list.push('\n');
    }
    let mut was = String::new();
    for l in &before {
        was.push_str(l);
        was.push('\n');
    }
    fs::write(out.join("expected-after.txt"), list).unwrap();
    fs::write(out.join("expected-before.txt"), was).unwrap();
}
