//! `notecraft://` links (build_plan/05 PR 3.9, docs/markdown.md section 5.5): `page.copy_link`,
//! `link.open_url`, and the offer to turn a pasted link into a page link
//! (`links.convert_pasted_url`, `links.keep_pasted_url`).
//!
//! A link names a notebook by the id in its `notebook.toml` and a page by `notecraft.id` in
//! its frontmatter. Opening one finds the notebook among the open notebooks, then among the
//! recent ones (a recent page counts for its notebook), opens it if it is not open, and shows
//! the page. A link NoteCraft cannot place gets a plain message.

use std::path::{Path, PathBuf};

use notecraft_canvas::text::TextEdit;
use notecraft_markdown::NoteCraftUrl;
use serde_json::json;

use super::text::Ctx;
use super::{ids, CommandError, CommandId, CommandOutput, Map, Value};
use crate::open::{find_notebook_root, open_folder_for_navigation};
use crate::recent::{RecentItem, RecentKind};
use crate::session::{Session, UrlPasteOffer};

fn invalid(id: CommandId, reason: &str) -> CommandError {
    CommandError::InvalidArgs {
        id,
        reason: reason.to_owned(),
    }
}

fn applied(done: bool) -> CommandOutput {
    CommandOutput {
        value: json!({ "applied": done }),
    }
}

/// `page.copy_link { id? }`: the `notecraft://` link to a page (the one shown when `id` is
/// omitted), returned as `{ url, page }` for the front end to put on the clipboard. A page
/// without an id is given one first, through the ordinary save (docs/markdown.md section
/// 3.1), so `page` is the page's id afterward (it changes only when the save turns a `.md`
/// page that has ink into a `.notecraft` page).
pub(super) fn copy_link(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::PAGE_COPY_LINK;
    let page = match args.get("id").and_then(Value::as_str) {
        Some(page) => page.to_owned(),
        None => session
            .selection()
            .page
            .clone()
            .ok_or_else(|| invalid(id, "no page is shown"))?,
    };
    if !session.page_in_tree(&page) {
        return Err(invalid(id, "no such page"));
    }
    let (url, page) = session
        .page_link_url(&page)
        .map_err(|reason| invalid(id, &format!("cannot make a link: {reason}")))?;
    session.mark_changed();
    Ok(CommandOutput {
        value: json!({ "url": url, "page": page }),
    })
}

/// The folders of the notebooks the recent list knows: each recent notebook, and the notebook
/// around each recent page file.
fn recent_roots(session: &Session) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    for item in session.recents().items() {
        let root = match item.kind {
            RecentKind::Notebook => Some(PathBuf::from(&item.path)),
            RecentKind::Page => {
                let given = Path::new(&item.path);
                let file = std::path::absolute(given).unwrap_or_else(|_| given.to_path_buf());
                find_notebook_root(&file)
            }
        };
        if let Some(root) = root.filter(|root| !roots.contains(root)) {
            roots.push(root);
        }
    }
    roots
}

/// Make sure the notebook `notebook` is open, opening it from the recent list if needed.
/// Returns whether it had to be opened.
fn open_known_notebook(
    session: &mut Session,
    id: CommandId,
    notebook: &str,
) -> Result<bool, CommandError> {
    let open = session
        .notebooks()
        .iter()
        .any(|nb| nb.id == notebook && !session.is_loose_notebook(&nb.id));
    if open {
        return Ok(false);
    }
    for root in recent_roots(session) {
        if !root.is_dir() || notecraft_storage::read_notebook_header(&root).id != notebook {
            continue;
        }
        let nav = open_folder_for_navigation(&root).map_err(|err| invalid(id, &err.to_string()))?;
        super::file::register_notebook(session, &root, nav);
        if let Some(item) = RecentItem::new(RecentKind::Notebook, &root.to_string_lossy()) {
            session.recents_mut().push(item);
        }
        return Ok(true);
    }
    Err(invalid(
        id,
        "NoteCraft does not know that notebook. Open it once (File > Open), then try the link again.",
    ))
}

/// `link.open_url { url }`: show the page a `notecraft://open?notebook=<id>&page=<id>` link
/// points to, opening its notebook first when it is a known notebook that is not open. A link
/// without a page shows the notebook. Returns `{ notebook, page, opened_notebook }`. A link
/// that is not a NoteCraft link, names an unknown notebook, or names a page the notebook no
/// longer has is `invalid_args` with a message that says which.
pub(super) fn open_url(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::LINK_OPEN_URL;
    let text = args.get("url").and_then(Value::as_str).unwrap_or_default();
    let Some(url) = NoteCraftUrl::parse(text) else {
        return Err(invalid(id, "that is not a NoteCraft link"));
    };
    let opened = open_known_notebook(session, id, &url.notebook)?;
    let page = match &url.page {
        None => {
            super::nav::select_notebook(session, &url.notebook);
            session.selection().page.clone()
        }
        Some(fm_id) => {
            let found = session
                .find_page_by_frontmatter_id(&url.notebook, fm_id)
                .ok_or_else(|| {
                    invalid(
                        id,
                        "that page was not found in its notebook. It may have been deleted.",
                    )
                })?;
            super::links::show_page(session, &found);
            Some(found)
        }
    };
    session.mark_changed();
    Ok(CommandOutput {
        value: json!({
            "notebook": url.notebook,
            "page": page,
            "opened_notebook": opened,
        }),
    })
}

/// After `inserted` was pasted at byte `at` of page `page`: when it is one `notecraft://` link
/// to a page of the notebook shown, offer to turn it into a page link.
pub(super) fn after_paste(session: &mut Session, page: &str, at: usize, inserted: &str) {
    let trimmed = inserted.trim();
    let Some(url) = NoteCraftUrl::parse(trimmed) else {
        return;
    };
    let Some(fm_id) = url.page.as_deref() else {
        return;
    };
    if session.selection().notebook.as_deref() != Some(url.notebook.as_str()) {
        return;
    }
    let Some(target) = session.find_page_by_frontmatter_id(&url.notebook, fm_id) else {
        return;
    };
    let Some(text) = session.page_text(page) else {
        return;
    };
    let Some(region) = text.get(at..at + inserted.len()) else {
        return;
    };
    let Some(found) = region.find(trimmed) else {
        return;
    };
    let base = crate::session::body_start(text);
    let start = (at + found).saturating_sub(base);
    session.offer_url_paste(UrlPasteOffer {
        page: page.to_owned(),
        target,
        start,
        end: start + trimmed.len(),
        url: trimmed.to_owned(),
    });
}

/// `links.convert_pasted_url`: replace the pasted link with a link to the page in the shortest
/// form that resolves to it (`[[Page]]`; docs/markdown.md section 5.2), as one undo step.
/// Returns `{ applied }`.
pub(super) fn convert_pasted_url(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let Some(offer) = session.url_paste_offer().cloned() else {
        return Ok(applied(false));
    };
    let Some(span) = session.url_paste_span(&offer) else {
        return Ok(applied(false));
    };
    let index = session.link_index();
    let Some(target) = index.page(&offer.target) else {
        session.dismiss_url_paste();
        return Ok(applied(false));
    };
    let from = session.current_page_path().unwrap_or_default();
    let form = index.shortest_form(target, &from).replace('|', "\\|");
    let Some(ctx) = Ctx::new(session) else {
        return Ok(applied(false));
    };
    let insert = format!("[[{form}]]");
    let caret = span.start + insert.len();
    let edit = TextEdit {
        at: span.start,
        remove: span.len(),
        insert,
        anchor: caret,
        head: caret,
    };
    let done = ctx.apply(session, edit, false);
    session.dismiss_url_paste();
    Ok(applied(done))
}

/// `links.keep_pasted_url`: close the offer and keep the link as pasted.
pub(super) fn keep_pasted_url(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    Ok(applied(session.dismiss_url_paste()))
}
