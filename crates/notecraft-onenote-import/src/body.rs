//! Outlines, lists, tables, pictures, and files to markdown blocks (docs/onenote-import.md
//! section 5, rows "Outline", "Bullet and number lists", "Tables", "Pictures", "Embedded
//! files").

use notecraft_markdown::markup::align_comment;
use notecraft_markdown::{Align, Block, BlockKind, Cell, ListItem, ListKind, Run, Span, Table};
use notecraft_onenote::tree::{
    CellMerge, EmbeddedFile, Image, ImageFormat, OutlineChild, OutlineElement, Table as OneTable,
};

use crate::ctx::PageCtx;
use crate::links::LinkKind;
use crate::report::Kind;
use crate::text::{blk, Breaks};
use crate::util::{clean_name, clip, px};

/// Deepest nesting followed; deeper content is cut (the reader caps depth too).
const MAX_DEPTH: usize = 48;

/// One piece of an outline before lists are grouped.
pub(crate) enum Item {
    Block(Block, Option<Align>),
    List {
        numbered: bool,
        start: Option<u32>,
        task: Option<bool>,
        blocks: Vec<Block>,
    },
}

/// A picture or file written for the page.
pub(crate) struct Written {
    pub run: Run,
    pub token: String,
    pub file: bool,
}

fn format_ext(f: ImageFormat) -> &'static str {
    match f {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Gif => "gif",
        ImageFormat::Bmp => "bmp",
        ImageFormat::Tiff => "tif",
        ImageFormat::Emf => "emf",
        ImageFormat::Wmf => "wmf",
        ImageFormat::Unknown => "bin",
    }
}

/// `name` with the extension `ext` of a picture format: another image extension is replaced,
/// anything else is kept and the extension added.
fn with_image_ext(name: &str, ext: &str) -> String {
    const IMAGE_EXTS: [&str; 11] = [
        "png", "jpg", "jpeg", "jpe", "gif", "bmp", "dib", "tif", "tiff", "emf", "wmf",
    ];
    match name.rsplit_once('.') {
        Some((stem, e)) if e.eq_ignore_ascii_case(ext) && !stem.is_empty() => name.to_owned(),
        Some((stem, e))
            if !stem.is_empty() && IMAGE_EXTS.iter().any(|k| e.eq_ignore_ascii_case(k)) =>
        {
            format!("{stem}.{ext}")
        }
        _ => format!("{name}.{ext}"),
    }
}

fn paragraph_of(run: Run) -> Block {
    blk(BlockKind::Paragraph { runs: vec![run] })
}

impl PageCtx<'_> {
    /// The items of a list of outline children.
    pub(crate) fn children_items(&mut self, children: &[OutlineChild], depth: usize) -> Vec<Item> {
        let mut items = Vec::new();
        if depth > MAX_DEPTH {
            return items;
        }
        for child in children {
            match child {
                OutlineChild::Element(e) => items.extend(self.element_items(e, depth)),
                OutlineChild::Group(g) => items.extend(self.children_items(g, depth + 1)),
            }
        }
        items
    }

    fn element_items(&mut self, e: &OutlineElement, depth: usize) -> Vec<Item> {
        let list = e.lists.first();
        let in_list = list.is_some();
        let mut blocks: Vec<Block> = Vec::new();
        let mut align = None;
        let mut todo: Option<bool> = None;
        for (index, content) in e.content.iter().enumerate() {
            use notecraft_onenote::tree::ElementContent as C;
            match content {
                C::Text(rt) => {
                    if rt.is_title_text || rt.is_title_date || rt.is_title_time {
                        continue;
                    }
                    if let Some(p) = self.paragraph(rt, in_list, in_list && blocks.is_empty()) {
                        if blocks.is_empty() {
                            align = p.align;
                            todo = p.todo;
                        }
                        blocks.push(p.block);
                    }
                }
                C::Table(t) => {
                    let merges = e
                        .table_merges
                        .iter()
                        .find(|m| m.content_index == index)
                        .map_or(&[][..], |m| m.cells.as_slice());
                    blocks.extend(self.table(t, merges));
                }
                C::Image(img) => blocks.extend(self.image_blocks(img)),
                C::File(f) => blocks.extend(self.file_block(f)),
            }
        }
        if let Some(l) = list {
            if l.numbered && l.number_style.is_some_and(|s| s != 0) {
                self.note(Kind::NumberStyle, "");
            }
        }
        let nested = self.children_items(&e.children, depth + 1);
        let is_item = (in_list || todo.is_some()) && !blocks.is_empty();
        if is_item {
            let mut all = blocks;
            all.extend(self.items_to_blocks(nested).into_iter().map(|(b, _)| b));
            return vec![Item::List {
                numbered: list.is_some_and(|l| l.numbered),
                start: list.and_then(|l| l.restart),
                task: todo,
                blocks: all,
            }];
        }
        let mut out: Vec<Item> = Vec::new();
        let first = blocks.len().min(1);
        for (i, b) in blocks.into_iter().enumerate() {
            out.push(Item::Block(b, if i < first { align } else { None }));
        }
        if !nested.is_empty() && !e.children.is_empty() {
            let has_text = out.iter().any(|i| matches!(i, Item::Block(..)));
            if has_text && nested.iter().any(|i| matches!(i, Item::Block(..))) {
                self.note(Kind::Indent, "");
            }
        }
        out.extend(nested);
        out
    }

    /// Group list items into lists, and join neighboring code and quote paragraphs.
    pub(crate) fn items_to_blocks(&mut self, items: Vec<Item>) -> Vec<(Block, Option<Align>)> {
        let mut out: Vec<(Block, Option<Align>)> = Vec::new();
        let mut open: Option<(bool, Option<u32>, Vec<ListItem>)> = None;
        let close = |open: &mut Option<(bool, Option<u32>, Vec<ListItem>)>,
                     out: &mut Vec<(Block, Option<Align>)>| {
            if let Some((numbered, start, items)) = open.take() {
                let kind = if numbered {
                    ListKind::Ordered(start.unwrap_or(1))
                } else {
                    ListKind::Bullet
                };
                out.push((
                    blk(BlockKind::List {
                        kind,
                        tight: true,
                        items,
                    }),
                    None,
                ));
            }
        };
        for item in items {
            match item {
                Item::Block(b, a) => {
                    close(&mut open, &mut out);
                    push_joined(&mut out, b, a);
                }
                Item::List {
                    numbered,
                    start,
                    task,
                    blocks,
                } => {
                    self.shared.summary.lists_items += 1;
                    let fits = open
                        .as_ref()
                        .is_some_and(|(n, _, _)| *n == numbered && start.is_none());
                    if !fits {
                        close(&mut open, &mut out);
                        open = Some((numbered, start, Vec::new()));
                    }
                    if let Some((_, _, list)) = open.as_mut() {
                        list.push(ListItem {
                            span: Span::default(),
                            task,
                            blocks,
                        });
                    }
                }
            }
        }
        close(&mut open, &mut out);
        out
    }

    /// The markdown blocks of one outline, with alignment comments in front of the
    /// paragraphs they align.
    pub(crate) fn outline_blocks(&mut self, children: &[OutlineChild]) -> Vec<Block> {
        let items = self.children_items(children, 0);
        let mut blocks = Vec::new();
        for (b, align) in self.items_to_blocks(items) {
            if let Some(comment) = align.and_then(align_comment) {
                blocks.push(blk(BlockKind::Html { literal: comment }));
            }
            blocks.push(b);
        }
        crate::native::fold(blocks)
    }

    // ----- tables -----

    fn table(&mut self, t: &OneTable, merges: &[CellMerge]) -> Option<Block> {
        let cols = t.cells.iter().map(Vec::len).max().unwrap_or(0);
        if cols == 0 {
            return None;
        }
        self.shared.summary.tables += 1;
        if !t.tags.is_empty() {
            self.note(Kind::TagOnObject, "table");
        }
        if !t.column_widths.is_empty()
            || !t.borders_visible
            || t.cells.iter().flatten().any(|c| c.shading.is_some())
        {
            self.note(Kind::TableFormat, "");
        }
        // A cell that starts a merge spans 2 or more columns or rows (observed, section 13.8).
        // A markdown table has no merged cells: each stays one cell and its text stays in the
        // first one.
        let merged = merges
            .iter()
            .filter(|m| m.across.is_some_and(|n| n >= 2) || m.down.is_some_and(|n| n >= 2))
            .count();
        if merged > 0 {
            self.shared.summary.tables_merged += merged;
            self.note(Kind::TableMerged, format!("{merged} merged cells"));
        }
        let mut rows = Vec::new();
        for row in &t.cells {
            let mut cells = Vec::new();
            for cell in row {
                let mut runs = Vec::new();
                let mut paragraphs = 0usize;
                self.cell_runs(&cell.content, &mut runs, &mut paragraphs, 0);
                if paragraphs > 1 {
                    self.note(Kind::TableText, "");
                }
                cells.push(Cell {
                    span: Span::default(),
                    runs,
                });
            }
            rows.push(cells);
        }
        // [MS-ONE] gives jcidTableNode (2.2.26) no header row property, and none was found in
        // a OneNote table (S11, observed). A table whose first row is all bold text is read
        // as having a header row: that is how NoteCraft writes a markdown header (the only
        // difference from a body row), and OneNote's own API reports such a table as having
        // a header row (hand check on 662690f, docs/onenote-write.md section 29). Any other
        // table gets the empty header NoteCraft hides.
        let header = match take_bold_header(&mut rows) {
            Some(mut first) => {
                first.resize(
                    cols,
                    Cell {
                        span: Span::default(),
                        runs: Vec::new(),
                    },
                );
                first
            }
            None => vec![
                Cell {
                    span: Span::default(),
                    runs: Vec::new(),
                };
                cols
            ],
        };
        Some(blk(BlockKind::Table(Table {
            align: vec![Align::None; cols],
            header,
            rows,
        })))
    }

    fn cell_runs(
        &mut self,
        children: &[OutlineChild],
        runs: &mut Vec<Run>,
        paragraphs: &mut usize,
        depth: usize,
    ) {
        if depth > MAX_DEPTH {
            return;
        }
        for child in children {
            match child {
                OutlineChild::Group(g) => self.cell_runs(g, runs, paragraphs, depth + 1),
                OutlineChild::Element(e) => {
                    for content in &e.content {
                        use notecraft_onenote::tree::ElementContent as C;
                        let mut part: Vec<Run> = match content {
                            C::Text(rt) => self.text_runs(rt, false, Breaks::Space),
                            C::Image(img) => {
                                let w = self.image_run(img);
                                if let Some(w) = &w {
                                    self.occurrence(&w.token, w.file);
                                }
                                w.map(|w| w.run).into_iter().collect()
                            }
                            C::File(f) => {
                                let w = self.file_run(f);
                                if let Some(w) = &w {
                                    self.occurrence(&w.token, true);
                                }
                                w.map(|w| w.run).into_iter().collect()
                            }
                            C::Table(_) => {
                                self.note(Kind::TableText, "table inside a table");
                                Vec::new()
                            }
                        };
                        if part.iter().all(|r| r.text.trim().is_empty() && !r.image) {
                            continue;
                        }
                        if *paragraphs > 0 {
                            runs.push(Run::plain(" "));
                        }
                        *paragraphs += 1;
                        runs.append(&mut part);
                    }
                    self.cell_runs(&e.children, runs, paragraphs, depth + 1);
                }
            }
        }
    }

    // ----- pictures and files -----

    /// A picture as an image run (or, for a format NoteCraft cannot show, a file link).
    pub(crate) fn image_run(&mut self, img: &Image) -> Option<Written> {
        let Some(data) = img.data.as_ref() else {
            // The file refers to a picture it holds no bytes for: count it and say so.
            self.shared.summary.missing_data += 1;
            let name = img.file_name.as_deref().map(str::trim).unwrap_or_default();
            self.note(
                Kind::NoData,
                format!("picture {}", clip(name, 80)).trim_end(),
            );
            return None;
        };
        self.shared.summary.pictures += 1;
        if !img.tags.is_empty() {
            self.note(Kind::TagOnObject, "picture");
        }
        let shown = matches!(img.format, ImageFormat::Png | ImageFormat::Jpeg);
        let ext = format_ext(img.format);
        let name = match img.file_name.as_deref().and_then(clean_name) {
            Some(n) => n,
            None => format!("picture.{ext}"),
        };
        // The name's extension must say what the bytes are (OneNote names every pasted
        // picture alike whatever its format).
        let name = if img.format == ImageFormat::Unknown {
            name
        } else {
            with_image_ext(&name, ext)
        };
        let token = self.attach(&name, data);
        if shown {
            let alt = img.alt_text.clone().unwrap_or_default();
            let width = px(img.width)
                .filter(|w| *w >= 1.0)
                .map(|w| w.round().clamp(16.0, 4096.0) as u16);
            let run = Run {
                text: alt,
                link: Some(token.clone()),
                image: true,
                image_width: width,
                ..Run::default()
            };
            Some(Written {
                run,
                token,
                file: false,
            })
        } else {
            self.note(Kind::PictureFormat, format!("{ext} picture {name}"));
            let run = Run {
                text: name,
                link: Some(token.clone()),
                ..Run::default()
            };
            Some(Written {
                run,
                token,
                file: true,
            })
        }
    }

    /// A picture as blocks: its paragraph, and a paragraph with its link when it has one.
    pub(crate) fn image_blocks(&mut self, img: &Image) -> Vec<Block> {
        let Some(w) = self.image_run(img) else {
            return Vec::new();
        };
        self.occurrence(&w.token, w.file);
        let mut blocks = vec![paragraph_of(w.run)];
        if let Some(link) = self.picture_link(img) {
            blocks.push(paragraph_of(link));
        }
        blocks
    }

    /// The link of a picture as a run that follows it.
    pub(crate) fn picture_link(&mut self, img: &Image) -> Option<Run> {
        let url = img.hyperlink.as_deref()?.trim();
        if url.is_empty() {
            return None;
        }
        match self.shared.links.classify(url) {
            LinkKind::Page(target) => {
                self.shared.summary.links_rewritten += 1;
                self.note(Kind::LinkMoved, "");
                Some(Run {
                    text: target.clone(),
                    page_link: Some(target),
                    ..Run::default()
                })
            }
            LinkKind::Outside => {
                self.note(Kind::LinkOutside, clip(url, 120));
                self.shared.summary.links_dropped += 1;
                None
            }
            LinkKind::Other | LinkKind::Section => {
                self.note(Kind::LinkMoved, "");
                Some(Run {
                    text: url.to_owned(),
                    link: Some(url.to_owned()),
                    ..Run::default()
                })
            }
        }
    }

    /// A file as a link run named like the file.
    pub(crate) fn file_run(&mut self, f: &EmbeddedFile) -> Option<Written> {
        let source_name = f
            .source_path
            .as_deref()
            .and_then(|p| p.rsplit(['/', '\\']).next())
            .filter(|n| !n.trim().is_empty());
        let mut name = f
            .name
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .or(source_name)
            .unwrap_or("attachment")
            .to_owned();
        let Some(data) = f.data.as_ref() else {
            self.shared.summary.missing_data += 1;
            self.note(Kind::NoData, format!("file {}", clip(&name, 80)));
            return None;
        };
        if let Some(ext) = f.extension.as_deref().map(|e| e.trim_start_matches('.')) {
            if !ext.is_empty() && !name.contains('.') {
                name = format!("{name}.{ext}");
            }
        }
        if !f.tags.is_empty() {
            self.note(Kind::TagOnObject, "file");
        }
        self.shared.summary.files += 1;
        let token = self.attach(&name, data);
        Some(Written {
            run: Run {
                text: name,
                link: Some(token.clone()),
                ..Run::default()
            },
            token,
            file: true,
        })
    }

    pub(crate) fn file_block(&mut self, f: &EmbeddedFile) -> Option<Block> {
        let w = self.file_run(f)?;
        self.occurrence(&w.token, true);
        Some(paragraph_of(w.run))
    }
}

/// Push `b`, joining it to the block before when both are code, or both are quotes.
fn push_joined(out: &mut Vec<(Block, Option<Align>)>, b: Block, a: Option<Align>) {
    if let Some((last, _)) = out.last_mut() {
        match (&mut last.kind, &b.kind) {
            (BlockKind::Code { literal, .. }, BlockKind::Code { literal: more, .. }) => {
                literal.push('\n');
                literal.push_str(more);
                return;
            }
            (BlockKind::Quote { blocks }, BlockKind::Quote { blocks: more }) => {
                blocks.extend(more.iter().cloned());
                return;
            }
            _ => {}
        }
    }
    out.push((b, a));
}

/// The first row of `rows` as a markdown header, taken out of `rows`, when it is a header
/// row: the table has a body row after it, the row has text, and every run with text is
/// bold (pictures and files are not header text). The bold is dropped, since a markdown
/// header is shown bold anyway.
fn take_bold_header(rows: &mut Vec<Vec<Cell>>) -> Option<Vec<Cell>> {
    if rows.len() < 2 {
        return None;
    }
    let first = rows.first()?;
    let texts = || {
        first
            .iter()
            .flat_map(|c| c.runs.iter())
            .filter(|r| !r.text.trim().is_empty() || r.image)
    };
    if texts().next().is_none() || !texts().all(|r| r.bold && !r.image && r.link.is_none()) {
        return None;
    }
    let mut first = rows.remove(0);
    for run in first.iter_mut().flat_map(|c| c.runs.iter_mut()) {
        run.bold = false;
    }
    Some(first)
}
