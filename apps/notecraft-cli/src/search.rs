//! `search`: ranked full-text hits, or tagged items, from the notebook index. It calls the
//! same `notecraft_engine::search::search` the desktop app does.

use std::collections::BTreeMap;
use std::process::ExitCode;

use notecraft_engine::search::{
    index_notebook, search, HitKind, SearchHit, SearchRoot, SearchScope, SearchSort, MAX_RESULTS,
};
use notecraft_engine::session::Selection;
use notecraft_storage::index::{Index, TagScope, TaggedRow};
use notecraft_storage::index_path;

use crate::notebook::{self, folder_arg, Failure, Notebook};
use crate::{bad_args, code, err, fail, out, Globals};

/// Hits printed when `--limit` is not given.
pub const DEFAULT_LIMIT: usize = 20;
/// Most `--tag` options accepted.
pub const MAX_TAGS: usize = 32;

/// What the command line asked for.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub query: String,
    pub tags: Vec<String>,
    /// A bare `--tag` (no tag name): any note tag counts.
    pub any_tag: bool,
    pub limit: usize,
    pub scope: Option<String>,
    pub within: Option<String>,
    pub folder: Option<String>,
}

impl Request {
    /// Whether hits are limited to tagged pages (named tags or a bare `--tag`).
    pub fn filters_tags(&self) -> bool {
        self.any_tag || !self.tags.is_empty()
    }

    /// The tags to match; empty means any tag (a bare `--tag`).
    pub fn tag_filter(&self) -> &[String] {
        if self.any_tag {
            &[]
        } else {
            &self.tags
        }
    }
}

/// A note tag as typed: without the `#`, lowercase.
pub fn clean_tag(text: &str) -> String {
    text.trim().trim_start_matches('#').to_lowercase()
}

fn parse(rest: &[String]) -> Result<Request, String> {
    let mut request = Request {
        limit: DEFAULT_LIMIT,
        ..Request::default()
    };
    let mut positional: Vec<&str> = Vec::new();
    let mut args = rest.iter();
    while let Some(arg) = args.next() {
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_owned())),
            _ => (arg.as_str(), None),
        };
        // A bare `--tag` (last, or followed by another option) means any note tag.
        if name == "--tag" && inline.is_none() {
            let next_is_value = args
                .clone()
                .next()
                .is_some_and(|next| !next.starts_with("--"));
            if !next_is_value {
                request.any_tag = true;
                continue;
            }
        }
        match name {
            "--tag" | "--limit" | "--scope" | "--in" => {
                let Some(value) = inline.or_else(|| args.next().cloned()) else {
                    return Err(format!("{name} needs a value"));
                };
                match name {
                    "--tag" => {
                        let tag = clean_tag(&value);
                        if tag.is_empty() {
                            return Err("--tag needs a tag name".to_owned());
                        }
                        if request.tags.len() >= MAX_TAGS {
                            return Err(format!("at most {MAX_TAGS} --tag options"));
                        }
                        if !request.tags.contains(&tag) {
                            request.tags.push(tag);
                        }
                    }
                    "--limit" => {
                        request.limit = match value.trim().parse::<usize>() {
                            Ok(n) if n >= 1 => n.min(MAX_RESULTS),
                            _ => {
                                return Err(format!(
                                    "--limit must be a whole number from 1 to {MAX_RESULTS}"
                                ))
                            }
                        };
                    }
                    "--scope" => request.scope = Some(value),
                    _ => request.within = Some(value),
                }
            }
            other if other.starts_with("--") => {
                return Err(format!("unknown option `{other}` for search"));
            }
            _ => positional.push(arg),
        }
    }
    if positional.len() > 2 {
        return Err("search takes a query and at most one notebook folder".to_owned());
    }
    request.query = positional
        .first()
        .map(|q| (*q).to_owned())
        .unwrap_or_default();
    request.folder = positional.get(1).map(|f| (*f).to_owned());
    if request.query.trim().is_empty() && request.tags.is_empty() && !request.any_tag {
        return Err("search needs a query or at least one --tag".to_owned());
    }
    Ok(request)
}

/// The scope options, resolved against the notebook.
struct Where {
    scope: SearchScope,
    selection: Selection,
    tags: TagScope,
}

fn resolve_where(request: &Request, notebook: &Notebook) -> Result<Where, Failure> {
    let id = notebook.tree.id.clone();
    let scope = match request.scope.as_deref() {
        None => SearchScope::Notebook,
        Some(text) => SearchScope::from_id(text).ok_or_else(|| {
            Failure::new(
                code::BAD_ARGS,
                "--scope must be one of notebook, section, group, page",
            )
        })?,
    };
    let mut selection = Selection {
        notebook: Some(id.clone()),
        ..Selection::default()
    };
    let needs_in = matches!(
        scope,
        SearchScope::Page | SearchScope::Section | SearchScope::Group
    );
    let within = request
        .within
        .as_deref()
        .map(|w| w.trim().trim_matches('/'));
    if needs_in != within.is_some() {
        return Err(Failure::new(
            code::BAD_ARGS,
            if needs_in {
                "--scope page, section, or group needs --in <page or section path>"
            } else {
                "--in only goes with --scope page, section, or group"
            },
        ));
    }
    let mut tags = TagScope::Notebook;
    if let Some(within) = within {
        if scope == SearchScope::Page {
            let pages = notebook.pages();
            let page = notebook::resolve(&pages, within)?;
            selection.page = Some(page.id.clone());
            selection.section = Some(format!("{id}/{}", page.section));
            tags = TagScope::Page(page.id.clone());
        } else {
            let known = notebook
                .tree
                .sections()
                .iter()
                .any(|section| section.rel_path == within);
            if !known {
                return Err(Failure::new(
                    code::NOT_FOUND,
                    format!("no section `{within}` in the notebook"),
                ));
            }
            selection.section = Some(format!("{id}/{within}"));
            tags = if scope == SearchScope::Section {
                TagScope::Folder(within.to_owned())
            } else {
                // The group that holds the section; a top-level section means the notebook.
                within
                    .rsplit_once('/')
                    .map_or(TagScope::Notebook, |(group, _)| {
                        TagScope::Folder(group.to_owned())
                    })
            };
        }
    }
    Ok(Where {
        scope,
        selection,
        tags,
    })
}

/// What a search found, before it is shown.
pub enum Outcome {
    Ranked(RankedOut),
    Tagged(TaggedOut),
}

/// Ranked page (and attachment) hits.
pub struct RankedOut {
    pub hits: Vec<SearchHit>,
    pub truncated: bool,
    /// With `--tag`: the tags each hit's page carries, by page id.
    pub carried: BTreeMap<String, Vec<String>>,
    pub scope: SearchScope,
}

/// Tagged items, for a search with tags and no query.
pub struct TaggedOut {
    pub rows: Vec<TaggedRow>,
    pub truncated: bool,
    pub scope: SearchScope,
}

/// Run a request against the notebook: the index is brought up to date first, as the app's
/// refresh would. If that fails but an index exists (a read-only notebook), what is there is
/// searched and `warn` hears about it. Shared by the `search` subcommand and the MCP tool.
pub fn run_search(
    request: &Request,
    notebook: &Notebook,
    warn: &mut dyn FnMut(&str),
) -> Result<Outcome, Failure> {
    let place = resolve_where(request, notebook)?;
    if let Err(message) = index_notebook(&notebook.root, false) {
        if !index_path(&notebook.root).is_file() {
            return Err(Failure::new(
                code::ERROR,
                format!("cannot update the index: {message}"),
            ));
        }
        warn(&format!("the index was not updated: {message}"));
    }
    if request.query.trim().is_empty() {
        tagged_only(request, &place, notebook).map(Outcome::Tagged)
    } else {
        ranked(request, &place, notebook).map(Outcome::Ranked)
    }
}

/// `search <query> [--tag <t>]... [--limit <n>] [--scope <s> --in <path>] [<folder>]`.
pub fn search_command(globals: &Globals, rest: &[String]) -> ExitCode {
    let request = match parse(rest) {
        Ok(request) => request,
        Err(message) => return bad_args(&message),
    };
    let explicit = match folder_arg(globals.notebook.as_deref(), request.folder.as_deref()) {
        Ok(explicit) => explicit,
        Err(failure) => return fail(globals, &failure),
    };
    let notebook = match notebook::open(explicit.as_deref()) {
        Ok(notebook) => notebook,
        Err(failure) => return fail(globals, &failure),
    };
    let outcome = run_search(&request, &notebook, &mut |warning| {
        err(&format!("notecraft-cli: warning: {warning}"));
    });
    match outcome {
        Ok(Outcome::Ranked(found)) => show_ranked(globals, &request, &notebook, &found),
        Ok(Outcome::Tagged(found)) => show_tagged(globals, &request, &notebook, &found),
        Err(failure) => return fail(globals, &failure),
    }
    ExitCode::SUCCESS
}

/// The tagged items in `scope` carrying any of `tags`, in notebook order.
fn tagged(
    notebook: &Notebook,
    scope: &TagScope,
    tags: &[String],
) -> Result<Vec<TaggedRow>, String> {
    let index = Index::open(&index_path(&notebook.root)).map_err(|e| e.to_string())?;
    index.tagged_items(scope, tags).map_err(|e| e.to_string())
}

fn ranked(request: &Request, place: &Where, notebook: &Notebook) -> Result<RankedOut, Failure> {
    let root = SearchRoot {
        id: notebook.tree.id.clone(),
        name: notebook.tree.name.clone(),
        path: notebook.root.clone(),
    };
    let results = search(
        std::slice::from_ref(&root),
        &place.selection,
        &request.query,
        place.scope,
        SearchSort::Relevance,
    );
    let mut truncated = results.truncated;
    // With --tag, only pages that carry one of the tags stay, with the tags they carry.
    let mut carried: BTreeMap<String, Vec<String>> = BTreeMap::new();
    if request.filters_tags() {
        let rows = tagged(notebook, &TagScope::Notebook, request.tag_filter())
            .map_err(|m| Failure::new(code::ERROR, format!("cannot read tags: {m}")))?;
        for row in rows {
            let list = carried.entry(row.page_id).or_default();
            if !list.contains(&row.tag) {
                list.push(row.tag);
            }
        }
    }
    let mut hits: Vec<SearchHit> = results
        .hits
        .into_iter()
        .filter(|hit| {
            !request.filters_tags()
                || (hit.kind == HitKind::Page && carried.contains_key(&hit.page_id))
        })
        .collect();
    if hits.len() > request.limit {
        hits.truncate(request.limit);
        truncated = true;
    }
    Ok(RankedOut {
        hits,
        truncated,
        carried,
        scope: place.scope,
    })
}

/// The path a page is shown under: the path the notebook lists it by (for a notebook stored in
/// OneNote format, `<section>/<title>.md`, a name and not a file), else its id without the
/// notebook id.
fn page_path_of(notebook: &Notebook, page_id: &str) -> String {
    if let Some(page) = notebook.pages().iter().find(|p| p.id == page_id) {
        return page.entry.rel_path.clone();
    }
    page_id
        .strip_prefix(&format!("{}/", notebook.tree.id))
        .unwrap_or(page_id)
        .to_owned()
}

/// The path a hit is shown under: the file of an attachment, else the page path.
fn hit_path(notebook: &Notebook, hit: &SearchHit) -> String {
    match &hit.attachment {
        Some(file) => file.path.clone(),
        None => page_path_of(notebook, &hit.page_id),
    }
}

/// The JSON of ranked hits (`search --json` and the MCP `search_notes` tool).
pub fn ranked_json(request: &Request, notebook: &Notebook, found: &RankedOut) -> serde_json::Value {
    let list: Vec<serde_json::Value> = found
        .hits
        .iter()
        .map(|hit| {
            let mut value = serde_json::json!({
                "kind": if hit.kind == HitKind::Page { "page" } else { "attachment" },
                "path": hit_path(notebook, hit),
                "page_id": hit.page_id,
                "title": hit.title,
                "section": hit.section_path,
                "rank": hit.rank,
                "modified": hit.modified,
                "snippet": hit.snippet,
                "highlights": hit.highlights.iter().map(|(a, b)| [a, b]).collect::<Vec<_>>(),
            });
            if let (Some(tags), Some(map)) =
                (found.carried.get(&hit.page_id), value.as_object_mut())
            {
                map.insert("tags".to_owned(), serde_json::json!(tags));
            }
            value
        })
        .collect();
    serde_json::json!({
        "ok": true,
        "query": request.query,
        "tags": request.tags,
        "scope": found.scope.id(),
        "count": list.len(),
        "truncated": found.truncated,
        "hits": list,
    })
}

fn show_ranked(globals: &Globals, request: &Request, notebook: &Notebook, found: &RankedOut) {
    if globals.json {
        out(&ranked_json(request, notebook, found).to_string());
        return;
    }
    for hit in &found.hits {
        out(&format!("{}  {}", hit_path(notebook, hit), hit.title));
        if !hit.snippet.trim().is_empty() {
            out(&format!("    {}", hit.snippet.trim()));
        }
    }
    if found.hits.is_empty() && !globals.quiet {
        out("No matches.");
    }
    if found.truncated {
        err(&format!(
            "notecraft-cli: more pages matched; showing the first {}",
            found.hits.len()
        ));
    }
}

fn tagged_only(
    request: &Request,
    place: &Where,
    notebook: &Notebook,
) -> Result<TaggedOut, Failure> {
    let mut rows = tagged(notebook, &place.tags, request.tag_filter())
        .map_err(|m| Failure::new(code::ERROR, format!("cannot read tags: {m}")))?;
    let truncated = rows.len() > request.limit;
    rows.truncate(request.limit);
    Ok(TaggedOut {
        rows,
        truncated,
        scope: place.scope,
    })
}

/// The JSON of tagged items (`search --json` and the MCP `search_notes` tool).
pub fn tagged_json(request: &Request, notebook: &Notebook, found: &TaggedOut) -> serde_json::Value {
    let list: Vec<serde_json::Value> = found
        .rows
        .iter()
        .map(|row| {
            serde_json::json!({
                "path": page_path_of(notebook, &row.page_id),
                "page_id": row.page_id,
                "title": row.page_title,
                "section": row.section,
                "tag": row.tag,
                "text": row.text,
                "checked": row.checked,
                "modified": row.modified,
            })
        })
        .collect();
    serde_json::json!({
        "ok": true,
        "tags": request.tags,
        "scope": found.scope.id(),
        "count": list.len(),
        "truncated": found.truncated,
        "items": list,
    })
}

fn show_tagged(globals: &Globals, request: &Request, notebook: &Notebook, found: &TaggedOut) {
    if globals.json {
        out(&tagged_json(request, notebook, found).to_string());
        return;
    }
    for row in &found.rows {
        let mark = match row.checked {
            Some(true) => " [x]",
            Some(false) => " [ ]",
            None => "",
        };
        out(&format!(
            "{}  {}  #{}{} {}",
            page_path_of(notebook, &row.page_id),
            row.page_title,
            row.tag,
            mark,
            row.text.trim()
        ));
    }
    if found.rows.is_empty() && !globals.quiet {
        out("No tagged items.");
    }
    if found.truncated {
        err(&format!(
            "notecraft-cli: more items matched; showing the first {}",
            found.rows.len()
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn options_are_parsed() {
        let r = parse(&args(&[
            "budget",
            "--tag",
            "#Todo",
            "--tag=idea",
            "--limit",
            "5",
            "/nb",
        ]))
        .unwrap_or_default();
        assert_eq!(r.query, "budget");
        assert_eq!(r.tags, ["todo", "idea"]);
        assert_eq!(r.limit, 5);
        assert_eq!(r.folder.as_deref(), Some("/nb"));
        let r = parse(&args(&["--tag", "todo"])).unwrap_or_default();
        assert!(r.query.is_empty());
        assert_eq!(r.limit, DEFAULT_LIMIT);
        // A bare --tag lists every tagged item (the help text): last, or before an option.
        let r = parse(&args(&["--tag"])).unwrap_or_default();
        assert!(r.any_tag && r.tags.is_empty() && r.query.is_empty());
        assert!(r.filters_tags() && r.tag_filter().is_empty());
        let r = parse(&args(&["--tag", "--limit", "3"])).unwrap_or_default();
        assert!(r.any_tag);
        assert_eq!(r.limit, 3);
        let r = parse(&args(&["x", "--limit", "99999"])).unwrap_or_default();
        assert_eq!(r.limit, MAX_RESULTS);
    }

    #[test]
    fn bad_options_are_errors() {
        for bad in [
            &["--limit", "3"][..],
            &["x", "--limit", "0"],
            &["x", "--limit", "many"],
            &["x", "--tag", "#"],
            &["x", "--tag="],
            &["x", "--nope"],
            &["a", "b", "c"],
        ] {
            assert!(parse(&args(bad)).is_err(), "{bad:?}");
        }
    }
}
