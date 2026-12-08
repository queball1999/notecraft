//! The import report: a page at the top of the new notebook that lists everything that was
//! skipped or changed and why. Nothing is dropped silently (docs/onenote-import.md section 9,
//! decisions 1, 4, 9, and 12).

use std::collections::BTreeMap;

use notecraft_markdown::{runs_to_markdown, Run};

use crate::output::Summary;

/// What a finding is about, in the order the report lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    SectionUnreadable,
    SectionEncrypted,
    PageDeleted,
    PageConflict,
    PageEncrypted,
    PageUnreadable,
    /// Objects with a JCID the specifications do not list (ink, shapes, and the like).
    NotRead,
    LinkDropped,
    LinkMoved,
    LinkOutside,
    Indent,
    NumberStyle,
    HiddenText,
    EmbeddedObject,
    EquationText,
    TableText,
    TableFormat,
    TableMerged,
    TagOnObject,
    TagLimit,
    TagIcon,
    FollowUp,
    PictureFormat,
    NoData,
    Groups,
    Reader,
    /// Ink imported: shape, pressure, color, width, and highlighter are kept (observed, docs/onenote-import.md 13.2).
    InkPen,
}

impl Kind {
    fn title(self) -> &'static str {
        match self {
            Self::SectionUnreadable => "Sections that could not be read",
            Self::SectionEncrypted => "Password protected sections",
            Self::PageDeleted => "Deleted pages (skipped)",
            Self::PageConflict => "Conflict pages (skipped)",
            Self::PageEncrypted => "Password protected pages (skipped)",
            Self::PageUnreadable => "Pages that could not be read",
            Self::NotRead => "Content NoteCraft cannot read from the file (not imported)",
            Self::LinkDropped => "Links whose target is not known (link text kept)",
            Self::LinkMoved => "Picture links (written below the picture)",
            Self::LinkOutside => "Links to pages outside this notebook (link text kept)",
            Self::Indent => "Indented paragraphs with no list (indent not kept)",
            Self::NumberStyle => "Numbered lists with another number style (written as 1. 2. 3.)",
            Self::HiddenText => "Hidden text (shown)",
            Self::EmbeddedObject => "Embedded objects inside text (placeholder removed)",
            Self::EquationText => "Equations that NoteCraft cannot typeset (kept as plain text)",
            Self::TableText => "Table cells with more than one paragraph (joined on one line)",
            Self::TableFormat => "Table column widths, shading, and borders (not kept)",
            Self::TableMerged => "Merged table cells (split into single cells)",
            Self::TagOnObject => "Note tags on pictures, tables, and files (not kept)",
            Self::TagLimit => "Custom note tags over the limit (not kept)",
            Self::TagIcon => "Custom note tags (icon approximated)",
            Self::FollowUp => "Follow-up flags (due dates not kept)",
            Self::PictureFormat => "Pictures NoteCraft cannot display (kept as attached files)",
            Self::NoData => "Pictures and files with no data in the file (not imported)",
            Self::Groups => "Section groups",
            Self::Reader => "Other notes from reading the file",
            Self::InkPen => "Ink (pen tip and height not kept)",
        }
    }

    fn why(self) -> &'static str {
        match self {
            Self::SectionUnreadable => "The rest of the notebook was imported.",
            Self::SectionEncrypted => "Unlock the section in OneNote (remove its password), then import it again. NoteCraft does not decrypt sections.",
            Self::PageDeleted => "OneNote keeps deleted pages in the recycle bin; they are not imported.",
            Self::PageConflict => "OneNote makes a conflict page when two copies of a page change at once; they are not imported.",
            Self::PageEncrypted => "Unlock the page in OneNote, then import again.",
            Self::PageUnreadable => "The page is not in the new notebook.",
            Self::NotRead => "The published file format specifications do not describe these, so they cannot be read.",
            Self::LinkDropped => "The specifications do not say where a text link keeps its target.",
            Self::LinkMoved => "NoteCraft cannot link a picture, so the link follows the picture.",
            Self::LinkOutside => "The page is not in the imported notebook.",
            Self::Indent => "Markdown has no indent outside a list.",
            Self::NumberStyle => "NoteCraft lists number with digits.",
            Self::HiddenText => "NoteCraft has no hidden text.",
            Self::EmbeddedObject => "The object is not in the file in a form NoteCraft can read.",
            Self::EquationText => "The text of the equation is not LaTeX that NoteCraft can set.",
            Self::TableText => "A markdown table cell is one line.",
            Self::TableFormat => "NoteCraft tables are plain markdown tables.",
            Self::TableMerged => "A markdown table has no merged cells. The text of a merged cell stays in its first cell.",
            Self::TagOnObject => "A note tag belongs to a paragraph.",
            Self::TagLimit => "NoteCraft keeps at most 50 custom tags.",
            Self::TagIcon => "The file lists an icon number NoteCraft does not know; a plain dot is used. Change it in Customize Tags.",
            Self::FollowUp => "NoteCraft keeps the check box, not the due date.",
            Self::PictureFormat => "NoteCraft shows PNG and JPEG pictures; other formats are kept as files.",
            Self::NoData => "The file refers to data it does not hold.",
            Self::Groups => "The specifications do not say how a group is placed among sections, so groups are ordered by name, after the sections, with the default color.",
            Self::InkPen => "Stroke shapes, pressure, pen color, width, and the highlighter are kept. NoteCraft pens are round, so a flat pen tip and a pen height are not kept.",
            Self::Reader => "Things the reader repaired or skipped; the page text may be incomplete.",
        }
    }
}

/// Where a finding happened.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scope {
    Notebook,
    /// A section, by name.
    Section(String),
    /// A page: the name shown, and the `[[...]]` target when the page is in the notebook.
    Page {
        path: String,
        link: Option<String>,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct Finding {
    pub scope: Scope,
    pub kind: Kind,
    pub detail: String,
}

/// Most findings kept; the rest are counted.
const MAX_FINDINGS: usize = 20_000;
/// Most lines the report lists for one kind.
const MAX_LINES_PER_KIND: usize = 200;

#[derive(Default)]
pub(crate) struct Report {
    findings: Vec<Finding>,
    overflow: usize,
}

impl Report {
    pub(crate) fn add(&mut self, scope: Scope, kind: Kind, detail: impl Into<String>) {
        if self.findings.len() >= MAX_FINDINGS {
            self.overflow += 1;
            return;
        }
        self.findings.push(Finding {
            scope,
            kind,
            detail: detail.into(),
        });
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.findings.is_empty()
    }

    #[cfg(test)]
    pub(crate) fn count(&self, kind: Kind) -> usize {
        self.findings.iter().filter(|f| f.kind == kind).count()
    }

    /// The report page text.
    pub(crate) fn render(&self, source: &str, summary: &Summary) -> String {
        let mut out = String::new();
        out.push_str("# Import report\n\n");
        out.push_str(&format!(
            "Imported from {} into this notebook. This page lists everything that was skipped or changed, and why.\n\n",
            esc(source)
        ));
        out.push_str("| What | Count |\n|---|---|\n");
        let rows = [
            ("Sections", summary.sections),
            ("Section groups", summary.groups),
            ("Pages", summary.pages),
            ("Tables", summary.tables),
            ("Merged table cells", summary.tables_merged),
            ("Equations", summary.equations),
            ("File printouts", summary.printouts),
            ("Pictures", summary.pictures),
            ("Attached files", summary.files),
            ("Pictures and files with no data", summary.missing_data),
            ("List items", summary.lists_items),
            ("Note tags", summary.tags),
            ("Custom note tags added", summary.custom_tags),
            ("Page links rewritten", summary.links_rewritten),
            ("Deleted pages skipped", summary.deleted_pages),
            ("Conflict pages skipped", summary.conflict_pages),
            (
                "Pages not imported (password or unreadable)",
                summary.failed_pages,
            ),
            ("Sections not imported", summary.skipped_sections),
            ("Links kept as text only", summary.links_dropped),
        ];
        for (name, n) in rows {
            if n > 0 {
                out.push_str(&format!("| {name} | {n} |\n"));
            }
        }
        out.push('\n');
        let mut by_kind: BTreeMap<Kind, Vec<&Finding>> = BTreeMap::new();
        for f in &self.findings {
            by_kind.entry(f.kind).or_default().push(f);
        }
        if by_kind.is_empty() {
            out.push_str("Nothing was skipped or changed beyond the standing notes below.\n\n");
        }
        for (kind, findings) in &by_kind {
            out.push_str(&format!("## {}\n\n{}\n\n", kind.title(), kind.why()));
            // Aggregate by scope and detail, in a stable order.
            let mut lines: BTreeMap<(&Scope, &str), usize> = BTreeMap::new();
            for f in findings {
                *lines.entry((&f.scope, f.detail.as_str())).or_default() += 1;
            }
            let total = lines.len();
            for ((scope, detail), n) in lines.into_iter().take(MAX_LINES_PER_KIND) {
                out.push_str(&line(scope, detail, n));
            }
            if total > MAX_LINES_PER_KIND {
                out.push_str(&format!(
                    "- and {} more\n",
                    total.saturating_sub(MAX_LINES_PER_KIND)
                ));
            }
            out.push('\n');
        }
        if self.overflow > 0 {
            out.push_str(&format!(
                "{} more findings are not listed.\n\n",
                self.overflow
            ));
        }
        out.push_str("## Never imported\n\n");
        out.push_str("- Ink pen tip and height: NoteCraft pens are round. Shapes OneNote drew (lines, rectangles, ovals) come in as plain strokes of their outline; the shape type, fill, and line weight are not read. Pages that had any are listed above.\n");
        out.push_str("- Section and notebook colors: not carried over.\n");
        out.push_str("- Table header rows: the file has no header row flag, so a first row that is all bold becomes the markdown header. Picture crop and rotation are already part of the picture data. Merged cells, column widths, shading, and hidden borders are read but a markdown table cannot show them (tables that had them are listed above).\n");
        out.push_str("- Page authors, page version history, and the recycle bin: NoteCraft keeps its own history.\n");
        out.push_str("- Password protected sections and pages: unlock them in OneNote first.\n");
        out
    }
}

fn line(scope: &Scope, detail: &str, n: usize) -> String {
    let times = if n > 1 {
        format!(" ({n} times)")
    } else {
        String::new()
    };
    let plain = esc(detail);
    let suffix = if plain.is_empty() {
        String::new()
    } else {
        format!(": {plain}")
    };
    match scope {
        Scope::Notebook => {
            if plain.is_empty() {
                format!("- The notebook{times}\n")
            } else {
                format!("- {plain}{times}\n")
            }
        }
        Scope::Section(name) => format!("- Section {}{suffix}{times}\n", esc(name)),
        Scope::Page { path, link } => {
            let who = match link {
                Some(target) => format!("[[{target}]]"),
                None => esc(path),
            };
            format!("- {who}{suffix}{times}\n")
        }
    }
}

/// `text` escaped so it reads as plain text in markdown.
pub(crate) fn esc(text: &str) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    runs_to_markdown(&[Run::plain(flat)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_report_still_has_the_standing_notes() {
        let text = Report::default().render("Plans.one", &Summary::default());
        assert!(text.starts_with("# Import report\n"));
        assert!(text.contains("Nothing was skipped"));
        assert!(text.contains("## Never imported"));
        assert!(text.is_ascii());
    }

    #[test]
    fn findings_group_by_kind_and_count_repeats() {
        let mut report = Report::default();
        let page = Scope::Page {
            path: "Work / Plan".to_owned(),
            link: Some("Plan".to_owned()),
        };
        report.add(
            page.clone(),
            Kind::NotRead,
            "ink, shapes, or file printouts",
        );
        report.add(page, Kind::NotRead, "ink, shapes, or file printouts");
        report.add(Scope::Notebook, Kind::Groups, "2 groups");
        let text = report.render("Notes", &Summary::default());
        assert!(text.contains("## Content NoteCraft cannot read"));
        assert!(text.contains("- [[Plan]]: ink, shapes, or file printouts (2 times)"));
        assert!(text.contains("- 2 groups"));
        assert_eq!(report.count(Kind::NotRead), 2);
    }

    #[test]
    fn page_names_are_escaped() {
        let mut report = Report::default();
        report.add(
            Scope::Page {
                path: "A * B".to_owned(),
                link: None,
            },
            Kind::PageDeleted,
            "",
        );
        assert!(report
            .render("x", &Summary::default())
            .contains("- A \\* B\n"));
    }
}
