#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! The files of the ninth hand check (docs/onenote-write.md section 19.6): notebooks edited
//! through the engine (drawing, erasing, a turned shape, a text edit next to real ink) and
//! custom note tags with their icons and colors. Run with
//! `NOTECRAFT_WRITER_OUT=<folder> [NOTECRAFT_ONENOTE_SAMPLES=<folder>] cargo test -p
//! notecraft-engine --test onenote_write_out9 -- --ignored`. The synthetic files need nothing
//! else; the files made from the maintainer's own samples are written when the samples folder
//! is set and stay on the maintainer's machine.

use std::fs;
use std::path::{Path, PathBuf};

use notecraft_engine::cmd::Registry;
use notecraft_engine::session::{SaveOutcome, Session};
use notecraft_markdown::{TagIcon, TagSet};
use notecraft_onenote::error::ReadOptions;
use notecraft_onenote::tree::*;
use notecraft_onenote::write::emit::write_section;
use notecraft_onenote::write::notebook::notebook_files;
use notecraft_onenote::write::{strict, WriteOptions};
use notecraft_onenote::{read_section, NoFiles};
use notecraft_onenote_export::*;
use notecraft_onenote_import::{import_section, ImportNode, ImportOptions};
use notecraft_storage::{read_canvas, write_storage_kind, StorageKind};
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

fn pages(session: &Session) -> Vec<String> {
    session
        .current_section()
        .map(|s| s.pages.iter().map(|p| p.id.clone()).collect())
        .unwrap_or_default()
}

fn show(session: &mut Session, id: &str) {
    session.select_page_by_id(id);
    session.load_current_page();
}

fn append_text(session: &mut Session, id: &str, text: &str) {
    let now = session.page_text(id).unwrap().to_owned();
    let at = now.find("```notecraft-canvas").unwrap_or(now.len());
    assert!(session.edit_page_text(id, at, 0, text, false));
}

fn save(session: &mut Session, id: &str) {
    match session.save_page(id) {
        SaveOutcome::Saved => {}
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

/// Copy the OneNote files (not the working folders) of notebook `from` to `to`.
fn copy_files(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap().flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("");
        if p.is_file() && matches!(ext, "one" | "onetoc2") {
            fs::copy(&p, to.join(&name)).unwrap();
        }
    }
}

fn convert_to_onenote(session: &mut Session) {
    run(session, "notebook.convert", json!({ "to": "onenote" }));
    run(
        session,
        "notebook.convert",
        json!({ "to": "onenote", "yes": true }),
    );
}

/// E1: a notebook made in Markdown, converted, then drawn on through the commands.
fn engine_drawn(out: &Path, work: &Path) {
    let nb = work.join("e1");
    let dir = nb.join("B9 E1 engine draw");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("Drawn.md"),
        "# B9 E1 drawn page\n\nStrokes, a rectangle, an ellipse, and an arrow were drawn here; one stroke was erased.\n",
    )
    .unwrap();
    fs::write(
        dir.join("Text.md"),
        "# B9 E1 untouched page\n\nNothing was drawn on this page.\n",
    )
    .unwrap();
    fs::write(
        dir.join("Turned.md"),
        "# B9 E1 turned shapes\n\nA turned rectangle and a star: both are saved as ink outlines.\n",
    )
    .unwrap();
    let mut s = open(&nb);
    convert_to_onenote(&mut s);
    let ids = pages(&s);
    assert_eq!(ids.len(), 3);
    // Pages sort by name: Drawn, Text, Turned.
    show(&mut s, &ids[0]);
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
    run(&mut s, "draw.color", json!({ "color": "#3A8C00" }));
    run(
        &mut s,
        "ink.add_stroke",
        json!({ "points": [[120.0, 460.0], [330.0, 470.0]] }),
    );
    run(
        &mut s,
        "shape.insert",
        json!({ "kind": "rectangle", "x": 420.0, "y": 300.0, "w": 150.0, "h": 90.0 }),
    );
    run(
        &mut s,
        "shape.insert",
        json!({ "kind": "ellipse", "x": 420.0, "y": 420.0, "w": 150.0, "h": 90.0, "stroke": "#E71225", "width": 3.0 }),
    );
    run(
        &mut s,
        "shape.insert",
        json!({ "kind": "arrow", "x": 620.0, "y": 300.0, "w": 120.0, "h": 60.0 }),
    );
    save(&mut s, &ids[0]);
    // Erase the green stroke whole, and save again.
    run(
        &mut s,
        "ink.erase",
        json!({ "points": [[225.0, 465.0]], "radius": 8.0, "mode": "stroke" }),
    );
    save(&mut s, &ids[0]);
    show(&mut s, &ids[2]);
    run(&mut s, "draw.color", json!({ "color": "#000000" }));
    run(
        &mut s,
        "shape.insert",
        json!({ "kind": "rectangle", "x": 200.0, "y": 300.0, "w": 160.0, "h": 90.0, "rot": 30.0 }),
    );
    run(
        &mut s,
        "shape.insert",
        json!({ "kind": "star", "x": 420.0, "y": 300.0, "w": 110.0, "h": 110.0 }),
    );
    save(&mut s, &ids[2]);
    copy_files(&nb, &out.join("B9-E1-engine-drawn-notebook"));
}

/// A real section placed in a notebook folder of its own (new identifiers), opened through
/// the engine, changed, and saved. Returns false when the sample is missing.
fn real_edited(
    samples: &Path,
    prefix: &str,
    name: &str,
    out: &Path,
    work: &Path,
    edit: impl Fn(&mut Session, &[String]),
) -> bool {
    let Some(file) = fs::read_dir(samples)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(prefix) && n.ends_with(".one"))
        })
    else {
        return false;
    };
    let bytes = fs::read(file).unwrap();
    let mut tree = read_section(&bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    tree.guid.clear();
    tree.display_name = Some(name.into());
    for (i, p) in tree.pages.iter_mut().enumerate() {
        p.guid = None;
        p.title = format!("{name} page {}", i + 1);
    }
    let nb_tree = notecraft_onenote::tree::Notebook {
        name: Some(name.into()),
        entries: vec![notecraft_onenote::tree::NotebookEntry::Section(Box::new(
            tree,
        ))],
        color: None,
        groups: Vec::new(),
    };
    let (files, _) = notebook_files(&nb_tree, &WriteOptions::default()).unwrap();
    let nb = work.join(name.replace(' ', "-"));
    fs::create_dir_all(&nb).unwrap();
    for f in files {
        let target = nb.join(f.path.replace('\\', "/"));
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(target, f.data).unwrap();
    }
    write_storage_kind(&nb, StorageKind::OneNote).unwrap();
    let mut s = open(&nb);
    let ids = pages(&s);
    assert!(!ids.is_empty());
    edit(&mut s, &ids);
    copy_files(
        &nb,
        &out.join(format!("{}-notebook", name.replace(' ', "-"))),
    );
    true
}

fn tag_section(name: &str, set: &TagSet, lines: &[(String, &str)]) -> Vec<u8> {
    let source: String = lines
        .iter()
        .map(|(slug, text)| format!("#{slug} {text}\n\n"))
        .collect();
    let sec = ExportSection {
        name: name.into(),
        pages: vec![ExportPage {
            title: name.into(),
            level: 1,
            created: Some(1_760_000_000),
            modified: Some(1_760_003_600),
            source,
            ..ExportPage::default()
        }],
        tags: Some(set.clone()),
        ..ExportSection::default()
    };
    let tree = export_section(&sec, &NoMedia, &mut ExportReport::default());
    let w = write_section(&tree, &WriteOptions::default()).unwrap();
    let problems = strict::check(&w.bytes);
    assert!(problems.is_empty(), "{name}: {problems:#?}");
    w.bytes
}

const COLORS: [u32; 6] = [0xC00000, 0x0070C0, 0x00803C, 0x7030A0, 0xB45F06, 0x333333];
const HIGHLIGHTS: [u32; 4] = [0xFFF2CC, 0xDDEBF7, 0xE2EFDA, 0xFCE4D6];

pub const CHECKLIST: &str = "Batch 9: drawing in a OneNote format notebook and custom note tags (docs/onenote-write.md section 19).
Close batches 5 to 8 first. Each item is its own section or notebook folder; open one at a time.
The notebook folders hold Open Notebook.onetoc2 and the section file as NoteCraft saved them
(open the .onetoc2 in OneNote; or open the .one directly).

B9-E1-engine-drawn-notebook/     A notebook converted to OneNote format, then drawn on through
                                 the engine. Three pages (it also holds the Conversion report
                                 section that a conversion adds; ignore it).
B9-E2-real-ink-edited-notebook/  A real ink page (pens) opened in NoteCraft, one stroke and a
                                 shape added, one old stroke erased, saved (needs the samples).
B9-E3-real-ink-text-edit-notebook/  A real page with ink in text, one line of text added in
                                 NoteCraft; the ink was not touched (needs the samples).
B9-T1-custom-tag-icons.one       Twenty-two custom tags, one icon each, in one font color each.
B9-T2-custom-tag-colors.one      Custom tags with a text color, a highlight color, both, and none.
B9-T3-real-tags-regenerated.one  The real tags sample read, imported, and exported again with
                                 its gallery (needs the samples).
B9-C1-control.one                Control: one plain text page.

For each: opens with no error; no red mark on the section tab (File > Info > View Sync Status).
 E1 page 1: three strokes were drawn (red, blue, green) and the green one erased: expect red and
   blue strokes, a rectangle, a red thick ellipse, and an arrow; the shapes can be selected and
   resized as shapes, the strokes selected and erased. No stroke appears twice (select all with
   Ctrl+A in the Draw tab and look for doubled ink; a doubled stroke is darker).
 E1 page 2: only text. E1 page 3: a turned rectangle and a star, drawn as ink outlines: they
   are plain strokes (not shapes) and they look like the rectangle turned 30 degrees and a
   five point star.
 E2: the pens of the original page are as in the sample; plus one new stroke and a shape; the
   erased stroke is gone; nothing is doubled.
 E3: the ink and the text are as in the sample, plus the added line; the ink is as before.
 T1: each line has a tag icon in front of it. Say which icons look wrong or are missing, and
   what each shows (the shape numbers are from the published list; only 3, 13 and 15 were seen
   in a real file). The icon color is the one OneNote draws; the line text has the font color.
 T2: line 1 text color only, line 2 highlight only, line 3 both, line 4 neither (plain dot
   when the tag has no icon). Check Home > Tags > Customize Tags lists the names.
 T3: the tags as in the original sample (names, icons, checked states).
 C1 fails means the setup (close the earlier batches).

Reading: E1 page 1 fails with E1 page 2 passing: the ink objects NoteCraft wrote after a draw
and an erase. A doubled stroke: the old containers were kept (report as a bug). E1 page 3 shapes
instead of ink: not expected. E2 or E3 fail with E1 passing: something real pages have that the
synthetic ones lack. T1 icons missing: the shape ids in the table of section 19.3. T2 colors
missing: the property status bits of the definition. T3 fails alone: something in real tags.
";

fn write_batch9(dir: &Path, samples: Option<&Path>) -> Vec<String> {
    fs::create_dir_all(dir).unwrap();
    let work = std::env::temp_dir().join(format!("nc-batch9-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).unwrap();
    let mut names = Vec::new();

    engine_drawn(dir, &work);
    names.push("B9-E1-engine-drawn-notebook".to_owned());

    if let Some(samples) = samples {
        let mut file_names: Vec<String> = Vec::new();
        let done = real_edited(
            samples,
            "S2",
            "B9 E2 real ink edited",
            dir,
            &work,
            |s, ids| {
                show(s, &ids[0]);
                let text = s.page_text(&ids[0]).unwrap().to_owned();
                let canvas = read_canvas(&text);
                run(s, "draw.color", json!({ "color": "#7030A0" }));
                run(
                    s,
                    "ink.add_stroke",
                    json!({ "points": [[100.0, 100.0], [180.0, 130.0], [260.0, 100.0]] }),
                );
                run(
                    s,
                    "shape.insert",
                    json!({ "kind": "ellipse", "x": 300.0, "y": 90.0, "w": 120.0, "h": 70.0 }),
                );
                if let Some(first) = canvas.strokes.first().and_then(|st| st.points.first()) {
                    run(
                        s,
                        "ink.erase",
                        json!({ "points": [[first.x, first.y]], "radius": 6.0, "mode": "stroke" }),
                    );
                }
                save(s, &ids[0]);
            },
        );
        if done {
            file_names.push("B9-E2-real-ink-edited-notebook".to_owned());
        }
        let done = real_edited(
            samples,
            "S4",
            "B9 E3 real ink text edit",
            dir,
            &work,
            |s, ids| {
                show(s, &ids[0]);
                append_text(s, &ids[0], "A line added in NoteCraft.\n\n");
                save(s, &ids[0]);
            },
        );
        if done {
            file_names.push("B9-E3-real-ink-text-edit-notebook".to_owned());
        }
        names.extend(file_names);
    }

    // T1: one custom tag for each icon.
    let mut set = TagSet::default();
    let mut lines: Vec<(String, &str)> = Vec::new();
    for (i, icon) in TagIcon::ALL
        .iter()
        .copied()
        .filter(|i| !matches!(i, TagIcon::Checkbox | TagIcon::Marker))
        .enumerate()
    {
        let slug = set
            .add_custom(
                &format!("B9 icon {}", icon.id()),
                icon,
                Some(COLORS[i % COLORS.len()]),
                None,
            )
            .unwrap();
        lines.push((slug, "tag line"));
    }
    let bytes = tag_section("B9 T1 custom tag icons", &set, &lines);
    fs::write(dir.join("B9-T1-custom-tag-icons.one"), bytes).unwrap();
    names.push("B9-T1-custom-tag-icons.one".to_owned());

    // T2: colors.
    let mut set = TagSet::default();
    let mut lines: Vec<(String, &str)> = Vec::new();
    type Spec<'a> = (&'a str, TagIcon, Option<u32>, Option<u32>, &'a str);
    let specs: [Spec; 5] = [
        (
            "B9 text color",
            TagIcon::Star,
            Some(0xC00000),
            None,
            "red text",
        ),
        (
            "B9 highlight",
            TagIcon::Flag,
            None,
            Some(HIGHLIGHTS[0]),
            "cream highlight",
        ),
        (
            "B9 both",
            TagIcon::Heart,
            Some(0x0070C0),
            Some(HIGHLIGHTS[1]),
            "blue text on light blue",
        ),
        ("B9 neither", TagIcon::Pin, None, None, "no colors"),
        (
            "B9 plain dot",
            TagIcon::Dot,
            Some(0x00803C),
            None,
            "dot, green text",
        ),
    ];
    for (name, icon, font, hi, text) in specs {
        let slug = set.add_custom(name, icon, font, hi).unwrap();
        lines.push((slug, text));
    }
    let bytes = tag_section("B9 T2 custom tag colors", &set, &lines);
    fs::write(dir.join("B9-T2-custom-tag-colors.one"), bytes).unwrap();
    names.push("B9-T2-custom-tag-colors.one".to_owned());

    // T3: the real tags sample, imported with its gallery and exported again.
    if let Some(samples) = samples {
        if let Ok(bytes) = fs::read(samples.join("S16-tags.one")) {
            let tree = read_section(&bytes, &NoFiles, &ReadOptions::default())
                .unwrap()
                .value;
            let imp = import_section(
                &tree,
                &[],
                ImportOptions {
                    notebook_name: "B9".into(),
                    source_name: "B9 T3.one".into(),
                    tags: TagSet::default(),
                    fallback_section_name: None,
                    report_page: false,
                },
            );
            let mut sec = ExportSection {
                name: "B9 T3 real tags regenerated".into(),
                tags: Some(imp.tags.clone()),
                ..ExportSection::default()
            };
            for n in &imp.nodes {
                if let ImportNode::Section(s) = n {
                    for (i, p) in s.pages.iter().enumerate() {
                        sec.pages.push(ExportPage {
                            title: format!("B9 T3 page {}", i + 1),
                            level: 1,
                            created: Some(1_760_000_000),
                            modified: Some(1_760_003_600),
                            source: p.text.clone(),
                            ..ExportPage::default()
                        });
                    }
                }
            }
            let tree = export_section(&sec, &NoMedia, &mut ExportReport::default());
            let w = write_section(&tree, &WriteOptions::default()).unwrap();
            assert!(strict::check(&w.bytes).is_empty());
            fs::write(dir.join("B9-T3-real-tags-regenerated.one"), w.bytes).unwrap();
            names.push("B9-T3-real-tags-regenerated.one".to_owned());
        }
    }

    // C1: control.
    let sec = ExportSection {
        name: "B9 C1 plain".into(),
        pages: vec![ExportPage {
            title: "B9 C1 plain".into(),
            level: 1,
            created: Some(1_760_000_000),
            modified: Some(1_760_003_600),
            source: "This is one line of plain text.\n".into(),
            ..ExportPage::default()
        }],
        ..ExportSection::default()
    };
    let tree = export_section(&sec, &NoMedia, &mut ExportReport::default());
    let w = write_section(&tree, &WriteOptions::default()).unwrap();
    assert!(strict::check(&w.bytes).is_empty());
    fs::write(dir.join("B9-C1-control.one"), w.bytes).unwrap();
    names.push("B9-C1-control.one".to_owned());

    fs::write(dir.join("CHECKLIST.txt"), CHECKLIST).unwrap();
    let _ = fs::remove_dir_all(&work);
    names
}

#[test]
#[ignore]
fn write_batch9_for_the_maintainer() {
    let Ok(dir) = std::env::var("NOTECRAFT_WRITER_OUT") else {
        return;
    };
    let samples = std::env::var("NOTECRAFT_ONENOTE_SAMPLES")
        .ok()
        .map(PathBuf::from);
    let names = write_batch9(&PathBuf::from(dir), samples.as_deref());
    eprintln!("batch 9: {} items: {names:?}", names.len());
}

/// The synthetic items of batch 9 are strict clean and read back with what they should have.
#[test]
fn batch9_synthetic_items_are_strict_and_read_back() {
    let dir = std::env::temp_dir().join(format!("nc-batch9-out-{}", std::process::id()));
    let names = write_batch9(&dir, None);
    assert_eq!(names.len(), 4, "{names:?}");
    // E1: page 1 has two strokes and three shapes, page 3 only strokes.
    let folder = dir.join("B9-E1-engine-drawn-notebook");
    let one = fs::read_dir(&folder)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().and_then(|x| x.to_str()) == Some("one"))
        .unwrap();
    let bytes = fs::read(one).unwrap();
    assert!(strict::check(&bytes).is_empty());
    let s = read_section(&bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    let count = |p: &Page| {
        let (mut strokes, mut shapes) = (0, 0);
        for c in &p.content {
            if let PageContent::Ink(g) = c {
                if g.shape.is_some() {
                    shapes += 1;
                } else {
                    strokes += g.strokes.len();
                }
            }
        }
        (strokes, shapes)
    };
    assert_eq!(count(&s.pages[0]), (2, 3));
    assert_eq!(count(&s.pages[1]), (0, 0));
    let (strokes, shapes) = count(&s.pages[2]);
    assert!(strokes >= 2 && shapes == 0, "{strokes} {shapes}");
    // T1: every tag has its own shape.
    let bytes = fs::read(dir.join("B9-T1-custom-tag-icons.one")).unwrap();
    let t1 = read_section(&bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    let mut shapes: Vec<u16> = Vec::new();
    for p in &t1.pages {
        for c in &p.content {
            if let PageContent::Outline(o) = c {
                for k in &o.children {
                    if let OutlineChild::Element(e) = k {
                        if let Some(ElementContent::Text(t)) = e.content.first() {
                            shapes.extend(t.tags.iter().map(|t| t.shape));
                        }
                    }
                }
            }
        }
    }
    assert_eq!(shapes.len(), 22);
    let mut unique = shapes.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), 22, "{shapes:?}");
    let _ = fs::remove_dir_all(&dir);
}
