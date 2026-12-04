//! Page templates (ST-11, build_plan/05 PR 3.5): the built-in templates, and reading and
//! writing the user's own.
//!
//! A template is the starting file text of a new page: markdown, the page style in the
//! frontmatter, and, for a page with ink, shapes, pictures, or container places, the canvas
//! block (docs/markdown.md section 10.3). NoteCraft's built-in templates are original text
//! written for this project, grouped in categories matching OneNote's. The user's own templates
//! are files in the `templates` folder of the settings folder (the app passes the folder to the
//! session with `Session::set_templates_dir`; there is none when settings are kept in memory):
//! `<name>.md` for a page of text and style, `<name>.notecraft` for a page with a canvas block,
//! and `<name>.attachments/` for the pictures it links. Their ids are `user:<name>`.
//!
//! Built-in text may hold `{date}`, which becomes the date of the day (US format) when a page is
//! made from it. A user's template is used as it was saved.

use std::fs;
use std::path::{Path, PathBuf};

use notecraft_storage::paths::sanitize_file_name;

/// The id of the empty template, and of "no default" in `.section.toml`.
pub const BLANK_ID: &str = "blank";
/// Prefix of the id of a template the user saved.
pub const USER_PREFIX: &str = "user:";
/// The category the user's templates are listed under.
pub const USER_CATEGORY: &str = "My Templates";
/// Largest user template file read, in bytes.
pub const MAX_TEMPLATE_BYTES: u64 = 8 * 1024 * 1024;
/// Most pictures and files a saved template keeps.
pub const MAX_TEMPLATE_FILES: usize = 100;
/// Most bytes of pictures and files a saved template keeps.
pub const MAX_TEMPLATE_FILE_BYTES: u64 = 64 * 1024 * 1024;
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

/// Categories in the order the pane lists them (the user's last), after OneNote's.
pub const CATEGORIES: [&str; 6] = [
    "Blank",
    "Academic",
    "Business",
    "Decorative",
    "Planners",
    USER_CATEGORY,
];

/// The frontmatter of a blank page style: each line is a key of the `notecraft:` map.
macro_rules! style {
    ($($line:literal),+) => {
        concat!("---\nnotecraft:\n", $("  ", $line, "\n",)+ "---\n")
    };
}

const BUILT_IN: &[BuiltIn] = &[
    BuiltIn {
        id: BLANK_ID,
        name: "Blank",
        category: "Blank",
        title: "",
        body: "",
    },
    BuiltIn {
        id: "blank-lined",
        name: "Lined Page",
        category: "Blank",
        title: "",
        body: style!("paper: lined"),
    },
    BuiltIn {
        id: "blank-grid",
        name: "Grid Page",
        category: "Blank",
        title: "",
        body: style!("paper: grid"),
    },
    BuiltIn {
        id: "blank-cream",
        name: "Cream Lined Page",
        category: "Blank",
        title: "",
        body: style!(
            "paper: lined",
            "paper_spacing: wide",
            "rule_color: \"#C9B88A\"",
            "color: \"#FFF8E1\""
        ),
    },
    BuiltIn {
        id: "blank-blue",
        name: "Blue Grid Page",
        category: "Blank",
        title: "",
        body: style!(
            "paper: grid",
            "paper_spacing: large",
            "rule_color: \"#9DB7D5\"",
            "color: \"#EAF2FB\""
        ),
    },
    BuiltIn {
        id: "lecture",
        name: "Simple Lecture Notes",
        category: "Academic",
        title: "Lecture Notes",
        body: "Course:\nTopic:\nDate: {date}\n\n## Key points\n\n- \n\n## Notes\n\n\n## Questions to follow up\n\n- [ ] \n\n## Summary\n\n",
    },
    BuiltIn {
        id: "lecture-detailed",
        name: "Detailed Lecture Notes",
        category: "Academic",
        title: "Lecture Notes",
        body: "Course:\nInstructor:\nTopic:\nDate: {date}\nReading for today:\n\n## Learning goals\n\n- \n\n## Outline\n\n1. \n   - \n2. \n   - \n\n## Notes\n\n\n## Key terms\n\n| Term | Meaning |\n|---|---|\n|  |  |\n|  |  |\n\n## Examples and diagrams\n\n\n## Questions to follow up\n\n- [ ] \n\n## Assignments and due dates\n\n- [ ] \n\n## Summary in my own words\n\n",
    },
    BuiltIn {
        id: "meeting",
        name: "Simple Meeting Notes",
        category: "Business",
        title: "Meeting Notes",
        body: "Date: {date}\nAttendees:\nLocation:\n\n## Agenda\n\n1. \n\n## Discussion\n\n\n## Decisions\n\n- \n\n## Action items\n\n- [ ] \n- [ ] \n",
    },
    BuiltIn {
        id: "meeting-detailed",
        name: "Detailed Meeting Notes",
        category: "Business",
        title: "Meeting Notes",
        body: "Meeting:\nDate: {date}\nTime:\nLocation:\nFacilitator:\nNote taker:\n\n## Attendees\n\n- Present: \n- Absent: \n\n## Agenda\n\n| Topic | Owner | Time |\n|---|---|---|\n|  |  |  |\n|  |  |  |\n\n## Discussion\n\n\n## Decisions\n\n- \n\n## Action items\n\n| Task | Owner | Due |\n|---|---|---|\n|  |  |  |\n|  |  |  |\n\n## Parking lot\n\n- \n\n## Next meeting\n\nDate:\nTopics:\n",
    },
    BuiltIn {
        id: "project",
        name: "Project Overview",
        category: "Business",
        title: "Project Overview",
        body: "Owner:\nStart: {date}\nTarget finish:\n\n## Goal\n\n\n## Scope\n\n- In scope: \n- Out of scope: \n\n## Milestones\n\n- [ ] \n- [ ] \n- [ ] \n\n## Team\n\n- \n\n## Risks\n\n- \n\n## Next steps\n\n- [ ] \n",
    },
    BuiltIn {
        id: "decor-journal",
        name: "Garden Journal",
        category: "Decorative",
        title: "Garden Journal",
        body: concat!(
            "---\nnotecraft:\n  paper: lined\n  paper_spacing: wide\n  rule_color: \"#A9C79A\"\n  color: \"#EEF6E8\"\n---\n",
            "Date: {date}\nWeather:\n\n## What I planted or picked\n\n- \n\n## What I noticed\n\n\n## To do next\n\n- [ ] \n"
        ),
    },
    BuiltIn {
        id: "decor-night",
        name: "Night Sky",
        category: "Decorative",
        title: "",
        body: style!(
            "paper: lined",
            "rule_color: \"#3B4A63\"",
            "color: \"#1F2A3C\""
        ),
    },
    BuiltIn {
        id: "decor-header",
        name: "Accent Header",
        category: "Decorative",
        title: "",
        body: concat!(
            "## Topic\n\n\n## Notes\n\n\n",
            "```notecraft-canvas\n",
            "{\n",
            "  \"format\": 1,\n",
            "  \"units\": \"px96\",\n",
            "  \"shapes\": [\n",
            "    { \"id\": \"sh1\", \"kind\": \"rectangle\", \"x\": 48, \"y\": 104, \"w\": 720, \"h\": 6, \"stroke\": \"#2B579A\", \"width\": 1, \"fill\": \"#2B579A\" },\n",
            "    { \"id\": \"sh2\", \"kind\": \"star\", \"x\": 722, \"y\": 36, \"w\": 46, \"h\": 46, \"stroke\": \"#C55A11\", \"width\": 1.5, \"fill\": \"#F4B183\" }\n",
            "  ]\n",
            "}\n",
            "```\n"
        ),
    },
    BuiltIn {
        id: "todo",
        name: "To Do List",
        category: "Planners",
        title: "To Do List",
        body: "## Today\n\n- [ ] \n- [ ] \n- [ ] \n\n## This week\n\n- [ ] \n- [ ] \n\n## Later\n\n- [ ] \n\n## Done\n\n",
    },
    BuiltIn {
        id: "todo-prioritized",
        name: "Prioritized To Do List",
        category: "Planners",
        title: "Prioritized To Do List",
        body: "Date: {date}\n\n## Priority 1: do first\n\n- [ ] \n- [ ] \n\n## Priority 2: do next\n\n- [ ] \n- [ ] \n\n## Priority 3: if there is time\n\n- [ ] \n- [ ] \n\n## Waiting on someone else\n\n- [ ] \n\n## Done\n\n",
    },
    BuiltIn {
        id: "weekly",
        name: "Weekly Planner",
        category: "Planners",
        title: "Weekly Planner",
        body: "Week of: {date}\n\n## Goals for the week\n\n- [ ] \n- [ ] \n\n## Days\n\n| Day | Focus | Notes |\n|---|---|---|\n| Monday |  |  |\n| Tuesday |  |  |\n| Wednesday |  |  |\n| Thursday |  |  |\n| Friday |  |  |\n| Saturday |  |  |\n| Sunday |  |  |\n\n## Carry over to next week\n\n- [ ] \n",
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

/// A picture or file a template keeps beside its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateFile {
    /// The file name inside `attachments/` (what the page text links).
    pub name: String,
    /// Where the template keeps the bytes.
    pub source: PathBuf,
}

/// A template ready to make a page from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateText {
    /// The page name to start with (empty for none, which gives `Untitled Page`).
    pub title: String,
    /// The whole file text: frontmatter, markdown, and the canvas block when there is one.
    pub body: String,
    /// The pictures and files the text links, copied into the section when a page is made.
    pub files: Vec<TemplateFile>,
}

impl TemplateText {
    /// The page file's extension: `notecraft` when the text holds a canvas block, else `md`.
    pub fn ext(&self) -> &'static str {
        if notecraft_storage::find_canvas_block(&self.body).is_some() {
            "notecraft"
        } else {
            "md"
        }
    }
}

/// The built-in template `id`, with `{date}` replaced by `date`.
pub fn built_in_text(id: &str, date: &str) -> Option<TemplateText> {
    let found = BUILT_IN.iter().find(|t| t.id == id)?;
    Some(TemplateText {
        title: found.title.to_owned(),
        body: found.body.replace("{date}", date),
        files: Vec::new(),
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

/// The folder a user template keeps its pictures and files in.
pub fn user_files_dir(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.attachments"))
}

/// `name` of a template file name `name.md` or `name.notecraft`.
fn template_stem(file: &str) -> Option<&str> {
    file.strip_suffix(".md")
        .or_else(|| file.strip_suffix(".notecraft"))
        .filter(|stem| !stem.is_empty() && !stem.starts_with('.'))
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
            let stem = template_stem(&file)?;
            if !entry.file_type().ok()?.is_file() {
                return None;
            }
            Some(TemplateInfo {
                id: format!("{USER_PREFIX}{stem}"),
                name: stem.to_owned(),
                category: USER_CATEGORY.to_owned(),
                user: true,
            })
        })
        .take(MAX_USER_TEMPLATES * 2)
        .collect();
    found.sort_by_key(|t| (t.name.to_lowercase(), t.name.clone()));
    // `a.md` and `a.notecraft` are one template (the text file wins).
    found.dedup_by(|a, b| a.id == b.id);
    found.truncate(MAX_USER_TEMPLATES);
    found
}

/// The file of the user template `name` in `dir`: `<name>.md`, else `<name>.notecraft`.
pub fn user_file(dir: &Path, name: &str) -> Option<PathBuf> {
    ["md", "notecraft"]
        .iter()
        .map(|ext| dir.join(format!("{name}.{ext}")))
        .find(|path| path.is_file())
}

/// The user template `id` in `dir`, or `None` when it is missing, unreadable, not UTF-8, or
/// over [`MAX_TEMPLATE_BYTES`]. `files` is left empty; the session fills it from the text.
pub fn user_text(dir: &Path, id: &str) -> Option<TemplateText> {
    let name = user_name(id)?;
    let path = user_file(dir, name)?;
    let meta = fs::metadata(&path).ok()?;
    if meta.len() > MAX_TEMPLATE_BYTES {
        return None;
    }
    Some(TemplateText {
        title: name.to_owned(),
        body: fs::read_to_string(path).ok()?,
        files: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_templates_are_original_ascii_and_have_known_categories() {
        let list = built_in_templates();
        // OneNote's categories, each with the templates it ships.
        for name in [
            "Blank",
            "Simple Lecture Notes",
            "Detailed Lecture Notes",
            "Simple Meeting Notes",
            "Detailed Meeting Notes",
            "Project Overview",
            "To Do List",
            "Prioritized To Do List",
            "Weekly Planner",
        ] {
            assert!(list.iter().any(|t| t.name == name), "{name} is missing");
        }
        for category in ["Blank", "Academic", "Business", "Decorative", "Planners"] {
            assert!(
                list.iter().any(|t| t.category == category),
                "{category} has no template"
            );
        }
        assert!(
            list.iter().filter(|t| t.category == "Blank").count() >= 3,
            "at least two blank page styles besides Blank"
        );
        let mut ids = std::collections::BTreeSet::new();
        for t in &list {
            assert!(CATEGORIES.contains(&t.category.as_str()));
            assert!(ids.insert(t.id.clone()), "{} is listed twice", t.id);
            let text = built_in_text(&t.id, "11/5/2026").unwrap();
            assert!(text.body.is_ascii() && text.title.is_ascii() && t.name.is_ascii());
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
    fn blank_page_styles_set_colors_and_rule_lines() {
        for id in ["blank-lined", "blank-grid", "blank-cream", "blank-blue"] {
            let text = built_in_text(id, "d").unwrap();
            let fm = notecraft_markdown::parse_frontmatter(&text.body).unwrap();
            assert!(fm.notecraft("paper").is_some(), "{id} has no rule lines");
        }
        for id in ["blank-cream", "blank-blue", "decor-journal", "decor-night"] {
            let text = built_in_text(id, "d").unwrap();
            let fm = notecraft_markdown::parse_frontmatter(&text.body).unwrap();
            assert!(fm.notecraft("color").is_some(), "{id} has no page color");
            assert!(
                fm.notecraft("rule_color").is_some(),
                "{id} has no rule color"
            );
        }
    }

    #[test]
    fn a_built_in_with_shapes_is_a_notecraft_page_that_reads_back() {
        let text = built_in_text("decor-header", "d").unwrap();
        assert_eq!(text.ext(), "notecraft");
        let read = notecraft_storage::read_canvas(&text.body);
        assert!(read.problem.is_none());
        assert_eq!(read.shapes.len(), 2);
        assert_eq!(built_in_text("todo", "d").unwrap().ext(), "md");
    }

    #[test]
    fn user_templates_are_listed_and_read() {
        let dir = tempfile::TempDir::new().unwrap();
        fs::write(dir.path().join("Weekly review.md"), "## Wins\n").unwrap();
        fs::write(dir.path().join("alpha.md"), "a").unwrap();
        fs::write(dir.path().join("Sketch.notecraft"), "s").unwrap();
        fs::write(dir.path().join("alpha.notecraft"), "second").unwrap();
        fs::write(dir.path().join("notes.txt"), "x").unwrap();
        fs::write(dir.path().join(".hidden.md"), "x").unwrap();
        fs::create_dir(dir.path().join("sub.md")).unwrap();
        fs::create_dir(dir.path().join("alpha.attachments")).unwrap();
        let list = list_user_templates(dir.path());
        let names: Vec<&str> = list.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["alpha", "Sketch", "Weekly review"]);
        assert!(list.iter().all(|t| t.user && t.category == USER_CATEGORY));
        let text = user_text(dir.path(), "user:Weekly review").unwrap();
        assert_eq!(text.title, "Weekly review");
        assert_eq!(text.body, "## Wins\n");
        // The text file wins over a canvas file of the same name.
        assert_eq!(user_text(dir.path(), "user:alpha").unwrap().body, "a");
        assert_eq!(user_text(dir.path(), "user:Sketch").unwrap().body, "s");
        assert!(user_text(dir.path(), "user:../x").is_none());
        assert!(user_text(dir.path(), "user:missing").is_none());
        assert!(list_user_templates(&dir.path().join("none")).is_empty());
    }
}
