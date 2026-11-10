//! A generator for test notebooks, shared by the criterion bench (`benches/engine.rs`) and the
//! `perf_open` example. Not shipped: both are built only for `cargo bench` and `cargo test`.

use std::fs;
use std::path::Path;

/// The markdown of page `page` of section `section`: about 2 KiB with headings, paragraphs
/// (with bold, a link, and code), a list, a table, and a code block.
pub fn page_text(section: usize, page: usize) -> String {
    let mut text = format!("# Page {page} of section {section}\n\n");
    for para in 0..6 {
        text.push_str(&format!(
            "Paragraph {para} of the notes: the quick brown fox jumps over the lazy dog, \
             keyword{} and **bold** text with a [link](https://example.com) and `code`.\n\n",
            (section * 50 + page + para) % 97
        ));
    }
    text.push_str("## Tasks\n\n- one\n- two\n- three\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n");
    text.push_str("```\nlet x = 1;\n```\n");
    text
}

/// Write `sections` sections of `pages_per_section` pages under `root`. A failed write is
/// skipped, so a full disk gives a smaller notebook, not a panic.
pub fn build_notebook(root: &Path, sections: usize, pages_per_section: usize) {
    for section in 0..sections {
        let dir = root.join(format!("Section {section:02}"));
        if fs::create_dir_all(&dir).is_err() {
            return;
        }
        for page in 0..pages_per_section {
            let _ = fs::write(
                dir.join(format!("Page {page:03}.md")),
                page_text(section, page),
            );
        }
    }
}
