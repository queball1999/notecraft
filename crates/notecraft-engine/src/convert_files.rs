//! The file moves of a notebook format switch, and the journal that makes them crash safe
//! (docs/onenote-write.md section 3.8, PR 3.20 follow-up).
//!
//! A conversion has these steps: write `convert.journal`, build the new files in a staging
//! folder, record the plan in the journal, move the old files aside, move the new files in, and
//! write the new storage kind to `notebook.toml`. The kind write is the point of no return.
//! After a crash the next open calls [`recover`], which reads the journal and looks at the kind:
//! still the old kind means roll back (put the old files back, drop the new ones), already the
//! new kind means finish (clean up). Either way the notebook is whole again and the message says
//! what happened. Nothing here touches the session.
//!
//! The working files (journal, staging folder, the kept-aside files) are always in the
//! notebook's own `.notecraft` folder, whichever format the notebook has at that moment: it is
//! the one place both formats can find after a crash. A notebook stored in OneNote format keeps
//! no `.notecraft` folder (docs/onenote-write.md section 21), so a conversion to OneNote format
//! ends by moving what is left in it to the notebook's data folder and deleting it, and a
//! conversion to Markdown starts by making it. The marker file is the commit of the format.

use std::fs;
use std::path::{Path, PathBuf};

use notecraft_storage::meta::{meta_dir, MARKER_FILE_NAME};
use notecraft_storage::notebook_dir::NOTEBOOK_DIR_NAME;
use notecraft_storage::{read_storage_kind, write_storage_kind, StorageKind};
use serde_json::{json, Value};

/// The journal file name, inside `.notecraft`.
pub const JOURNAL_NAME: &str = "convert.journal";
/// Where the moved-aside files of a conversion go, from the notebook folder.
pub const CONVERT_DIR: &str = ".notecraft/history/convert";
/// The staging folder of a conversion, from the notebook folder.
pub const STAGING_DIR: &str = ".notecraft/convert-staging";
/// Most entries a journal lists (a notebook folder has far fewer top-level entries).
const MAX_ENTRIES: usize = 20_000;

/// Where a conversion stops when a crash is simulated (tests only; the commands pass `None`).
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrashAt {
    /// The journal exists; nothing is staged.
    AfterJournal,
    /// The new files are staged; the plan is not in the journal yet.
    AfterStaging,
    /// The plan is in the journal; nothing has moved.
    AfterPlan,
    /// This many old entries were moved aside.
    MidAside(usize),
    /// Every old entry is aside.
    AfterAside,
    /// This many new entries were moved in.
    MidIn(usize),
    /// Every new entry is in place; the kind is not written.
    AfterIn,
    /// The kind is written; the journal and staging folder are still there.
    AfterKind,
}

/// Why a conversion did not finish.
#[derive(Debug, PartialEq, Eq)]
pub enum SwapError {
    /// The conversion failed and everything was put back. The text says why.
    Failed(String),
    /// A simulated crash: the files are left as they were at that point.
    Crashed(CrashAt),
}

/// What a conversion moves.
pub struct Swap<'a> {
    /// The notebook folder.
    pub root: &'a Path,
    pub from: StorageKind,
    pub to: StorageKind,
    /// A short unique tag (the time) for the kept-aside folder.
    pub tag: &'a str,
    /// The backup zip, recorded in the journal for the message.
    pub backup: Option<String>,
}

impl Swap<'_> {
    /// The kept-aside folder while the conversion runs, from the notebook folder.
    pub fn aside_rel(&self) -> String {
        format!("{CONVERT_DIR}/{}-{}", self.from.id(), self.tag)
    }

    /// Where the kept-aside files are when the conversion is done: a notebook stored in
    /// OneNote format keeps them in its data folder, not in the notebook folder.
    pub fn aside_final(&self) -> PathBuf {
        if self.to == StorageKind::OneNote {
            meta_dir(self.root)
                .join("history")
                .join("convert")
                .join(format!("{}-{}", self.from.id(), self.tag))
        } else {
            self.root.join(self.aside_rel())
        }
    }

    /// The kept-aside folder as the report page and the messages name it.
    pub fn aside_shown(&self) -> String {
        if self.to == StorageKind::OneNote {
            format!(
                "history/convert/{}-{} in NoteCraft's data folder for this notebook",
                self.from.id(),
                self.tag
            )
        } else {
            self.aside_rel()
        }
    }
}

/// What a finished conversion left behind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Swapped {
    /// The folder the old files were moved into.
    pub aside: PathBuf,
}

/// The journal as kept on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Journal {
    from: StorageKind,
    to: StorageKind,
    /// `staging`, `moving`, or `committed` (informational; recovery follows the kind).
    stage: String,
    aside: String,
    backup: Option<String>,
    /// Top-level entries of the old notebook that move aside.
    old: Vec<String>,
    /// Top-level entries of the new notebook that move in.
    new: Vec<String>,
}

impl Journal {
    fn to_text(&self) -> String {
        let value = json!({
            "version": 1,
            "from": self.from.id(),
            "to": self.to.id(),
            "stage": self.stage,
            "aside": self.aside,
            "backup": self.backup,
            "old": self.old,
            "new": self.new,
        });
        serde_json::to_string_pretty(&value).unwrap_or_default()
    }

    fn parse(text: &str) -> Option<Self> {
        let v: Value = serde_json::from_str(text).ok()?;
        let kind = |key: &str| v.get(key)?.as_str().and_then(StorageKind::from_id);
        let list = |key: &str| -> Option<Vec<String>> {
            let items = v.get(key)?.as_array()?;
            if items.len() > MAX_ENTRIES {
                return None;
            }
            items
                .iter()
                .map(|i| i.as_str().filter(|s| safe_name(s)).map(str::to_owned))
                .collect()
        };
        let aside = v.get("aside")?.as_str()?.to_owned();
        // The aside folder must stay under the convert folder.
        if !aside.starts_with(CONVERT_DIR) || aside.contains("..") {
            return None;
        }
        Some(Self {
            from: kind("from")?,
            to: kind("to")?,
            stage: v.get("stage")?.as_str()?.to_owned(),
            aside,
            backup: v.get("backup").and_then(Value::as_str).map(str::to_owned),
            old: list("old")?,
            new: list("new")?,
        })
    }
}

/// A single path component with no separators, so a damaged journal cannot reach outside the
/// notebook folder.
fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\'])
        && !name.contains('\0')
}

/// The journal file of the notebook at `root`.
pub fn journal_path(root: &Path) -> PathBuf {
    root.join(NOTEBOOK_DIR_NAME).join(JOURNAL_NAME)
}

fn write_journal(root: &Path, journal: &Journal) -> Result<(), String> {
    let path = journal_path(root);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)
            .map_err(|e| format!("The conversion journal could not be made: {e}"))?;
    }
    craft_atomic::atomic_write(&path, journal.to_text().as_bytes())
        .map_err(|e| format!("The conversion journal could not be written: {e}"))
}

/// The names of the top-level entries of `dir` except `.notecraft` and the format marker (the
/// marker is written and removed by `write_storage_kind`, never moved aside), sorted.
fn entries_of(dir: &Path) -> std::io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if name != NOTEBOOK_DIR_NAME && name != MARKER_FILE_NAME && safe_name(&name) {
            names.push(name);
        }
        if names.len() > MAX_ENTRIES {
            break;
        }
    }
    names.sort();
    Ok(names)
}

fn rename_all(
    names: &[String],
    from_dir: &Path,
    to_dir: &Path,
    stop_after: Option<usize>,
) -> Result<bool, std::io::Error> {
    for (index, name) in names.iter().enumerate() {
        if stop_after == Some(index) {
            return Ok(true);
        }
        fs::rename(from_dir.join(name), to_dir.join(name))?;
    }
    Ok(stop_after == Some(names.len()))
}

/// Run a conversion of the notebook folder `swap.root`. `stage` builds the new files in the
/// folder it is given (the staging folder, empty). On a failure before the point of no return
/// everything is put back and [`SwapError::Failed`] says why.
pub fn run(
    swap: &Swap<'_>,
    stage: impl FnOnce(&Path) -> Result<(), String>,
    crash: Option<CrashAt>,
) -> Result<Swapped, SwapError> {
    let root = swap.root;
    let staging = root.join(STAGING_DIR);
    let aside_rel = swap.aside_rel();
    let aside = root.join(&aside_rel);
    let mut journal = Journal {
        from: swap.from,
        to: swap.to,
        stage: "staging".to_owned(),
        aside: aside_rel,
        backup: swap.backup.clone(),
        old: Vec::new(),
        new: Vec::new(),
    };
    write_journal(root, &journal).map_err(SwapError::Failed)?;
    if crash == Some(CrashAt::AfterJournal) {
        return Err(SwapError::Crashed(CrashAt::AfterJournal));
    }
    let _ = fs::remove_dir_all(&staging);
    if let Err(why) = fs::create_dir_all(&staging) {
        return Err(fail(
            root,
            &journal,
            format!("The staging folder could not be made: {why}"),
        ));
    }
    if let Err(why) = stage(&staging) {
        return Err(fail(root, &journal, why));
    }
    if crash == Some(CrashAt::AfterStaging) {
        return Err(SwapError::Crashed(CrashAt::AfterStaging));
    }
    let (old, new) = match (entries_of(root), entries_of(&staging)) {
        (Ok(old), Ok(new)) => (old, new),
        (Err(e), _) | (_, Err(e)) => {
            return Err(fail(
                root,
                &journal,
                format!("The notebook folder could not be read: {e}"),
            ));
        }
    };
    journal.old = old;
    journal.new = new;
    journal.stage = "moving".to_owned();
    if let Err(why) = write_journal(root, &journal) {
        return Err(fail(root, &journal, why));
    }
    if crash == Some(CrashAt::AfterPlan) {
        return Err(SwapError::Crashed(CrashAt::AfterPlan));
    }
    if let Err(why) = fs::create_dir_all(&aside) {
        return Err(fail(
            root,
            &journal,
            format!("The kept-aside folder could not be made: {why}"),
        ));
    }
    let mid_aside = match crash {
        Some(CrashAt::MidAside(n)) => Some(n),
        _ => None,
    };
    match rename_all(&journal.old, root, &aside, mid_aside) {
        Ok(true) => return Err(SwapError::Crashed(crash.unwrap_or(CrashAt::AfterAside))),
        Ok(false) => {}
        Err(why) => {
            return Err(fail(
                root,
                &journal,
                format!("The old files could not be moved aside, nothing was changed: {why}"),
            ));
        }
    }
    if crash == Some(CrashAt::AfterAside) {
        return Err(SwapError::Crashed(CrashAt::AfterAside));
    }
    let mid_in = match crash {
        Some(CrashAt::MidIn(n)) => Some(n),
        _ => None,
    };
    match rename_all(&journal.new, &staging, root, mid_in) {
        Ok(true) => return Err(SwapError::Crashed(crash.unwrap_or(CrashAt::AfterIn))),
        Ok(false) => {}
        Err(why) => {
            return Err(fail(
                root,
                &journal,
                format!("The new files could not be put in place, nothing was changed: {why}"),
            ));
        }
    }
    if crash == Some(CrashAt::AfterIn) {
        return Err(SwapError::Crashed(CrashAt::AfterIn));
    }
    if let Err(why) = write_storage_kind(root, swap.to) {
        return Err(fail(
            root,
            &journal,
            format!("The storage format could not be recorded, nothing was changed: {why}"),
        ));
    }
    if crash == Some(CrashAt::AfterKind) {
        return Err(SwapError::Crashed(CrashAt::AfterKind));
    }
    finish(root, &journal);
    Ok(Swapped {
        aside: swap.aside_final(),
    })
}

/// Put everything back and report why.
fn fail(root: &Path, journal: &Journal, why: String) -> SwapError {
    rollback(root, journal);
    SwapError::Failed(why)
}

/// After the point of no return: remove what only the old format needed, the staging folder,
/// and the journal. Safe to run again.
fn finish(root: &Path, journal: &Journal) {
    // Any new entry still in staging (an interrupted move in) goes in now.
    let staging = root.join(STAGING_DIR);
    for name in &journal.new {
        let from = staging.join(name);
        let to = root.join(name);
        if from.exists() && !to.exists() {
            let _ = fs::rename(&from, &to);
        }
    }
    let _ = fs::remove_dir_all(&staging);
    if journal.to == StorageKind::Markdown {
        let _ = fs::remove_dir_all(crate::onenote_store::media_dir(root));
        let _ = fs::remove_dir_all(crate::onenote_store::history_sections_dir(root));
    }
    // The search index of the old format is stale in the new one; it is rebuilt on demand.
    if let Ok(read) = fs::read_dir(root.join(NOTEBOOK_DIR_NAME)) {
        for entry in read.flatten() {
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with("index.sqlite")
            {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    let _ = fs::remove_file(journal_path(root));
    if journal.to == StorageKind::OneNote {
        // What is left in `.notecraft` (the kept-aside Markdown files, the history, the
        // Recycle Bin) moves to the data folder and the folder goes.
        let _ = notecraft_storage::sidecar::prepare(root);
    }
}

/// Undo a conversion that stopped before the point of no return.
fn rollback(root: &Path, journal: &Journal) {
    let staging = root.join(STAGING_DIR);
    let aside = root.join(&journal.aside);
    // New entries already in place go first, so an old entry with the same name can come back.
    for name in &journal.new {
        if !staging.join(name).exists()
            && root.join(name).exists()
            && aside_has_all(&aside, journal)
        {
            remove_any(&root.join(name));
        }
    }
    for name in &journal.old {
        let from = aside.join(name);
        let to = root.join(name);
        if from.exists() && !to.exists() {
            if let Err(err) = fs::rename(&from, &to) {
                tracing::warn!("cannot put {} back: {err}", to.display());
            }
        }
    }
    let _ = fs::remove_dir_all(&staging);
    // The kept-aside folder is removed when it is empty; a failed put back leaves it.
    let _ = fs::remove_dir(&aside);
    let _ = fs::remove_file(journal_path(root));
}

/// Whether every old entry is aside, which is when move in may have started.
fn aside_has_all(aside: &Path, journal: &Journal) -> bool {
    journal.old.iter().all(|name| aside.join(name).exists())
}

fn remove_any(path: &Path) {
    let result = if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    if let Err(err) = result {
        tracing::warn!("cannot remove {}: {err}", path.display());
    }
}

/// What [`recover`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recovered {
    /// The notebook was put back as it was before the conversion started.
    RolledBack { from: StorageKind, to: StorageKind },
    /// The conversion had passed the point of no return; it was finished.
    Completed { to: StorageKind },
    /// The journal could not be read; it was set aside and nothing else changed.
    Unreadable,
}

impl Recovered {
    /// The message for the person who opened the notebook.
    pub fn message(&self) -> String {
        match self {
            Self::RolledBack { from, to } => format!(
                "A conversion to {} format was interrupted. NoteCraft put the notebook back as it was ({} format). Convert again when you are ready.",
                to.id(),
                from.id()
            ),
            Self::Completed { to } => format!(
                "A conversion to {} format was interrupted at the very end. NoteCraft finished it; the old files are kept in {}.",
                to.id(),
                if *to == StorageKind::OneNote {
                    "history/convert in NoteCraft's data folder for this notebook"
                } else {
                    ".notecraft/history/convert"
                }
            ),
            Self::Unreadable => "A conversion was interrupted and its journal could not be read. The notebook was left as it is; the old files may be in .notecraft/history/convert.".to_owned(),
        }
    }
}

/// Repair a conversion a crash interrupted. `None` when there is no journal. Call it before the
/// notebook folder is read.
pub fn recover(root: &Path) -> Option<Recovered> {
    let path = journal_path(root);
    let text = fs::read_to_string(&path).ok().or_else(|| {
        // A journal that is not text counts as unreadable when it exists.
        path.is_file().then(String::new)
    })?;
    let Some(journal) = Journal::parse(&text) else {
        let _ = fs::rename(&path, path.with_extension("journal.bad"));
        return Some(Recovered::Unreadable);
    };
    if read_storage_kind(root) == journal.to {
        finish(root, &journal);
        tracing::info!(to = journal.to.id(), "finished an interrupted conversion");
        Some(Recovered::Completed { to: journal.to })
    } else {
        rollback(root, &journal);
        tracing::info!(
            from = journal.from.id(),
            "rolled back an interrupted conversion"
        );
        Some(Recovered::RolledBack {
            from: journal.from,
            to: journal.to,
        })
    }
}

#[cfg(test)]
#[path = "convert_files_tests.rs"]
mod tests;
