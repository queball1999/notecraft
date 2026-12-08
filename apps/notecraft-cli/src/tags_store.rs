//! The note tag gallery of a headless session, kept in the same `config.toml` the desktop app
//! uses (`[tags]`), so a custom tag made with `tag.custom_add` in one `run` is still there, with
//! its name, icon, and colors, in the next one and in the app. Only the `[tags]` section is
//! read and written: craft-settings keeps every other key and section of the file as it is.

use craft_settings::{Location, SettingsStore};
use notecraft_engine::tag_prefs::TagPrefs;
use notecraft_engine::Session;
use serde::{Deserialize, Serialize};

/// The part of the app's settings the command line touches.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
struct CliSettings {
    tags: TagPrefs,
}

impl craft_settings::Settings for CliSettings {
    const APP_ID: &'static str = "notecraft";
    // The same schema version the desktop app writes.
    const SCHEMA_VERSION: u32 = 1;
}

/// The open settings file, kept to save the gallery after the commands ran.
pub struct TagStore {
    store: SettingsStore<CliSettings>,
}

/// True when `NOTECRAFT_NO_PREFS` is set to anything but empty or "0": nothing is read or
/// written (the desktop app honors the same variable).
fn no_prefs() -> bool {
    std::env::var("NOTECRAFT_NO_PREFS").is_ok_and(|v| !v.is_empty() && v != "0")
}

/// Load the saved gallery into `session`. A settings file that cannot be read leaves the
/// built-in gallery, never an error.
pub fn load(session: &mut Session) -> TagStore {
    let location = if no_prefs() {
        Location::Memory
    } else {
        Location::Auto
    };
    load_at(location, session)
}

fn load_at(location: Location, session: &mut Session) -> TagStore {
    let (store, _report) = SettingsStore::<CliSettings>::open(location);
    session.set_tags(store.get().tags.tag_set());
    TagStore { store }
}

impl TagStore {
    /// Save the session's gallery when a command changed it. A settings file that cannot be
    /// written is a warning on the log, not a failure of the run.
    pub fn save(mut self, session: &Session) {
        let tags = session.tags();
        if !self.store.update(|settings| settings.tags.observe(tags)) {
            return;
        }
        if let Err(err) = self.store.flush() {
            crate::err(&format!("notecraft-cli: cannot save the note tags: {err}"));
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use notecraft_engine::cmd::Registry;

    fn run(session: &mut Session, id: &str, args: serde_json::Value) -> serde_json::Value {
        Registry::builtin().run(session, id, args).unwrap().value
    }

    #[test]
    fn a_custom_tag_made_in_one_session_is_there_in_the_next() {
        let dir = tempfile::tempdir().unwrap();
        let mut first = Session::new();
        let store = load_at(Location::Dir(dir.path().to_path_buf()), &mut first);
        run(
            &mut first,
            "tag.custom_add",
            serde_json::json!({ "name": "Follow up", "icon": "pin" }),
        );
        store.save(&first);

        let mut second = Session::new();
        let _store = load_at(Location::Dir(dir.path().to_path_buf()), &mut second);
        let tag = second
            .tags()
            .get("follow-up")
            .expect("the custom tag is back");
        assert_eq!(tag.name, "Follow up");
        assert_eq!(second.tags().custom_count(), 1);
    }

    #[test]
    fn other_settings_in_the_file_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config.toml");
        std::fs::write(
            &file,
            "schema_version = 1\n\n[window]\nwidth = 999.0\nheight = 700.0\n",
        )
        .unwrap();
        let mut session = Session::new();
        let store = load_at(Location::Dir(dir.path().to_path_buf()), &mut session);
        run(
            &mut session,
            "tag.custom_add",
            serde_json::json!({ "name": "Errand" }),
        );
        store.save(&session);
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("width = 999.0"), "{text}");
        assert!(text.contains("Errand"), "{text}");
    }

    #[test]
    fn nothing_is_written_when_the_gallery_did_not_change() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new();
        let store = load_at(Location::Dir(dir.path().to_path_buf()), &mut session);
        store.save(&session);
        assert!(!dir.path().join("config.toml").exists());
    }
}
