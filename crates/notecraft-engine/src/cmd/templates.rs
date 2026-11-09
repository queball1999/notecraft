//! Page template commands (build_plan/05 PR 3.5): `insert.page_template` (opens the Templates
//! pane, or makes a page from the template it is given), `insert.page_template_save`,
//! `insert.page_template_delete`, `insert.page_template_default`, and
//! `insert.page_template_close`.

use serde_json::json;

use super::{ids, CommandError, CommandId, CommandOutput, Map, Value};
use crate::session::{EditError, Session};

fn bad(id: CommandId, err: EditError) -> CommandError {
    CommandError::InvalidArgs { id, reason: err.0 }
}

fn text<'a>(args: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
}

fn missing(id: CommandId, name: &str) -> CommandError {
    CommandError::InvalidArgs {
        id,
        reason: format!("{name} is required"),
    }
}

fn templates_value(session: &Session) -> Value {
    let list: Vec<Value> = session
        .page_templates()
        .iter()
        .map(|t| {
            json!({
                "id": t.id,
                "name": t.name,
                "category": t.category,
                "user": t.user,
            })
        })
        .collect();
    json!({ "templates": list })
}

/// The section a template command acts on: `section`, else the one shown.
fn section_of(
    session: &Session,
    id: CommandId,
    args: &Map<String, Value>,
) -> Result<String, CommandError> {
    text(args, "section")
        .map(str::to_owned)
        .or_else(|| session.selection().section.clone())
        .ok_or_else(|| missing(id, "section"))
}

/// `insert.page_template { template? }`: with a template id (`blank`, `lecture`, `meeting`,
/// `todo`, `project`, or `user:<name>`), add a page made from it to the section shown and show
/// it, as one undo step; without one, show the Templates pane. Returns the new page id, or the
/// list of templates.
pub(super) fn page_template(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::INSERT_PAGE_TEMPLATE;
    let Some(template) = text(args, "template") else {
        session.open_templates();
        return Ok(CommandOutput {
            value: templates_value(session),
        });
    };
    let section = section_of(session, id, args)?;
    let page = session
        .create_page_from_template(&section, template)
        .map_err(|e| bad(id, e))?;
    Ok(CommandOutput {
        value: json!({ "page": page }),
    })
}

/// `insert.page_template_save { name }`: save the page shown as a template of your own.
pub(super) fn save(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::INSERT_PAGE_TEMPLATE_SAVE;
    let name = text(args, "name").ok_or_else(|| missing(id, "name"))?;
    let template = session
        .save_page_as_template(name)
        .map_err(|e| bad(id, e))?;
    Ok(CommandOutput {
        value: json!({ "template": template }),
    })
}

/// `insert.page_template_delete { template }`: delete one of your own templates for good.
pub(super) fn delete(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::INSERT_PAGE_TEMPLATE_DELETE;
    let template = text(args, "template").ok_or_else(|| missing(id, "template"))?;
    session
        .delete_user_template(template)
        .map_err(|e| bad(id, e))?;
    Ok(CommandOutput {
        value: json!({ "deleted": template }),
    })
}

/// `insert.page_template_default { template?, section? }`: make a template the one new pages in
/// the section start from; without `template` (or with `blank`) the section has no default.
/// One undo step.
pub(super) fn default_for_section(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::INSERT_PAGE_TEMPLATE_DEFAULT;
    let section = section_of(session, id, args)?;
    let template = text(args, "template");
    session
        .set_section_default_template(&section, template)
        .map_err(|e| bad(id, e))?;
    Ok(CommandOutput {
        value: json!({ "section": section, "template": session.section_default_template(&section) }),
    })
}

/// `insert.page_template_close`: hide the Templates pane.
pub(super) fn close(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    if session.templates_state().open {
        session.close_side_panes(None);
        session.mark_changed();
    }
    Ok(CommandOutput::default())
}
