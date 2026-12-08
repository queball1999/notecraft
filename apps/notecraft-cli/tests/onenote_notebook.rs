//! The command line and the MCP server on a notebook stored in OneNote format
//! (docs/onenote-write.md section 22.7). The notebook is made here from synthetic text and
//! switched with `convert`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;

use notecraft_onenote::tree::{ElementContent, Notebook, NotebookEntry, OutlineChild, PageContent};
use notecraft_onenote::write::notebook::notebook_files;
use notecraft_onenote::write::WriteOptions;
use notecraft_onenote_export::{export_section, ExportPage, ExportReport, ExportSection, NoMedia};
use serde_json::{json, Value};

/// NoteCraft's data folder for these runs, so the tests never touch the user's own.
fn data_dir() -> PathBuf {
    static DIR: OnceLock<tempfile::TempDir> = OnceLock::new();
    DIR.get_or_init(|| tempfile::tempdir().unwrap())
        .path()
        .to_path_buf()
}

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_notecraft-cli"))
        .env("NOTECRAFT_DATA_DIR", data_dir())
        .args(args)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn make(dir: &Path) {
    std::fs::create_dir_all(dir.join("Work")).unwrap();
    std::fs::write(
        dir.join("Work/Plan.md"),
        "# Plan\n\nBudget review with [[Notes]].\n\n- [ ] file taxes #todo\n",
    )
    .unwrap();
    std::fs::write(dir.join("Work/Notes.md"), "# Notes\n\nOther page.\n").unwrap();
    let out = cli(&["convert", dir.to_str().unwrap(), "--to", "onenote", "--yes"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(dir.join("Work.one").is_file());
}

fn run(nb: &str, args: &[&str]) -> Output {
    let mut all = vec!["--notebook", nb];
    all.extend_from_slice(args);
    cli(&all)
}

#[test]
fn read_commands_work_on_a_onenote_notebook() {
    let tmp = tempfile::tempdir().unwrap();
    make(tmp.path());
    let nb = tmp.path().to_str().unwrap();

    let info = run(nb, &["--json", "info"]);
    let v: Value = serde_json::from_str(text(&info.stdout).trim()).unwrap();
    assert_eq!(v["storage"], "onenote");

    let shown = run(nb, &["text", "Plan"]);
    assert!(shown.status.success(), "{}", text(&shown.stderr));
    assert!(text(&shown.stdout).contains("Budget review"));

    let found = run(nb, &["--json", "search", "budget"]);
    assert!(found.status.success(), "{}", text(&found.stderr));
    assert!(
        text(&found.stdout).contains("Plan"),
        "{}",
        text(&found.stdout)
    );

    let checked = run(nb, &["check"]);
    assert!(checked.status.success(), "{}", text(&checked.stderr));

    let html = run(nb, &["render", "Plan", "--format", "html"]);
    assert!(html.status.success(), "{}", text(&html.stderr));
    assert!(text(&html.stdout).contains("Budget review"));

    // Tag search: tagged items with no query, and pages that carry a tag with one.
    let tagged = run(nb, &["--json", "search", "--tag", "todo"]);
    assert!(tagged.status.success(), "{}", text(&tagged.stderr));
    let v: Value = serde_json::from_str(text(&tagged.stdout).trim()).unwrap();
    assert_eq!(v["count"], 1, "{v}");
    assert_eq!(v["items"][0]["tag"], "todo");
    assert_eq!(v["items"][0]["path"], "Work/Plan.md");
    assert_eq!(v["items"][0]["text"], "file taxes");
    let with_query = run(nb, &["--json", "search", "budget", "--tag", "todo"]);
    assert!(with_query.status.success(), "{}", text(&with_query.stderr));
    let v: Value = serde_json::from_str(text(&with_query.stdout).trim()).unwrap();
    assert_eq!(v["count"], 1, "{v}");
    assert_eq!(v["hits"][0]["path"], "Work/Plan.md");
    let none = run(nb, &["--json", "search", "budget", "--tag", "idea"]);
    let v: Value = serde_json::from_str(text(&none.stdout).trim()).unwrap();
    assert_eq!(v["count"], 0);
    // The index summary counts the tags.
    let index = run(nb, &["--json", "index"]);
    let v: Value = serde_json::from_str(text(&index.stdout).trim()).unwrap();
    assert_eq!(v["tagged_items"], 1, "{v}");
}

/// A OneNote notebook folder whose page `Notes` links to the page `Plan` with a OneNote page
/// link (the form OneNote writes), so the link is in the file.
fn make_linked(dir: &Path) {
    const PLAN: &str = "{2B1E64A0-5C3D-4F0A-9A57-0C6D1E2F3A4B}";
    let page = |title: &str, source: &str| ExportPage {
        title: title.into(),
        level: 1,
        created: Some(1_760_000_000),
        modified: Some(1_760_003_600),
        source: source.into(),
        ..ExportPage::default()
    };
    let section = ExportSection {
        name: "Work".into(),
        pages: vec![
            page("Plan", "Budget review.\n"),
            page(
                "Notes",
                "Second page, see [the plan](https://example.org/plan).\n",
            ),
        ],
        ..ExportSection::default()
    };
    let mut tree = export_section(&section, &NoMedia, &mut ExportReport::default());
    tree.pages[0].guid = Some(PLAN.to_owned());
    let target = format!(
        "onenote:#Plan&section-id={{AAAAAAAA-0000-0000-0000-000000000000}}&page-id={PLAN}&end"
    );
    for content in &mut tree.pages[1].content {
        let PageContent::Outline(outline) = content else {
            continue;
        };
        for child in &mut outline.children {
            let OutlineChild::Element(element) = child else {
                continue;
            };
            for part in &mut element.content {
                if let ElementContent::Text(text) = part {
                    for run in &mut text.runs {
                        if run.format.link.as_deref() == Some("https://example.org/plan") {
                            run.format.link = Some(target.clone());
                        }
                    }
                }
            }
        }
    }
    let nb = Notebook {
        name: Some("Linked".into()),
        color: None,
        entries: vec![NotebookEntry::Section(Box::new(tree))],
        groups: Vec::new(),
    };
    let (files, _) = notebook_files(&nb, &WriteOptions::default()).unwrap();
    for f in files {
        let at = dir.join(f.path.replace('\\', "/"));
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, f.data).unwrap();
    }
    std::fs::write(
        dir.join("notecraft.toml"),
        "storage = \"onenote\"\nformat = 2\nuuid = \"5d7a3e50-2f0c-4a36-8c2b-1f7a6a9d0c11\"\n",
    )
    .unwrap();
}

#[test]
fn the_mcp_server_lists_backlinks_of_a_onenote_notebook() {
    let tmp = tempfile::tempdir().unwrap();
    make_linked(tmp.path());
    let nb = tmp.path().to_str().unwrap();
    let info = run(nb, &["--json", "info"]);
    let v: Value = serde_json::from_str(text(&info.stdout).trim()).unwrap();
    assert_eq!(v["storage"], "onenote", "{v}");
    let mut client = Client::start(nb);
    client.ask(
        1,
        "initialize",
        json!({ "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": { "name": "e2e", "version": "1" } }),
    );
    let back = client.call(2, "get_backlinks", json!({ "page": "Plan" }));
    assert_eq!(back["count"], 1, "{back}");
    assert_eq!(back["backlinks"][0]["title"], "Notes");
    assert_eq!(back["backlinks"][0]["path"], "Work/Notes.md");
    let none = client.call(3, "get_backlinks", json!({ "page": "Notes" }));
    assert_eq!(none["count"], 0, "{none}");
    let links = client.call(4, "get_links", json!({ "page": "Notes" }));
    assert_eq!(links["count"], 1, "{links}");
    drop(client.stdin.take());
    client.child.wait().unwrap();
}

#[test]
fn write_commands_work_through_run_page() {
    let tmp = tempfile::tempdir().unwrap();
    make(tmp.path());
    let nb = tmp.path().to_str().unwrap();

    let appended = run(
        nb,
        &[
            "run",
            "--page",
            "Plan",
            "--cmd",
            r#"text.set_caret={"at":9999}"#,
            "--cmd",
            r#"text.insert={"text":"\nAppended line"}"#,
            "--cmd",
            r#"page.rename={"name":"Plan Two"}"#,
        ],
    );
    assert!(appended.status.success(), "{}", text(&appended.stderr));
    let shown = run(nb, &["text", "Plan Two"]);
    assert!(text(&shown.stdout).contains("Appended line"));

    let made = run(
        nb,
        &[
            "run",
            "--page",
            "Plan Two",
            "--cmd",
            r#"page.new={"title":"Fresh"}"#,
        ],
    );
    assert!(made.status.success(), "{}", text(&made.stderr));
    let info = run(nb, &["--json", "info"]);
    let v: Value = serde_json::from_str(text(&info.stdout).trim()).unwrap();
    // Plan Two, Notes, Fresh, and the conversion report page.
    assert_eq!(v["pages"], 4);

    let gone = run(nb, &["run", "--page", "Notes", "--cmd", "page.delete={}"]);
    assert!(gone.status.success(), "{}", text(&gone.stderr));
    let info = run(nb, &["--json", "info"]);
    let v: Value = serde_json::from_str(text(&info.stdout).trim()).unwrap();
    assert_eq!(v["pages"], 3);
}

struct Client {
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    stdout: BufReader<std::process::ChildStdout>,
}

impl Client {
    fn start(nb: &str) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_notecraft-cli"))
            .env("NOTECRAFT_DATA_DIR", data_dir())
            .args(["--notebook", nb, "mcp"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Self {
            child,
            stdin,
            stdout,
        }
    }

    fn ask(&mut self, id: u64, method: &str, params: Value) -> Value {
        let stdin = self.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            "{}",
            json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
        )
        .unwrap();
        stdin.flush().unwrap();
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }

    fn call(&mut self, id: u64, tool: &str, args: Value) -> Value {
        let r = self.ask(id, "tools/call", json!({ "name": tool, "arguments": args }));
        assert_eq!(r["result"]["isError"], false, "{tool}: {r}");
        let body = r["result"]["content"][0]["text"].as_str().unwrap();
        serde_json::from_str(body).unwrap_or_else(|_| Value::String(body.to_owned()))
    }
}

#[test]
fn the_mcp_server_reads_and_writes_a_onenote_notebook() {
    let tmp = tempfile::tempdir().unwrap();
    make(tmp.path());
    let nb = tmp.path().to_str().unwrap();
    let mut client = Client::start(nb);
    client.ask(
        1,
        "initialize",
        json!({ "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": { "name": "e2e", "version": "1" } }),
    );

    let listed = client.call(2, "list_pages", json!({}));
    assert_eq!(listed["count"], 3);

    let read = client.call(3, "read_page", json!({ "page": "Plan" }));
    assert!(read.to_string().contains("Budget review"), "{read}");

    let made = client.call(
        4,
        "create_note",
        json!({ "section": "Work", "title": "Via MCP", "markdown": "written by an agent\n" }),
    );
    assert!(made["saved"][0]["outcome"] == "saved", "{made}");

    client.call(
        5,
        "edit_note",
        json!({ "page": "Plan", "edits": [{ "op": "append", "text": "\nMore text.\n" }] }),
    );
    let found = client.call(6, "search_notes", json!({ "query": "agent" }));
    assert_eq!(found["count"], 1, "{found}");
    let again = client.call(7, "read_page", json!({ "page": "Plan" }));
    assert!(again.to_string().contains("More text."), "{again}");

    drop(client.stdin.take());
    client.child.wait().unwrap();
}
