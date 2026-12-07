use super::*;
use notecraft_storage::meta::{marker_path, meta_dir, override_data_dir, DataDirGuard};
use notecraft_storage::write_storage_kind;

/// An injected data folder, so no test touches the real user folder.
fn data() -> (tempfile::TempDir, DataDirGuard) {
    let dir = tempfile::tempdir().unwrap();
    let guard = override_data_dir(dir.path());
    (dir, guard)
}

fn notebook(dir: &Path) {
    fs::create_dir_all(dir.join("Work")).unwrap();
    fs::write(dir.join("Work/Plan.md"), "plan\n").unwrap();
    fs::write(dir.join("Work/Notes.md"), "notes\n").unwrap();
    fs::write(dir.join("Loose.md"), "loose\n").unwrap();
    write_storage_kind(dir, StorageKind::Markdown).unwrap();
}

fn stage_onenote(staging: &Path) -> Result<(), String> {
    fs::write(staging.join("Work.one"), b"one").map_err(|e| e.to_string())?;
    fs::write(staging.join("Open Notebook.onetoc2"), b"toc").map_err(|e| e.to_string())
}

fn swap(root: &Path) -> Swap<'_> {
    Swap {
        root,
        from: StorageKind::Markdown,
        to: StorageKind::OneNote,
        tag: "100",
        backup: Some("b.zip".to_owned()),
    }
}

fn assert_original(root: &Path) {
    assert_eq!(
        fs::read_to_string(root.join("Work/Plan.md")).unwrap(),
        "plan\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("Work/Notes.md")).unwrap(),
        "notes\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("Loose.md")).unwrap(),
        "loose\n"
    );
    assert!(!root.join("Work.one").exists());
    assert!(!root.join("Open Notebook.onetoc2").exists());
    assert!(!root.join(STAGING_DIR).exists());
    assert!(!journal_path(root).exists());
    assert_eq!(read_storage_kind(root), StorageKind::Markdown);
}

fn assert_converted(root: &Path) {
    assert_eq!(fs::read(root.join("Work.one")).unwrap(), b"one");
    assert_eq!(
        fs::read(root.join("Open Notebook.onetoc2")).unwrap(),
        b"toc"
    );
    assert!(!root.join("Work").exists());
    assert!(!root.join("Loose.md").exists());
    assert!(!root.join(STAGING_DIR).exists());
    assert!(!journal_path(root).exists());
    assert_eq!(read_storage_kind(root), StorageKind::OneNote);
    // No `.notecraft` folder: the marker is the one file NoteCraft leaves in the notebook, and
    // the kept-aside files are in the data folder.
    assert!(!root.join(".notecraft").exists());
    assert!(marker_path(root).is_file());
    let aside = meta_dir(root).join("history/convert/markdown-100");
    assert_eq!(
        fs::read_to_string(aside.join("Work/Plan.md")).unwrap(),
        "plan\n"
    );
    assert_eq!(
        fs::read_to_string(aside.join("Loose.md")).unwrap(),
        "loose\n"
    );
}

#[test]
fn a_conversion_without_a_crash_leaves_no_journal() {
    let _data = data();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    notebook(root);
    let done = run(&swap(root), stage_onenote, None).unwrap();
    assert!(done.aside.ends_with("markdown-100"));
    assert!(done.aside.starts_with(_data.0.path()), "the data folder");
    assert_converted(root);
    assert_eq!(recover(root), None);
}

#[test]
fn a_crash_before_the_kind_is_written_rolls_back_at_every_step() {
    let _data = data();
    let points = [
        CrashAt::AfterJournal,
        CrashAt::AfterStaging,
        CrashAt::AfterPlan,
        CrashAt::MidAside(0),
        CrashAt::MidAside(1),
        CrashAt::MidAside(2),
        CrashAt::AfterAside,
        CrashAt::MidIn(0),
        CrashAt::MidIn(1),
        CrashAt::AfterIn,
    ];
    for point in points {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        notebook(root);
        let result = run(&swap(root), stage_onenote, Some(point));
        assert_eq!(result, Err(SwapError::Crashed(point)), "{point:?}");
        assert!(journal_path(root).is_file(), "{point:?}");
        let recovered = recover(root);
        assert_eq!(
            recovered,
            Some(Recovered::RolledBack {
                from: StorageKind::Markdown,
                to: StorageKind::OneNote
            }),
            "{point:?}"
        );
        assert_original(root);
        assert!(
            !root.join(CONVERT_DIR).join("markdown-100").exists(),
            "{point:?}"
        );
        assert_eq!(recover(root), None, "{point:?}");
    }
}

#[test]
fn a_crash_after_the_kind_is_written_is_finished() {
    let _data = data();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    notebook(root);
    let result = run(&swap(root), stage_onenote, Some(CrashAt::AfterKind));
    assert_eq!(result, Err(SwapError::Crashed(CrashAt::AfterKind)));
    let recovered = recover(root).unwrap();
    assert_eq!(
        recovered,
        Recovered::Completed {
            to: StorageKind::OneNote
        }
    );
    assert!(recovered.message().contains("finished it"));
    assert_converted(root);
}

#[test]
fn a_crash_while_converting_back_is_repaired_too() {
    let _data = data();
    // OneNote to Markdown: the old entries are .one files, the new ones a folder.
    for point in [
        CrashAt::MidAside(1),
        CrashAt::MidIn(0),
        CrashAt::AfterIn,
        CrashAt::AfterKind,
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::write(root.join("Work.one"), b"one").unwrap();
        fs::write(root.join("Open Notebook.onetoc2"), b"toc").unwrap();
        write_storage_kind(root, StorageKind::OneNote).unwrap();
        fs::create_dir_all(notecraft_storage::meta::meta_path(root, "media")).unwrap();
        let back = Swap {
            root,
            from: StorageKind::OneNote,
            to: StorageKind::Markdown,
            tag: "200",
            backup: None,
        };
        let stage = |staging: &Path| {
            fs::create_dir_all(staging.join("Work")).map_err(|e| e.to_string())?;
            fs::write(staging.join("Work/Plan.md"), "plan\n").map_err(|e| e.to_string())?;
            fs::write(staging.join("Work/Notes.md"), "notes\n").map_err(|e| e.to_string())
        };
        assert!(run(&back, stage, Some(point)).is_err());
        assert!(recover(root).is_some(), "{point:?}");
        assert!(!journal_path(root).exists());
        assert!(!root.join(STAGING_DIR).exists());
        if point == CrashAt::AfterKind {
            assert_eq!(read_storage_kind(root), StorageKind::Markdown);
            assert!(root.join("Work/Plan.md").is_file());
            assert!(!root.join("Work.one").exists());
            assert!(!root.join(".notecraft/media").exists());
            assert!(!marker_path(root).exists());
            assert!(root.join(".notecraft/notebook.toml").is_file());
        } else {
            assert_eq!(read_storage_kind(root), StorageKind::OneNote, "{point:?}");
            assert_eq!(fs::read(root.join("Work.one")).unwrap(), b"one");
            assert!(root.join("Open Notebook.onetoc2").is_file());
            assert!(!root.join("Work").exists());
        }
    }
}

#[test]
fn a_failure_while_staging_puts_everything_back_with_a_message() {
    let _data = data();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    notebook(root);
    let result = run(&swap(root), |_| Err("The export failed.".to_owned()), None);
    assert_eq!(
        result,
        Err(SwapError::Failed("The export failed.".to_owned()))
    );
    assert_original(root);
}

#[test]
fn a_damaged_journal_is_set_aside_and_the_notebook_is_left_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    notebook(root);
    fs::write(journal_path(root), "{ not json").unwrap();
    assert_eq!(recover(root), Some(Recovered::Unreadable));
    assert!(!journal_path(root).exists());
    assert!(root.join(".notecraft/convert.journal.bad").is_file());
    assert_eq!(
        fs::read_to_string(root.join("Loose.md")).unwrap(),
        "loose\n"
    );
    assert_eq!(recover(root), None);
}

#[test]
fn a_journal_cannot_name_a_path_outside_the_notebook() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    notebook(root);
    let text = json!({
        "version": 1, "from": "markdown", "to": "onenote", "stage": "moving",
        "aside": ".notecraft/history/convert/markdown-1",
        "old": ["../victim"], "new": ["a/b"],
    })
    .to_string();
    fs::write(journal_path(root), text).unwrap();
    assert_eq!(recover(root), Some(Recovered::Unreadable));
}

#[test]
fn no_journal_means_nothing_to_do() {
    let tmp = tempfile::tempdir().unwrap();
    notebook(tmp.path());
    assert_eq!(recover(tmp.path()), None);
}
