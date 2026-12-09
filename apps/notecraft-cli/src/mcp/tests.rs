//! Protocol tests: the server is driven over in-memory pipes (a cursor for stdin, a vector for
//! stdout), so every test is a real conversation: JSON-RPC lines in, JSON-RPC lines out.
// Test code: clippy only exempts #[test] functions, not their helpers.
#![allow(clippy::unwrap_used)]

use std::path::Path;

use serde_json::{json, Value};

use super::rpc::{Rpc, MAX_BATCH, MAX_LINE_BYTES};
use super::tools::{Server, MAX_ARGS_BYTES, MAX_RESULT_BYTES};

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
        "Work/Plan.md",
        "# Plan\n\nSee [[Notes]] and [[Nowhere]]. #todo budget review\n",
    );
    write(
        root,
        "Work/Notes.md",
        "# Notes\n\nBudget numbers live here.\n",
    );
    write(root, "Home/Garden.md", "# Garden\n\nShed storage ideas.\n");
    write(root, "Work/data.txt", "attachment text\n");
    dir
}

/// Send `lines` (after a handshake unless `raw`) and return every reply line parsed.
fn talk_raw(root: &Path, allow: bool, input: Vec<u8>) -> Vec<Value> {
    let mut rpc = Rpc::new(Server::new(root.to_path_buf(), allow), false);
    let mut out = Vec::new();
    rpc.serve(std::io::Cursor::new(input), &mut out).unwrap();
    String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn init() -> String {
    json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize",
            "params": { "protocolVersion": "2025-06-18", "capabilities": {},
                        "clientInfo": { "name": "test", "version": "1" } } })
    .to_string()
}

/// A conversation: the handshake, then each message; the replies without the handshake's.
fn talk(root: &Path, allow: bool, messages: &[Value]) -> Vec<Value> {
    let mut input = init();
    input.push('\n');
    for m in messages {
        input.push_str(&m.to_string());
        input.push('\n');
    }
    let mut replies = talk_raw(root, allow, input.into_bytes());
    replies.remove(0);
    replies
}

fn request(id: u64, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

fn call(id: u64, tool: &str, args: Value) -> Value {
    request(id, "tools/call", json!({ "name": tool, "arguments": args }))
}

/// One tool call on a notebook, returning the whole reply.
fn one(root: &Path, allow: bool, tool: &str, args: Value) -> Value {
    talk(root, allow, &[call(1, tool, args)]).remove(0)
}

/// The JSON a successful tool call returned in its text block.
fn data(reply: &Value) -> Value {
    assert_eq!(reply["result"]["isError"], false, "{reply}");
    let text = reply["result"]["content"][0]["text"].as_str().unwrap();
    serde_json::from_str(text).unwrap()
}

/// The stable code of a failed tool call.
fn tool_error(reply: &Value) -> String {
    assert_eq!(reply["result"]["isError"], true, "{reply}");
    reply["result"]["structuredContent"]["error"]["code"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn page_id(root: &Path, path: &str) -> String {
    let pages = data(&one(root, false, "list_pages", json!({})));
    pages["pages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["path"] == path)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

// ---- handshake ----

#[test]
fn the_handshake_names_the_protocol_version_and_capabilities() {
    let dir = notebook();
    let replies = talk_raw(dir.path(), false, format!("{}\n", init()).into_bytes());
    let result = &replies[0]["result"];
    assert_eq!(replies[0]["id"], 0);
    assert_eq!(replies[0]["jsonrpc"], "2.0");
    assert_eq!(result["protocolVersion"], "2025-06-18");
    assert!(result["capabilities"]["tools"].is_object());
    assert!(result["capabilities"]["resources"].is_object());
    assert_eq!(result["serverInfo"]["name"], "notecraft");
    assert!(result["serverInfo"]["version"].is_string());
}

#[test]
fn an_older_protocol_version_is_echoed_and_an_unknown_one_gets_the_newest() {
    let dir = notebook();
    let ask = |version: &str| {
        let msg = request(1, "initialize", json!({ "protocolVersion": version }));
        talk_raw(dir.path(), false, format!("{msg}\n").into_bytes()).remove(0)
    };
    assert_eq!(ask("2024-11-05")["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(ask("1999-01-01")["result"]["protocolVersion"], "2025-06-18");
}

#[test]
fn requests_before_initialize_are_refused_except_ping() {
    let dir = notebook();
    let input = format!(
        "{}\n{}\n{}\n",
        request(1, "tools/list", json!({})),
        request(2, "ping", json!({})),
        init()
    );
    let replies = talk_raw(dir.path(), false, input.into_bytes());
    assert_eq!(replies[0]["error"]["code"], -32600);
    assert_eq!(replies[1]["result"], json!({}));
    assert!(replies[2]["result"].is_object());
}

#[test]
fn notifications_get_no_reply_and_ping_answers() {
    let dir = notebook();
    let replies = talk(
        dir.path(),
        false,
        &[
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 1 } }),
            request(7, "ping", json!({})),
        ],
    );
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0]["id"], 7);
    assert_eq!(replies[0]["result"], json!({}));
}

#[test]
fn string_ids_are_echoed() {
    let dir = notebook();
    let msg = json!({ "jsonrpc": "2.0", "id": "abc-1", "method": "ping" });
    let replies = talk(dir.path(), false, &[msg]);
    assert_eq!(replies[0]["id"], "abc-1");
}

// ---- tool list ----

fn names(reply: &Value) -> Vec<String> {
    reply["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn the_tool_list_hides_destructive_tools_until_they_are_allowed() {
    let dir = notebook();
    let list = request(1, "tools/list", json!({}));
    let safe = names(&talk(dir.path(), false, std::slice::from_ref(&list))[0]);
    for tool in [
        "list_notebooks",
        "list_pages",
        "read_page",
        "create_note",
        "edit_note",
        "draw_ink",
        "embed_attachment",
        "render_canvas",
        "search_notes",
        "get_links",
        "get_backlinks",
        "list_commands",
        "find_commands",
        "execute_command",
    ] {
        assert!(safe.contains(&tool.to_owned()), "{tool}");
    }
    assert!(!safe.contains(&"delete_page".to_owned()));
    assert!(!safe.contains(&"delete_section".to_owned()));
    let all = names(&talk(dir.path(), true, &[list])[0]);
    assert!(all.contains(&"delete_page".to_owned()));
    assert!(all.contains(&"delete_section".to_owned()));
    assert_eq!(all.len(), safe.len() + 2);
}

#[test]
fn every_tool_has_a_schema_and_a_description() {
    let dir = notebook();
    let reply = talk(dir.path(), true, &[request(1, "tools/list", json!({}))]).remove(0);
    for tool in reply["result"]["tools"].as_array().unwrap() {
        assert_eq!(tool["inputSchema"]["type"], "object", "{tool}");
        assert!(!tool["description"].as_str().unwrap().is_empty());
        assert!(tool["annotations"]["destructiveHint"].is_boolean());
    }
}

// ---- reading tools ----

#[test]
fn list_notebooks_and_list_pages_show_the_notebook() {
    let dir = notebook();
    let books = data(&one(dir.path(), false, "list_notebooks", json!({})));
    assert_eq!(books["notebooks"].as_array().unwrap().len(), 1);
    assert_eq!(books["notebooks"][0]["pages"], 3);

    let pages = data(&one(dir.path(), false, "list_pages", json!({})));
    assert_eq!(pages["total"], 3);
    assert_eq!(pages["truncated"], false);
    let paths: Vec<&str> = pages["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["path"].as_str().unwrap())
        .collect();
    assert!(paths.contains(&"Work/Plan.md") && paths.contains(&"Home/Garden.md"));

    let work = data(&one(
        dir.path(),
        false,
        "list_pages",
        json!({ "section": "Work" }),
    ));
    assert_eq!(work["total"], 2);
    let none = one(
        dir.path(),
        false,
        "list_pages",
        json!({ "section": "Nope" }),
    );
    assert_eq!(tool_error(&none), "not_found");
    let other = one(
        dir.path(),
        false,
        "list_pages",
        json!({ "notebook": "somewhere-else" }),
    );
    assert_eq!(tool_error(&other), "not_found");
}

#[test]
fn list_pages_is_bounded_and_pages_through_offset() {
    let dir = notebook();
    let first = data(&one(dir.path(), false, "list_pages", json!({ "limit": 2 })));
    assert_eq!(first["count"], 2);
    assert_eq!(first["truncated"], true);
    let rest = data(&one(
        dir.path(),
        false,
        "list_pages",
        json!({ "limit": 2, "offset": 2 }),
    ));
    assert_eq!(rest["count"], 1);
    assert_eq!(rest["truncated"], false);
    let bad = one(dir.path(), false, "list_pages", json!({ "limit": "many" }));
    assert_eq!(bad["error"]["code"], -32602);
    assert_eq!(bad["error"]["data"]["code"], "invalid_args");
}

#[test]
fn read_page_returns_markdown_or_json_by_id_path_or_link_target() {
    let dir = notebook();
    let md = one(
        dir.path(),
        false,
        "read_page",
        json!({ "page": "Work/Notes.md" }),
    );
    assert_eq!(
        md["result"]["content"][0]["text"],
        "# Notes\n\nBudget numbers live here.\n"
    );
    let id = page_id(dir.path(), "Home/Garden.md");
    for query in [id.as_str(), "Garden", "home/garden"] {
        let reply = one(
            dir.path(),
            false,
            "read_page",
            json!({ "page": query, "format": "json" }),
        );
        let page = data(&reply);
        assert_eq!(page["path"], "Home/Garden.md");
        assert_eq!(page["title"], "Garden");
        assert!(page["plain_text"]
            .as_str()
            .unwrap()
            .contains("Shed storage"));
        assert_eq!(page["truncated"], false);
    }
    let missing = one(dir.path(), false, "read_page", json!({ "page": "Nope" }));
    assert_eq!(tool_error(&missing), "not_found");
    let bad_format = one(
        dir.path(),
        false,
        "read_page",
        json!({ "page": "Notes", "format": "xml" }),
    );
    assert_eq!(bad_format["error"]["code"], -32602);
}

#[test]
fn a_name_shared_by_two_pages_is_ambiguous() {
    let dir = notebook();
    write(dir.path(), "Home/Notes.md", "# Home notes\n");
    let reply = one(dir.path(), false, "read_page", json!({ "page": "Notes" }));
    assert_eq!(tool_error(&reply), "ambiguous");
}

#[test]
fn search_notes_finds_text_and_tags() {
    let dir = notebook();
    let found = data(&one(
        dir.path(),
        false,
        "search_notes",
        json!({ "query": "budget" }),
    ));
    assert_eq!(found["count"], 2);
    assert!(found["hits"][0]["snippet"].is_string());
    let tagged = data(&one(
        dir.path(),
        false,
        "search_notes",
        json!({ "query": "budget", "tags": ["#todo"] }),
    ));
    assert_eq!(tagged["count"], 1);
    assert_eq!(tagged["hits"][0]["path"], "Work/Plan.md");
    let only_tags = data(&one(
        dir.path(),
        false,
        "search_notes",
        json!({ "tags": ["todo"] }),
    ));
    assert_eq!(only_tags["items"][0]["tag"], "todo");
    let limited = data(&one(
        dir.path(),
        false,
        "search_notes",
        json!({ "query": "budget", "limit": 1 }),
    ));
    assert_eq!(limited["count"], 1);
    assert_eq!(limited["truncated"], true);
    let scoped = data(&one(
        dir.path(),
        false,
        "search_notes",
        json!({ "query": "budget", "scope": "page", "in": "Work/Notes.md" }),
    ));
    assert_eq!(scoped["count"], 1);
    assert_eq!(scoped["hits"][0]["path"], "Work/Notes.md");
    let empty = one(dir.path(), false, "search_notes", json!({}));
    assert_eq!(empty["error"]["code"], -32602);
}

#[test]
fn links_and_backlinks_follow_page_links() {
    let dir = notebook();
    let links = data(&one(
        dir.path(),
        false,
        "get_links",
        json!({ "page": "Plan" }),
    ));
    assert_eq!(links["count"], 2);
    let by_target = |target: &str| {
        links["links"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["target"] == target)
            .unwrap()
            .clone()
    };
    assert_eq!(by_target("Notes")["status"], "resolved");
    assert_eq!(by_target("Notes")["path"], "Work/Notes.md");
    assert_eq!(by_target("Nowhere")["status"], "unresolved");
    let back = data(&one(
        dir.path(),
        false,
        "get_backlinks",
        json!({ "page": "Notes" }),
    ));
    assert_eq!(back["count"], 1);
    assert_eq!(back["backlinks"][0]["path"], "Work/Plan.md");
    let none = data(&one(
        dir.path(),
        false,
        "get_backlinks",
        json!({ "page": "Garden" }),
    ));
    assert_eq!(none["count"], 0);
}

#[test]
fn render_canvas_returns_a_png_or_a_pdf_as_base64() {
    let dir = notebook();
    let png = one(
        dir.path(),
        false,
        "render_canvas",
        json!({ "page": "Notes" }),
    );
    let block = &png["result"]["content"][0];
    assert_eq!(block["type"], "image");
    assert_eq!(block["mimeType"], "image/png");
    // The base64 of the PNG signature.
    assert!(block["data"].as_str().unwrap().starts_with("iVBORw0KGgo"));
    let pdf = one(
        dir.path(),
        false,
        "render_canvas",
        json!({ "page": "Notes", "format": "pdf" }),
    );
    let block = &pdf["result"]["content"][0];
    assert_eq!(block["resource"]["mimeType"], "application/pdf");
    // The base64 of "%PDF-".
    assert!(block["resource"]["blob"]
        .as_str()
        .unwrap()
        .starts_with("JVBERi0"));
    let scaled = one(
        dir.path(),
        false,
        "render_canvas",
        json!({ "page": "Notes", "scale": 2 }),
    );
    assert_eq!(scaled["error"]["code"], -32602);
    let bad = one(
        dir.path(),
        false,
        "render_canvas",
        json!({ "page": "Notes", "format": "gif" }),
    );
    assert_eq!(bad["error"]["code"], -32602);
}

#[test]
fn list_commands_lists_the_registry_and_marks_what_is_refused() {
    let dir = notebook();
    let list = data(&one(dir.path(), false, "list_commands", json!({})));
    let commands = list["commands"].as_array().unwrap();
    let find = |id: &str| commands.iter().find(|c| c["id"] == id).unwrap();
    assert_eq!(find("page.new")["available"], true);
    assert_eq!(find("page.delete")["destructive"], true);
    assert_eq!(find("page.delete")["available"], false);
    assert_eq!(find("file.open")["available"], false);
    assert_eq!(find("draw.ink_to_text")["status"], "coming_soon");
    assert!(find("page.new")["args"].is_array());
    let allowed = data(&one(dir.path(), true, "list_commands", json!({})));
    let delete = allowed["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "page.delete")
        .unwrap()
        .clone();
    assert_eq!(delete["available"], true);
}

#[test]
fn find_commands_ranks_matches_and_carries_schemas() {
    let dir = notebook();
    let found = data(&one(
        dir.path(),
        false,
        "find_commands",
        json!({ "query": "theme", "limit": 5 }),
    ));
    let commands = found["commands"].as_array().unwrap();
    assert!(commands.len() <= 5);
    assert_eq!(commands[0]["id"], "view.theme.set");
    assert_eq!(
        commands[0]["input_schema"]["properties"]["preset"]["type"],
        "string"
    );
    assert_eq!(commands[0]["available"], true);
    let delete = data(&one(
        dir.path(),
        false,
        "find_commands",
        json!({ "query": "page.delete" }),
    ));
    assert_eq!(delete["commands"][0]["id"], "page.delete");
    assert_eq!(delete["commands"][0]["available"], false);
    let bad = one(
        dir.path(),
        false,
        "find_commands",
        json!({ "include_coming_soon": "yes" }),
    );
    assert_eq!(bad["error"]["code"], -32602, "{bad}");
}

// ---- writing tools ----

#[test]
fn create_note_adds_a_page_with_markdown_and_saves_it() {
    let dir = notebook();
    let reply = one(
        dir.path(),
        false,
        "create_note",
        json!({ "section": "Home", "title": "Ideas", "markdown": "First **idea**\n\nSecond\n" }),
    );
    let made = data(&reply);
    assert_eq!(made["path"], "Home/Ideas.md");
    let text = read(dir.path(), "Home/Ideas.md");
    assert!(text.contains("First **idea**\n\nSecond"), "{text}");
    let back = one(
        dir.path(),
        false,
        "read_page",
        json!({ "page": made["id"] }),
    );
    assert!(back["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("Second"));
    let no_section = one(
        dir.path(),
        false,
        "create_note",
        json!({ "section": "Nowhere", "title": "X" }),
    );
    assert_eq!(tool_error(&no_section), "not_found");
    let bare = data(&one(
        dir.path(),
        false,
        "create_note",
        json!({ "section": "Home", "title": "Empty" }),
    ));
    assert_eq!(bare["path"], "Home/Empty.md");
}

#[test]
fn edit_note_inserts_replaces_and_appends_with_one_minimal_diff() {
    let dir = notebook();
    let before = read(dir.path(), "Work/Notes.md");
    assert_eq!(before, "# Notes\n\nBudget numbers live here.\n");
    let reply = one(
        dir.path(),
        false,
        "edit_note",
        json!({ "page": "Notes", "edits": [
            { "op": "insert", "at": 7, "text": " and Plans" },
            { "op": "replace", "at": 12, "end": 17, "text": "Spending" },
            { "op": "append", "text": "Last line\n" },
        ] }),
    );
    assert_eq!(data(&reply)["path"], "Work/Notes.md");
    let after = read(dir.path(), "Work/Notes.md");
    assert!(
        after.starts_with("# Notes and Spending\n\nBudget"),
        "{after}"
    );
    assert!(after.ends_with("Last line\n"), "{after}");
    // A replace with no text deletes the range.
    one(
        dir.path(),
        false,
        "edit_note",
        json!({ "page": "Notes", "edits": [{ "op": "replace", "at": 7, "end": 20, "text": "" }] }),
    );
    assert!(read(dir.path(), "Work/Notes.md").starts_with("# Notes\n"));
}

#[test]
fn edit_note_rejects_bad_edits_and_writes_nothing() {
    let dir = notebook();
    let before = read(dir.path(), "Work/Notes.md");
    for edits in [
        json!([{ "op": "insert", "at": 9999, "text": "x" }]),
        json!([{ "op": "replace", "at": 5, "end": 2, "text": "x" }]),
        json!([{ "op": "insert", "text": "x" }]),
        json!([{ "op": "insert", "at": 0, "text": "x", "container": "c1" }]),
        json!([{ "op": "shred", "at": 0, "text": "x" }]),
        json!([{ "op": "append", "text": "ok" }, { "op": "insert", "at": 99999, "text": "x" }]),
        json!([]),
        json!("not a list"),
    ] {
        let reply = one(
            dir.path(),
            false,
            "edit_note",
            json!({ "page": "Notes", "edits": edits }),
        );
        let is_protocol_error = reply["error"]["code"] == -32602;
        assert!(
            is_protocol_error || reply["result"]["isError"] == true,
            "{reply}"
        );
    }
    assert_eq!(read(dir.path(), "Work/Notes.md"), before);
}

#[test]
fn draw_ink_adds_strokes_and_the_page_becomes_a_notecraft_page() {
    let dir = notebook();
    let reply = one(
        dir.path(),
        false,
        "draw_ink",
        json!({ "page": "Garden", "strokes": [
            { "points": [[10, 10], [40, 40, 0.5], [80, 20]], "color": "#FF0000", "width": 3 },
            { "points": [[0, 0], [100, 0]], "tool": "highlighter" },
        ] }),
    );
    let done = data(&reply);
    assert_eq!(done["strokes"].as_array().unwrap().len(), 2);
    assert!(done["page"]
        .as_str()
        .unwrap()
        .ends_with("Home/Garden.notecraft"));
    assert!(done["previous_page"]
        .as_str()
        .unwrap()
        .ends_with("Home/Garden.md"));
    let text = read(dir.path(), "Home/Garden.notecraft");
    assert!(text.contains("\"#FF0000\""), "{text}");
    assert!(text.contains("highlighter"));
    assert!(!dir.path().join("Home/Garden.md").exists());
    let bad = one(
        dir.path(),
        false,
        "draw_ink",
        json!({ "page": "Garden", "strokes": [{ "points": [] }] }),
    );
    assert_eq!(tool_error(&bad), "invalid_args");
    let bad_color = one(
        dir.path(),
        false,
        "draw_ink",
        json!({ "page": "Garden", "strokes": [{ "points": [[1, 1]], "color": "nope" }] }),
    );
    assert_eq!(tool_error(&bad_color), "invalid_args");
}

#[test]
fn embed_attachment_takes_files_from_inside_the_notebook_only() {
    let dir = notebook();
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "secret.txt", "secret");
    let ok = one(
        dir.path(),
        false,
        "embed_attachment",
        json!({ "page": "Notes", "path": "Work/data.txt", "x": 20, "y": 20 }),
    );
    let done = data(&ok);
    assert!(done["result"]["link"]
        .as_str()
        .unwrap()
        .contains("data.txt"));
    let stored = std::fs::read_dir(dir.path().join("Work/attachments"))
        .unwrap()
        .count();
    assert_eq!(stored, 1);

    let absolute = outside.path().join("secret.txt");
    for path in [absolute.to_str().unwrap(), "../secret.txt", "Work/../../x"] {
        let refused = one(
            dir.path(),
            false,
            "embed_attachment",
            json!({ "page": "Notes", "path": path }),
        );
        assert_eq!(tool_error(&refused), "invalid_args", "{path}");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(outside.path(), dir.path().join("Work/escape")).unwrap();
        let refused = one(
            dir.path(),
            false,
            "embed_attachment",
            json!({ "page": "Notes", "path": "Work/escape/secret.txt" }),
        );
        assert_eq!(tool_error(&refused), "invalid_args");
    }
}

// ---- execute_command ----

#[test]
fn execute_command_runs_registry_commands_and_saves() {
    let dir = notebook();
    let zoom = data(&one(
        dir.path(),
        false,
        "execute_command",
        json!({ "id": "view.zoom", "args": { "percent": 150 } }),
    ));
    assert_eq!(zoom["ok"], true);
    let typed = one(
        dir.path(),
        false,
        "execute_command",
        json!({ "id": "text.insert", "page": "Notes", "args": { "text": "X" } }),
    );
    assert_eq!(data(&typed)["ok"], true);
    assert!(read(dir.path(), "Work/Notes.md").contains('X'));
    let added = data(&one(
        dir.path(),
        false,
        "execute_command",
        json!({ "id": "section.new", "args": { "name": "Fresh" } }),
    ));
    assert_eq!(added["ok"], true);
    assert!(dir.path().join("Fresh").is_dir());
}

#[test]
fn execute_command_reports_unknown_unready_and_malformed_commands() {
    let dir = notebook();
    let unknown = one(
        dir.path(),
        false,
        "execute_command",
        json!({ "id": "no.such" }),
    );
    assert_eq!(tool_error(&unknown), "not_found");
    let soon = one(
        dir.path(),
        false,
        "execute_command",
        json!({ "id": "draw.ink_to_text" }),
    );
    assert_eq!(tool_error(&soon), "coming_soon");
    let bad = one(
        dir.path(),
        false,
        "execute_command",
        json!({ "id": "view.zoom", "args": { "percent": "wide" } }),
    );
    assert_eq!(tool_error(&bad), "invalid_args");
    let no_id = one(dir.path(), false, "execute_command", json!({}));
    assert_eq!(no_id["error"]["code"], -32602);
    let bad_args = one(
        dir.path(),
        false,
        "execute_command",
        json!({ "id": "view.zoom_in", "args": [1] }),
    );
    assert_eq!(bad_args["error"]["code"], -32602);
    let no_page = one(
        dir.path(),
        false,
        "execute_command",
        json!({ "id": "text.insert", "page": "Nope", "args": { "text": "x" } }),
    );
    assert_eq!(tool_error(&no_page), "not_found");
}

#[test]
fn commands_that_reach_outside_the_notebook_are_never_run() {
    let dir = notebook();
    for id in [
        "file.open",
        "file.open_notebook",
        "file.new_notebook",
        "file.save_as_markdown",
        "file.print",
        "link.open_url",
        "window.close",
    ] {
        for allow in [false, true] {
            let reply = one(
                dir.path(),
                allow,
                "execute_command",
                json!({ "id": id, "args": { "path": "x" } }),
            );
            assert_eq!(tool_error(&reply), "invalid_args", "{id}");
        }
    }
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("out.pdf");
    let export = one(
        dir.path(),
        true,
        "execute_command",
        json!({ "id": "file.export_pdf", "page": "Notes", "args": { "scope": "page", "path": target.to_str().unwrap() } }),
    );
    assert_eq!(tool_error(&export), "invalid_args");
    assert!(!target.exists());
    let picture = one(
        dir.path(),
        false,
        "execute_command",
        json!({ "id": "insert.picture", "page": "Notes", "args": { "path": "/etc/hostname" } }),
    );
    assert_eq!(tool_error(&picture), "invalid_args");
}

#[test]
fn an_export_inside_the_notebook_works_and_never_overwrites_without_the_flag() {
    let dir = notebook();
    let args = json!({ "id": "file.export_pdf", "page": "Notes",
                       "args": { "scope": "page", "path": "Work/notes.pdf" } });
    let first = one(dir.path(), false, "execute_command", args.clone());
    assert_eq!(data(&first)["ok"], true);
    assert!(dir.path().join("Work/notes.pdf").is_file());
    let again = one(dir.path(), false, "execute_command", args.clone());
    assert_eq!(tool_error(&again), "destructive_refused");
    let allowed = one(dir.path(), true, "execute_command", args);
    assert_eq!(data(&allowed)["ok"], true);
}

#[test]
fn a_markdown_export_of_a_page_stays_inside_the_notebook_and_a_notebook_export_is_refused() {
    let dir = notebook();
    let page = one(
        dir.path(),
        false,
        "execute_command",
        json!({ "id": "file.export_markdown", "page": "Notes",
                "args": { "scope": "page", "path": "Work/notes-copy.md" } }),
    );
    assert_eq!(data(&page)["ok"], true);
    assert!(dir.path().join("Work/notes-copy.md").is_file());
    // Outside the folder: refused, nothing written.
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("out.md");
    let refused = one(
        dir.path(),
        true,
        "execute_command",
        json!({ "id": "file.export_markdown", "page": "Notes",
                "args": { "scope": "page", "path": target.to_str().unwrap() } }),
    );
    assert_eq!(tool_error(&refused), "invalid_args");
    assert!(!target.exists());
    // A notebook cannot be exported into itself, and Save As Markdown is not offered.
    let inside = one(
        dir.path(),
        true,
        "execute_command",
        json!({ "id": "file.export_markdown",
                "args": { "scope": "notebook", "path": "export-copy" } }),
    );
    assert_eq!(tool_error(&inside), "invalid_args");
    assert!(!dir.path().join("export-copy").exists());
}

// ---- destructive tools ----

#[test]
fn destructive_tools_are_refused_without_the_flag_and_work_with_it() {
    let dir = notebook();
    let refused = one(
        dir.path(),
        false,
        "delete_page",
        json!({ "page": "Garden" }),
    );
    assert_eq!(tool_error(&refused), "destructive_refused");
    assert!(dir.path().join("Home/Garden.md").is_file());
    let refused = one(
        dir.path(),
        false,
        "delete_section",
        json!({ "section": "Home" }),
    );
    assert_eq!(tool_error(&refused), "destructive_refused");
    assert!(dir.path().join("Home").is_dir());

    let done = data(&one(
        dir.path(),
        true,
        "delete_page",
        json!({ "page": "Garden" }),
    ));
    assert_eq!(done["path"], "Home/Garden.md");
    assert!(!dir.path().join("Home/Garden.md").exists());
    // Deleted pages go to the trash, not away.
    let trashed = walk(&dir.path().join(".notecraft/trash"));
    assert!(
        trashed.iter().any(|p| p.ends_with("Garden.md")),
        "{trashed:?}"
    );

    let done = data(&one(
        dir.path(),
        true,
        "delete_section",
        json!({ "section": "Work" }),
    ));
    assert!(done["deleted"].as_str().unwrap().ends_with("/Work"));
    assert!(!dir.path().join("Work/Plan.md").exists());
}

fn walk(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(walk(&path));
            } else {
                out.push(path.to_string_lossy().into_owned());
            }
        }
    }
    out
}

#[test]
fn destructive_commands_through_execute_command_follow_the_same_rule() {
    let dir = notebook();
    for (id, args) in [
        ("page.delete", json!({})),
        ("section.delete", json!({})),
        ("page.move", json!({ "section": "x" })),
        ("history.recycle.empty", json!({ "confirm": true })),
        ("page.convert_to_markdown", json!({ "confirm": true })),
    ] {
        let reply = one(
            dir.path(),
            false,
            "execute_command",
            json!({ "id": id, "page": "Garden", "args": args }),
        );
        assert_eq!(tool_error(&reply), "destructive_refused", "{id}");
    }
    assert!(dir.path().join("Home/Garden.md").is_file());
    let allowed = one(
        dir.path(),
        true,
        "execute_command",
        json!({ "id": "page.delete", "page": "Garden" }),
    );
    assert_eq!(data(&allowed)["ok"], true);
    assert!(!dir.path().join("Home/Garden.md").exists());
}

// ---- resources ----

#[test]
fn pages_are_resources_that_read_as_markdown() {
    let dir = notebook();
    let replies = talk(
        dir.path(),
        false,
        &[
            request(1, "resources/list", json!({})),
            request(2, "resources/templates/list", json!({})),
        ],
    );
    let resources = replies[0]["result"]["resources"].as_array().unwrap();
    assert_eq!(resources.len(), 3);
    assert!(replies[0]["result"].get("nextCursor").is_none());
    let notes = resources
        .iter()
        .find(|r| r["description"] == "Work/Notes.md")
        .unwrap();
    assert_eq!(notes["mimeType"], "text/markdown");
    let uri = notes["uri"].as_str().unwrap();
    assert!(uri.starts_with("notecraft://page/"));
    assert!(!uri.contains(' '));
    assert!(replies[1]["result"]["resourceTemplates"][0]["uriTemplate"]
        .as_str()
        .unwrap()
        .starts_with("notecraft://page/"));
    let read = talk(
        dir.path(),
        false,
        &[request(1, "resources/read", json!({ "uri": uri }))],
    )
    .remove(0);
    let contents = &read["result"]["contents"][0];
    assert_eq!(contents["uri"], uri);
    assert_eq!(contents["mimeType"], "text/markdown");
    assert_eq!(contents["text"], "# Notes\n\nBudget numbers live here.\n");
}

#[test]
fn resource_ids_with_spaces_and_unicode_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "My Section/Caf\u{e9} notes.md",
        "# Caf\u{e9}\n\nhello\n",
    );
    let list = talk(
        dir.path(),
        false,
        &[request(1, "resources/list", json!({}))],
    )
    .remove(0);
    let uri = list["result"]["resources"][0]["uri"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(uri.is_ascii());
    let read = talk(
        dir.path(),
        false,
        &[request(1, "resources/read", json!({ "uri": uri }))],
    )
    .remove(0);
    assert!(read["result"]["contents"][0]["text"]
        .as_str()
        .unwrap()
        .contains("hello"));
}

#[test]
fn bad_resource_requests_get_errors() {
    let dir = notebook();
    let replies = talk(
        dir.path(),
        false,
        &[
            request(
                1,
                "resources/read",
                json!({ "uri": "notecraft://page/nope/Missing.md" }),
            ),
            request(2, "resources/read", json!({ "uri": "file:///etc/passwd" })),
            request(3, "resources/read", json!({})),
            request(
                4,
                "resources/read",
                json!({ "uri": "notecraft://page/%ZZ" }),
            ),
            request(5, "resources/list", json!({ "cursor": "not-a-number" })),
        ],
    );
    assert_eq!(replies[0]["error"]["code"], -32002);
    assert_eq!(replies[0]["error"]["data"]["code"], "not_found");
    assert_eq!(replies[1]["error"]["data"]["code"], "not_found");
    assert_eq!(replies[2]["error"]["code"], -32602);
    assert_eq!(replies[3]["error"]["code"], -32602);
    assert_eq!(replies[4]["error"]["code"], -32602);
}

#[test]
fn the_resource_list_pages_with_a_cursor() {
    let dir = tempfile::tempdir().unwrap();
    for n in 0..130 {
        write(dir.path(), &format!("S/p{n:03}.md"), "# x\n");
    }
    let first = talk(
        dir.path(),
        false,
        &[request(1, "resources/list", json!({}))],
    )
    .remove(0);
    assert_eq!(first["result"]["resources"].as_array().unwrap().len(), 100);
    let cursor = first["result"]["nextCursor"].as_str().unwrap().to_owned();
    let second = talk(
        dir.path(),
        false,
        &[request(1, "resources/list", json!({ "cursor": cursor }))],
    )
    .remove(0);
    assert_eq!(second["result"]["resources"].as_array().unwrap().len(), 30);
    assert!(second["result"].get("nextCursor").is_none());
}

// ---- malformed input ----

#[test]
fn malformed_json_and_bad_messages_get_json_rpc_errors() {
    let dir = notebook();
    let input = [
        "{not json",
        "[]",
        "42",
        "\"text\"",
        r#"{"jsonrpc":"2.0","id":1}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":7}"#,
        r#"{"jsonrpc":"2.0","id":{"a":1},"method":"ping"}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"ping","params":[1]}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"no/such/method"}"#,
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call"}"#,
        r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"list_pages","arguments":[1]}}"#,
        r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"no_such_tool"}}"#,
        "",
        "   ",
        r#"{"jsonrpc":"2.0","id":8,"method":"ping"}"#,
    ];
    let mut text = format!("{}\n", init());
    for line in input {
        text.push_str(line);
        text.push('\n');
    }
    // A line that is not UTF-8.
    let mut bytes = text.into_bytes();
    bytes.extend_from_slice(&[0xff, 0xfe, b'\n']);
    bytes.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":9,\"method\":\"ping\"}\n");
    let replies = talk_raw(dir.path(), false, bytes);
    let code = |n: usize| replies[n]["error"]["code"].as_i64().unwrap();
    assert_eq!(code(1), -32700);
    assert_eq!(replies[1]["id"], Value::Null);
    for n in 2..=5 {
        assert_eq!(code(n), -32600, "{n}");
    }
    assert_eq!(replies[5]["id"], 1);
    assert_eq!(code(6), -32600);
    assert_eq!(replies[6]["id"], 2);
    assert_eq!(code(7), -32600);
    assert_eq!(code(8), -32602);
    assert_eq!(code(9), -32601);
    assert_eq!(code(10), -32602);
    assert_eq!(code(11), -32602);
    assert_eq!(code(12), -32602);
    assert_eq!(replies[12]["error"]["data"]["code"], "not_found");
    // Empty lines are skipped; the server keeps serving after a bad line.
    assert_eq!(replies[13]["id"], 8);
    assert_eq!(code(14), -32700);
    assert_eq!(replies[15]["id"], 9);
    assert_eq!(replies[15]["result"], json!({}));
}

#[test]
fn a_batch_is_answered_in_one_array_and_is_bounded() {
    let dir = notebook();
    let batch = json!([
        { "jsonrpc": "2.0", "id": 1, "method": "ping" },
        { "jsonrpc": "2.0", "method": "notifications/initialized" },
        { "jsonrpc": "2.0", "id": 2, "method": "no/such" },
    ]);
    let replies = talk(dir.path(), false, &[batch]);
    let list = replies[0].as_array().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0]["id"], 1);
    assert_eq!(list[1]["error"]["code"], -32601);
    let too_many: Vec<Value> = (0..=MAX_BATCH)
        .map(|i| json!({ "jsonrpc": "2.0", "id": i, "method": "ping" }))
        .collect();
    let replies = talk(dir.path(), false, &[Value::Array(too_many)]);
    assert_eq!(replies[0]["error"]["data"]["code"], "limit_exceeded");
}

// ---- limits ----

#[test]
fn an_oversized_request_line_is_refused_and_the_server_goes_on() {
    let dir = notebook();
    let mut input = format!("{}\n", init()).into_bytes();
    input.extend_from_slice(
        b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"params\":{\"pad\":\"",
    );
    input.extend(std::iter::repeat_n(b'a', MAX_LINE_BYTES + 10));
    input.extend_from_slice(b"\"}}\n");
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}\n");
    let replies = talk_raw(dir.path(), false, input);
    assert_eq!(replies.len(), 3);
    assert_eq!(replies[1]["error"]["code"], -32600);
    assert_eq!(replies[1]["error"]["data"]["code"], "limit_exceeded");
    assert_eq!(replies[2]["id"], 2);
    assert_eq!(replies[2]["result"], json!({}));
}

#[test]
fn oversized_arguments_are_refused_before_any_work() {
    let dir = notebook();
    let big = "x".repeat(MAX_ARGS_BYTES + 1);
    let reply = one(
        dir.path(),
        false,
        "edit_note",
        json!({ "page": "Notes", "edits": [{ "op": "append", "text": big }] }),
    );
    assert_eq!(tool_error(&reply), "limit_exceeded");
    assert_eq!(
        read(dir.path(), "Work/Notes.md"),
        "# Notes\n\nBudget numbers live here.\n"
    );
    let long_edit = "y".repeat(200 * 1024);
    let reply = one(
        dir.path(),
        false,
        "edit_note",
        json!({ "page": "Notes", "edits": [{ "op": "append", "text": long_edit }] }),
    );
    assert_eq!(tool_error(&reply), "limit_exceeded");
}

#[test]
fn a_huge_page_is_cut_in_the_result_with_a_note() {
    let dir = notebook();
    let line = "A long line of page text that repeats.\n";
    let body = line.repeat(MAX_RESULT_BYTES / line.len() + 500);
    write(dir.path(), "Work/Huge.md", &format!("# Huge\n\n{body}"));
    let reply = one(dir.path(), false, "read_page", json!({ "page": "Huge" }));
    let text = reply["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.len() < MAX_RESULT_BYTES + 200);
    assert!(
        text.contains("[truncated:"),
        "{}",
        &text[text.len() - 120..]
    );
    let json_reply = one(
        dir.path(),
        false,
        "read_page",
        json!({ "page": "Huge", "format": "json" }),
    );
    let page = data(&json_reply);
    assert_eq!(page["truncated"], true);
    let resource = talk(
        dir.path(),
        false,
        &[request(
            1,
            "resources/read",
            json!({ "uri": format!("notecraft://page/{}", super::tools::percent_encode(&page_id(dir.path(), "Work/Huge.md"))) }),
        )],
    )
    .remove(0);
    let text = resource["result"]["contents"][0]["text"].as_str().unwrap();
    assert!(text.contains("[truncated:"));
}

#[test]
fn a_long_page_list_is_capped() {
    let dir = tempfile::tempdir().unwrap();
    for n in 0..620 {
        write(dir.path(), &format!("S/p{n:03}.md"), "# x\n");
    }
    let all = data(&one(
        dir.path(),
        false,
        "list_pages",
        json!({ "limit": 100000 }),
    ));
    assert_eq!(all["count"], 500);
    assert_eq!(all["total"], 620);
    assert_eq!(all["truncated"], true);
    let default = data(&one(dir.path(), false, "list_pages", json!({})));
    assert_eq!(default["count"], 200);
}

#[test]
fn unknown_tools_are_protocol_errors() {
    let dir = notebook();
    let reply = one(dir.path(), true, "format_disk", json!({}));
    assert_eq!(reply["error"]["code"], -32602);
    assert_eq!(reply["error"]["data"]["code"], "not_found");
    assert!(reply.get("result").is_none());
}

#[test]
fn a_notebook_with_unreadable_pages_still_serves() {
    let dir = notebook();
    std::fs::write(dir.path().join("Work/Bad.md"), [0xff, 0xfe, 0x00, 0x41]).unwrap();
    let read = one(dir.path(), false, "read_page", json!({ "page": "Bad" }));
    assert_eq!(read["result"]["isError"], false);
    let edit = one(
        dir.path(),
        false,
        "edit_note",
        json!({ "page": "Bad", "edits": [{ "op": "append", "text": "x" }] }),
    );
    assert_eq!(tool_error(&edit), "read_only");
    assert_eq!(
        std::fs::read(dir.path().join("Work/Bad.md")).unwrap(),
        [0xff, 0xfe, 0x00, 0x41]
    );
}
