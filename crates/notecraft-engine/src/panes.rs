//! State of the History and Insert panes that open beside the page (build_plan/05 PR 3.5):
//! Page Versions, the Notebook Recycle Bin, and Page Templates. The session holds it, commands
//! change it, and the front end draws it; one of these panes (or the search or Tags Summary
//! pane) is open at a time.

use notecraft_storage::trash::TrashItem;
use notecraft_storage::versions::Version;

/// The Page Versions pane: the versions of the page shown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VersionsState {
    pub open: bool,
    /// The page the list is for.
    pub page: Option<String>,
    /// Its versions, newest first.
    pub rows: Vec<Version>,
    /// The version shown read-only, by file name.
    pub selected: Option<String>,
    /// The text of the selected version (its body, without the frontmatter and canvas block).
    pub preview: Option<String>,
    /// The selected version read as a page (text, style, container places, ink, shapes,
    /// pictures), for the pane to draw as the canvas does. Read-only: nothing here is saved.
    pub view: Option<std::sync::Arc<crate::PageView>>,
    /// Goes up when this session adds, restores, or deletes a version, so the list is read
    /// again.
    pub(crate) generation: u64,
    /// What the list was last read for: page, its save count, and `generation`.
    pub(crate) seen: Option<(String, u64, u64)>,
}

/// The Notebook Recycle Bin pane: the deleted pages and sections of the notebook shown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecycleState {
    pub open: bool,
    /// The notebook the list is for.
    pub notebook: Option<String>,
    /// Deleted items, newest first.
    pub items: Vec<TrashItem>,
    /// Empty Recycle Bin was asked for and waits for the user to confirm.
    pub confirm_empty: bool,
    /// The list is out of date (a delete, a restore, or an undo changed the trash).
    pub(crate) stale: bool,
}

/// The Page Templates pane.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TemplatesState {
    pub open: bool,
    /// The default template of the section shown (`.section.toml`), read when the pane is
    /// open and the session changed.
    pub default: Option<String>,
    /// Goes up when the pane opens and when a template is saved or deleted, so the front end
    /// makes its thumbnails again.
    pub generation: u64,
    /// The session revision `default` was read at.
    pub(crate) seen: Option<u64>,
}

/// The side panes of this file, for closing the others when one opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    Versions,
    Recycle,
    Templates,
}
