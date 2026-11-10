//! The Quick Access Toolbar (SH-16): the commands shown in the strip above the ribbon.
//!
//! The list is command ids only. The front end saves it in the app settings and restores it at
//! startup, so everything restored is checked again here: unknown or badly formed ids are
//! dropped, duplicates keep their first place, and the list is cut to [`MAX_ITEMS`]. A missing
//! list means the defaults; a saved empty list is an empty toolbar.

/// The commands of a new toolbar: Undo, Redo, and Back, as in OneNote.
pub const DEFAULTS: [&str; 3] = ["edit.undo", "edit.redo", "nav.back"];
/// Most commands on the toolbar.
pub const MAX_ITEMS: usize = 24;
/// The commands the Customize menu lists, in order: common ones that need no arguments.
pub const CHOICES: [&str; 9] = [
    "nav.back",
    "nav.forward",
    "edit.undo",
    "edit.redo",
    "page.new",
    "file.open_notebook",
    "search.open",
    "view.new_window",
    "page.copy_link",
];

/// Whether `id` names a command NoteCraft has (Coming Soon ones included).
pub fn is_known(id: &str) -> bool {
    crate::cmd::is_known_command(id)
}

/// The commands on the toolbar, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickAccess {
    commands: Vec<String>,
}

impl Default for QuickAccess {
    fn default() -> Self {
        Self {
            commands: DEFAULTS.iter().map(|id| (*id).to_owned()).collect(),
        }
    }
}

impl QuickAccess {
    /// A toolbar restored from settings; `None` (nothing saved) gives the defaults.
    pub fn from_saved(saved: Option<Vec<String>>) -> Self {
        let Some(saved) = saved else {
            return Self::default();
        };
        let mut commands: Vec<String> = Vec::new();
        for id in saved {
            if commands.len() == MAX_ITEMS {
                break;
            }
            let id = id.trim();
            if is_known(id) && !commands.iter().any(|have| have == id) {
                commands.push(id.to_owned());
            }
        }
        Self { commands }
    }

    pub fn commands(&self) -> &[String] {
        &self.commands
    }

    pub fn contains(&self, id: &str) -> bool {
        self.commands.iter().any(|have| have == id)
    }

    /// Add `id` at the end. `false` when it is unknown, already there, or the toolbar is full.
    pub fn add(&mut self, id: &str) -> bool {
        let ok = is_known(id) && !self.contains(id) && self.commands.len() < MAX_ITEMS;
        if ok {
            self.commands.push(id.to_owned());
        }
        ok
    }

    /// Remove `id`. `false` when it was not there.
    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.commands.len();
        self.commands.retain(|have| have != id);
        self.commands.len() != before
    }

    /// Back to the defaults. `false` when they were already in place.
    pub fn reset(&mut self) -> bool {
        let defaults = Self::default();
        let changed = *self != defaults;
        *self = defaults;
        changed
    }

    /// Whether the toolbar is the default one.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn saved(ids: &[&str]) -> Option<Vec<String>> {
        Some(ids.iter().map(|id| (*id).to_owned()).collect())
    }

    #[test]
    fn nothing_saved_means_the_defaults() {
        assert_eq!(QuickAccess::from_saved(None).commands(), DEFAULTS);
        assert!(QuickAccess::default().is_default());
    }

    #[test]
    fn a_saved_empty_list_is_an_empty_toolbar() {
        assert!(QuickAccess::from_saved(saved(&[])).commands().is_empty());
    }

    #[test]
    fn restoring_drops_junk_and_duplicates() {
        let q = QuickAccess::from_saved(saved(&[
            "edit.undo",
            "no.such_command",
            "",
            " page.new ",
            "edit.undo",
            "NOT AN ID",
        ]));
        assert_eq!(q.commands(), ["edit.undo", "page.new"]);
    }

    #[test]
    fn restoring_is_capped() {
        let many: Vec<String> = crate::cmd::ids::ALL
            .iter()
            .map(|id| id.as_str().to_owned())
            .collect();
        assert!(many.len() > MAX_ITEMS);
        assert_eq!(
            QuickAccess::from_saved(Some(many)).commands().len(),
            MAX_ITEMS
        );
    }

    #[test]
    fn add_remove_and_reset() {
        let mut q = QuickAccess::default();
        assert!(!q.add("edit.undo"), "already there");
        assert!(!q.add("bogus.id"));
        assert!(q.add("page.new"));
        assert!(q.contains("page.new"));
        assert!(q.remove("edit.redo"));
        assert!(!q.remove("edit.redo"));
        assert!(!q.is_default());
        assert!(q.reset());
        assert!(q.is_default());
        assert!(!q.reset());
    }

    #[test]
    fn every_choice_is_a_real_command() {
        for id in CHOICES {
            assert!(is_known(id), "{id}");
        }
        for id in DEFAULTS {
            assert!(CHOICES.contains(&id), "{id}");
        }
    }
}
