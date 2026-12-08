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
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_notecraft-cli"))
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
        "# Plan\n\nBudget review with [[Notes]].\n",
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

    // Tag search needs the tag index, which a OneNote format notebook does not have yet.
    let tags = run(nb, &["search", "x", "--tag", "todo"]);
    assert_eq!(tags.status.code(), Some(2));
    assert!(text(&tags.stderr).contains("OneNote format"));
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
