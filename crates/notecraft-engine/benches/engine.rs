//! Engine hot paths against SCRD section 11: a 1,000-page notebook opens to the sidebar in
//! under 500 ms, search over 1,000 pages, and PDF export of a long page.
//! Run with `cargo bench -p notecraft-engine`.
//!
//! The notebook is generated in a temporary folder (20 sections of 50 pages, each page about
//! 2 KiB of markdown with headings, lists, a table, and a code block) and is not shipped.

use std::hint::black_box;

use criterion::{criterion_group, criterion_main, Criterion};
use notecraft_engine::export::{export_pdf, NoPictures, PdfFonts, PdfInput, PdfOptions, PdfPage};
use notecraft_engine::open::open_folder_for_navigation;
use notecraft_engine::search::{
    index_notebook, search, SearchRoot, SearchScope, SearchSort, MAX_RESULTS,
};
use notecraft_engine::Selection;
use notecraft_markdown::TagSet;

mod support;

fn notebook(c: &mut Criterion) {
    let Ok(dir) = tempfile::tempdir() else {
        return;
    };
    let root = dir.path().join("nb");
    support::build_notebook(&root, 20, 50);

    c.bench_function("index_notebook_cold_1000_pages", |b| {
        b.iter(|| black_box(index_notebook(&root, true)))
    });
    let _ = index_notebook(&root, true);
    c.bench_function("index_notebook_unchanged_1000_pages", |b| {
        b.iter(|| black_box(index_notebook(&root, false)))
    });
    // What the app does on start: the tree from the index, with no folder listing.
    c.bench_function("open_folder_for_navigation_1000_pages", |b| {
        b.iter(|| black_box(open_folder_for_navigation(&root)))
    });

    let roots = [SearchRoot {
        id: "nb".to_owned(),
        name: "nb".to_owned(),
        path: root.clone(),
    }];
    let context = Selection::default();
    for (name, query) in [
        ("search_common_word_1000_pages", "keyword5"),
        ("search_phrase_1000_pages", "lazy dog"),
    ] {
        c.bench_function(name, |b| {
            b.iter(|| {
                let found = search(
                    &roots,
                    &context,
                    query,
                    SearchScope::All,
                    SearchSort::default(),
                );
                black_box(found.hits.len().min(MAX_RESULTS))
            })
        });
    }
}

fn pdf(c: &mut Criterion) {
    // A long page: 400 paragraphs, headings, and lists (about 40 sheets of paper).
    let mut text = String::new();
    for n in 0..400 {
        if n % 20 == 0 {
            text.push_str(&format!("# Heading {n}\n\n"));
        }
        text.push_str(&format!(
            "Paragraph {n}: the quick brown fox jumps over the lazy dog again and again so \
             that the line wraps more than once in the column.\n\n- item a\n- item b\n\n"
        ));
    }
    let pages = [PdfPage {
        id: "nb/long.md".to_owned(),
        path: "long.md".to_owned(),
        title: "Long page".to_owned(),
        text,
        ..PdfPage::default()
    }];
    let fonts = PdfFonts::builtin();
    let tags = TagSet::default();
    let options = PdfOptions::default();
    let input = PdfInput {
        pages: &pages,
        tags: &tags,
        links: None,
        pictures: &NoPictures,
        fonts: &fonts,
        options: &options,
        title: "Long page",
    };
    let mut group = c.benchmark_group("pdf");
    group.sample_size(10);
    group.bench_function("export_pdf_long_page", |b| {
        b.iter(|| black_box(export_pdf(&input).map(|out| out.page_count)))
    });
    group.finish();
}

criterion_group!(benches, notebook, pdf);
criterion_main!(benches);
