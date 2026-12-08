//! The note tag part of the settings (`[tags]` in `config.toml`): the custom tags of the
//! Customize Tags dialog, changes to the default tags, and the gallery order. It lives in the
//! engine so the desktop app and the command line read and write the same section.

use notecraft_markdown::{markup, SavedOverride, SavedTag, SavedTags, TagSet};
use serde::{Deserialize, Serialize};

/// The custom note tags of the Customize Tags dialog. Icons and colors are strings, so an entry
/// from a newer version that does not parse falls back (an unknown icon becomes the dot, a bad
/// color is dropped) instead of failing the file; the engine drops entries with a bad slug or
/// name.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct TagPrefs {
    pub custom: Vec<TagPref>,
    /// Changes to default tags, only the fields that differ from the built-in value.
    pub overrides: Vec<TagOverridePref>,
    /// Slugs of the tags in the gallery, in order; empty is the built-in order.
    pub order: Vec<String>,
    /// Slugs of default tags taken out of the gallery.
    pub hidden: Vec<String>,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct TagPref {
    /// What is stored after the `#`.
    pub slug: String,
    pub name: String,
    pub icon: String,
    /// `#RRGGBB`, or empty for none.
    pub font_color: String,
    pub highlight: String,
}

/// A change to a default tag. An empty field is not changed (the built-in value applies); a
/// color is `#RRGGBB`, or `none` for no color.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct TagOverridePref {
    pub slug: String,
    pub name: String,
    pub icon: String,
    pub font_color: String,
    pub highlight: String,
}

/// An override color: unchanged (empty or damaged), cleared (`none`), or a color.
fn override_color(text: &str) -> Option<Option<u32>> {
    if text.trim().eq_ignore_ascii_case("none") {
        return Some(None);
    }
    markup::color_value(text).map(Some)
}

fn override_color_text(color: Option<Option<u32>>) -> String {
    match color {
        None => String::new(),
        Some(None) => "none".to_owned(),
        Some(Some(rgb)) => markup::color_text(rgb),
    }
}

impl TagPrefs {
    fn saved(&self) -> SavedTags {
        SavedTags {
            custom: self
                .custom
                .iter()
                .map(|t| SavedTag {
                    slug: t.slug.clone(),
                    name: t.name.clone(),
                    icon: t.icon.clone(),
                    font_color: markup::color_value(&t.font_color),
                    highlight: markup::color_value(&t.highlight),
                })
                .collect(),
            overrides: self
                .overrides
                .iter()
                .map(|o| SavedOverride {
                    slug: o.slug.clone(),
                    name: (!o.name.trim().is_empty()).then(|| o.name.clone()),
                    icon: (!o.icon.trim().is_empty()).then(|| o.icon.clone()),
                    font_color: override_color(&o.font_color),
                    highlight: override_color(&o.highlight),
                })
                .collect(),
            order: self.order.clone(),
            hidden: self.hidden.clone(),
        }
    }

    /// The gallery: the default tags with the saved changes, hiding, and order, plus the saved
    /// custom tags. Damaged entries are dropped one by one.
    pub fn tag_set(&self) -> TagSet {
        TagSet::restore(&self.saved())
    }

    /// Record the session's gallery; leaves the entries alone when nothing changed.
    pub fn observe(&mut self, set: &TagSet) {
        if self.tag_set() == *set {
            return;
        }
        let color = |c: Option<u32>| c.map(markup::color_text).unwrap_or_default();
        let saved = set.to_saved_all();
        self.custom = saved
            .custom
            .into_iter()
            .map(|t| TagPref {
                slug: t.slug,
                name: t.name,
                icon: t.icon,
                font_color: color(t.font_color),
                highlight: color(t.highlight),
            })
            .collect();
        self.overrides = saved
            .overrides
            .into_iter()
            .map(|o| TagOverridePref {
                slug: o.slug,
                name: o.name.unwrap_or_default(),
                icon: o.icon.unwrap_or_default(),
                font_color: override_color_text(o.font_color),
                highlight: override_color_text(o.highlight),
            })
            .collect();
        self.order = saved.order;
        self.hidden = saved.hidden;
    }
}
