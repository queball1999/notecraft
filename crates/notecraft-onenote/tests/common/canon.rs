#![allow(dead_code)]
use notecraft_onenote::tree::*;

/// The canonical form of a section: what must survive write and read (docs/onenote-write.md
/// section 6.1). Identifiers, warnings, and the split of text into equal runs are not content.
pub fn canonical(s: &Section) -> Section {
    fn runs(rt: &mut RichText) {
        if rt.runs.is_empty() && !rt.text.is_empty() {
            rt.runs.push(TextRun {
                text: rt.text.clone(),
                format: CharFormat::default(),
            });
        }
        let mut out: Vec<TextRun> = Vec::new();
        for r in std::mem::take(&mut rt.runs) {
            if r.text.is_empty() {
                continue;
            }
            match out.last_mut() {
                Some(l) if l.format == r.format => l.text.push_str(&r.text),
                _ => out.push(r),
            }
        }
        if rt.style_format.as_ref() == Some(&CharFormat::default()) {
            rt.style_format = None;
        }
        rt.text = out.iter().map(|r| r.text.as_str()).collect();
        rt.runs = out;
    }
    // The writer adds what OneNote needs: times on a tag, the icon of a file, its name text.
    fn tags(t: &mut [NoteTag]) {
        for x in t {
            x.created = None;
            x.completed_at = None;
            x.completed = x.completed && x.checkable;
            x.due = None;
        }
    }
    fn file(f: &mut EmbeddedFile) {
        f.icon = None;
        // The writer makes a drive path from the name when the file has no source path.
        if f.source_path.as_deref() == f.name.as_ref().map(|n| format!("C:\\{n}")).as_deref() {
            f.source_path = None;
        }
        if f.name.as_deref() == Some("") {
            f.name = None;
        }
        if f.width.is_some_and(|w| (w - 2.0 / 3.0).abs() < 1e-4) {
            f.width = None;
        }
        if f.height.is_some_and(|w| (w - 2.0 / 3.0).abs() < 1e-4) {
            f.height = None;
        }
        tags(&mut f.tags);
    }
    fn kids(c: &mut [OutlineChild]) {
        for k in c {
            match k {
                OutlineChild::Element(e) => elem(e),
                OutlineChild::Group(g) => kids(g),
            }
        }
    }
    fn elem(e: &mut OutlineElement) {
        for l in &mut e.lists {
            // The writer gives every list item a font (ListFont MUST be set).
            if matches!(l.font.as_deref(), Some("Arial" | "Calibri")) {
                l.font = None;
            }
            let units: Vec<u16> = l.format.encode_utf16().collect();
            let pos = units.iter().position(|u| *u == 0xFFFD);
            l.numbered = pos.is_some();
            l.number_style = pos.and_then(|p| units.get(p + 1).copied());
        }
        for c in &mut e.content {
            match c {
                ElementContent::Text(t) => {
                    runs(t);
                    tags(&mut t.tags);
                }
                ElementContent::File(f) => file(f),
                ElementContent::Image(i) => tags(&mut i.tags),
                ElementContent::Table(t) => {
                    for row in &mut t.cells {
                        for cell in row {
                            kids(&mut cell.content);
                        }
                    }
                }
            }
        }
        kids(&mut e.children);
    }
    let mut c = s.clone();
    c.guid.clear();
    c.warnings.clear();
    for p in &mut c.pages {
        p.guid = None;
        p.warnings.clear();
        for o in p.title_outlines.iter_mut() {
            kids(&mut o.children);
        }
        for pc in &mut p.content {
            match pc {
                PageContent::Outline(o) => kids(&mut o.children),
                PageContent::File(f) => file(f),
                PageContent::Image(i) => tags(&mut i.tags),
                _ => {}
            }
        }
    }
    c
}
