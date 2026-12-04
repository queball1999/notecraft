//! Golden tests for file attachments, full-resolution pictures, and textured pens in the PDF
//! (parity row EX-02). The PDF is read back with `lopdf`.

use lopdf::{Document, Object};
use notecraft_core::{InkColor, InkPoint, InkTexture, InkTool, Stroke};
use notecraft_markdown::TagSet;

use super::super::*;
use super::{content_of, export, page, squash, Made};

/// A PNG of `w` by `h` pixels, solid color.
fn png_of(w: u32, h: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(w, h, image::Rgba([10, 120, 200, 255]));
    let mut bytes = Vec::new();
    image
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .expect("png");
    bytes
}

/// Sources for the tests: a decoded copy of 4 by 2 pixels for any picture, the original PNG of
/// "big.png" at 3000 by 4, and some attachments.
struct Sources {
    attachments: Vec<(String, Vec<u8>)>,
}

impl PictureSource for Sources {
    fn picture(
        &self,
        _page_id: &str,
        link: &str,
    ) -> Result<notecraft_canvas::picture::Picture, String> {
        let (width, height) = if link == "big.png" {
            (3000, 4)
        } else {
            (40, 20)
        };
        Ok(notecraft_canvas::picture::Picture {
            width,
            height,
            texture_width: 4,
            texture_height: 2,
            rgba: [[200u8, 30, 30, 255]; 8].concat(),
        })
    }

    fn original(&self, _page_id: &str, link: &str) -> Result<Vec<u8>, String> {
        match link {
            "big.png" => Ok(png_of(3000, 4)),
            _ => Err("no original".to_owned()),
        }
    }

    fn file(&self, _page_id: &str, link: &str) -> Result<Vec<u8>, String> {
        self.attachments
            .iter()
            .find(|(l, _)| l == link)
            .map(|(_, bytes)| bytes.clone())
            .ok_or_else(|| "the file is missing".to_owned())
    }
}

fn export_from(pages: &[PdfPage], source: &dyn PictureSource) -> Made {
    let fonts = PdfFonts::builtin();
    let tags = TagSet::default();
    let options = PdfOptions::default();
    let input = PdfInput {
        pages,
        tags: &tags,
        links: None,
        pictures: source,
        fonts: &fonts,
        options: &options,
        title: "Sources",
    };
    let out = export_pdf(&input).expect("export");
    let doc = Document::load_mem(&out.bytes).expect("a valid pdf");
    Made { out, doc }
}

/// Follow a reference to the object it names.
fn deref<'a>(doc: &'a Document, object: &'a Object) -> &'a Object {
    match object {
        Object::Reference(id) => doc.get_object(*id).unwrap_or(object),
        other => other,
    }
}

/// The embedded files of a PDF (name and content), read from the catalog's name tree.
fn embedded_files(doc: &Document) -> Vec<(String, Vec<u8>)> {
    let Ok(catalog) = doc.catalog() else {
        return Vec::new();
    };
    let Some(names) = catalog
        .get(b"Names")
        .ok()
        .and_then(|o| deref(doc, o).as_dict().ok())
    else {
        return Vec::new();
    };
    let Some(tree) = names
        .get(b"EmbeddedFiles")
        .ok()
        .and_then(|o| deref(doc, o).as_dict().ok())
    else {
        return Vec::new();
    };
    let Some(pairs) = tree.get(b"Names").ok().and_then(|o| o.as_array().ok()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for pair in pairs.chunks(2) {
        let (Some(Object::String(name, _)), Some(spec)) = (pair.first(), pair.get(1)) else {
            continue;
        };
        let Some(spec) = deref(doc, spec).as_dict().ok() else {
            continue;
        };
        let stream = spec
            .get(b"EF")
            .ok()
            .and_then(|o| deref(doc, o).as_dict().ok())
            .and_then(|ef| ef.get(b"F").ok())
            .and_then(|o| deref(doc, o).as_stream().ok());
        if let Some(stream) = stream {
            let content = stream
                .decompressed_content()
                .unwrap_or_else(|_| stream.content.clone());
            out.push((String::from_utf8_lossy(name).into_owned(), content));
        }
    }
    out
}

fn files(pairs: &[(&str, Vec<u8>)]) -> Vec<(String, Vec<u8>)> {
    pairs
        .iter()
        .map(|(link, bytes)| ((*link).to_owned(), bytes.clone()))
        .collect()
}

#[test]
fn file_attachments_are_embedded_in_the_pdf_and_still_drawn_as_icon_and_name() {
    let source = Sources {
        attachments: files(&[
            ("attachments/budget.xlsx", b"spreadsheet bytes".to_vec()),
            ("attachments/notes.txt", b"plain notes".to_vec()),
            ("other/notes.txt", b"same name, other file".to_vec()),
            ("attachments/huge.bin", vec![1u8; MAX_ATTACHMENT_BYTES + 1]),
        ]),
    };
    let text = "[budget.xlsx](attachments/budget.xlsx)\n\n[notes.txt](attachments/notes.txt)\n\n[notes.txt](other/notes.txt)\n\n[huge.bin](attachments/huge.bin)\n\n[gone.doc](attachments/gone.doc)\n\n[budget again](attachments/budget.xlsx)\n";
    let made = export_from(&[page("nb/f.md", "Files", text)], &source);
    assert_eq!(made.out.files_embedded, 3);
    assert_eq!(made.out.files_left_out, 2, "the huge and the missing file");
    let mut found = embedded_files(&made.doc);
    found.sort();
    let names: Vec<&str> = found.iter().map(|(n, _)| n.as_str()).collect();
    // The same link twice is one file; the same name twice is made unique.
    assert_eq!(names, ["budget.xlsx", "notes (2).txt", "notes.txt"]);
    let content = |name: &str| {
        found
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, c)| c.clone())
    };
    assert_eq!(content("budget.xlsx"), Some(b"spreadsheet bytes".to_vec()));
    assert_eq!(content("notes.txt"), Some(b"plain notes".to_vec()));
    assert_eq!(
        content("notes (2).txt"),
        Some(b"same name, other file".to_vec())
    );
    // Where each file sits is still an icon and its name.
    let text = squash(&made.all_text());
    for name in ["budget.xlsx", "huge.bin", "gone.doc"] {
        assert!(text.contains(name), "{name} in {text}");
    }
}

#[test]
fn the_total_size_of_embedded_attachments_is_bounded() {
    let big = vec![9u8; MAX_ATTACHMENT_BYTES];
    let attachments: Vec<(String, Vec<u8>)> = (0..6)
        .map(|i| (format!("attachments/f{i}.bin"), big.clone()))
        .collect();
    let text: String = (0..6)
        .map(|i| format!("[f{i}.bin](attachments/f{i}.bin)\n\n"))
        .collect();
    let made = export_from(&[page("nb/t.md", "Total", &text)], &Sources { attachments });
    // 16 MiB each against a 64 MiB total: four fit, two are left out.
    assert_eq!(made.out.files_embedded, 4);
    assert_eq!(made.out.files_left_out, 2);
    assert!(embedded_files(&made.doc).len() == 4);
}

#[test]
fn kerned_and_ligated_words_stay_selectable_text() {
    // "office", "affair", and "fifty" use ligatures in the built-in font; "AVATAR" is kerned.
    // Text extraction goes through the ToUnicode map, so a ligature glyph reads back as its
    // letters.
    let made = export(&[page(
        "nb/k.md",
        "Kerning",
        "The office affair, fifty AVATAR waves.\n",
    )]);
    let text = squash(&made.all_text());
    assert!(
        text.contains("The office affair, fifty AVATAR waves."),
        "{text}"
    );
}

#[test]
fn pdfs_without_attachments_have_no_embedded_files() {
    let made = export(&[page("nb/n.md", "N", "No files.\n")]);
    assert_eq!(made.out.files_embedded, 0);
    assert_eq!(made.out.files_left_out, 0);
    assert!(embedded_files(&made.doc).is_empty());
}

/// The width and height of every image object of the PDF.
fn image_sizes(doc: &Document) -> Vec<(i64, i64)> {
    doc.objects
        .values()
        .filter_map(|o| match o {
            Object::Stream(s)
                if s.dict
                    .get(b"Subtype")
                    .and_then(Object::as_name)
                    .is_ok_and(|n| n == b"Image") =>
            {
                Some((
                    s.dict.get(b"Width").and_then(Object::as_i64).unwrap_or(0),
                    s.dict.get(b"Height").and_then(Object::as_i64).unwrap_or(0),
                ))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn pictures_use_the_original_file_at_full_resolution() {
    let source = Sources {
        attachments: Vec::new(),
    };
    let made = export_from(
        &[page(
            "nb/p.md",
            "Pics",
            "![wide](big.png)\n\n![small](small.png)\n",
        )],
        &source,
    );
    let sizes = image_sizes(&made.doc);
    // The wide picture is its 3000 by 4 file, not the 4 by 2 decoded copy; the other has no
    // original and keeps the decoded copy.
    assert!(sizes.contains(&(3000, 4)), "{sizes:?}");
    assert!(sizes.contains(&(4, 2)), "{sizes:?}");
}

#[test]
fn pictures_over_the_originals_cap_keep_the_decoded_copy() {
    struct Hog;
    impl PictureSource for Hog {
        fn picture(
            &self,
            page_id: &str,
            link: &str,
        ) -> Result<notecraft_canvas::picture::Picture, String> {
            Sources {
                attachments: Vec::new(),
            }
            .picture(page_id, link)
        }

        fn original(&self, _page_id: &str, _link: &str) -> Result<Vec<u8>, String> {
            // A PNG followed by padding past the per-picture cap.
            let mut bytes = png_of(3000, 4);
            bytes.resize(MAX_ORIGINAL_BYTES + 1, 0);
            Ok(bytes)
        }
    }
    let made = export_from(&[page("nb/p.md", "Pics", "![wide](big.png)\n")], &Hog);
    let sizes = image_sizes(&made.doc);
    assert!(!sizes.contains(&(3000, 4)), "{sizes:?}");
    assert!(sizes.contains(&(4, 2)), "{sizes:?}");
}

#[test]
fn a_file_that_is_not_a_picture_never_replaces_the_decoded_copy() {
    struct Text;
    impl PictureSource for Text {
        fn picture(
            &self,
            page_id: &str,
            link: &str,
        ) -> Result<notecraft_canvas::picture::Picture, String> {
            Sources {
                attachments: Vec::new(),
            }
            .picture(page_id, link)
        }

        fn original(&self, _page_id: &str, _link: &str) -> Result<Vec<u8>, String> {
            // An SVG file: the decoded copy is the drawn picture, so the bytes are not used.
            Ok(b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>".to_vec())
        }
    }
    let made = export_from(&[page("nb/p.md", "Pics", "![v](vector.svg)\n")], &Text);
    assert!(image_sizes(&made.doc).contains(&(4, 2)));
}

/// How many clip paths a content stream sets: the tile band, plus one per textured stroke.
fn clips(content: &str) -> usize {
    content.matches("W\nn").count()
}

fn textured(id: &str, texture: InkTexture, color: [u8; 4]) -> Stroke {
    Stroke {
        id: id.into(),
        tool: InkTool::Pen,
        color: InkColor(color),
        width: 10.0,
        texture,
        points: vec![
            InkPoint::new(60.0, 200.0, 1.0),
            InkPoint::new(160.0, 230.0, 1.0),
            InkPoint::new(260.0, 200.0, 1.0),
        ],
    }
}

#[test]
fn textured_pens_are_drawn_with_their_texture_not_a_plain_stroke() {
    for texture in [
        InkTexture::Rainbow,
        InkTexture::Galaxy,
        InkTexture::Lava,
        InkTexture::Ocean,
        InkTexture::Gold,
        InkTexture::Pencil,
    ] {
        let mut p = page("nb/ink.md", "Ink", "Text.\n");
        p.strokes = vec![textured("t", texture, [20, 40, 200, 255])];
        let made = export(&[p]);
        let content = content_of(&made, 1);
        // The picture is clipped to the stroke shape (W n), then painted.
        assert!(clips(&content) >= 2, "{texture:?}: no clip in {content}");
        let sizes = image_sizes(&made.doc);
        assert!(
            sizes.iter().any(|(w, h)| *w >= 200 && *h >= 40),
            "{texture:?}: {sizes:?}"
        );
    }
    // A plain pen stays a vector fill with no picture.
    let mut plain = page("nb/plain.md", "Ink", "Text.\n");
    plain.strokes = vec![textured("t", InkTexture::Plain, [20, 40, 200, 255])];
    let made = export(&[plain]);
    assert!(image_sizes(&made.doc).is_empty());
    assert_eq!(clips(&content_of(&made, 1)), 1, "only the tile clip");
}

#[test]
fn a_textured_stroke_that_straddles_a_cut_appears_on_both_pages() {
    let mut p = page("nb/long.md", "Long", &"A line of text.\n\n".repeat(120));
    p.strokes = vec![Stroke {
        points: vec![
            InkPoint::new(60.0, 100.0, 1.0),
            InkPoint::new(80.0, 3000.0, 1.0),
        ],
        ..textured("t", InkTexture::Ocean, [0, 0, 0, 255])
    }];
    let made = export(&[p]);
    assert!(made.out.page_count >= 2);
    for n in 1..=2 {
        assert!(clips(&content_of(&made, n)) >= 2, "page {n}");
    }
}
