//! The shell's side of agent control (docs/control-protocol.md sections 3.1 and 3.2): the
//! state an agent inspects (`state.get` on the control channel), and `dialog.close` and
//! `dialog.answer`, which press dialog buttons by id. A child module of `app_shell`, so the
//! shell's own file only gains the one line that routes the two dialog commands here.

use super::AppShell;
use crate::agent::AgentDialog;
use notecraft_engine::cmd::{ids, no_dialog, CommandError, CommandOutput, Value};
use notecraft_engine::selection::ObjectRef;
use serde_json::json;

impl AppShell {
    /// The dialogs open now, the one in front first.
    pub(crate) fn open_dialogs(&self) -> Vec<AgentDialog> {
        [
            self.print.agent_view(),
            self.insert_table.agent_view(),
            self.onenote_dialogs.agent_view(),
            self.notebook_props.agent_view(),
            self.missing_item.agent_view(),
            self.customize_tags.agent_view(),
            self.whats_new.agent_view(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// What an agent needs to know about the window without a screenshot: the notebook,
    /// section, and page shown, the caret and selected objects, the tool, open dialogs and
    /// toasts, and unsaved pages. Page ids are the session's (`<notebook id>/<path>`); caret
    /// offsets are byte offsets into the page's markdown text.
    pub fn agent_state(&self) -> Value {
        let session = &self.session;
        let selection = session.selection();
        let notebook = session
            .current_notebook()
            .map(|nb| json!({ "id": nb.id, "name": nb.name }));
        let section = session
            .current_section()
            .map(|s| json!({ "id": s.id, "name": s.name, "pages": s.pages.len() }));
        let page = selection.page.as_deref().map(|id| {
            let title = session.current_page().map(|p| p.title.clone());
            json!({
                "id": id,
                "title": title,
                "path": session.current_page_path(),
                "dirty": session.is_page_dirty(id),
                "read_only": session.page_is_read_only(id),
                "editable": session.page_is_editable(id),
                "notice": session.current_page_notice().map(|n| n.text.clone()),
            })
        });
        let notebooks: Vec<Value> = session
            .notebooks()
            .iter()
            .map(|nb| json!({ "id": nb.id, "name": nb.name }))
            .collect();
        let caret = session.text_cursor().map(|c| {
            json!({
                "anchor": c.anchor,
                "head": c.head,
                "collapsed": c.is_caret(),
                "units": "bytes",
            })
        });
        let objects: Vec<Value> = session.selected_objects().iter().map(object_json).collect();
        let saves = session.save_state();
        let view = session.view();
        json!({
            "notebook": notebook,
            "section": section,
            "page": page,
            "notebooks": notebooks,
            "caret": caret,
            "selected_objects": objects,
            "tool": session.ink().tool().id(),
            "dialogs": self.open_dialogs().iter().map(AgentDialog::to_json).collect::<Vec<_>>(),
            "backstage": self.ribbon.backstage_open(),
            "toasts": self.toasts.texts().collect::<Vec<_>>(),
            "unsaved": { "pages": saves.unsaved, "conflicts": saves.conflicts },
            "view": {
                "theme": view.theme_preset.id(),
                "zoom_percent": view.zoom_percent,
            },
        })
    }

    /// Run `dialog.close` or `dialog.answer` against the dialog in front (or the one `dialog`
    /// names). A button presses the same commands its click does, through
    /// [`AppShell::dispatch`], so a failure shows the same toast.
    pub(super) fn run_dialog_command(
        &mut self,
        id: &str,
        args: Value,
    ) -> Result<CommandOutput, CommandError> {
        self.registry.validate(id, &args)?;
        let command = if id == ids::DIALOG_ANSWER.as_str() {
            ids::DIALOG_ANSWER
        } else {
            ids::DIALOG_CLOSE
        };
        let invalid = |reason: String| CommandError::InvalidArgs {
            id: command,
            reason,
        };
        let map = args.as_object().cloned().unwrap_or_default();
        let dialogs = self.open_dialogs();
        let target = match map.get("dialog").and_then(Value::as_str) {
            Some(want) => dialogs.iter().find(|d| d.id == want).ok_or_else(|| {
                let open: Vec<&str> = dialogs.iter().map(|d| d.id).collect();
                let shown: String = want.chars().take(64).collect();
                invalid(format!(
                    "the {shown} dialog is not open (open: {})",
                    if open.is_empty() {
                        "none".to_owned()
                    } else {
                        open.join(", ")
                    }
                ))
            })?,
            None => dialogs.first().ok_or_else(|| no_dialog(command))?,
        }
        .clone();
        if command == ids::DIALOG_CLOSE {
            self.close_dialog(target.id);
            return Ok(CommandOutput {
                value: json!({ "dialog": target.id, "closed": true, "open": self.front_dialog() }),
            });
        }
        let button = map
            .get("button")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let mut out = Vec::new();
        let pressed = match target.id {
            "export_report" | "conversion_report" | "convert_notebook" => {
                self.onenote_dialogs.agent_answer(button, &mut out)
            }
            "missing_item" => self.missing_item.agent_answer(button, &mut out),
            "insert_table" => self.insert_table.agent_answer(button, &map, &mut out),
            "notebook_properties" => self.notebook_props.agent_answer(button, &map, &mut out),
            other if target.buttons.contains(&button) => {
                // Close or Cancel is the only button of the rest.
                self.close_dialog(other);
                Ok(())
            }
            other => Err(crate::agent::unknown_button(other, button, &target.buttons)),
        };
        pressed.map_err(invalid)?;
        let mut ran = Vec::new();
        for click in out {
            let ok = self.dispatch(click.command.as_str(), click.args);
            ran.push(json!({ "command": click.command.as_str(), "ok": ok }));
        }
        Ok(CommandOutput {
            value: json!({
                "dialog": target.id,
                "button": button,
                "commands": ran,
                "open": self.front_dialog(),
            }),
        })
    }

    /// The id of the dialog in front, if one is open.
    fn front_dialog(&self) -> Option<&'static str> {
        self.open_dialogs().first().map(|d| d.id)
    }

    /// Close a dialog as its Close, Cancel, or Esc does.
    fn close_dialog(&mut self, dialog: &str) {
        match dialog {
            "print" => self.print.close(),
            "insert_table" => self.insert_table.agent_close(),
            "export_report" | "conversion_report" | "convert_notebook" => {
                self.onenote_dialogs.agent_close();
            }
            "notebook_properties" => self.notebook_props.agent_close(),
            "missing_item" => self.missing_item.agent_close(),
            "customize_tags" => self.customize_tags.agent_close(),
            "whats_new" => self.whats_new.agent_close(),
            _ => {}
        }
    }
}

/// A selected object as JSON: its kind and its id, or the link and index of a picture or file.
fn object_json(object: &ObjectRef) -> Value {
    match object {
        ObjectRef::Stroke(id) | ObjectRef::Shape(id) | ObjectRef::Container(id) => {
            json!({ "kind": object.kind_word(), "id": id })
        }
        ObjectRef::Picture { src, nth } | ObjectRef::File { src, nth } => {
            json!({ "kind": object.kind_word(), "src": src, "nth": nth })
        }
    }
}
