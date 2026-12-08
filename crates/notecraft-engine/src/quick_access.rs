//! The Quick Access Toolbar (SH-16): the commands shown in the strip above the ribbon.
//!
//! The list is command ids only. The front end saves it in the app settings and restores it at
//! startup, so everything restored is checked again here: unknown or badly formed ids are
//! dropped, duplicates keep their first place, and the list is cut to [`MAX_ITEMS`]. A missing
//! list means the defaults; a saved empty list is an empty toolbar.
//!
//! An item is a command id, or a control id (`control:font_family`): a ribbon box or color
//! picker that carries its own argument (the font, the size, a color), which the toolbar draws
//! and opens itself. [`CONTROLS`] says which command each control runs. The toolbar also keeps
//! where it is shown: above the ribbon (the default) or below it.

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

/// The controls that can stand on the toolbar: the id of the item and the command it runs.
/// The front end draws the ribbon's own box or picker for each.
pub const CONTROLS: [(&str, &str); 5] = [
    ("control:font_family", "format.font_family"),
    ("control:font_size", "format.font_size"),
    ("control:highlight_color", "format.highlight"),
    ("control:font_color", "format.font_color"),
    ("control:pen_color", "draw.color"),
];

/// The command a control id runs, or `None` when `id` is not a control.
pub fn control_command(id: &str) -> Option<&'static str> {
    CONTROLS
        .iter()
        .find(|(control, _)| *control == id)
        .map(|(_, command)| *command)
}

/// Whether `id` can stand on the toolbar: a control, or a command that works. A Coming Soon
/// command is refused (and dropped when a saved list holds one), because its button would do
/// nothing but show a toast.
pub fn is_known(id: &str) -> bool {
    control_command(id).is_some() || crate::cmd::is_ready_command(id)
}

/// The commands on the toolbar, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickAccess {
    commands: Vec<String>,
    below: bool,
}

impl Default for QuickAccess {
    fn default() -> Self {
        Self {
            commands: DEFAULTS.iter().map(|id| (*id).to_owned()).collect(),
            below: false,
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
        Self {
            commands,
            below: false,
        }
    }

    /// Whether the toolbar is shown below the ribbon instead of above it.
    pub fn below(&self) -> bool {
        self.below
    }

    /// Show the toolbar below the ribbon (`true`) or above it. `false` when nothing changed.
    pub fn set_below(&mut self, below: bool) -> bool {
        let changed = self.below != below;
        self.below = below;
        changed
    }

    /// Move `id` to place `to` (0 is first; past the end means last). `None` when `id` is not
    /// on the toolbar, else whether the order changed.
    pub fn move_to(&mut self, id: &str, to: usize) -> Option<bool> {
        let from = self.commands.iter().position(|have| have == id)?;
        let to = to.min(self.commands.len() - 1);
        if from == to {
            return Some(false);
        }
        let item = self.commands.remove(from);
        self.commands.insert(to, item);
        Some(true)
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

    /// The commands back to the defaults; where the toolbar is shown stays. `false` when they
    /// were already in place.
    pub fn reset(&mut self) -> bool {
        let changed = !self.is_default();
        *self = Self {
            below: self.below,
            ..Self::default()
        };
        changed
    }

    /// Whether the commands are the default ones.
    pub fn is_default(&self) -> bool {
        self.commands == Self::default().commands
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
    fn a_coming_soon_command_cannot_be_added_and_is_dropped_on_restore() {
        let soon = crate::cmd::Registry::builtin()
            .specs()
            .find(|spec| spec.status == crate::cmd::Status::ComingSoon)
            .map(|spec| spec.id.as_str().to_owned())
            .expect("some command is still Coming Soon");
        assert!(crate::cmd::is_known_command(&soon));
        assert!(!is_known(&soon));
        let mut q = QuickAccess::default();
        assert!(!q.add(&soon));
        assert!(!q.contains(&soon));
        let restored = QuickAccess::from_saved(saved(&["page.new", &soon]));
        assert_eq!(restored.commands(), ["page.new"]);
    }

    #[test]
    fn controls_are_items_and_run_real_commands() {
        let q = QuickAccess::from_saved(saved(&["control:font_size", "control:nope", "edit.undo"]));
        assert_eq!(q.commands(), ["control:font_size", "edit.undo"]);
        for (id, command) in CONTROLS {
            assert!(is_known(id), "{id}");
            assert!(crate::cmd::is_known_command(command), "{command}");
            assert_eq!(control_command(id), Some(command));
        }
        assert_eq!(control_command("edit.undo"), None);
    }

    #[test]
    fn items_move_and_the_position_is_kept_by_reset() {
        let mut q = QuickAccess::default();
        assert_eq!(q.move_to("nav.back", 0), Some(true));
        assert_eq!(q.commands(), ["nav.back", "edit.undo", "edit.redo"]);
        assert_eq!(q.move_to("nav.back", 0), Some(false));
        assert_eq!(q.move_to("nav.back", 99), Some(true));
        assert_eq!(q.commands(), DEFAULTS);
        assert_eq!(q.move_to("page.new", 0), None);
        assert!(q.set_below(true));
        assert!(!q.set_below(true));
        assert!(q.add("page.new"));
        assert!(q.reset());
        assert!(q.below(), "reset leaves the position alone");
        assert!(q.is_default());
        let empty = QuickAccess::from_saved(saved(&[]));
        let mut empty = empty;
        assert_eq!(empty.move_to("edit.undo", 0), None);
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
