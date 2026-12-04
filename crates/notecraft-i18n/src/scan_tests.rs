//! Source scans that keep the code and `locales/en-US.ftl` in step: every message id used in
//! code exists, and every id in the table is used somewhere.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::*;

/// Ids built at run time from a prefix; other tests check them against the registry or the
/// enum lists they cover (`cmd-*` in ui-egui `i18n.rs`, the enum labels in the pane tests).
const DYNAMIC_PREFIXES: &[&str] = &[
    "cmd-",
    "search-scope-",
    "search-sort-",
    "tags-summary-group-",
    "trash-kind-",
    "template-",
];

/// Calls whose first argument is a message id.
const CALLS: &[&str] = &["tr", "tr_args", "t", "t_args"];

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn sources() -> Vec<(PathBuf, String)> {
    let root = workspace_root();
    let mut files = Vec::new();
    for top in ["crates", "apps"] {
        rust_files(&root.join(top), &mut files);
    }
    files
        .into_iter()
        .filter(|p| !p.ends_with("scan_tests.rs"))
        .filter_map(|p| std::fs::read_to_string(&p).ok().map(|s| (p, s)))
        .collect()
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '.'
}

/// The string literal ids passed straight to a lookup call, as (file, id).
fn used_ids(files: &[(PathBuf, String)]) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    for (path, text) in files {
        for call in CALLS {
            let needle = format!("{call}(");
            let mut from = 0;
            while let Some(found) = text[from..].find(&needle) {
                let at = from + found;
                from = at + needle.len();
                let before = text[..at].chars().next_back();
                // `notecraft_i18n::t(` is a call; `format(` or `x.t(` is not.
                let is_call = match before {
                    None => true,
                    Some(c) => !is_ident_char(c) || text[..at].ends_with("i18n::"),
                };
                if !is_call {
                    continue;
                }
                let rest = text[from..].trim_start();
                if let Some(rest) = rest.strip_prefix('"') {
                    if let Some(end) = rest.find('"') {
                        out.push((path.clone(), rest[..end].to_owned()));
                    }
                }
            }
        }
    }
    out
}

#[test]
fn the_table_is_sound() {
    assert_eq!(table_problems(), Vec::<String>::new());
}

#[test]
fn every_id_used_in_code_exists_in_en_us() {
    let files = sources();
    assert!(
        files.len() > 50,
        "the scan found only {} files",
        files.len()
    );
    let known: BTreeSet<String> = message_ids().into_iter().collect();
    let used = used_ids(&files);
    assert!(used.len() > 300, "the scan found only {} calls", used.len());
    let mut missing = Vec::new();
    for (path, id) in used {
        if !known.contains(&id) && !id.starts_with("no-such") {
            missing.push(format!("{}: {id}", path.display()));
        }
    }
    assert_eq!(missing, Vec::<String>::new());
}

#[test]
fn every_en_us_id_is_used_in_code() {
    let files = sources();
    let mut unused = Vec::new();
    for id in message_ids() {
        if DYNAMIC_PREFIXES.iter().any(|p| id.starts_with(p)) || id.starts_with("i18n-test-") {
            continue;
        }
        let quoted = format!("\"{id}\"");
        if !files.iter().any(|(_, text)| text.contains(&quoted)) {
            unused.push(id);
        }
    }
    assert_eq!(unused, Vec::<String>::new());
}
