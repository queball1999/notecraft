//! String table access for the UI: [`t`] and [`t_args`] from `notecraft-i18n`, plus the
//! localized label and tooltip of an engine command.
//!
//! The engine's `CommandSpec` text is English metadata that the command line and the control
//! channel also serve. The UI shows the string table's version, `cmd-<id>-label` and
//! `cmd-<id>-desc` (dots and underscores of the command id become hyphens), and falls back to
//! the spec's text when the table has no entry. A test keeps the two in step.

pub use notecraft_i18n::{t as tr, t_args as tr_args};

use notecraft_engine::cmd::CommandSpec;

/// The message id for one part (`label` or `desc`) of a command.
pub fn command_message_id(command: &str, part: &str) -> String {
    let slug: String = command
        .chars()
        .map(|c| if c == '.' || c == '_' { '-' } else { c })
        .collect();
    format!("cmd-{slug}-{part}")
}

/// The text for an engine enum value whose stable English label is `english`: the message
/// `<prefix>-<slug of the label>`, or the English label when the table has none. A test per
/// enum keeps the table complete.
pub fn label_text(prefix: &str, english: &str) -> String {
    let mut slug = String::new();
    for c in english.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if c != '\'' && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let id = format!("{prefix}-{}", slug.trim_matches('-'));
    notecraft_i18n::lookup(&id, &[]).unwrap_or_else(|| english.to_owned())
}

/// The label of a command in the current locale.
pub fn command_label(spec: &CommandSpec) -> String {
    notecraft_i18n::lookup(&command_message_id(spec.id.as_str(), "label"), &[])
        .unwrap_or_else(|| spec.label.to_owned())
}

/// The tooltip sentence of a command in the current locale.
pub fn command_description(spec: &CommandSpec) -> String {
    notecraft_i18n::lookup(&command_message_id(spec.id.as_str(), "desc"), &[])
        .unwrap_or_else(|| spec.description.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_engine::cmd::Registry;

    /// The string table's command text is the engine's `CommandSpec` text, so the command
    /// line and the UI never disagree.
    #[test]
    fn every_command_has_table_text_equal_to_its_spec() {
        let registry = Registry::builtin();
        for spec in registry.specs() {
            let label = notecraft_i18n::lookup(&command_message_id(spec.id.as_str(), "label"), &[]);
            let desc = notecraft_i18n::lookup(&command_message_id(spec.id.as_str(), "desc"), &[]);
            assert_eq!(label.as_deref(), Some(spec.label), "{}", spec.id);
            assert_eq!(desc.as_deref(), Some(spec.description), "{}", spec.id);
        }
    }

    #[test]
    fn pseudo_locale_changes_command_text() {
        let registry = Registry::builtin();
        let spec = registry.specs().next().unwrap();
        let plain = command_label(spec);
        let pseudo =
            notecraft_i18n::with_locale(notecraft_i18n::Locale::Pseudo, || command_label(spec));
        assert_ne!(plain, pseudo);
    }
}
