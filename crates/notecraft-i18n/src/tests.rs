use super::*;

#[test]
fn known_id_is_english() {
    assert_eq!(t("i18n-test-plain"), "Plain text");
}

#[test]
fn missing_id_falls_back_to_the_id() {
    assert_eq!(t("no-such-message-id"), "no-such-message-id");
    assert!(!has("no-such-message-id"));
}

#[test]
fn variables_and_plurals() {
    let one = t_args("i18n-test-count", &[("count", 1.into())]);
    let many = t_args("i18n-test-count", &[("count", 3.into())]);
    assert_eq!(one, "1 page");
    assert_eq!(many, "3 pages");
    assert_eq!(
        t_args("i18n-test-name", &[("name", "Notes".into())]),
        "Open Notes now"
    );
}

#[test]
fn pseudo_locale_accents_and_lengthens() {
    let plain = t("i18n-test-plain");
    let pseudo = with_locale(Locale::Pseudo, || t("i18n-test-plain"));
    assert_ne!(plain, pseudo);
    assert!(pseudo.starts_with('[') && pseudo.ends_with(']'));
    assert!(pseudo.chars().count() > plain.chars().count() + 2);
    // The override ends with the closure.
    assert_eq!(t("i18n-test-plain"), plain);
}

#[test]
fn pseudo_keeps_newlines() {
    let out = pseudo_localize("One\nTwo");
    assert_eq!(out.matches('\n').count(), 1);
}

#[test]
fn locale_tags() {
    assert_eq!(Locale::from_tag("en-XA"), Locale::Pseudo);
    assert_eq!(Locale::from_tag("en-xa"), Locale::Pseudo);
    assert_eq!(Locale::from_tag("fr-FR"), Locale::EnUs);
    assert_eq!(Locale::Pseudo.tag(), "en-XA");
}

#[test]
fn message_ids_lists_top_level_messages() {
    let ids = message_ids();
    assert!(ids.iter().any(|i| i == "i18n-test-plain"));
}
