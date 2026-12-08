//! `run --page <page> --cmd ...`: run commands against one page of a notebook through the
//! engine, then save. Nothing is written when a command fails, and a page whose file changed
//! on disk since it was read is never written over (exit code 5).

use std::process::ExitCode;

use notecraft_engine::cmd::Value;
use notecraft_engine::{SaveOutcome, Session};

use crate::notebook::{self, Failure};
use crate::{code, fail, out, run_commands, Globals};

/// What saving did for one page, for the report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub page: String,
    pub outcome: &'static str,
}

/// Save every changed page of `session`. `Err` carries the exit code and message of the worst
/// outcome: 5 if a file changed on disk, else 1.
pub fn save_all(session: &mut Session) -> Result<Vec<Saved>, Failure> {
    let mut saved = Vec::new();
    let mut failure: Option<Failure> = None;
    for (page, outcome) in session.save_dirty() {
        let (label, problem) = match outcome {
            SaveOutcome::Saved | SaveOutcome::Promoted { .. } => ("saved", None),
            SaveOutcome::Unchanged | SaveOutcome::NotDirty => ("unchanged", None),
            SaveOutcome::Conflict => (
                "conflict",
                Some(Failure::new(
                    code::CONFLICT,
                    format!("{page} changed on disk since it was read; nothing was written"),
                )),
            ),
            SaveOutcome::ReadOnly => (
                "read_only",
                Some(Failure::new(
                    code::ERROR,
                    format!("{page} is read-only; nothing was written"),
                )),
            ),
            SaveOutcome::NoFile => (
                "no_file",
                Some(Failure::new(code::ERROR, format!("{page} has no file"))),
            ),
            SaveOutcome::NeedsConfirm => (
                "needs_confirmation",
                Some(Failure::new(
                    code::ERROR,
                    format!("{page} loses something in OneNote format; run notebook.onenote_confirm_save to save it anyway"),
                )),
            ),
            SaveOutcome::Failed(reason) => (
                "failed",
                Some(Failure::new(
                    code::ERROR,
                    format!("cannot save {page}: {reason}"),
                )),
            ),
        };
        saved.push(Saved {
            page,
            outcome: label,
        });
        // A conflict outranks the other failures; otherwise the first one is kept.
        match (&failure, problem) {
            (None, Some(new)) => failure = Some(new),
            (Some(old), Some(new)) if old.code != code::CONFLICT && new.code == code::CONFLICT => {
                failure = Some(new);
            }
            _ => {}
        }
    }
    match failure {
        Some(failure) => Err(failure),
        None => Ok(saved),
    }
}

/// `run --page`: open the notebook, show the page, run `cmds`, and save.
pub fn run_on_page(globals: &Globals, query: &str, cmds: Vec<(String, Value)>) -> ExitCode {
    let notebook = match notebook::open(globals.notebook.as_deref()) {
        Ok(notebook) => notebook,
        Err(failure) => return fail(globals, &failure),
    };
    let pages = notebook.pages();
    let page = match notebook::resolve(&pages, query) {
        Ok(page) => page,
        Err(failure) => return fail(globals, &failure),
    };

    let crate::pagejob::Opened {
        registry,
        mut session,
    } = crate::pagejob::fresh(&notebook);
    // The saved note tags again, kept as a store so new custom tags are written back.
    let tags = crate::tags_store::load(&mut session);
    if let Err(error) = registry.run(
        &mut session,
        "nav.page.select",
        serde_json::json!({ "id": page.id }),
    ) {
        return fail(globals, &Failure::new(code::ERROR, error.to_string()));
    }
    session.load_current_page();
    if let Some(notice) = session.current_page_notice() {
        if notice.read_only {
            let message = format!("cannot edit {}: {}", page.entry.rel_path, notice.text);
            return fail(globals, &Failure::new(code::ERROR, message));
        }
    }

    let ran = run_commands(&registry, &mut session, cmds, globals.quiet);
    tags.save(&session);
    if let Err(code) = ran {
        return ExitCode::from(code);
    }
    match save_all(&mut session) {
        Ok(saved) => {
            if !globals.quiet {
                let saved: Vec<Value> = saved
                    .iter()
                    .map(|s| serde_json::json!({ "page": s.page, "outcome": s.outcome }))
                    .collect();
                out(&serde_json::json!({ "ok": true, "saved": saved }).to_string());
            }
            ExitCode::SUCCESS
        }
        Err(failure) => fail(globals, &failure),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use notecraft_engine::cmd::Registry;
    use notecraft_engine::open::notebook_from_tree;

    fn sample() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let section = dir.path().join("S");
        std::fs::create_dir_all(&section).unwrap();
        std::fs::write(section.join("P.md"), "# Title\n\nBody\n").unwrap();
        dir
    }

    fn open(dir: &std::path::Path) -> (Session, Registry, String) {
        let root = dir.to_str().unwrap();
        let notebook = notebook::open(Some(root)).unwrap();
        let pages = notebook.pages();
        let id = pages[0].id.clone();
        let registry = Registry::builtin();
        let mut session = Session::new();
        session.open_notebook(notebook_from_tree(&notebook.tree));
        session.set_notebook_root(&notebook.tree.id, &notebook.root);
        registry
            .run(
                &mut session,
                "nav.page.select",
                serde_json::json!({ "id": id }),
            )
            .unwrap();
        session.load_current_page();
        (session, registry, id)
    }

    fn type_text(session: &mut Session, registry: &Registry, at: u64, text: &str) {
        registry
            .run(session, "text.set_caret", serde_json::json!({ "at": at }))
            .unwrap();
        registry
            .run(session, "text.insert", serde_json::json!({ "text": text }))
            .unwrap();
    }

    #[test]
    fn a_changed_page_is_saved() {
        let dir = sample();
        let (mut session, registry, _) = open(dir.path());
        type_text(&mut session, &registry, 7, " two");
        let saved = save_all(&mut session).unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].outcome, "saved");
        let text = std::fs::read_to_string(dir.path().join("S").join("P.md")).unwrap();
        assert_eq!(text, "# Title two\n\nBody\n");
    }

    #[test]
    fn a_file_changed_on_disk_is_a_conflict_and_is_not_written_over() {
        let dir = sample();
        let (mut session, registry, _) = open(dir.path());
        type_text(&mut session, &registry, 7, " two");
        let file = dir.path().join("S").join("P.md");
        std::fs::write(&file, "# Changed elsewhere\n").unwrap();
        let failure = save_all(&mut session).unwrap_err();
        assert_eq!(failure.code, code::CONFLICT);
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "# Changed elsewhere\n"
        );
    }

    #[test]
    fn converting_a_page_updates_the_section_list_in_the_form_the_app_writes() {
        let dir = sample();
        let section = dir.path().join("S");
        std::fs::write(
            section.join(".section.toml"),
            "format = 1\nkind = \"section\"\n\n[[pages]]\nfile = \"P.md\"\nlevel = 0\n",
        )
        .unwrap();
        let (mut session, registry, _) = open(dir.path());
        registry
            .run(
                &mut session,
                "shape.insert",
                serde_json::json!({ "x": 10.0, "y": 10.0, "w": 80.0, "h": 60.0, "kind": "rectangle" }),
            )
            .unwrap();
        let saved = save_all(&mut session).unwrap();
        assert_eq!(saved[0].outcome, "saved");
        assert!(section.join("P.notecraft").is_file());
        assert!(!section.join("P.md").exists());
        let toml = std::fs::read_to_string(section.join(".section.toml")).unwrap();
        assert!(toml.contains("file = \"P.notecraft\""), "{toml}");
        assert!(!toml.contains("P.md"), "{toml}");
    }

    #[test]
    fn nothing_changed_means_nothing_to_save() {
        let dir = sample();
        let (mut session, _, _) = open(dir.path());
        assert_eq!(save_all(&mut session).unwrap(), Vec::new());
    }
}
