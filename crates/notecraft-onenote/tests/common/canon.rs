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
            let units: Vec<u16> = l.format.encode_utf16().collect();
            let pos = units.iter().position(|u| *u == 0xFFFD);
            l.numbered = pos.is_some();
            l.number_style = pos.and_then(|p| units.get(p + 1).copied());
        }
        for c in &mut e.content {
            match c {
                ElementContent::Text(t) => runs(t),
                ElementContent::Table(t) => {
                    for row in &mut t.cells {
                        for cell in row {
                            kids(&mut cell.content);
                        }
                    }
                }
                _ => {}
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
            if let PageContent::Outline(o) = pc {
                kids(&mut o.children);
            }
        }
    }
    c
}
