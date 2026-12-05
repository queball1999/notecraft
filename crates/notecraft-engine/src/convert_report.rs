//! The "Conversion report" page a notebook format switch adds to the notebook, and the backup
//! zip with its fallback location (docs/onenote-write.md section 3.8).
//!
//! The page is plain markdown, written like the "Import report" section of a OneNote import: it
//! lists what the conversion changed or could not carry, and where the old files and the backup
//! are. It is a normal page, so the person can read it, keep it, or delete it.

use std::path::{Path, PathBuf};

use notecraft_storage::StorageKind;

use crate::export::zip_notebook;

/// The title of the report section and its page.
pub const REPORT_TITLE: &str = "Conversion report";

/// Most report lines written to the page.
const MAX_LINES: usize = 500;

/// What the report page says.
pub struct ReportInput<'a> {
    pub from: StorageKind,
    pub to: StorageKind,
    pub sections: usize,
    pub pages: usize,
    /// What changed or was lost, one per line (the export report, or the notes of the reverse
    /// direction).
    pub lines: &'a [String],
    /// The backup zip as shown to the person, or `None` when the backup was turned off.
    pub backup: Option<&'a str>,
    /// Where the old files were kept, from the notebook folder.
    pub aside: &'a str,
    /// Seconds since the Unix epoch.
    pub when: u64,
}

fn format_name(kind: StorageKind) -> &'static str {
    match kind {
        StorageKind::Markdown => "a Markdown folder",
        StorageKind::OneNote => "OneNote format",
    }
}

/// `YYYY-MM-DD` (UTC) of Unix seconds.
pub fn utc_date(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    // Civil from days, the usual algorithm.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    format!("{year:04}-{month:02}-{day:02}")
}

/// The report page as markdown text.
pub fn report_markdown(input: &ReportInput<'_>) -> String {
    let mut text = format!(
        "---\ntitle: {REPORT_TITLE}\n---\n# {REPORT_TITLE}\n\nThis notebook was converted from {} to {} on {}.\n\n{} sections and {} pages were converted.\n\n## What changed or was lost\n\n",
        format_name(input.from),
        format_name(input.to),
        utc_date(input.when),
        input.sections,
        input.pages,
    );
    if input.lines.is_empty() {
        text.push_str("Nothing was lost. Every page was carried over.\n");
    } else {
        for line in input.lines.iter().take(MAX_LINES) {
            text.push_str("- ");
            text.push_str(line.trim());
            text.push('\n');
        }
        if input.lines.len() > MAX_LINES {
            text.push_str(&format!(
                "- ... and {} more lines.\n",
                input.lines.len() - MAX_LINES
            ));
        }
    }
    text.push_str("\n## Where the old files are\n\n");
    text.push_str(&format!(
        "- The files this notebook had before are kept in `{}`.\n",
        input.aside
    ));
    match input.backup {
        Some(path) => text.push_str(&format!(
            "- A backup zip of the notebook was written to `{path}`.\n"
        )),
        None => text.push_str("- No backup zip was made.\n"),
    }
    text.push_str("\nYou can delete this page. Converting again writes a new report.\n");
    text
}

/// `Conversion report`, or `Conversion report 2`, `3`, ... when `taken` has the name already.
pub fn unique_title<'a>(taken: impl IntoIterator<Item = &'a str>) -> String {
    let taken: Vec<&str> = taken.into_iter().collect();
    let mut name = REPORT_TITLE.to_owned();
    let mut n = 2;
    while taken.iter().any(|t| t.eq_ignore_ascii_case(&name)) && n < 1_000 {
        name = format!("{REPORT_TITLE} {n}");
        n += 1;
    }
    name
}

/// Where a backup zip went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    pub path: PathBuf,
    /// The zip is in the fallback folder because the primary place could not be written.
    pub fallback: bool,
    /// What to tell the person when the fallback was used.
    pub note: Option<String>,
}

/// Zip the notebook at `root` to `primary` (beside the notebook); when that cannot be written,
/// to `fallback` (inside the notebook, under `.notecraft/history/convert`). An error only when
/// neither place works, and then nothing has been changed.
pub fn write_backup(root: &Path, primary: &Path, fallback: &Path) -> Result<Backup, String> {
    let first = match zip_notebook(root, primary) {
        Ok(_) => {
            return Ok(Backup {
                path: primary.to_path_buf(),
                fallback: false,
                note: None,
            });
        }
        Err(err) => err.to_string(),
    };
    if let Some(dir) = fallback.parent() {
        if let Err(err) = std::fs::create_dir_all(dir) {
            return Err(format!(
                "The backup could not be written beside the notebook ({first}) or inside it ({err}), so nothing was changed."
            ));
        }
    }
    match zip_notebook(root, fallback) {
        Ok(_) => Ok(Backup {
            path: fallback.to_path_buf(),
            fallback: true,
            note: Some(format!(
                "The backup could not be written beside the notebook ({first}). It was written to {} instead.",
                fallback.display()
            )),
        }),
        Err(second) => Err(format!(
            "The backup could not be written beside the notebook ({first}) or inside it ({second}), so nothing was changed."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_utc_calendar_dates() {
        assert_eq!(utc_date(0), "1970-01-01");
        assert_eq!(utc_date(951_782_400), "2000-02-29");
        assert_eq!(utc_date(1_764_892_800), "2025-12-05");
    }

    #[test]
    fn the_title_gets_a_number_when_taken() {
        assert_eq!(unique_title(["Work"]), "Conversion report");
        assert_eq!(
            unique_title(["conversion report", "Work"]),
            "Conversion report 2"
        );
        assert_eq!(
            unique_title(["Conversion report", "Conversion report 2"]),
            "Conversion report 3"
        );
    }

    #[test]
    fn the_page_lists_the_lines_and_the_places() {
        let lines = vec!["Page A: a table cell has no OneNote form.".to_owned()];
        let text = report_markdown(&ReportInput {
            from: StorageKind::Markdown,
            to: StorageKind::OneNote,
            sections: 2,
            pages: 5,
            lines: &lines,
            backup: Some("nb-before-convert-1.zip"),
            aside: ".notecraft/history/convert/markdown-1",
            when: 0,
        });
        assert!(text.starts_with("---\ntitle: Conversion report\n---\n"));
        assert!(text.contains("from a Markdown folder to OneNote format on 1970-01-01"));
        assert!(text.contains("- Page A: a table cell has no OneNote form."));
        assert!(text.contains("`nb-before-convert-1.zip`"));
        assert!(text.is_ascii());
        let none = report_markdown(&ReportInput {
            lines: &[],
            backup: None,
            ..ReportInput {
                from: StorageKind::OneNote,
                to: StorageKind::Markdown,
                sections: 1,
                pages: 1,
                lines: &[],
                backup: None,
                aside: "x",
                when: 0,
            }
        });
        assert!(none.contains("Nothing was lost."));
        assert!(none.contains("No backup zip was made."));
    }

    #[test]
    fn a_backup_falls_back_when_the_first_place_cannot_be_written() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("nb");
        std::fs::create_dir_all(root.join("Work")).unwrap();
        std::fs::write(root.join("Work/A.md"), "a\n").unwrap();
        // A file where the folder should be: the primary place cannot be written.
        let blocker = tmp.path().join("blocker");
        std::fs::write(&blocker, "x").unwrap();
        let primary = blocker.join("nb.zip");
        let fallback = root.join(".notecraft/history/convert/nb.zip");
        let backup = write_backup(&root, &primary, &fallback).unwrap();
        assert!(backup.fallback);
        assert_eq!(backup.path, fallback);
        assert!(fallback.is_file());
        assert!(backup.note.unwrap().contains("instead"));
        // Both places bad: an error.
        let bad_fallback = blocker.join("again.zip");
        assert!(write_backup(&root, &primary, &bad_fallback).is_err());
        // The primary place works: no fallback.
        let good = tmp.path().join("good.zip");
        let backup = write_backup(&root, &good, &fallback).unwrap();
        assert!(!backup.fallback);
        assert!(backup.note.is_none());
    }
}
