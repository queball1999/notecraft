//! Agent control of the shell (docs/control-protocol.md sections 3.1 and 3.2): the state an
//! agent inspects, and `dialog.close` and `dialog.answer` on every dialog.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use notecraft_engine::cmd::{ids, Value};
use notecraft_engine::recent::{RecentItem, RecentKind};
use serde_json::json;

use crate::insert_table::InsertTable;
use crate::missing_item::MissingItem;
use crate::notebook_props::NotebookProps;
use crate::onenote_dialog::OneNoteDialogs;
use crate::AppShell;

fn run(shell: &mut AppShell, id: &str, args: Value) -> Result<Value, (String, String)> {
    match shell.run_command(id, args) {
        Some(Ok(output)) => Ok(output.value),
        Some(Err(error)) => Err((error.code().to_owned(), error.to_string())),
        None => Err(("canceled".to_owned(), String::new())),
    }
}

#[test]
fn state_names_the_page_shown_and_has_no_dialog() {
    let shell = AppShell::new();
    let state = shell.agent_state();
    let page = state["page"]["id"].as_str().unwrap();
    assert_eq!(Some(page), shell.session().selection().page.as_deref());
    assert!(state["notebook"]["id"].is_string());
    assert!(state["section"]["name"].is_string());
    assert!(!state["notebooks"].as_array().unwrap().is_empty());
    assert_eq!(state["dialogs"], json!([]));
    assert_eq!(state["tool"], "type");
    assert_eq!(state["backstage"], false);
    assert_eq!(state["unsaved"]["pages"], 0);
    assert!(state["view"]["zoom_percent"].is_u64());
    assert!(state["caret"].is_null());
    assert_eq!(state["selected_objects"], json!([]));
}

#[test]
fn dialog_commands_fail_when_no_dialog_is_open() {
    let mut shell = AppShell::new();
    let (code, message) = run(&mut shell, ids::DIALOG_CLOSE.as_str(), Value::Null).unwrap_err();
    assert_eq!(code, "invalid_args");
    assert!(message.contains("no dialog is open"), "{message}");
    let (code, _) = run(
        &mut shell,
        ids::DIALOG_ANSWER.as_str(),
        json!({ "button": "ok" }),
    )
    .unwrap_err();
    assert_eq!(code, "invalid_args");
    // The arguments are checked against the schema first.
    let (code, _) = run(&mut shell, ids::DIALOG_ANSWER.as_str(), json!({})).unwrap_err();
    assert_eq!(code, "invalid_args");
    let (code, _) = run(&mut shell, ids::DIALOG_CLOSE.as_str(), json!({ "nope": 1 })).unwrap_err();
    assert_eq!(code, "invalid_args");
}

#[test]
fn insert_table_is_listed_answered_and_closed_by_id() {
    let mut shell = AppShell::new();
    // The Insert Table button without a size opens the dialog.
    assert!(shell
        .run_command(ids::INSERT_TABLE.as_str(), Value::Null)
        .is_none());
    let state = shell.agent_state();
    assert_eq!(state["dialogs"][0]["id"], "insert_table");
    assert_eq!(state["dialogs"][0]["buttons"], json!(["ok", "cancel"]));
    assert_eq!(state["dialogs"][0]["detail"]["rows"], "2");

    // Another dialog's name, or a button it does not have, is refused and leaves it open.
    let (code, message) = run(
        &mut shell,
        ids::DIALOG_ANSWER.as_str(),
        json!({ "button": "ok", "dialog": "whats_new" }),
    )
    .unwrap_err();
    assert_eq!(code, "invalid_args");
    assert!(message.contains("insert_table"), "{message}");
    let (_, message) = run(
        &mut shell,
        ids::DIALOG_ANSWER.as_str(),
        json!({ "button": "maybe" }),
    )
    .unwrap_err();
    assert!(message.contains("ok, cancel"), "{message}");
    let (_, message) = run(
        &mut shell,
        ids::DIALOG_ANSWER.as_str(),
        json!({ "button": "ok", "rows": 0 }),
    )
    .unwrap_err();
    assert!(message.contains("rows"), "{message}");
    assert_eq!(shell.open_dialogs().len(), 1);

    let done = run(
        &mut shell,
        ids::DIALOG_ANSWER.as_str(),
        json!({ "button": "ok", "dialog": "insert_table", "rows": 3, "columns": 4 }),
    )
    .unwrap();
    assert_eq!(done["dialog"], "insert_table");
    assert_eq!(done["commands"][0]["command"], "insert.table");
    assert_eq!(done["open"], Value::Null);
    assert!(shell.open_dialogs().is_empty());

    // Cancel and dialog.close close it without running anything.
    shell.run_command(ids::INSERT_TABLE.as_str(), Value::Null);
    let closed = run(&mut shell, ids::DIALOG_CLOSE.as_str(), Value::Null).unwrap();
    assert_eq!(closed["dialog"], "insert_table");
    assert_eq!(closed["closed"], true);
    shell.run_command(ids::INSERT_TABLE.as_str(), Value::Null);
    let canceled = run(
        &mut shell,
        ids::DIALOG_ANSWER.as_str(),
        json!({ "button": "cancel" }),
    )
    .unwrap();
    assert_eq!(canceled["commands"], json!([]));
    assert!(shell.open_dialogs().is_empty());
}

#[test]
fn whats_new_closes_by_command() {
    let mut shell = AppShell::new();
    run(&mut shell, ids::HELP_WHATS_NEW.as_str(), Value::Null).unwrap();
    assert_eq!(shell.agent_state()["dialogs"][0]["id"], "whats_new");
    let closed = run(
        &mut shell,
        ids::DIALOG_ANSWER.as_str(),
        json!({ "button": "close", "dialog": "whats_new" }),
    )
    .unwrap();
    assert_eq!(closed["dialog"], "whats_new");
    assert!(!shell.whats_new_open());
}

#[test]
fn print_and_customize_tags_close_by_command() {
    let mut shell = AppShell::new();
    assert!(shell
        .run_command(ids::FILE_PRINT.as_str(), Value::Null)
        .is_none());
    assert_eq!(shell.agent_state()["dialogs"][0]["id"], "print");
    run(
        &mut shell,
        ids::DIALOG_ANSWER.as_str(),
        json!({ "button": "cancel" }),
    )
    .unwrap();
    assert!(shell.open_dialogs().is_empty());

    run(&mut shell, ids::TAG_CUSTOMIZE.as_str(), Value::Null).unwrap();
    assert!(shell.customize_tags_open());
    run(
        &mut shell,
        ids::DIALOG_CLOSE.as_str(),
        json!({ "dialog": "customize_tags" }),
    )
    .unwrap();
    assert!(!shell.customize_tags_open());
}

#[test]
fn missing_item_buttons_push_what_a_click_does() {
    let mut dialog = MissingItem::default();
    dialog.open(RecentItem::new(RecentKind::Page, "/n/Plan.md").unwrap());
    let view = dialog.agent_view().unwrap();
    assert_eq!(view.id, "missing_item");
    assert_eq!(view.buttons, ["remove", "keep"]);
    assert_eq!(view.detail["path"], "/n/Plan.md");
    let mut out = Vec::new();
    assert!(dialog.agent_answer("nope", &mut out).is_err());
    dialog.agent_answer("remove", &mut out).unwrap();
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].command, ids::FILE_RECENT_REMOVE);
    assert_eq!(out[0].args["kind"], "page");
    assert!(dialog.agent_view().is_none());

    dialog.open(RecentItem::new(RecentKind::Notebook, "/n/Work").unwrap());
    let mut out = Vec::new();
    dialog.agent_answer("keep", &mut out).unwrap();
    assert!(out.is_empty());
    assert!(dialog.agent_view().is_none());
}

#[test]
fn notebook_properties_ok_types_the_name_and_color() {
    let mut dialog = NotebookProps::default();
    let open = json!({
        "notebook": "nb1", "name": "Work", "color": "#9FD3E8", "path": "/n/Work",
        "folder_exists": true, "storage": "markdown", "sections": 2, "pages": 5,
    });
    dialog.open_from(&open);
    let view = dialog.agent_view().unwrap();
    assert_eq!(view.id, "notebook_properties");
    assert_eq!(view.buttons, ["ok", "cancel", "open_folder", "convert"]);
    assert_eq!(view.detail["color"], "#9FD3E8");

    let mut out = Vec::new();
    let bad = dialog.agent_answer(
        "ok",
        json!({ "color": "red" }).as_object().unwrap(),
        &mut out,
    );
    assert!(bad.is_err());
    assert!(dialog.agent_view().is_some(), "a bad color leaves it open");

    dialog
        .agent_answer(
            "ok",
            json!({ "name": "Home", "color": "#112233" })
                .as_object()
                .unwrap(),
            &mut out,
        )
        .unwrap();
    let commands: Vec<&str> = out.iter().map(|c| c.command.as_str()).collect();
    assert_eq!(commands, ["notebook.rename", "notebook.set_color"]);
    assert_eq!(out[0].args["name"], "Home");
    assert_eq!(out[1].args["color"], "#112233");
    assert!(dialog.agent_view().is_none());

    // Open Folder leaves it open; Convert asks to switch to the other format.
    dialog.open_from(&open);
    let mut out = Vec::new();
    let none = serde_json::Map::new();
    dialog.agent_answer("open_folder", &none, &mut out).unwrap();
    assert!(dialog.agent_view().is_some());
    dialog.agent_answer("convert", &none, &mut out).unwrap();
    assert_eq!(out.last().unwrap().command, ids::NOTEBOOK_CONVERT);
    assert_eq!(out.last().unwrap().args["to"], "onenote");
    assert!(dialog.agent_view().is_none());

    // No folder and no format: only OK and Cancel.
    dialog.open_from(&json!({ "notebook": "m", "name": "Mock", "color": "#000000" }));
    assert_eq!(dialog.agent_view().unwrap().buttons, ["ok", "cancel"]);
    assert!(dialog
        .agent_answer("convert", &none, &mut Vec::new())
        .is_err());
}

#[test]
fn onenote_dialogs_answer_convert_and_close_reports() {
    let mut dialogs = OneNoteDialogs::default();
    assert!(dialogs.agent_view().is_none());
    dialogs.ask_convert("onenote", 2, 7, vec!["a line".to_owned()]);
    let view = dialogs.agent_view().unwrap();
    assert_eq!(view.id, "convert_notebook");
    assert_eq!(view.buttons, ["convert", "cancel"]);
    assert_eq!(view.detail["pages"], 7);
    assert_eq!(view.detail["lines"], json!(["a line"]));
    let mut out = Vec::new();
    assert!(dialogs.agent_answer("close", &mut out).is_err());
    dialogs.agent_answer("convert", &mut out).unwrap();
    assert_eq!(out[0].command, ids::NOTEBOOK_CONVERT);
    assert_eq!(out[0].args, json!({ "to": "onenote", "yes": true }));
    assert!(dialogs.agent_view().is_none());

    let many: Vec<String> = (0..120).map(|i| format!("line {i}")).collect();
    dialogs.show_report(many);
    let view = dialogs.agent_view().unwrap();
    assert_eq!(view.id, "export_report");
    assert_eq!(view.detail["line_count"], 120);
    assert_eq!(
        view.detail["lines"].as_array().unwrap().len(),
        crate::agent::MAX_REPORT_LINES
    );
    let mut out = Vec::new();
    dialogs.agent_answer("close", &mut out).unwrap();
    assert!(out.is_empty());
    assert!(dialogs.agent_view().is_none());

    dialogs.show_conversion_report(Vec::new(), None, Some("/b".to_owned()), false);
    assert_eq!(dialogs.agent_view().unwrap().id, "conversion_report");
    dialogs.agent_close();
    assert!(dialogs.agent_view().is_none());
}

#[test]
fn insert_table_component_rejects_bad_sizes() {
    let mut dialog = InsertTable::default();
    assert!(dialog.agent_view().is_none());
    assert!(dialog
        .agent_answer("ok", &serde_json::Map::new(), &mut Vec::new())
        .is_err());
    dialog.open();
    let mut out = Vec::new();
    let big = json!({ "columns": 100_000 });
    assert!(dialog
        .agent_answer("ok", big.as_object().unwrap(), &mut out)
        .is_err());
    assert!(out.is_empty());
}
