//! What an agent or a UI test sees of the window's dialogs (docs/control-protocol.md section
//! 3.2): each open dialog reports a stable id, its title, and the ids of its buttons, and
//! `dialog.answer` presses a button by id. Pressing a button pushes the same commands a click
//! does, so an agent works the window the way a person does.

use serde_json::{json, Value};

/// One open dialog, as `state.get` reports it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AgentDialog {
    /// Stable id, for example `insert_table`.
    pub id: &'static str,
    /// The title the window shows (localized).
    pub title: String,
    /// The button ids `dialog.answer` takes, in the order the dialog shows them.
    pub buttons: Vec<&'static str>,
    /// What the dialog shows that an agent may need, such as the field values.
    pub detail: Value,
}

impl AgentDialog {
    pub(crate) fn new(id: &'static str, title: String, buttons: &[&'static str]) -> Self {
        Self {
            id,
            title,
            buttons: buttons.to_vec(),
            detail: json!({}),
        }
    }

    pub(crate) fn with_detail(mut self, detail: Value) -> Self {
        self.detail = detail;
        self
    }

    pub(crate) fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "title": self.title,
            "buttons": self.buttons,
            "detail": self.detail,
        })
    }
}

/// The error for a button the open dialog does not have.
pub(crate) fn unknown_button(dialog: &str, button: &str, buttons: &[&str]) -> String {
    let shown: String = button.chars().take(64).collect();
    format!(
        "the {dialog} dialog has no button `{shown}`; its buttons are: {}",
        buttons.join(", ")
    )
}

/// Most report lines `state.get` shows for a report dialog; the rest are counted.
pub(crate) const MAX_REPORT_LINES: usize = 50;

/// Report lines for `detail`: the first [`MAX_REPORT_LINES`] and the total. The caller adds
/// its own fields to the map.
pub(crate) fn report_detail(lines: &[String]) -> serde_json::Map<String, Value> {
    let shown: Vec<Value> = lines
        .iter()
        .take(MAX_REPORT_LINES)
        .map(|line| Value::from(line.as_str()))
        .collect();
    let mut map = serde_json::Map::new();
    map.insert("lines".to_owned(), Value::Array(shown));
    map.insert("line_count".to_owned(), Value::from(lines.len()));
    map
}
