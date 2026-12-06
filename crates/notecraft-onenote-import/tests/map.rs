//! Mapping tests: spec made OneNote trees (docs/onenote-import.md section 5) in, page text out.
//! Each test names the mapping table row it covers (docs/onenote-import.md section 11.3).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::sync::Arc;

use notecraft_markdown::TagSet;
use notecraft_onenote::tree::*;
use notecraft_onenote::{ReadError, ReadErrorKind, ReadWarning, WarnKind};
use notecraft_onenote_import::{
    import_notebook, import_section, ImportNode, ImportOptions, ImportPage, Imported,
};

fn opts() -> ImportOptions {
    ImportOptions {
        notebook_name: "Notes".into(),
        source_name: "Notes.one".into(),
        tags: TagSet::default(),
        fallback_section_name: None,
        report_page: true,
    }
}

fn run_of(text: &str, format: CharFormat) -> TextRun {
    TextRun {
        text: text.into(),
        format,
    }
}

fn rich(text: &str) -> RichText {
    RichText {
        text: text.into(),
        runs: vec![run_of(text, CharFormat::default())],
        ..RichText::default()
    }
}

fn element(content: Vec<ElementContent>) -> OutlineChild {
    OutlineChild::Element(Box::new(OutlineElement {
        content,
        ..OutlineElement::default()
    }))
}

fn para(text: &str) -> OutlineChild {
    element(vec![ElementContent::Text(rich(text))])
}

fn item(text: &str, numbered: bool, children: Vec<OutlineChild>) -> OutlineChild {
    OutlineChild::Element(Box::new(OutlineElement {
        lists: vec![ListItem {
            numbered,
            number_style: numbered.then_some(0),
            ..ListItem::default()
        }],
        content: vec![ElementContent::Text(rich(text))],
        children,
        ..OutlineElement::default()
    }))
}

fn outline(children: Vec<OutlineChild>) -> PageContent {
    PageContent::Outline(Outline {
        x: Some(1.0),
        y: Some(2.0),
        width: Some(6.0),
        children,
        ..Outline::default()
    })
}

fn page(title: &str, level: u8, content: Vec<PageContent>) -> Page {
    Page {
        title: title.into(),
        level,
        created: Some(1_262_347_200),
        modified: Some(1_262_350_800),
        content,
        ..Page::default()
    }
}

fn section(name: &str, pages: Vec<Page>) -> Section {
    Section {
        display_name: Some(name.into()),
        pages,
        ..Section::default()
    }
}

fn import(pages: Vec<Page>) -> Imported {
    import_section(&section("Work", pages), &[], opts())
}

fn work(imp: &Imported) -> &notecraft_onenote_import::ImportSection {
    imp.nodes
        .iter()
        .find_map(|n| match n {
            ImportNode::Section(s) if s.name == "Work" => Some(s),
            _ => None,
        })
        .expect("Work section")
}

fn first(imp: &Imported) -> &ImportPage {
    work(imp).pages.first().expect("a page")
}

fn report(imp: &Imported) -> &str {
    match imp.nodes.first() {
        Some(ImportNode::Section(s)) => &s.pages[0].text,
        _ => panic!("no report"),
    }
}

// Row "Section", "Page", "Page metadata".
#[test]
fn structure_levels_titles_and_dates() {
    let imp = import(vec![
        page("Top", 1, vec![outline(vec![para("a")])]),
        page("Sub", 2, vec![outline(vec![para("b")])]),
        page("Deep", 3, vec![outline(vec![para("c")])]),
        page("Too deep", 9, vec![outline(vec![para("d")])]),
    ]);
    let s = work(&imp);
    let levels: Vec<u8> = s.pages.iter().map(|p| p.level).collect();
    assert_eq!(levels, [0, 1, 2, 2]);
    assert_eq!(s.pages[0].file, "Top.notecraft");
    assert!(s.pages[0]
        .text
        .starts_with("---\ncreated: 2010-01-01T12:00:00Z\nmodified: 2010-01-01T13:00:00Z\n---\n"));
    assert_eq!(imp.summary.pages, 4);
    // The report is first.
    assert!(matches!(&imp.nodes[0], ImportNode::Section(s) if s.name == "Import report"));
}

// A title that cannot be a file name keeps its title in frontmatter; repeats get numbers.
#[test]
fn titles_and_file_names() {
    let imp = import(vec![
        page("A/B", 1, vec![outline(vec![para("x")])]),
        page("A/B", 1, vec![outline(vec![para("y")])]),
        page("", 1, vec![outline(vec![para("z")])]),
    ]);
    let s = work(&imp);
    assert_eq!(s.pages[0].file, "A-B.notecraft");
    assert!(s.pages[0].text.contains("title: A/B\n"));
    assert_eq!(s.pages[1].file, "A-B 2.notecraft");
    assert_eq!(s.pages[2].file, "Untitled Page.notecraft");
}

// Row "Outline": position and width go to the canvas block (half inch is 48 units).
#[test]
fn outline_position_and_width() {
    let imp = import(vec![page("P", 1, vec![outline(vec![para("hello")])])]);
    let t = &first(&imp).text;
    assert!(t.contains("<!-- notecraft:container id=c1 -->\nhello\n"));
    assert!(t.contains("```notecraft-canvas"));
    assert!(t.contains("\"c1\""));
    assert!(t.contains("48"), "{t}");
    assert!(t.contains("96"), "{t}");
    assert!(t.contains("288"), "{t}");
}

// A page with no positions at all stays a plain .md page.
#[test]
fn an_unpositioned_page_is_markdown() {
    let o = PageContent::Outline(Outline {
        children: vec![para("plain")],
        ..Outline::default()
    });
    let imp = import(vec![page("P", 1, vec![o])]);
    assert_eq!(first(&imp).file, "P.md");
    assert!(!first(&imp).text.contains("notecraft-canvas"));
}

// Row "Rich text".
#[test]
fn character_formatting() {
    let mut rt = RichText::default();
    let f = |b, i| CharFormat {
        bold: b,
        italic: i,
        ..CharFormat::default()
    };
    rt.runs = vec![
        run_of("plain ", CharFormat::default()),
        run_of("bold ", f(true, false)),
        run_of("both", f(true, true)),
        run_of(
            " struck",
            CharFormat {
                strikethrough: true,
                underline: true,
                ..CharFormat::default()
            },
        ),
        run_of(
            " red",
            CharFormat {
                color: Some(Rgb(255, 0, 0)),
                highlight: Some(Rgb(0, 255, 0)),
                ..CharFormat::default()
            },
        ),
    ];
    let imp = import(vec![page(
        "P",
        1,
        vec![outline(vec![element(vec![ElementContent::Text(rt)])])],
    )]);
    let t = &first(&imp).text;
    assert!(t.contains("plain **bold** ***both***"), "{t}");
    assert!(t.contains("<u>~~struck~~</u>"), "{t}");
    assert!(t.contains("#FF0000"), "{t}");
    assert!(t.contains("#00FF00"), "{t}");
}

// Row "Rich text": the most common font and size of the page is not written on every run.
#[test]
fn body_font_and_size_are_not_repeated() {
    let body = CharFormat {
        font: Some("Calibri".into()),
        size: Some(22),
        ..CharFormat::default()
    };
    let big = CharFormat {
        font: Some("Calibri".into()),
        size: Some(40),
        ..CharFormat::default()
    };
    let rt = RichText {
        text: "ab".into(),
        runs: vec![run_of("body text here ", body), run_of("BIG", big)],
        ..RichText::default()
    };
    let imp = import(vec![page(
        "P",
        1,
        vec![outline(vec![element(vec![ElementContent::Text(rt)])])],
    )]);
    let t = &first(&imp).text;
    assert!(
        t.contains("body text here <span style=\"font-size:20pt\">BIG</span>"),
        "{t}"
    );
    assert!(!t.contains("Calibri"), "{t}");
}

// Row "Styles" (decision 8).
#[test]
fn style_names_become_headings_code_and_quotes() {
    let styled = |text: &str, style: &str| {
        let mut rt = rich(text);
        rt.style = Some(style.into());
        element(vec![ElementContent::Text(rt)])
    };
    let imp = import(vec![page(
        "P",
        1,
        vec![outline(vec![
            styled("Big", "Heading 1"),
            styled("Smaller", "Heading 3"),
            styled("let a = 1;", "Code"),
            styled("let b = 2;", "Code"),
            styled("Said once", "Quote"),
            styled("Custom", "My Style"),
            para("tail"),
        ])],
    )]);
    let t = &first(&imp).text;
    assert!(t.contains("# Big\n\n### Smaller\n"), "{t}");
    assert!(t.contains("```\nlet a = 1;\nlet b = 2;\n```"), "{t}");
    assert!(t.contains("> Said once"), "{t}");
    assert!(t.contains("Custom\n\ntail"), "{t}");
}

// Row "Rich text": alignment.
#[test]
fn alignment_comment_goes_above_the_paragraph() {
    let mut rt = rich("centered");
    rt.alignment = Some(1);
    let imp = import(vec![page(
        "P",
        1,
        vec![outline(vec![element(vec![ElementContent::Text(rt)])])],
    )]);
    assert!(first(&imp)
        .text
        .contains("<!-- notecraft:align=center -->\n\ncentered"));
}

// Row "Bullet and number lists".
#[test]
fn bullet_and_number_lists_with_levels() {
    let imp = import(vec![page(
        "P",
        1,
        vec![outline(vec![
            item("one", false, vec![item("inner", false, vec![])]),
            item("two", false, vec![]),
            para("break"),
            item("first", true, vec![item("sub", true, vec![])]),
            item("second", true, vec![]),
        ])],
    )]);
    let t = &first(&imp).text;
    assert!(t.contains("- one\n  - inner\n- two\n"), "{t}");
    assert!(t.contains("1. first\n   1. sub\n2. second"), "{t}");
}

// Row "Bullet and number lists": another number style is written with digits and reported.
#[test]
fn other_number_styles_are_reported() {
    let mut e = OutlineElement {
        content: vec![ElementContent::Text(rich("a"))],
        ..OutlineElement::default()
    };
    e.lists = vec![ListItem {
        numbered: true,
        number_style: Some(4),
        ..ListItem::default()
    }];
    let imp = import(vec![page(
        "P",
        1,
        vec![outline(vec![OutlineChild::Element(Box::new(e))])],
    )]);
    assert!(first(&imp).text.contains("1. a"));
    assert!(report(&imp).contains("Numbered lists with another number style"));
}

// Row "Tables" and decision 12.
#[test]
fn tables_become_gfm_tables_and_formatting_is_reported() {
    let cell = |t: &str, shade: bool| TableCell {
        shading: shade.then_some(Rgb(1, 2, 3)),
        content: vec![para(t)],
    };
    let table = Table {
        rows: 2,
        columns: 2,
        column_widths: vec![3.0, 4.0],
        borders_visible: false,
        cells: vec![
            vec![cell("a", true), cell("b | c", false)],
            vec![cell("d", false), cell("e", false)],
        ],
        tags: vec![],
    };
    let imp = import(vec![page(
        "P",
        1,
        vec![outline(vec![element(vec![ElementContent::Table(table)])])],
    )]);
    let t = &first(&imp).text;
    assert!(
        t.contains("|  |  |\n| --- | --- |\n| a | b \\| c |\n| d | e |"),
        "{t}"
    );
    assert_eq!(imp.summary.tables, 1);
    assert!(report(&imp).contains("Table column widths, shading, and borders"));
}

// Row "Pictures": inline in a container, sized, with alt text; the same picture twice is one file.
#[test]
fn pictures_inline_and_placed() {
    let data = Arc::new(vec![1u8, 2, 3]);
    let img = |placed: bool| Image {
        data: Some(data.clone()),
        format: ImageFormat::Png,
        alt_text: Some("A cat".into()),
        file_name: Some("cat.png".into()),
        hyperlink: None,
        width: Some(4.0),
        height: Some(2.0),
        max_width: None,
        max_height: None,
        x: placed.then_some(3.0),
        y: placed.then_some(5.0),
        is_background: false,
        tags: vec![],
    };
    let imp = import(vec![page(
        "P",
        1,
        vec![
            outline(vec![element(vec![ElementContent::Image(img(false))])]),
            PageContent::Image(img(true)),
        ],
    )]);
    let p = first(&imp);
    assert_eq!(p.attachments.len(), 1, "one file for the same picture");
    let tok = &p.attachments[0].token;
    assert_eq!(p.attachments[0].name, "cat.png");
    assert!(
        p.text
            .contains(&format!("![A cat]({tok})<!-- notecraft:width=192 -->")),
        "{}",
        p.text
    );
    // The placed copy is the second occurrence.
    assert!(
        p.text.contains("\"nth\": 1") || p.text.contains("\"nth\":1"),
        "{}",
        p.text
    );
    assert_eq!(imp.summary.pictures, 2);
}

// Row "Pictures": formats NoteCraft cannot show are kept as files and reported.
#[test]
fn an_emf_picture_is_a_file_with_a_report_line() {
    let img = Image {
        data: Some(Arc::new(vec![9])),
        format: ImageFormat::Emf,
        alt_text: None,
        file_name: None,
        hyperlink: None,
        width: None,
        height: None,
        max_width: None,
        max_height: None,
        x: None,
        y: None,
        is_background: false,
        tags: vec![],
    };
    let imp = import(vec![page(
        "P",
        1,
        vec![outline(vec![element(vec![ElementContent::Image(img)])])],
    )]);
    let p = first(&imp);
    assert_eq!(p.attachments[0].name, "picture.emf");
    assert!(p.text.contains("[picture.emf](import-attachment-0-end)"));
    assert!(report(&imp).contains("Pictures NoteCraft cannot display"));
}

// Row "Embedded files".
#[test]
fn files_become_links_and_no_data_is_reported() {
    let f = |data: Option<Vec<u8>>| EmbeddedFile {
        name: Some("budget".into()),
        extension: Some("xlsx".into()),
        data: data.map(Arc::new),
        ..EmbeddedFile::default()
    };
    let imp = import(vec![page(
        "P",
        1,
        vec![
            outline(vec![element(vec![ElementContent::File(f(Some(vec![7])))])]),
            PageContent::File(f(None)),
        ],
    )]);
    let p = first(&imp);
    assert_eq!(p.attachments[0].name, "budget.xlsx");
    assert!(p.text.contains("[budget.xlsx](import-attachment-0-end)"));
    assert_eq!(imp.summary.files, 1);
    assert!(report(&imp).contains("Pictures and files with no data"));
}

// Row "Note tags" and "To Do state".
#[test]
fn tags_default_custom_and_to_do() {
    let tagged = |text: &str, tag: NoteTag| {
        let mut rt = rich(text);
        rt.tags = vec![tag];
        element(vec![ElementContent::Text(rt)])
    };
    let def = |label: &str, shape, checkable, completed| NoteTag {
        label: Some(label.into()),
        shape,
        checkable,
        completed,
        ..NoteTag::default()
    };
    let imp = import(vec![page(
        "P",
        1,
        vec![outline(vec![
            tagged("call", def("Important", 13, false, false)),
            tagged("open task", def("To Do", 1, true, false)),
            tagged("done task", def("To Do", 1, true, true)),
            tagged("special", def("Ship it", 40, false, false)),
        ])],
    )]);
    let text = &first(&imp).text;
    assert!(text.contains("#important call"), "{text}");
    assert!(text.contains("- [ ] open task\n- [x] done task"), "{text}");
    assert!(text.contains("#ship-it special"), "{text}");
    assert_eq!(imp.custom_tags, ["ship-it"]);
    assert!(imp.tags.get("ship-it").is_some());
    assert_eq!(imp.summary.tags, 4);
    assert!(report(&imp).contains("Custom note tags (icon approximated)"));
}

// Row "Equations".
#[test]
fn equations_are_inline_math_or_plain_text() {
    let math = CharFormat {
        math: true,
        ..CharFormat::default()
    };
    let rt = RichText {
        text: "x".into(),
        runs: vec![
            run_of("see ", CharFormat::default()),
            run_of("x^2+1", math.clone()),
            run_of(" and ", CharFormat::default()),
            run_of("\\frac{", math),
        ],
        ..RichText::default()
    };
    let imp = import(vec![page(
        "P",
        1,
        vec![outline(vec![element(vec![ElementContent::Text(rt)])])],
    )]);
    let t = &first(&imp).text;
    assert!(t.contains("see $x^2+1$ and "), "{t}");
    assert!(report(&imp).contains("Equations that NoteCraft cannot typeset"));
}

// Rows "Hyperlinks" and "`onenote:` links" (decision 9).
#[test]
fn links_to_pages_in_the_notebook_become_page_links() {
    let link = CharFormat {
        hyperlink: true,
        ..CharFormat::default()
    };
    let mut a = page("Target", 1, vec![outline(vec![para("t")])]);
    a.guid = Some("{11111111-2222-3333-4444-555555555555}".into());
    let rt = RichText {
        text: "".into(),
        runs: vec![
            run_of(
                "onenote:#T&page-id={11111111-2222-3333-4444-555555555555}",
                link.clone(),
            ),
            run_of(" ", CharFormat::default()),
            run_of(
                "onenote:#X&page-id={99999999-2222-3333-4444-555555555555}",
                link.clone(),
            ),
            run_of(" and a word", link),
        ],
        ..RichText::default()
    };
    let b = page(
        "Source",
        1,
        vec![outline(vec![element(vec![ElementContent::Text(rt)])])],
    );
    let imp = import(vec![a, b]);
    let t = &work(&imp).pages[1].text;
    assert!(t.contains("[[Target]] "), "{t}");
    assert!(t.contains("onenote:#X"), "{t}");
    assert_eq!(imp.summary.links_rewritten, 1);
    let r = report(&imp);
    assert!(r.contains("Links to pages outside this notebook"));
    assert!(r.contains("Links whose target is not known"));
    assert!(r.contains("[[Source]]"));
}

// Pages with the same name in two sections link by path.
#[test]
fn duplicate_names_link_with_the_section_path() {
    let link = CharFormat {
        hyperlink: true,
        ..CharFormat::default()
    };
    let plan = |n: &str, guid: &str| {
        let mut p = page("Plan", 1, vec![outline(vec![para(n)])]);
        p.guid = Some(guid.into());
        p
    };
    let rt = RichText {
        runs: vec![run_of(
            "onenote:#P&page-id={AAAAAAAA-0000-0000-0000-000000000002}",
            link,
        )],
        ..RichText::default()
    };
    let src = page(
        "Src",
        1,
        vec![outline(vec![element(vec![ElementContent::Text(rt)])])],
    );
    let nb = Notebook {
        name: None,
        color: None,
        entries: vec![
            NotebookEntry::Section(Box::new(section(
                "S1",
                vec![plan("1", "{AAAAAAAA-0000-0000-0000-000000000001}"), src],
            ))),
            NotebookEntry::Section(Box::new(section(
                "S2",
                vec![plan("2", "{AAAAAAAA-0000-0000-0000-000000000002}")],
            ))),
        ],
        groups: vec![],
    };
    let imp = import_notebook(&nb, &[], opts());
    let s1 = match &imp.nodes[1] {
        ImportNode::Section(s) => s,
        _ => panic!("section"),
    };
    assert!(
        s1.pages[1].text.contains("[[S2/Plan]]"),
        "{}",
        s1.pages[1].text
    );
}

// Row "Section group" (decision 7): groups come after sections, ordered as given, and are reported.
#[test]
fn groups_follow_sections_and_are_reported() {
    let nb = Notebook {
        name: None,
        color: None,
        entries: vec![NotebookEntry::Section(Box::new(section("Top", vec![])))],
        groups: vec![SectionGroup {
            name: "Archive".into(),
            color: None,
            entries: vec![NotebookEntry::Section(Box::new(section("Old", vec![])))],
            groups: vec![],
        }],
    };
    let imp = import_notebook(&nb, &[], opts());
    let names: Vec<&str> = imp
        .nodes
        .iter()
        .map(|n| match n {
            ImportNode::Section(s) => s.name.as_str(),
            ImportNode::Group(g) => g.name.as_str(),
        })
        .collect();
    assert_eq!(names, ["Import report", "Top", "Archive"]);
    assert_eq!(imp.summary.groups, 1);
    assert!(report(&imp).contains("1 section groups, ordered by name"));
}

// Decisions 4 and 11: deleted, conflict, encrypted, and unreadable things are skipped and listed.
#[test]
fn skipped_pages_and_sections_are_counted_and_listed() {
    let mut deleted = page("Gone", 1, vec![]);
    deleted.deleted = true;
    let mut conflict = page("Twin", 1, vec![]);
    conflict.conflict = true;
    let mut locked = page("Locked", 1, vec![]);
    locked.encrypted = true;
    let mut broken = page("Broken", 1, vec![]);
    broken.unreadable = Some(ReadError::new(ReadErrorKind::Eof, 12, "Page"));
    let kept = page("Kept", 1, vec![outline(vec![para("x")])]);
    let nb = Notebook {
        name: None,
        color: None,
        entries: vec![
            NotebookEntry::Section(Box::new(section(
                "Work",
                vec![deleted, conflict, locked, broken, kept],
            ))),
            NotebookEntry::Skipped(SkippedSection {
                name: "Secret".into(),
                error: ReadError::new(ReadErrorKind::Encrypted, 0, "Header"),
            }),
        ],
        groups: vec![],
    };
    let imp = import_notebook(&nb, &[], opts());
    let s = &imp.summary;
    assert_eq!(
        (
            s.deleted_pages,
            s.conflict_pages,
            s.failed_pages,
            s.skipped_sections,
            s.pages
        ),
        (1, 1, 2, 1, 1)
    );
    let r = report(&imp);
    assert!(r.contains("Deleted pages (skipped)"));
    assert!(r.contains("Gone"));
    assert!(r.contains("Password protected sections"));
    assert!(r.contains("Unlock the section in OneNote"));
    assert!(r.contains("Secret"));
    assert!(r.contains("Pages that could not be read"));
    assert!(imp.has_findings);
}

// Decisions 1 and 12: what the reader could not read is carried into the report.
#[test]
fn reader_warnings_flow_into_the_report() {
    let mut p = page("Inky", 1, vec![outline(vec![para("x")])]);
    p.warnings = vec![
        ReadWarning::new(
            WarnKind::NotReadable,
            0,
            "content this reader cannot read: ink, shapes, or file printouts",
        ),
        ReadWarning::new(
            WarnKind::NotReadable,
            0,
            "properties the specifications do not describe were skipped: merged cells or other table settings",
        ),
        ReadWarning::new(WarnKind::MissingFileData, 5, "file {X}.onebin was not supplied"),
    ];
    let file_level = [ReadWarning::new(WarnKind::TruncatedFile, 99, "cut short")];
    let imp = import_section(&section("Work", vec![p]), &file_level, opts());
    let r = report(&imp);
    assert!(r.contains("Content NoteCraft cannot read from the file"));
    assert!(r.contains("ink, shapes, or file printouts"));
    assert!(r.contains("merged cells or other table settings"));
    assert!(r.contains("MissingFileData"));
    assert!(r.contains("TruncatedFile"));
    assert!(r.is_ascii());
}

// Row "Page size and margins".
#[test]
fn paper_size_is_written_when_it_matches() {
    let mut p = page("P", 1, vec![outline(vec![para("x")])]);
    p.width = Some(16.54);
    p.height = Some(23.39);
    let imp = import(vec![p]);
    assert!(first(&imp).text.contains("notecraft:\n  paper_size: a4\n"));
}

// No file text is lost to an empty section name; a fallback name is used.
#[test]
fn unnamed_sections_use_the_fallback_name() {
    let s = Section {
        pages: vec![],
        ..Section::default()
    };
    let mut o = opts();
    o.fallback_section_name = Some("Meeting".into());
    let imp = import_section(&s, &[], o);
    assert!(matches!(&imp.nodes[1], ImportNode::Section(s) if s.name == "Meeting"));
}

// Hostile input stays bounded: deep nesting and huge text do not panic.
#[test]
fn deep_nesting_is_bounded() {
    let mut node = para("leaf");
    for _ in 0..500 {
        node = item("x", false, vec![node]);
    }
    let imp = import(vec![page("P", 1, vec![outline(vec![node])])]);
    assert_eq!(imp.summary.pages, 1);
}

fn plain_image(data: Option<Vec<u8>>, format: ImageFormat, name: Option<&str>) -> Image {
    Image {
        data: data.map(Arc::new),
        format,
        alt_text: None,
        file_name: name.map(str::to_owned),
        hyperlink: None,
        width: None,
        height: None,
        max_width: None,
        max_height: None,
        x: None,
        y: None,
        is_background: false,
        tags: vec![],
    }
}

// A real file: a title that is only ink (21 object replacement characters) became the page
// title and the file name. It is "Untitled Page" now, and two of them are told apart.
#[test]
fn a_title_of_object_characters_is_untitled() {
    let ink = "\u{FFFC}".repeat(21);
    let imp = import(vec![
        page(&ink, 1, vec![outline(vec![para("a")])]),
        page(&ink, 1, vec![outline(vec![para("b")])]),
        page("\u{0}\u{7} \u{FFFD}", 1, vec![outline(vec![para("c")])]),
        page("///", 1, vec![outline(vec![para("d")])]),
        page("Plan \u{FFFC} A", 1, vec![outline(vec![para("e")])]),
    ]);
    let s = work(&imp);
    let files: Vec<&str> = s.pages.iter().map(|p| p.file.as_str()).collect();
    assert_eq!(
        files,
        [
            "Untitled Page.notecraft",
            "Untitled Page 2.notecraft",
            "Untitled Page 3.notecraft",
            "Untitled Page 4.notecraft",
            "Plan A.notecraft"
        ]
    );
    for p in &s.pages {
        assert!(!p.text.contains('\u{FFFC}'), "{}", p.text);
        assert!(!p.title.contains('\u{FFFC}'));
    }
    assert!(report(&imp).is_ascii());
}

// A section whose name has no readable characters is "Section 1"; one whose name is only
// characters a file name cannot hold gets a plain folder name.
#[test]
fn hollow_section_names_get_a_plain_folder_name() {
    let pages = || vec![page("P", 1, vec![outline(vec![para("x")])])];
    let imp = import_section(&section("\u{FFFC}\u{FFFC}", pages()), &[], opts());
    assert!(matches!(&imp.nodes[1], ImportNode::Section(s) if s.dir == "Section 1"));
    let imp = import_section(&section("///", pages()), &[], opts());
    assert!(matches!(&imp.nodes[1], ImportNode::Section(s) if s.dir == "Section"));
}

// A real file: pictures whose bytes were not found vanished with no count and no line.
#[test]
fn a_picture_with_no_data_is_counted_and_reported() {
    let img = plain_image(None, ImageFormat::Unknown, Some("lost.png"));
    let placed = plain_image(None, ImageFormat::Unknown, None);
    let file = EmbeddedFile {
        name: Some("sheet.pdf".into()),
        ..EmbeddedFile::default()
    };
    let imp = import(vec![page(
        "P",
        1,
        vec![
            outline(vec![element(vec![
                ElementContent::Image(img),
                ElementContent::File(file),
            ])]),
            PageContent::Image(placed),
        ],
    )]);
    assert_eq!(imp.summary.missing_data, 3);
    assert_eq!(imp.summary.pictures, 0);
    assert!(imp.has_findings);
    let r = report(&imp);
    assert!(
        r.contains("Pictures and files with no data in the file"),
        "{r}"
    );
    assert!(r.contains("picture lost.png"), "{r}");
    assert!(r.contains("file sheet.pdf"), "{r}");
    assert!(r.contains("| Pictures and files with no data | 3 |"), "{r}");
}

// The name of a picture says what its bytes are, whatever OneNote called it.
#[test]
fn a_picture_name_gets_the_extension_of_its_bytes() {
    let jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3];
    let png = vec![0x89, b'P', b'N', b'G', 1, 2, 3];
    let imp = import(vec![page(
        "P",
        1,
        vec![outline(vec![
            element(vec![ElementContent::Image(plain_image(
                Some(jpeg),
                ImageFormat::Jpeg,
                Some("Untitled picture.png"),
            ))]),
            element(vec![ElementContent::Image(plain_image(
                Some(png),
                ImageFormat::Png,
                Some("Scan 1"),
            ))]),
        ])],
    )]);
    let names: Vec<&str> = first(&imp)
        .attachments
        .iter()
        .map(|a| a.name.as_str())
        .collect();
    assert_eq!(names, ["Untitled picture.jpg", "Scan 1.png"]);
}

// Real files carry properties the specifications do not list on every page and picture, so the
// reader no longer turns them into per page report lines; ink still is one.
#[test]
fn unknown_properties_alone_make_no_report_lines() {
    let mut p = page("P", 1, vec![outline(vec![para("x")])]);
    p.warnings = vec![ReadWarning::new(
        WarnKind::UnknownProperty,
        0,
        "property 0x1c9e (type 0x5) on JCID 0x0006000b",
    )];
    let imp = import(vec![p]);
    assert!(!imp.has_findings);
    let r = report(&imp);
    assert!(!r.contains("page color, rule lines, or other page settings"));
    assert!(r.contains("Table header rows"));
}

fn ink_stroke(points: &[(i32, i32, Option<i32>)]) -> InkStroke {
    InkStroke {
        points: points
            .iter()
            .map(
                |(x, y, pressure)| notecraft_onenote::observed::ink::Sample {
                    x: *x,
                    y: *y,
                    pressure: *pressure,
                },
            )
            .collect(),
        pen: InkPen::default(),
    }
}

// Row "Ink strokes", pens (observed): color, width in hundredths of a millimeter, highlighter.
#[test]
fn ink_pens_set_color_width_and_tool() {
    let mut red = ink_stroke(&[(0, 0, None), (100, 100, None)]);
    red.pen = InkPen {
        color: Some(Rgb(0xE7, 0x12, 0x25)),
        width: Some(254),
        ..InkPen::default()
    };
    let mut hl = ink_stroke(&[(0, 0, None), (500, 0, None)]);
    hl.pen = InkPen {
        color: Some(Rgb(0xFF, 0xFC, 0x00)),
        width: Some(500),
        highlighter: true,
        transparency: Some(0x7F),
        ..InkPen::default()
    };
    let plain = ink_stroke(&[(0, 0, None), (100, 100, None)]);
    let g = InkGroup {
        strokes: vec![red, hl, plain],
        ..InkGroup::default()
    };
    let imp = import(vec![page("P", 1, vec![PageContent::Ink(g)])]);
    let t = &first(&imp).text;
    assert!(t.contains("#E71225"), "{t}");
    assert!(t.contains("#FFFC0080"), "{t}");
    assert!(t.contains("highlighter"), "{t}");
    assert!(t.contains("#1F1F1F"), "{t}");
    // 254 hundredths of a millimeter is 0.1 inch, 9.6 page units.
    assert!(t.contains("9.6"), "{t}");
}

// Row "Ink strokes" (observed): hundredths of a millimeter become page units (1/96 inch).
#[test]
fn ink_strokes_go_to_the_canvas() {
    let g = InkGroup {
        strokes: vec![
            ink_stroke(&[(0, 0, Some(32767)), (2540, 2540, Some(16384))]),
            ink_stroke(&[(100, 100, None)]),
        ],
        skipped: 1,
        ..InkGroup::default()
    };
    let imp = import(vec![page("P", 1, vec![PageContent::Ink(g)])]);
    let p = first(&imp);
    assert_eq!(p.file, "P.notecraft");
    assert!(p.text.contains("\"ink\""), "{}", p.text);
    // One inch is 96 page units.
    assert!(p.text.contains("96"), "{}", p.text);
    let r = report(&imp);
    assert!(r.contains("2 ink strokes"), "{r}");
    assert!(
        r.contains("1 ink strokes whose points could not be decoded"),
        "{r}"
    );
}

// Row "Shapes" (observed, docs/onenote-import.md 13.5): a shape of the gallery becomes a shape
// object with the pen of its outline, and its outline strokes are not imported as ink too.
#[test]
fn shapes_become_shape_objects_with_the_pen_of_their_outline() {
    use notecraft_onenote::observed::shape::{InkShape, InkShapeKind};
    let mut outline_stroke = ink_stroke(&[(0, 0, None), (2540, 0, None)]);
    outline_stroke.pen = InkPen {
        color: Some(Rgb(0x00, 0x4F, 0x8B)),
        width: Some(254),
        ..InkPen::default()
    };
    let rect = InkGroup {
        strokes: vec![outline_stroke],
        shape: Some(InkShape {
            kind: InkShapeKind::Rectangle,
            x: 2540,
            y: 5080,
            w: 7620,
            h: 2540,
        }),
        ..InkGroup::default()
    };
    let arrow = InkGroup {
        strokes: vec![ink_stroke(&[(0, 0, None), (100, 100, None)])],
        shape: Some(InkShape {
            kind: InkShapeKind::Arrow,
            x: 0,
            y: 0,
            w: 2540,
            h: -2540,
        }),
        ..InkGroup::default()
    };
    let imp = import(vec![page(
        "P",
        1,
        vec![PageContent::Ink(rect), PageContent::Ink(arrow)],
    )]);
    let p = first(&imp);
    assert_eq!(p.file, "P.notecraft");
    let t = &p.text;
    assert!(t.contains("\"shapes\""), "{t}");
    assert!(t.contains("\"rectangle\""), "{t}");
    assert!(t.contains("\"arrow\""), "{t}");
    assert!(t.contains("#004F8B"), "{t}");
    // No outline strokes: the page has no ink list.
    assert!(t.contains("\"ink\": []"), "{t}");
    // One inch is 96 page units: the rectangle starts at 96, 192 and is 288 wide.
    assert!(t.contains("96") && t.contains("288"), "{t}");
    assert!(report(&imp).contains("2 shapes"), "{}", report(&imp));
}

// Row "Page color and rule lines" (observed ids 1, 2, and 7; others are reported).
#[test]
fn page_color_and_rules_go_to_the_style_keys() {
    let mut p = page("P", 1, vec![outline(vec![para("x")])]);
    p.color = Some(Rgb(0xFE, 0xF8, 0xE6));
    p.rules = Some(PageRules {
        preset: 7,
        sets: vec![RuleSet {
            angle: Some(0.0),
            spacing: Some(0.1),
            color: Some([0xCA, 0xEB, 0xFD, 0xFF]),
        }],
    });
    let imp = import(vec![p]);
    let t = &first(&imp).text;
    assert!(t.contains("#FEF8E6"), "{t}");
    assert!(t.contains("paper: grid"), "{t}");
    assert!(t.contains("paper_spacing: large"), "{t}");
    assert!(t.contains("#CAEBFD"), "{t}");
    let mut q = page("Q", 1, vec![outline(vec![para("x")])]);
    q.rules = Some(PageRules {
        preset: 99,
        sets: Vec::new(),
    });
    let imp = import(vec![q]);
    assert!(!first(&imp).text.contains("paper:"));
    assert!(report(&imp).contains("rule lines preset 99 is not decoded"));
}

// Row "Text links" (observed): the target comes from the field code.
#[test]
fn link_targets_become_markdown_links() {
    let f = CharFormat {
        hyperlink: true,
        link: Some("https://example.org/a".into()),
        ..CharFormat::default()
    };
    let rt = RichText {
        text: "shown".into(),
        runs: vec![run_of("shown", f)],
        ..RichText::default()
    };
    let imp = import(vec![page(
        "P",
        1,
        vec![outline(vec![element(vec![ElementContent::Text(rt)])])],
    )]);
    let t = &first(&imp).text;
    assert!(t.contains("[shown](https://example.org/a)"), "{t}");
}

// ---- PR 3.18 follow-up (docs/onenote-import.md sections 13.8 to 13.11): structures observed in
// the maintainer's samples, built here with invented values.

// Row "Styles": the style ids OneNote for Windows writes for its built-in styles.
#[test]
fn built_in_style_ids_become_headings_quotes_and_code() {
    let styled = |text: &str, style: &str, look: bool| {
        let mut rt = rich(text);
        rt.style = Some(style.into());
        if look {
            // The gray italic look of the style itself is not copied onto the quote runs.
            rt.style_format = Some(CharFormat {
                italic: true,
                color: Some(Rgb(0x59, 0x59, 0x59)),
                ..CharFormat::default()
            });
        }
        element(vec![ElementContent::Text(rt)])
    };
    let imp = import(vec![page(
        "P",
        1,
        vec![outline(vec![
            styled("one", "h1", false),
            styled("six", "h6", false),
            styled("said", "blockquote", true),
            styled("source", "cite", true),
            styled("fn main", "code", false),
            styled("plain", "p", false),
        ])],
    )]);
    let t = &first(&imp).text;
    assert!(t.contains("# one"), "{t}");
    assert!(t.contains("###### six"), "{t}");
    assert!(t.contains("> said"), "{t}");
    assert!(t.contains("> source"), "{t}");
    assert!(!t.contains("*said*"), "{t}");
    assert!(!t.contains("color:#595959"), "{t}");
    assert!(t.contains("```\nfn main\n```"), "{t}");
    assert!(t.contains("\nplain\n"), "{t}");
}

fn merge(row: usize, column: usize, across: Option<u32>, down: Option<u32>) -> CellMerge {
    CellMerge {
        row,
        column,
        across,
        down,
    }
}

// Row "Tables": merged cells stay single cells and are counted and reported.
#[test]
fn merged_table_cells_are_split_counted_and_reported() {
    let cell = |t: &str| TableCell {
        shading: None,
        content: vec![para(t)],
    };
    let table = Table {
        rows: 2,
        columns: 2,
        column_widths: vec![],
        borders_visible: true,
        cells: vec![vec![cell("wide"), cell("")], vec![cell("a"), cell("b")]],
        tags: vec![],
    };
    let holder = OutlineChild::Element(Box::new(OutlineElement {
        content: vec![ElementContent::Table(table)],
        table_merges: vec![TableMerges {
            content_index: 0,
            cells: vec![
                merge(0, 0, Some(2), None),
                merge(0, 1, Some(0), None),
                merge(1, 1, None, Some(2)),
            ],
        }],
        ..OutlineElement::default()
    }));
    let imp = import(vec![page("P", 1, vec![outline(vec![holder])])]);
    let t = &first(&imp).text;
    assert!(t.contains("| wide |  |"), "{t}");
    assert!(t.contains("| a | b |"), "{t}");
    // Two cells start a merge; the covered cell (0 columns) does not count.
    assert_eq!(imp.summary.tables_merged, 2);
    let r = report(&imp);
    assert!(
        r.contains("Merged table cells (split into single cells)"),
        "{r}"
    );
    assert!(r.contains("2 merged cells"), "{r}");
    assert!(r.contains("| Merged table cells | 2 |"), "{r}");
}

// Row "Equations": the structure of a built-up equation (section 13.9).
fn mark(kind: u32, args: Option<u32>, ch: Option<u16>, ch2: Option<u16>) -> MathMark {
    MathMark {
        kind,
        args,
        ch,
        ch2,
    }
}

fn math_run(text: &str) -> TextRun {
    run_of(
        text,
        CharFormat {
            math: true,
            ..CharFormat::default()
        },
    )
}

fn equation(runs: Vec<(&str, MathMark)>, before: Option<&str>) -> RichText {
    let mut all: Vec<TextRun> = Vec::new();
    let mut marks: Vec<MathMark> = Vec::new();
    if let Some(text) = before {
        all.push(run_of(text, CharFormat::default()));
        marks.push(MathMark::default());
    }
    for (text, m) in runs {
        all.push(math_run(text));
        marks.push(m);
    }
    RichText {
        text: all.iter().map(|r| r.text.as_str()).collect(),
        runs: all,
        math: marks,
        ..RichText::default()
    }
}

fn sup_runs() -> Vec<(&'static str, MathMark)> {
    vec![
        ("\u{1D434}=", mark(0x9000_0000, None, None, None)),
        ("\u{FDD0}", mark(0x1F, Some(2), Some(0x5E), None)),
        ("\u{1D45F}\u{FDEE}", mark(0x1F, None, None, None)),
        ("2\u{FDEF}", mark(0x1F, Some(1), None, None)),
    ]
}

#[test]
fn a_whole_paragraph_equation_is_display_latex() {
    let rt = equation(sup_runs(), None);
    let imp = import(vec![page(
        "P",
        1,
        vec![outline(vec![element(vec![ElementContent::Text(rt)])])],
    )]);
    let t = &first(&imp).text;
    assert!(t.contains("$$A={r}^{2}$$"), "{t}");
    assert_eq!(imp.summary.equations, 1);
    assert!(!imp.has_findings);
}

#[test]
fn an_equation_inside_text_is_inline_latex() {
    let rt = equation(sup_runs(), Some("where "));
    let imp = import(vec![page(
        "P",
        1,
        vec![outline(vec![element(vec![ElementContent::Text(rt)])])],
    )]);
    let t = &first(&imp).text;
    assert!(t.contains("where $A={r}^{2}$"), "{t}");
    assert!(!t.contains("$$"), "{t}");
}

#[test]
fn an_equation_with_an_unknown_kind_stays_readable_text_and_is_reported() {
    let runs = vec![
        ("\u{FDD0}", mark(0x07, Some(2), Some(0x221A), None)),
        ("\u{1D44E}\u{FDEE}", mark(0x07, None, None, None)),
        ("\u{1D44F}\u{FDEF}", mark(0x07, Some(1), None, None)),
    ];
    let rt = equation(runs, None);
    let imp = import(vec![page(
        "P",
        1,
        vec![outline(vec![element(vec![ElementContent::Text(rt)])])],
    )]);
    let t = &first(&imp).text;
    assert!(t.contains("(a, b)"), "{t}");
    assert!(!t.contains('\u{FDD0}') && !t.contains('\u{1D44E}'), "{t}");
    assert_eq!(imp.summary.equations, 0);
    assert!(report(&imp).contains("Equations that NoteCraft cannot typeset"));
}

// Row "File printouts": the pictures are the pages of the embedded file (section 13.10).
#[test]
fn printout_pages_are_named_ordered_and_counted() {
    let png = |n: u8| vec![0x89, b'P', b'N', b'G', n, 2, 3];
    let page_image = |n: u8, y: f32| {
        let mut i = plain_image(Some(png(n)), ImageFormat::Png, Some("scan_1.pdf"));
        i.x = Some(1.0);
        i.y = Some(y);
        i.width = Some(17.0);
        i
    };
    let group = "ab".repeat(16);
    let file = EmbeddedFile {
        name: Some("Handout.pdf".into()),
        data: Some(Arc::new(b"%PDF-1.4 x".to_vec())),
        printout_group: Some(group.clone()),
        ..EmbeddedFile::default()
    };
    let mut p = page(
        "P",
        1,
        vec![
            // OneNote lists page 2 before page 1 among the page children.
            PageContent::Image(page_image(2, 30.0)),
            PageContent::Image(page_image(1, 4.0)),
            outline(vec![element(vec![ElementContent::File(file)])]),
        ],
    );
    p.printout_pages = vec![
        PrintoutPage {
            content_index: 0,
            group: group.clone(),
            page: 2,
        },
        PrintoutPage {
            content_index: 1,
            group,
            page: 1,
        },
    ];
    let imp = import(vec![p]);
    let page = first(&imp);
    let t = &page.text;
    let at = |s: &str| t.find(s).unwrap_or_else(|| panic!("{s} not in {t}"));
    assert!(at("[Handout.pdf]") < at("![Handout page 1]"), "{t}");
    assert!(at("![Handout page 1]") < at("![Handout page 2]"), "{t}");
    let names: Vec<&str> = page.attachments.iter().map(|a| a.name.as_str()).collect();
    assert!(names.contains(&"Handout page 1.png"), "{names:?}");
    assert!(names.contains(&"Handout page 2.png"), "{names:?}");
    assert_eq!(imp.summary.printouts, 1);
    assert!(report(&imp).contains("| File printouts | 1 |"));
}

#[test]
fn pictures_with_an_unknown_printout_group_stay_plain_pictures() {
    let mut img = plain_image(
        Some(vec![0x89, b'P', b'N', b'G', 1]),
        ImageFormat::Png,
        Some("pic.png"),
    );
    img.x = Some(1.0);
    img.y = Some(1.0);
    let mut p = page("P", 1, vec![PageContent::Image(img)]);
    p.printout_pages = vec![PrintoutPage {
        content_index: 0,
        group: "cd".repeat(16),
        page: 1,
    }];
    let imp = import(vec![p]);
    assert_eq!(imp.summary.printouts, 0);
    assert_eq!(first(&imp).attachments[0].name, "pic.png");
}
