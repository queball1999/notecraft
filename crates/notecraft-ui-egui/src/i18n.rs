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

/// The name of a template in the current locale. A built-in template has the message
/// `template-<id>-name`; a template of the user's own is shown as named.
pub fn template_name(template: &notecraft_engine::templates::TemplateInfo) -> String {
    if template.user {
        return template.name.clone();
    }
    notecraft_i18n::lookup(&format!("template-{}-name", template.id), &[])
        .unwrap_or_else(|| template.name.clone())
}

/// The heading of a template category in the current locale (`template-category-<slug>`).
pub fn template_category(category: &str) -> String {
    label_text("template-category", category)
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

    /// Every built-in template has its name in the table, equal to the English name, and the
    /// pseudo-locale changes it; a template of the user's is shown as named.
    #[test]
    fn built_in_template_names_are_in_the_table() {
        use notecraft_engine::templates::{built_in_templates, TemplateInfo};
        let list = built_in_templates();
        assert!(list.len() >= 15);
        for template in &list {
            assert_eq!(template_name(template), template.name, "{}", template.id);
            let pseudo = notecraft_i18n::with_locale(notecraft_i18n::Locale::Pseudo, || {
                template_name(template)
            });
            assert_ne!(pseudo, template.name, "{} has no message", template.id);
        }
        let own = TemplateInfo {
            id: "user:blank".to_owned(),
            name: "Blank".to_owned(),
            category: "My Templates".to_owned(),
            user: true,
        };
        let pseudo =
            notecraft_i18n::with_locale(notecraft_i18n::Locale::Pseudo, || template_name(&own));
        assert_eq!(pseudo, "Blank");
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

    /// The engine enums shown through [`label_text`] each have a table entry, so none falls
    /// back to English silently.
    #[test]
    fn engine_enum_labels_are_in_the_table() {
        use notecraft_engine::search::{SearchScope, SearchSort};
        use notecraft_engine::tag_summary::SummaryGroup;
        let pseudo = |prefix: &str, english: &str| {
            notecraft_i18n::with_locale(notecraft_i18n::Locale::Pseudo, || {
                label_text(prefix, english)
            })
        };
        let mut all: Vec<(&str, &str)> = Vec::new();
        all.extend(
            SearchScope::LIST
                .iter()
                .map(|v| ("search-scope", v.label())),
        );
        all.extend(SearchSort::LIST.iter().map(|v| ("search-sort", v.label())));
        all.extend(
            SummaryGroup::LIST
                .iter()
                .map(|v| ("tags-summary-group", v.label())),
        );
        all.extend(
            [
                notecraft_storage::trash::TrashKind::Page,
                notecraft_storage::trash::TrashKind::Section,
                notecraft_storage::trash::TrashKind::Group,
            ]
            .iter()
            .map(|v| ("trash-kind", v.label())),
        );
        for category in notecraft_engine::templates::CATEGORIES {
            all.push(("template-category", category));
        }
        for (prefix, english) in all {
            assert_eq!(label_text(prefix, english), english, "{prefix} {english}");
            assert_ne!(
                pseudo(prefix, english),
                english,
                "{prefix} {english} missing"
            );
        }
    }
}
