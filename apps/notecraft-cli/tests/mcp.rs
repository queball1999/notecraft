//! Spawns the built `notecraft-cli mcp` and talks to it over its real stdin and stdout, as an
//! MCP client would (PR 3.15). The protocol itself is covered in `src/mcp/tests.rs`.
// Test code: clippy only exempts #[test] functions, not their helpers.
#![allow(clippy::unwrap_used)]

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{json, Value};

struct Client {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
}

impl Client {
    fn start(args: &[&str]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_notecraft-cli"))
            .args(args)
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

    fn send(&mut self, message: &Value) {
        let stdin = self.stdin.as_mut().unwrap();
        writeln!(stdin, "{message}").unwrap();
        stdin.flush().unwrap();
    }

    fn read(&mut self) -> Value {
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }

    fn ask(&mut self, id: u64, method: &str, params: Value) -> Value {
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        self.read()
    }

    /// Close stdin and wait for the exit code.
    fn finish(mut self) -> i32 {
        drop(self.stdin.take());
        self.child.wait().unwrap().code().unwrap()
    }
}

fn notebook() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("Work")).unwrap();
    std::fs::write(
        dir.path().join("Work/Plan.md"),
        "# Plan\n\nBudget review.\n",
    )
    .unwrap();
    dir
}

#[test]
fn a_client_can_handshake_list_call_and_read_over_real_stdio() {
    let dir = notebook();
    let path = dir.path().to_str().unwrap();
    let mut client = Client::start(&["--notebook", path, "mcp"]);

    let init = client.ask(
        1,
        "initialize",
        json!({ "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": { "name": "e2e", "version": "1" } }),
    );
    assert_eq!(init["result"]["serverInfo"]["name"], "notecraft");
    client.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    assert_eq!(client.ask(2, "ping", json!({}))["result"], json!({}));

    let tools = client.ask(3, "tools/list", json!({}));
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"search_notes"));
    assert!(!names.contains(&"delete_page"));

    let made = client.ask(
        4,
        "tools/call",
        json!({ "name": "create_note", "arguments": {
            "section": "Work", "title": "Made", "markdown": "Written over stdio\n" } }),
    );
    assert_eq!(made["result"]["isError"], false, "{made}");
    assert!(std::fs::read_to_string(dir.path().join("Work/Made.md"))
        .unwrap()
        .contains("Written over stdio"));

    let found = client.ask(
        5,
        "tools/call",
        json!({ "name": "search_notes", "arguments": { "query": "stdio" } }),
    );
    let hits: Value =
        serde_json::from_str(found["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(hits["count"], 1);

    let refused = client.ask(
        6,
        "tools/call",
        json!({ "name": "delete_page", "arguments": { "page": "Plan" } }),
    );
    assert_eq!(refused["result"]["isError"], true);
    assert_eq!(
        refused["result"]["structuredContent"]["error"]["code"],
        "destructive_refused"
    );
    assert!(dir.path().join("Work/Plan.md").is_file());

    let resources = client.ask(7, "resources/list", json!({}));
    let uri = resources["result"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["description"] == "Work/Plan.md")
        .unwrap()["uri"]
        .as_str()
        .unwrap()
        .to_owned();
    let read = client.ask(8, "resources/read", json!({ "uri": uri }));
    assert_eq!(
        read["result"]["contents"][0]["text"],
        "# Plan\n\nBudget review.\n"
    );

    // A broken line does not end the session.
    let stdin = client.stdin.as_mut().unwrap();
    writeln!(stdin, "{{oops").unwrap();
    stdin.flush().unwrap();
    assert_eq!(client.read()["error"]["code"], -32700);
    assert_eq!(client.ask(9, "ping", json!({}))["result"], json!({}));

    // Closing stdin ends the server cleanly.
    assert_eq!(client.finish(), 0);
}

#[test]
fn allow_destructive_turns_the_delete_tools_on() {
    let dir = notebook();
    let path = dir.path().to_str().unwrap();
    let mut client = Client::start(&["--notebook", path, "mcp", "--allow-destructive"]);
    client.ask(1, "initialize", json!({}));
    let tools = client.ask(2, "tools/list", json!({}));
    assert!(tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["name"] == "delete_page"));
    let deleted = client.ask(
        3,
        "tools/call",
        json!({ "name": "delete_page", "arguments": { "page": "Plan" } }),
    );
    assert_eq!(deleted["result"]["isError"], false, "{deleted}");
    assert!(!dir.path().join("Work/Plan.md").exists());
    assert_eq!(client.finish(), 0);
}

#[test]
fn startup_problems_exit_with_the_usual_codes() {
    let missing = Command::new(env!("CARGO_BIN_EXE_notecraft-cli"))
        .args(["--notebook", "/no/such/notebook/folder", "mcp"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(3));
    let connect = Command::new(env!("CARGO_BIN_EXE_notecraft-cli"))
        .args(["mcp", "--connect", "1234"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(connect.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&connect.stderr).contains("post-parity"));
    let unknown = Command::new(env!("CARGO_BIN_EXE_notecraft-cli"))
        .args(["mcp", "--nope"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(unknown.status.code(), Some(2));
}

#[test]
fn the_server_reads_nothing_but_stdin_and_writes_only_json_lines_to_stdout() {
    let dir = notebook();
    let path = dir.path().to_str().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_notecraft-cli"))
        .args(["--notebook", path, "--log-level", "info", "mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    writeln!(stdin, r#"{{"jsonrpc":"2.0","id":1,"method":"initialize"}}"#).unwrap();
    writeln!(
        stdin,
        r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"read_page","arguments":{{"page":"Plan"}}}}}}"#
    )
    .unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 2);
    for line in stdout.lines() {
        let _: Value = serde_json::from_str(line).unwrap();
    }
    // The log names tools and timing, never page content.
    let log = String::from_utf8(output.stderr).unwrap();
    assert!(log.contains("tools/call read_page ok"), "{log}");
    assert!(!log.contains("Budget review"), "{log}");
}
