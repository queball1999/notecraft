//! Command discovery for agents: each command as JSON with a JSON Schema for its arguments,
//! and a ranked search over ids, labels, and descriptions. The control channel's
//! `command.list` and `command.find` and the MCP server's `find_commands` share this, so
//! every surface describes a command the same way (docs/control-protocol.md section 3).

use super::{ArgKind, CommandSpec, Registry, Status, Value};
use serde_json::{json, Map};

/// Most results one search returns.
pub const MAX_FIND: usize = 200;
/// Results a search returns when no limit is given.
pub const DEFAULT_FIND: usize = 20;
/// Longest query looked at, in characters; the rest is ignored.
const MAX_QUERY_CHARS: usize = 200;
/// Most query words looked at.
const MAX_WORDS: usize = 8;

/// The JSON type name of an argument kind, as JSON Schema writes it.
pub fn kind_name(kind: ArgKind) -> &'static str {
    match kind {
        ArgKind::Bool => "boolean",
        ArgKind::Integer => "integer",
        ArgKind::Number => "number",
        ArgKind::String => "string",
        ArgKind::Array => "array",
    }
}

/// `ready` or `coming_soon`.
pub fn status_name(status: Status) -> &'static str {
    match status {
        Status::Ready => "ready",
        Status::ComingSoon => "coming_soon",
    }
}

/// The JSON Schema of a command's arguments: an object whose properties are its arguments.
/// Unknown arguments are refused by the registry, so `additionalProperties` is false.
pub fn input_schema(spec: &CommandSpec) -> Value {
    let mut properties = Map::new();
    let mut required = Vec::new();
    for arg in spec.args_schema {
        properties.insert(
            arg.name.to_owned(),
            json!({ "type": kind_name(arg.kind), "description": arg.description }),
        );
        if arg.required {
            required.push(Value::from(arg.name));
        }
    }
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    })
}

/// One command as JSON: id, label, description, status, shortcut, flags, and `input_schema`.
pub fn spec_json(spec: &CommandSpec) -> Value {
    json!({
        "id": spec.id.as_str(),
        "label": spec.label,
        "description": spec.description,
        "status": status_name(spec.status),
        "shortcut": spec.default_shortcut,
        "undoable": spec.undoable,
        "destructive": spec.destructive,
        "input_schema": input_schema(spec),
    })
}

/// The commands whose id, label, or description holds every word of `query` (any case),
/// best first: a word in the id counts most, then the label, then the description. An empty
/// query lists every command in id order. Coming Soon commands are left out unless
/// `coming_soon` is set. At most `limit` results (capped at [`MAX_FIND`]).
pub fn find<'r>(
    registry: &'r Registry,
    query: &str,
    limit: usize,
    coming_soon: bool,
) -> Vec<&'r CommandSpec> {
    let query: String = query.chars().take(MAX_QUERY_CHARS).collect();
    let words: Vec<String> = query
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|w| !w.is_empty())
        .take(MAX_WORDS)
        .map(str::to_lowercase)
        .collect();
    let mut hits: Vec<(u32, &CommandSpec)> = registry
        .specs()
        .filter(|spec| coming_soon || spec.status == Status::Ready)
        .filter_map(|spec| score(spec, &words).map(|s| (s, spec)))
        .collect();
    // Stable sort: equal scores keep id order.
    hits.sort_by_key(|hit| std::cmp::Reverse(hit.0));
    hits.into_iter()
        .take(limit.min(MAX_FIND))
        .map(|(_, spec)| spec)
        .collect()
}

/// How well `spec` matches every word, or `None` when one word is missing.
fn score(spec: &CommandSpec, words: &[String]) -> Option<u32> {
    let id = spec.id.as_str().to_lowercase();
    let label = spec.label.to_lowercase();
    let description = spec.description.to_lowercase();
    let mut total = 0u32;
    for word in words {
        let mut best = 0u32;
        if id == *word {
            best = 100;
        } else if id.starts_with(word.as_str()) {
            best = 40;
        } else if id.contains(word.as_str()) {
            best = 30;
        }
        if label.contains(word.as_str()) {
            best = best.max(20);
        }
        if description.contains(word.as_str()) {
            best = best.max(5);
        }
        if best == 0 {
            return None;
        }
        total = total.saturating_add(best);
    }
    Some(total)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::cmd::ids;

    #[test]
    fn the_schema_lists_arguments_and_required_ones() {
        let registry = Registry::builtin();
        let spec = registry.get(ids::VIEW_THEME_SET.as_str()).unwrap();
        let schema = input_schema(spec);
        assert_eq!(schema["type"], "object");
        assert_eq!(schema["additionalProperties"], false);
        assert_eq!(schema["properties"]["preset"]["type"], "string");
        assert!(schema["required"]
            .as_array()
            .unwrap()
            .contains(&Value::from("preset")));
        let json = spec_json(spec);
        assert_eq!(json["id"], "view.theme.set");
        assert_eq!(json["status"], "ready");
        assert_eq!(json["input_schema"], schema);
    }

    #[test]
    fn every_schema_is_an_object_with_known_types() {
        for spec in Registry::builtin().specs() {
            let schema = input_schema(spec);
            for (_, property) in schema["properties"].as_object().unwrap() {
                let kind = property["type"].as_str().unwrap();
                assert!(
                    ["boolean", "integer", "number", "string", "array"].contains(&kind),
                    "{}",
                    spec.id
                );
            }
        }
    }

    #[test]
    fn find_ranks_id_matches_first_and_needs_every_word() {
        let registry = Registry::builtin();
        let hits = find(&registry, "theme", 10, false);
        assert_eq!(hits[0].id.as_str(), "view.theme.set");
        let hits = find(&registry, "dialog close", 10, false);
        assert_eq!(hits[0].id.as_str(), "dialog.close");
        assert!(find(&registry, "theme zzzzzz", 10, false).is_empty());
        let exact = find(&registry, "DIALOG.ANSWER", 10, false);
        assert_eq!(exact[0].id.as_str(), "dialog.answer");
    }

    #[test]
    fn find_limits_and_filters_coming_soon() {
        let registry = Registry::builtin();
        assert_eq!(find(&registry, "", 3, true).len(), 3);
        assert!(find(&registry, "", usize::MAX, true).len() <= MAX_FIND);
        let ready = find(&registry, "", MAX_FIND, false);
        assert!(ready.iter().all(|spec| spec.status == Status::Ready));
        let all = find(&registry, "help", MAX_FIND, true);
        assert!(all.iter().any(|spec| spec.status == Status::ComingSoon));
        // A hostile query is bounded and matches nothing.
        let long = "x".repeat(100_000);
        assert!(find(&registry, &long, 5, true).is_empty());
    }
}
