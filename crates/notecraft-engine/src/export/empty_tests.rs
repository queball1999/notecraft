#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! An empty page exports its title and nothing under it: no blank container takes room or is
//! outlined (docs/markdown.md section 3.3).

use notecraft_markdown::TagSet;

use super::*;

fn laid(text: &str) -> display::Laid {
    let mut faces = fonts::FaceSet::new(&PdfFonts::builtin()).expect("faces");
    let tags = TagSet::default();
    let options = PdfOptions::default();
    let export_pages = std::collections::HashSet::new();
    let env = layout::Env {
        tags: &tags,
        links: None,
        pictures: &NoPictures,
        export_pages: &export_pages,
        options: &options,
        original_budget: std::cell::Cell::new(0),
        full_quality: false,
    };
    let page = PdfPage {
        id: "nb/e.md".to_owned(),
        path: "e.md".to_owned(),
        title: "Empty".to_owned(),
        text: text.to_owned(),
        ..PdfPage::default()
    };
    layout::lay_page(&env, &mut faces, &page)
}

#[test]
fn an_empty_page_lays_out_the_title_only() {
    let empty = laid("");
    let blank = laid("\n\n");
    assert_eq!(empty.items.len(), blank.items.len());
    assert!(empty.owners.is_empty());
    // With body text the page has more to draw.
    assert!(laid("Hello\n").items.len() > empty.items.len());
}
