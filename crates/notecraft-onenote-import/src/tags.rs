//! Note tags (docs/markdown.md section 4): OneNote tags become the NoteCraft gallery's tags by
//! label; a tag the gallery does not have becomes a custom tag with its name and colors.

use std::collections::HashMap;

use notecraft_markdown::{TagError, TagIcon, TagSet, MAX_TAG_NAME_CHARS};
use notecraft_onenote::tree::NoteTag;

use crate::util::{clip, rgb};

/// What one OneNote tag becomes on a paragraph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TagUse {
    /// The `#slug` to write, or `None` for the plain To Do check box.
    pub slug: Option<String>,
    /// The tag is a check box: the paragraph becomes a task list item.
    pub todo: bool,
    pub completed: bool,
}

/// Why a tag could not be used (the report says so).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Problem {
    /// Over the limit of custom tags.
    Limit,
}

/// Name comparison as the gallery does it: ignoring case and surrounding space.
fn key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// The gallery icon that draws a OneNote NoteTagShape: the inverse of the export's table
/// (docs/onenote-write.md 19.3). Shape 0 is "no icon" (a marker style tag when it has a
/// highlight color), 36 is the plain dot. `None` for a shape the gallery has no icon for.
pub(crate) fn icon_of_shape(shape: u16, highlighted: bool) -> Option<TagIcon> {
    Some(match shape {
        0 if highlighted => TagIcon::Marker,
        0 | 36 => TagIcon::Dot,
        3 => TagIcon::Checkbox,
        13 => TagIcon::Star,
        14 => TagIcon::Flag,
        15 => TagIcon::Question,
        17 => TagIcon::Alert,
        18 => TagIcon::Person,
        19 => TagIcon::Calendar,
        21 => TagIcon::Bulb,
        22 => TagIcon::Pin,
        24 => TagIcon::Chat,
        27 => TagIcon::Key,
        106 => TagIcon::Mail,
        109 => TagIcon::Phone,
        110 => TagIcon::Callback,
        118 => TagIcon::Briefcase,
        121 => TagIcon::Note,
        122 => TagIcon::Film,
        123 => TagIcon::Quote,
        124 => TagIcon::Globe,
        132 => TagIcon::Book,
        136 => TagIcon::Pencil,
        142 => TagIcon::Heart,
        _ => return None,
    })
}

pub(crate) struct Tags {
    set: TagSet,
    added: Vec<String>,
    /// (label key, shape) to the answer, so one tag is looked up once.
    cache: HashMap<(String, u16), Result<Option<String>, Problem>>,
    /// Custom tags whose icon was approximated (counted once each).
    approximated: Vec<String>,
}

impl Tags {
    pub(crate) fn new(set: TagSet) -> Self {
        Self {
            set,
            added: Vec::new(),
            cache: HashMap::new(),
            approximated: Vec::new(),
        }
    }

    pub(crate) fn finish(self) -> (TagSet, Vec<String>) {
        (self.set, self.added)
    }

    /// The names of custom tags that got the approximated icon, once each, in order.
    pub(crate) fn take_approximated(&mut self) -> Vec<String> {
        std::mem::take(&mut self.approximated)
    }

    fn find_by_name(&self, name: &str) -> Option<String> {
        let wanted = key(name);
        self.set
            .all()
            .iter()
            .chain(self.set.hidden())
            .find(|t| key(&t.name) == wanted)
            .map(|t| t.slug.clone())
    }

    /// What `tag` becomes. `Err` when a custom tag was needed and could not be added.
    pub(crate) fn resolve(&mut self, tag: &NoteTag) -> Result<TagUse, Problem> {
        let label = tag.label.as_deref().map(str::trim).unwrap_or("");
        let cache_key = (key(label), tag.shape);
        let slug = match self.cache.get(&cache_key) {
            Some(answer) => answer.clone()?,
            None => {
                let answer = self.make(tag, label);
                self.cache.insert(cache_key, answer.clone());
                answer?
            }
        };
        Ok(TagUse {
            slug,
            todo: tag.checkable,
            completed: tag.checkable && tag.completed,
        })
    }

    fn make(&mut self, tag: &NoteTag, label: &str) -> Result<Option<String>, Problem> {
        if let Some(slug) = (!label.is_empty())
            .then(|| self.find_by_name(label))
            .flatten()
        {
            // The plain To Do tag is the check box itself.
            return Ok((slug != "todo").then_some(slug));
        }
        if label.is_empty() && tag.checkable {
            // A check box with no name (a follow-up flag, for example) is a plain To Do.
            return Ok(None);
        }
        let name = if label.is_empty() {
            format!("Tag {}", tag.shape)
        } else {
            clip(label, MAX_TAG_NAME_CHARS)
        };
        let mapped = icon_of_shape(tag.shape, tag.highlight.is_some());
        let icon = if tag.checkable {
            TagIcon::Checkbox
        } else {
            mapped.unwrap_or(TagIcon::Dot)
        };
        let font = tag.text_color.map(rgb);
        let highlight = tag.highlight.map(rgb);
        match self.set.add_custom(&name, icon, font, highlight) {
            Ok(slug) => {
                self.added.push(slug.clone());
                if !tag.checkable && mapped.is_none() {
                    self.approximated.push(name);
                }
                Ok(Some(slug))
            }
            Err(TagError::DuplicateName) => match self.find_by_name(&name) {
                Some(slug) => Ok(Some(slug)),
                None => Err(Problem::Limit),
            },
            Err(_) => Err(Problem::Limit),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_onenote::tree::Rgb;

    fn tag(label: &str, shape: u16, checkable: bool, completed: bool) -> NoteTag {
        NoteTag {
            shape,
            label: (!label.is_empty()).then(|| label.to_owned()),
            checkable,
            completed,
            ..NoteTag::default()
        }
    }

    #[test]
    fn default_tags_match_by_label_ignoring_case() {
        let mut tags = Tags::new(TagSet::default());
        let used = tags.resolve(&tag("important", 13, false, false)).unwrap();
        assert_eq!(used.slug.as_deref(), Some("important"));
        assert!(!used.todo);
        let used = tags.resolve(&tag("To Do", 1, true, true)).unwrap();
        assert_eq!(used.slug, None);
        assert!(used.todo && used.completed);
        let used = tags
            .resolve(&tag("To Do priority 1", 2, true, false))
            .unwrap();
        assert_eq!(used.slug.as_deref(), Some("todo-1"));
        assert!(used.todo && !used.completed);
        let (_, added) = tags.finish();
        assert!(added.is_empty());
    }

    #[test]
    fn a_new_label_becomes_a_custom_tag_once() {
        let mut tags = Tags::new(TagSet::default());
        let mut t = tag("Ship it", 40, false, false);
        t.text_color = Some(Rgb(0x11, 0x22, 0x33));
        t.highlight = Some(Rgb(0xFF, 0xEE, 0x00));
        let first = tags.resolve(&t).unwrap();
        let second = tags.resolve(&t).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.slug.as_deref(), Some("ship-it"));
        assert_eq!(tags.take_approximated(), ["Ship it"]);
        let (set, added) = tags.finish();
        assert_eq!(added, ["ship-it"]);
        let def = set.get("ship-it").unwrap();
        assert_eq!(def.font_color, Some(0x0011_2233));
        assert_eq!(def.highlight, Some(0x00FF_EE00));
    }

    #[test]
    fn a_custom_tag_keeps_the_icon_its_shape_draws() {
        let mut tags = Tags::new(TagSet::default());
        let used = tags
            .resolve(&tag("Pinned thing", 22, false, false))
            .unwrap();
        assert!(tags.take_approximated().is_empty());
        let (set, _) = tags.finish();
        let slug = used.slug.unwrap();
        assert_eq!(set.get(&slug).unwrap().icon, TagIcon::Pin);
    }

    #[test]
    fn a_nameless_check_box_is_a_plain_to_do() {
        let mut tags = Tags::new(TagSet::default());
        let used = tags.resolve(&tag("", 89, true, false)).unwrap();
        assert_eq!(used.slug, None);
        assert!(used.todo);
        let used = tags.resolve(&tag("", 50, false, false)).unwrap();
        assert_eq!(used.slug.as_deref(), Some("tag-50"));
    }

    #[test]
    fn the_custom_tag_limit_is_reported_not_crashed() {
        let mut tags = Tags::new(TagSet::default());
        for n in 0..60 {
            let _ = tags.resolve(&tag(&format!("Custom {n}"), 70, false, false));
        }
        let over = tags.resolve(&tag("One more", 70, false, false));
        assert_eq!(over, Err(Problem::Limit));
        let (_, added) = tags.finish();
        assert_eq!(added.len(), 50);
    }
}
