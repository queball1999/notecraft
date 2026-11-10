//! More windows on one session (View > New Window) and the Back and Forward history.
//!
//! Every window shows the same open notebooks and the same page texts; what differs is which
//! notebook, section, and page each window shows. The main window's choice is the session's
//! [`Session::selection`]. Another window keeps its own [`Selection`] here; to draw or run a
//! command for it, the front end calls [`Session::enter_window`], which puts that selection in
//! place, and [`Session::leave_window`] afterward, which keeps what the window did and
//! restores the main one. Nothing else is copied, so an edit in one window is at once in the
//! other.
//!
//! Back and Forward (`nav.back`, `nav.forward`) follow the pages the main window showed.

use super::{Selection, Session};

/// Most windows besides the main one.
pub const MAX_EXTRA_WINDOWS: usize = 4;
/// Most pages kept for Back and for Forward.
pub const MAX_HISTORY: usize = 50;

/// A window besides the main one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtraWindow {
    /// Stable for as long as the window is open.
    pub id: u32,
    pub selection: Selection,
}

/// The extra windows and the navigation history.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct WindowState {
    list: Vec<ExtraWindow>,
    next_id: u32,
    /// A window's selection is in place, so page changes are not main window history.
    in_window: bool,
    back: Vec<String>,
    forward: Vec<String>,
    /// The command that just ran was Back or Forward: its page change is not new history.
    moved: bool,
}

impl Session {
    /// The windows besides the main one, oldest first.
    pub fn windows(&self) -> &[ExtraWindow] {
        &self.window_state.list
    }

    /// Open a window on `page` (the page shown now when `None`). Returns its id, or says why
    /// not.
    pub fn open_window(&mut self, page: Option<&str>) -> Result<u32, String> {
        if self.window_state.list.len() >= MAX_EXTRA_WINDOWS {
            return Err(format!(
                "at most {} extra windows can be open; close one first",
                MAX_EXTRA_WINDOWS
            ));
        }
        let selection = match page {
            None => self.selection.clone(),
            Some(page) => self
                .selection_for_page(page)
                .ok_or("that page is not in an open notebook")?,
        };
        if selection.page.is_none() || !self.selection_is_valid(&selection) {
            return Err("open a notebook with a page first".to_owned());
        }
        let state = &mut self.window_state;
        state.next_id = state.next_id.wrapping_add(1).max(1);
        let id = state.next_id;
        state.list.push(ExtraWindow { id, selection });
        self.mark_changed();
        Ok(id)
    }

    /// Close window `id`. Returns whether there was one.
    pub fn close_window(&mut self, id: u32) -> bool {
        let before = self.window_state.list.len();
        self.window_state.list.retain(|w| w.id != id);
        let closed = self.window_state.list.len() != before;
        if closed {
            self.mark_changed();
        }
        closed
    }

    /// Make window `id`'s selection the session's, returning the main window's selection to
    /// hand back to [`Self::leave_window`]. A window whose page is gone (deleted or its
    /// notebook closed) first moves to the page the main window shows. `None` for an unknown
    /// id, in which case nothing changed.
    pub fn enter_window(&mut self, id: u32) -> Option<Selection> {
        if self.window_state.in_window {
            return None;
        }
        let mut own = self
            .window_state
            .list
            .iter()
            .find(|w| w.id == id)?
            .selection
            .clone();
        if !self.selection_is_valid(&own) {
            own = self.selection.clone();
            if let Some(window) = self.window_state.list.iter_mut().find(|w| w.id == id) {
                window.selection = own.clone();
            }
        }
        self.window_state.in_window = true;
        Some(std::mem::replace(&mut self.selection, own))
    }

    /// Keep the selection window `id` ended on and put the main window's back.
    pub fn leave_window(&mut self, id: u32, main: Selection) {
        let own = std::mem::replace(&mut self.selection, main);
        if let Some(window) = self.window_state.list.iter_mut().find(|w| w.id == id) {
            window.selection = own;
        }
        self.window_state.in_window = false;
    }

    /// Whether a window's selection is in place.
    pub fn in_extra_window(&self) -> bool {
        self.window_state.in_window
    }

    /// The selection that shows `page`, if an open notebook has it.
    pub(crate) fn selection_for_page(&self, page: &str) -> Option<Selection> {
        self.notebooks.iter().find_map(|nb| {
            nb.section_of_page(page).map(|section| Selection {
                notebook: Some(nb.id.clone()),
                section: Some(section.id.clone()),
                page: Some(page.to_owned()),
            })
        })
    }

    /// Whether `selection` names a page that exists.
    fn selection_is_valid(&self, selection: &Selection) -> bool {
        selection.page.as_deref().is_some_and(|page| {
            self.selection_for_page(page)
                .is_some_and(|found| found.section == selection.section)
        })
    }

    // ----- Back and Forward -----

    /// Called after every command with the page that was shown before it ran: a page change
    /// the user made becomes a step Back can undo, and clears Forward.
    pub(crate) fn note_navigation(&mut self, before: Option<String>) {
        let state = &mut self.window_state;
        if std::mem::take(&mut state.moved) || state.in_window {
            return;
        }
        let now = self.selection.page.clone();
        let Some(before) = before.filter(|b| Some(b) != now.as_ref()) else {
            return;
        };
        state.back.push(before);
        if state.back.len() > MAX_HISTORY {
            state.back.remove(0);
        }
        state.forward.clear();
    }

    fn live_page(&self, page: &str) -> bool {
        self.selection_for_page(page).is_some()
    }

    /// Whether Back has a page to go to.
    pub fn can_go_back(&self) -> bool {
        self.window_state.back.iter().any(|p| self.live_page(p))
    }

    /// Whether Forward has a page to go to.
    pub fn can_go_forward(&self) -> bool {
        self.window_state.forward.iter().any(|p| self.live_page(p))
    }

    /// Show the page before this one in the history. Returns the page, or `None` when there
    /// is none.
    pub(crate) fn go_back(&mut self) -> Option<String> {
        self.go(true)
    }

    /// Show the page after this one in the history.
    pub(crate) fn go_forward(&mut self) -> Option<String> {
        self.go(false)
    }

    fn go(&mut self, back: bool) -> Option<String> {
        loop {
            let state = &mut self.window_state;
            let stack = if back {
                &mut state.back
            } else {
                &mut state.forward
            };
            let target = stack.pop()?;
            let Some(selection) = self.selection_for_page(&target) else {
                continue;
            };
            let current = self.selection.page.clone();
            let state = &mut self.window_state;
            let other = if back {
                &mut state.forward
            } else {
                &mut state.back
            };
            if let Some(current) = current.filter(|c| *c != target) {
                other.push(current);
                if other.len() > MAX_HISTORY {
                    other.remove(0);
                }
            }
            state.moved = true;
            self.selection = selection;
            self.mark_changed();
            return Some(target);
        }
    }
}
