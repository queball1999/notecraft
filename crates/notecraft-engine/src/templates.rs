//! Page templates (ST-11, build_plan/05 PR 3.5): the built-in templates, and reading and
//! writing the user's own.
//!
//! A template is the starting markdown of a new page. NoteCraft's built-in templates are
//! original text written for this project, grouped in categories. The user's own templates are
//! `.md` files in the `templates` folder of the settings folder (the app passes the folder to
//! the session with `Session::set_templates_dir`; there is none when settings are kept in
//! memory). Their ids are `user:<file name without .md>`.
//!
//! Built-in text may hold `{date}`, which becomes the date of the day (US format) when a page is
//! made from it. A user's template is used as it was saved.

use std::fs;
use std::path::Path;

use notecraft_storage::paths::sanitize_file_name;

/// The id of the empty template, and of "no default" in `.section.toml`.
pub const BLANK_ID: &str = "blank";
/// Prefix of the id of a template the user saved.
pub const USER_PREFIX: &str = "user:";
/// The category the user's templates are listed under.
pub const USER_CATEGORY: &str = "My Templates";
/// Largest user template read, in bytes.
pub const MAX_TEMPLATE_BYTES: u64 = 1024 * 1024;
/// Most user templates listed.
pub const MAX_USER_TEMPLATES: usize = 200;

/// A template in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateInfo {
    /// `blank`, `meeting`, ... for a built-in template, `user:<name>` for the user's own.
    pub id: String,
    /// The name shown.
    pub name: String,
    pub category: String,
    pub user: bool,
}

/// A built-in template.
struct BuiltIn {
    id: &'static str,
    name: &'static str,
    category: &'static str,
    /// The page name a page made from it starts with.
    title: &'static str,
    body: &'static str,
}

/// Categories in the order the pane lists them (the user's last).
pub const CATEGORIES: [&str; 5] = ["Basic", "Academic", "Business", "Planners", USER_CATEGORY];

const BUILT_IN: &[BuiltIn] = &[
    BuiltIn {
        id: BLANK_ID,
        name: "Blank",
        category: "Basic",
        title: "",
        body: "",
    },
    BuiltIn {
        id: "lecture",
        name: "Simple Lecture Notes",
        category: "Academic",
        title: "Lecture Notes",
        body: "Course:\nTopic:\nDate: {date}\n\n## Key points\n\n- \n\n## Notes\n\n\n## Questions to follow up\n\n- [ ] \n\n## Summary\n\n",
    },
    BuiltIn {
        id: "meeting",
        name: "Meeting Notes",
        category: "Business",
        title: "Meeting Notes",
        body: "Date: {date}\nAttendees:\nLocation:\n\n## Agenda\n\n1. \n\n## Discussion\n\n\n## Decisions\n\n- \n\n## Action items\n\n- [ ] \n- [ ] \n",
    },
    BuiltIn {
        id: "project",
        name: "Project Overview",
        category: "Business",
        title: "Project Overview",
        body: "Owner:\nStart: {date}\nTarget finish:\n\n## Goal\n\n\n## Scope\n\n- In scope: \n- Out of scope: \n\n## Milestones\n\n- [ ] \n- [ ] \n- [ ] \n\n## Team\n\n- \n\n## Risks\n\n- \n\n## Next steps\n\n- [ ] \n",
    },
    BuiltIn {
        id: "todo",
        name: "To Do List",
        category: "Planners",
        title: "To Do List",
        body: "## Today\n\n- [ ] \n- [ ] \n- [ ] \n\n## This week\n\n- [ ] \n- [ ] \n\n## Later\n\n- [ ] \n\n## Done\n\n",
    },
];

/// Every built-in template, in list order.
pub fn built_in_templates() -> Vec<TemplateInfo> {
    BUILT_IN
        .iter()
        .map(|t| TemplateInfo {
            id: t.id.to_owned(),
            name: t.name.to_owned(),
            category: t.category.to_owned(),
            user: false,
        })
        .collect()
}

/// A template ready to make a page from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateText {
    /// The page name to start with (empty for none, which gives `Untitled Page`).
    pub title: String,
    pub body: String,
}

/// The built-in template `id`, with `{date}` replaced by `date`.
pub fn built_in_text(id: &str, date: &str) -> Option<TemplateText> {
    let found = BUILT_IN.iter().find(|t| t.id == id)?;
    Some(TemplateText {
        title: found.title.to_owned(),
        body: found.body.replace("{date}", date),
    })
}

/// The file name (with `.md`) of the user template `name`, made safe for every system.
pub fn user_file_name(name: &str) -> String {
    format!("{}.md", sanitize_file_name(name.trim()))
}

/// The name part of a user template id.
pub fn user_name(id: &str) -> Option<&str> {
    id.strip_prefix(USER_PREFIX)
        .filter(|name| !name.is_empty() && !name.contains(['/', '\\']))
}

/// The user's templates in `dir`, sorted by name; an unreadable or missing folder is none.
pub fn list_user_templates(dir: &Path) -> Vec<TemplateInfo> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<TemplateInfo> = read
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let file = entry.file_name().into_string().ok()?;
            let stem = file.strip_suffix(".md")?;
            if stem.is_empty() || stem.starts_with('.') || !entry.file_type().ok()?.is_file() {
                return None;
            }
            Some(TemplateInfo {
                id: format!("{USER_PREFIX}{stem}"),
                name: stem.to_owned(),
                category: USER_CATEGORY.to_owned(),
                user: true,
            })
        })
        .take(MAX_USER_TEMPLATES)
        .collect();
    found.sort_by_key(|t| t.name.to_lowercase());
    found
}

/// The user template `id` in `dir`, or `None` when it is missing, unreadable, not UTF-8, or
/// over [`MAX_TEMPLATE_BYTES`].
pub fn user_text(dir: &Path, id: &str) -> Option<TemplateText> {
    let name = user_name(id)?;
    let path = dir.join(format!("{name}.md"));
    let meta = fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > MAX_TEMPLATE_BYTES {
        return None;
    }
    Some(TemplateText {
        title: name.to_owned(),
        body: fs::read_to_string(path).ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_templates_are_original_ascii_and_have_known_categories() {
        let list = built_in_templates();
        assert!(list.len() >= 5);
        for name in [
            "Blank",
            "Simple Lecture Notes",
            "Meeting Notes",
            "To Do List",
            "Project Overview",
        ] {
            assert!(list.iter().any(|t| t.name == name), "{name} is missing");
        }
        for t in &list {
            assert!(CATEGORIES.contains(&t.category.as_str()));
            let text = built_in_text(&t.id, "11/5/2026").unwrap();
            assert!(text.body.is_ascii() && text.title.is_ascii());
            assert!(!text.body.contains("{date}"));
        }
        assert_eq!(built_in_text(BLANK_ID, "x").unwrap().body, "");
        assert!(built_in_text("nope", "x").is_none());
        assert!(built_in_text("meeting", "11/5/2026")
            .unwrap()
            .body
            .contains("Date: 11/5/2026"));
    }

    #[test]
    fn user_templates_are_listed_and_read() {
        let dir = tempfile::TempDir::new().unwrap();
        fs::write(dir.path().join("Weekly review.md"), "## Wins\n").unwrap();
        fs::write(dir.path().join("alpha.md"), "a").unwrap();
        fs::write(dir.path().join("notes.txt"), "x").unwrap();
        fs::write(dir.path().join(".hidden.md"), "x").unwrap();
        fs::create_dir(dir.path().join("sub.md")).unwrap();
        let list = list_user_templates(dir.path());
        let names: Vec<&str> = list.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["alpha", "Weekly review"]);
        assert!(list.iter().all(|t| t.user && t.category == USER_CATEGORY));
        let text = user_text(dir.path(), "user:Weekly review").unwrap();
        assert_eq!(text.title, "Weekly review");
        assert_eq!(text.body, "## Wins\n");
        assert!(user_text(dir.path(), "user:../x").is_none());
        assert!(user_text(dir.path(), "user:missing").is_none());
        assert!(list_user_templates(&dir.path().join("none")).is_empty());
    }
}
