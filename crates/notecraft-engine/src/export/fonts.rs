//! Fonts for the PDF export (docs/printing.md section 4: text is written as real text with
//! embedded font subsets).
//!
//! The caller passes the fonts in as bytes ([`PdfFonts`]): the OS UI font and its bold face on
//! the desktop ([`PdfFonts::system`], native builds only), or just the fonts egui ships
//! ([`PdfFonts::builtin`], Ubuntu-Light and Hack). A style with no face of its own (bold or
//! italic text with only a regular font) is drawn with a synthetic bold (a thin stroke) or
//! italic (a shear), so text stays real text. Characters the chosen font lacks fall to the
//! next font in the list.
//!
//! Latin, Greek, and Cyrillic words are shaped with `rustybuzz` (a pure Rust port of HarfBuzz),
//! so the font's kerning and ligatures (the `kern`, `liga`, and `clig` features) apply: see
//! [`FaceSet::shape`]. Every other character maps to one glyph through the font's `cmap` and
//! advances by the glyph's advance width; complex scripts (Arabic, Indic, and so on) are not
//! shaped. Code (the monospace face) is never shaped, so columns stay aligned.

use std::collections::HashMap;
use std::sync::Arc;

use skrifa::instance::{LocationRef, Size};
use skrifa::{FontRef, GlyphId, MetadataProvider};

/// Largest font file accepted, in bytes.
pub const MAX_FONT_BYTES: usize = 40 * 1024 * 1024;

/// Weight asked of a variable font for bold text.
const BOLD_WEIGHT: f32 = 700.0;

/// One font file, or one face of a collection, and optionally a weight for a variable font.
#[derive(Clone)]
pub struct FontSource {
    pub bytes: Arc<Vec<u8>>,
    /// The face inside a collection (0 for a plain font file).
    pub index: u32,
    /// The value of the `wght` axis when the font is variable.
    pub weight: Option<f32>,
}

impl std::fmt::Debug for FontSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FontSource")
            .field("bytes", &self.bytes.len())
            .field("index", &self.index)
            .field("weight", &self.weight)
            .finish()
    }
}

impl FontSource {
    /// A font from file bytes, or `None` when they are not a usable font (too big, or no
    /// glyph for `a`).
    pub fn new(bytes: Vec<u8>) -> Option<Self> {
        Self::from_arc(Arc::new(bytes), 0)
    }

    fn from_arc(bytes: Arc<Vec<u8>>, index: u32) -> Option<Self> {
        if bytes.len() > MAX_FONT_BYTES {
            return None;
        }
        let font = FontRef::from_index(&bytes, index).ok()?;
        font.charmap().map('a')?;
        Some(Self {
            bytes,
            index,
            weight: None,
        })
    }

    /// The same font at `weight` on its `wght` axis; `None` when it has no such axis or the
    /// axis stops short of semi-bold.
    pub fn variable_bold(&self) -> Option<Self> {
        let font = FontRef::from_index(&self.bytes, self.index).ok()?;
        let axis = font
            .axes()
            .iter()
            .find(|a| a.tag().to_be_bytes() == *b"wght")?;
        let weight = BOLD_WEIGHT.clamp(axis.min_value(), axis.max_value());
        (weight >= 600.0).then(|| Self {
            weight: Some(weight),
            ..self.clone()
        })
    }
}

/// The fonts an export draws with. `regular` is required; a missing bold, italic, or mono
/// face is made from the regular one (synthetic bold and italic) or the built-in Hack.
#[derive(Clone, Debug)]
pub struct PdfFonts {
    pub regular: FontSource,
    pub bold: Option<FontSource>,
    pub italic: Option<FontSource>,
    pub bold_italic: Option<FontSource>,
    pub mono: Option<FontSource>,
    /// Tried in order for a character none of the above has.
    pub fallbacks: Vec<FontSource>,
}

impl PdfFonts {
    /// The fonts egui ships: Ubuntu-Light for text and Hack for code. Always available.
    pub fn builtin() -> Self {
        let regular = FontSource::new(epaint_default_fonts::UBUNTU_LIGHT.to_vec());
        let mono = FontSource::new(epaint_default_fonts::HACK_REGULAR.to_vec());
        let emoji = FontSource::new(epaint_default_fonts::NOTO_EMOJI_REGULAR.to_vec());
        // The bundled fonts always parse; if one did not, text would have no glyphs and the
        // export reports it (see `PdfError::NoFont`).
        Self {
            regular: regular.unwrap_or_else(empty_source),
            bold: None,
            italic: None,
            bold_italic: None,
            mono,
            fallbacks: emoji.into_iter().collect(),
        }
    }

    /// `font` as the regular face, then the fonts egui ships as fallbacks and for code.
    pub fn with_regular(font: FontSource) -> Self {
        let builtin = Self::builtin();
        let mut fallbacks = vec![builtin.regular];
        fallbacks.extend(builtin.fallbacks);
        Self {
            regular: font,
            bold: None,
            italic: None,
            bold_italic: None,
            mono: builtin.mono,
            fallbacks,
        }
    }

    /// The OS UI font (and its bold face, when one is found) with the built-in fonts behind
    /// it. Never fails: with no OS font (and always in a browser build) it is
    /// [`PdfFonts::builtin`].
    pub fn system() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            system::load()
        }
        #[cfg(target_arch = "wasm32")]
        {
            Self::builtin()
        }
    }
}

/// A source that holds no font. It never maps a character, so every glyph is missing; only
/// reachable if the bundled font did not parse.
fn empty_source() -> FontSource {
    FontSource {
        bytes: Arc::new(Vec::new()),
        index: 0,
        weight: None,
    }
}

/// How a run of text is styled for choosing a face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub mono: bool,
}

/// A glyph chosen for a character.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    /// Which face of the [`FaceSet`].
    pub face: usize,
    pub id: u32,
    /// Advance width in em (1.0 is the font size).
    pub advance: f32,
    /// The face is not bold: draw with a thin stroke.
    pub synth_bold: bool,
    /// The face is not italic: draw sheared.
    pub synth_italic: bool,
}

/// One loaded face with its metrics.
pub struct Face {
    bytes: Arc<Vec<u8>>,
    index: u32,
    location: skrifa::instance::Location,
    upem: f32,
    /// Distance from the baseline to the top, in em.
    pub ascent: f32,
    /// Distance from the baseline to the bottom, in em (positive).
    pub descent: f32,
    pub line_gap: f32,
    pub krilla: krilla::text::Font,
    cache: HashMap<char, Option<(u32, f32)>>,
    weight: Option<f32>,
}

impl Face {
    fn new(source: &FontSource) -> Option<Self> {
        let font = FontRef::from_index(&source.bytes, source.index).ok()?;
        let location = match source.weight {
            Some(weight) => font.axes().location([("wght", weight)]),
            None => skrifa::instance::Location::default(),
        };
        let metrics = font.metrics(Size::unscaled(), LocationRef::from(&location));
        let upem = f32::from(metrics.units_per_em.max(1));
        let data = krilla::Data::from(Arc::clone(&source.bytes));
        let krilla = match source.weight {
            Some(weight) => krilla::text::Font::new_variable(
                data,
                source.index,
                &[(krilla::text::Tag::new(b"wght"), weight)],
            )?,
            None => krilla::text::Font::new(data, source.index)?,
        };
        Some(Self {
            bytes: Arc::clone(&source.bytes),
            index: source.index,
            location,
            upem,
            ascent: metrics.ascent / upem,
            descent: -metrics.descent / upem,
            line_gap: metrics.leading.max(0.0) / upem,
            krilla,
            cache: HashMap::new(),
            weight: source.weight,
        })
    }

    /// Shape `text` (left to right, one script) with the font's own features. Each result is a
    /// glyph id, its advance in em with kerning applied, and the byte offset in `text` of the
    /// first character it stands for. `None` when the face cannot be shaped.
    fn shape_text(&self, text: &str) -> Option<Vec<RawGlyph>> {
        let mut face = rustybuzz::Face::from_slice(&self.bytes, self.index)?;
        if let Some(weight) = self.weight {
            face.set_variation(rustybuzz::ttf_parser::Tag::from_bytes(b"wght"), weight);
        }
        let mut buffer = rustybuzz::UnicodeBuffer::new();
        buffer.push_str(text);
        buffer.set_direction(rustybuzz::Direction::LeftToRight);
        let shaped = rustybuzz::shape(&face, &[], buffer);
        let upem = face.units_per_em().max(1) as f32;
        Some(
            shaped
                .glyph_infos()
                .iter()
                .zip(shaped.glyph_positions())
                .map(|(info, pos)| {
                    (
                        info.glyph_id,
                        pos.x_advance as f32 / upem,
                        info.cluster as usize,
                    )
                })
                .collect(),
        )
    }

    /// The glyph id and advance (in em) for `c`, or `None` when the face has no glyph.
    fn glyph(&mut self, c: char) -> Option<(u32, f32)> {
        if let Some(found) = self.cache.get(&c) {
            return *found;
        }
        let found = self.lookup(c);
        if self.cache.len() < 20_000 {
            self.cache.insert(c, found);
        }
        found
    }

    fn lookup(&self, c: char) -> Option<(u32, f32)> {
        let font = FontRef::from_index(&self.bytes, self.index).ok()?;
        let gid: GlyphId = font.charmap().map(c)?;
        if gid.to_u32() == 0 {
            return None;
        }
        let metrics = font.glyph_metrics(Size::unscaled(), LocationRef::from(&self.location));
        let advance = metrics.advance_width(gid).unwrap_or(self.upem * 0.5);
        Some((gid.to_u32(), advance / self.upem))
    }
}

/// One glyph of a shaped word and the characters it stands for.
#[derive(Clone, Debug, PartialEq)]
pub struct Shaped {
    pub glyph: Glyph,
    /// The characters of the word this glyph draws, as a range of character indexes: one for a
    /// plain glyph, two or more for a ligature.
    pub chars: std::ops::Range<usize>,
}

/// Whether `c` belongs to a script the shaper handles here (Latin, Greek, Cyrillic, their
/// extensions, and general punctuation): left to right, no reordering or joining.
fn is_simple_script(c: char) -> bool {
    c < '\u{0590}'
        || ('\u{1E00}'..='\u{1FFF}').contains(&c)
        || ('\u{2000}'..='\u{214F}').contains(&c)
}

/// A shaped glyph: id, advance in em, and the byte offset in the text of its first character.
type RawGlyph = (u32, f32, usize);

/// Most shaped words kept.
const SHAPE_CACHE_MAX: usize = 50_000;

/// The face for a style, and whether bold or italic has to be faked on it.
#[derive(Clone, Copy)]
struct Pick {
    face: usize,
    synth_bold: bool,
    synth_italic: bool,
}

/// The loaded faces, which one serves each style, and the fallback chain.
pub struct FaceSet {
    faces: Vec<Face>,
    regular: Pick,
    bold: Pick,
    italic: Pick,
    bold_italic: Pick,
    mono: Pick,
    mono_bold: Pick,
    fallbacks: Vec<usize>,
    /// Shaped words by face and text: glyph id, advance in em, first character index.
    shaped: HashMap<(usize, String), Option<Vec<RawGlyph>>>,
}

impl FaceSet {
    /// Load the fonts. `None` when the regular font cannot be used.
    pub fn new(fonts: &PdfFonts) -> Option<Self> {
        let mut faces: Vec<Face> = Vec::new();
        let mut add = |source: &FontSource| -> Option<usize> {
            faces.push(Face::new(source)?);
            Some(faces.len() - 1)
        };
        let regular = add(&fonts.regular)?;
        let bold_source = fonts.bold.clone().or_else(|| fonts.regular.variable_bold());
        let bold = bold_source.as_ref().and_then(&mut add);
        let italic = fonts.italic.as_ref().and_then(&mut add);
        let bold_italic = fonts.bold_italic.as_ref().and_then(&mut add);
        let mono = fonts.mono.as_ref().and_then(&mut add);
        let fallbacks: Vec<usize> = fonts.fallbacks.iter().filter_map(&mut add).collect();
        let plain = |face: usize| Pick {
            face,
            synth_bold: false,
            synth_italic: false,
        };
        let regular_pick = plain(regular);
        let bold_pick = bold.map_or(
            Pick {
                face: regular,
                synth_bold: true,
                synth_italic: false,
            },
            plain,
        );
        let italic_pick = italic.map_or(
            Pick {
                face: regular,
                synth_bold: false,
                synth_italic: true,
            },
            plain,
        );
        let bold_italic_pick = match bold_italic {
            Some(face) => plain(face),
            None => Pick {
                face: bold_pick.face,
                synth_bold: bold_pick.synth_bold,
                synth_italic: true,
            },
        };
        let mono_pick = plain(mono.unwrap_or(regular));
        let mono_bold_pick = Pick {
            synth_bold: true,
            ..mono_pick
        };
        Some(Self {
            faces,
            regular: regular_pick,
            bold: bold_pick,
            italic: italic_pick,
            bold_italic: bold_italic_pick,
            mono: mono_pick,
            mono_bold: mono_bold_pick,
            fallbacks,
            shaped: HashMap::new(),
        })
    }

    fn pick(&self, style: Style) -> Pick {
        match (style.mono, style.bold, style.italic) {
            (true, true, _) => self.mono_bold,
            (true, false, _) => self.mono,
            (false, true, true) => self.bold_italic,
            (false, true, false) => self.bold,
            (false, false, true) => self.italic,
            (false, false, false) => self.regular,
        }
    }

    /// The glyph for `c` in the face for `style`, else in the regular face and the
    /// fallbacks, else a blank gap. Never fails. `synth_bold` and `synth_italic` say whether
    /// the glyph's face stands in for a bold or italic one.
    pub fn glyph(&mut self, c: char, style: Style) -> Glyph {
        let pick = self.pick(style);
        let mut order = vec![pick.face, self.regular.face];
        order.extend(self.fallbacks.iter().copied());
        for face in order {
            if let Some(f) = self.faces.get_mut(face) {
                if let Some((id, advance)) = f.glyph(c) {
                    // A fallback face is never bold or italic of its own, so it is faked.
                    let own = face == pick.face;
                    return Glyph {
                        face,
                        id,
                        advance,
                        synth_bold: if own { pick.synth_bold } else { style.bold },
                        synth_italic: if own { pick.synth_italic } else { style.italic },
                    };
                }
            }
        }
        // No face has it. Keep the character as a blank gap.
        Glyph {
            face: pick.face,
            id: 0,
            advance: 0.5,
            synth_bold: false,
            synth_italic: false,
        }
    }

    /// The glyphs for the characters of one word in the face for `style`, with the font's
    /// kerning and ligatures applied (Latin, Greek, and Cyrillic text in a face that has the
    /// glyphs; code is never shaped). Anything the shaper cannot handle falls back to one glyph
    /// per character (the same as [`FaceSet::glyph`]), so the result always covers every
    /// character exactly once and in order.
    pub fn shape(&mut self, word: &[char], style: Style) -> Vec<Shaped> {
        let glyphs: Vec<Glyph> = word.iter().map(|c| self.glyph(*c, style)).collect();
        let plain = |range: std::ops::Range<usize>, glyphs: &[Glyph]| -> Vec<Shaped> {
            range
                .filter_map(|i| {
                    glyphs.get(i).map(|g| Shaped {
                        glyph: *g,
                        chars: i..i + 1,
                    })
                })
                .collect()
        };
        if style.mono {
            return plain(0..word.len(), &glyphs);
        }
        let mut out = Vec::with_capacity(word.len());
        let mut start = 0;
        while start < word.len() {
            let Some(first) = glyphs.get(start).copied() else {
                break;
            };
            let simple = |i: usize| {
                word.get(i).is_some_and(|c| is_simple_script(*c))
                    && glyphs.get(i).is_some_and(|g| {
                        g.face == first.face
                            && g.synth_bold == first.synth_bold
                            && g.synth_italic == first.synth_italic
                            && g.id != 0
                    })
            };
            if !simple(start) {
                out.extend(plain(start..start + 1, &glyphs));
                start += 1;
                continue;
            }
            let mut end = start + 1;
            while end < word.len() && simple(end) {
                end += 1;
            }
            let text: String = word.get(start..end).unwrap_or_default().iter().collect();
            match self.shape_group(first.face, &text, end - start) {
                Some(shaped) => {
                    for (id, advance, from, to) in shaped {
                        out.push(Shaped {
                            glyph: Glyph {
                                id,
                                advance,
                                ..first
                            },
                            chars: start + from..start + to,
                        });
                    }
                }
                None => out.extend(plain(start..end, &glyphs)),
            }
            start = end;
        }
        out
    }

    /// Shape `text` (`count` characters) in `face`: `(glyph id, advance, first char, end char)`
    /// for each glyph. `None` unless every glyph covers its own run of characters, in order,
    /// with no missing glyph; the caller then uses one glyph per character.
    fn shape_group(
        &mut self,
        face: usize,
        text: &str,
        count: usize,
    ) -> Option<Vec<(u32, f32, usize, usize)>> {
        let key = (face, text.to_owned());
        if !self.shaped.contains_key(&key) {
            let result = self.faces.get(face).and_then(|f| f.shape_text(text));
            if self.shaped.len() < SHAPE_CACHE_MAX {
                self.shaped.insert(key.clone(), result);
            } else {
                return Self::cluster_runs(result?, text, count);
            }
        }
        let result = self.shaped.get(&key)?.clone()?;
        Self::cluster_runs(result, text, count)
    }

    /// Turn byte offsets into character indexes and check the glyphs are in order.
    fn cluster_runs(
        raw: Vec<RawGlyph>,
        text: &str,
        count: usize,
    ) -> Option<Vec<(u32, f32, usize, usize)>> {
        let char_at: HashMap<usize, usize> = text
            .char_indices()
            .enumerate()
            .map(|(i, (byte, _))| (byte, i))
            .collect();
        let mut starts = Vec::with_capacity(raw.len());
        for (id, _, cluster) in &raw {
            if *id == 0 {
                return None;
            }
            starts.push(*char_at.get(cluster)?);
        }
        // Strictly increasing, from the first character: one run of characters per glyph.
        if starts.first() != Some(&0) || starts.windows(2).any(|w| matches!(w, [a, b] if a >= b)) {
            return None;
        }
        Some(
            raw.iter()
                .zip(&starts)
                .enumerate()
                .map(|(k, ((id, advance, _), from))| {
                    let to = starts.get(k + 1).copied().unwrap_or(count);
                    (*id, *advance, *from, to)
                })
                .collect(),
        )
    }

    /// The face a glyph came from.
    pub fn face(&self, index: usize) -> Option<&Face> {
        self.faces.get(index)
    }

    /// Height of a line of text at one em, from the face for `style`.
    pub fn line_height_em(&self, style: Style) -> f32 {
        self.faces
            .get(self.pick(style).face)
            .map_or(1.2, |f| (f.ascent + f.descent + f.line_gap).max(1.1))
    }

    /// Distance from the top of the line box to the baseline, in em, when the line box is
    /// [`FaceSet::line_height_em`] tall.
    pub fn baseline_em(&self, style: Style) -> f32 {
        self.faces.get(self.pick(style).face).map_or(0.9, |f| {
            let total = (f.ascent + f.descent + f.line_gap).max(1.1);
            let extra = total - (f.ascent + f.descent);
            f.ascent + extra / 2.0
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod system {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use super::{FontSource, PdfFonts, MAX_FONT_BYTES};

    fn read(path: &Path) -> Option<Arc<Vec<u8>>> {
        let len = std::fs::metadata(path).ok()?.len();
        if len == 0 || len > MAX_FONT_BYTES as u64 {
            return None;
        }
        std::fs::read(path).ok().map(Arc::new)
    }

    fn source(path: &Path) -> Option<FontSource> {
        FontSource::from_arc(read(path)?, 0)
    }

    pub(super) fn load() -> PdfFonts {
        let regular = regular_candidates().iter().find_map(|p| source(p));
        let Some(regular) = regular else {
            return PdfFonts::builtin();
        };
        let mut fonts = PdfFonts::with_regular(regular.clone());
        fonts.bold = regular.variable_bold().or_else(|| {
            bold_candidates()
                .iter()
                .find_map(|p| source(p))
                .filter(is_bold)
        });
        fonts
    }

    /// A static face counts as bold when its OS/2 weight is 600 or more.
    fn is_bold(font: &FontSource) -> bool {
        use skrifa::MetadataProvider;
        skrifa::FontRef::from_index(&font.bytes, font.index)
            .is_ok_and(|f| f.attributes().weight.value() >= 600.0)
    }

    #[cfg(windows)]
    fn fonts_dir() -> PathBuf {
        std::env::var_os("WINDIR")
            .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
            .join("Fonts")
    }

    #[cfg(windows)]
    fn regular_candidates() -> Vec<PathBuf> {
        vec![fonts_dir().join("segoeui.ttf")]
    }

    #[cfg(windows)]
    fn bold_candidates() -> Vec<PathBuf> {
        vec![fonts_dir().join("segoeuib.ttf")]
    }

    #[cfg(target_os = "macos")]
    fn regular_candidates() -> Vec<PathBuf> {
        vec![
            PathBuf::from("/System/Library/Fonts/SFNS.ttf"),
            PathBuf::from("/System/Library/Fonts/Helvetica.ttc"),
        ]
    }

    #[cfg(target_os = "macos")]
    fn bold_candidates() -> Vec<PathBuf> {
        vec![PathBuf::from("/System/Library/Fonts/Helvetica.ttc")]
    }

    /// fontconfig names the file behind the desktop's sans-serif font.
    #[cfg(all(unix, not(target_os = "macos")))]
    fn fc_match_file(pattern: &str) -> Option<PathBuf> {
        std::process::Command::new("fc-match")
            .args(["--format=%{file}", pattern])
            .output()
            .ok()
            .filter(|out| out.status.success())
            .and_then(|out| String::from_utf8(out.stdout).ok())
            .map(|file| file.trim().to_owned())
            .filter(|file| !file.is_empty() && file.len() < 4096)
            .map(PathBuf::from)
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    fn regular_candidates() -> Vec<PathBuf> {
        fc_match_file("sans-serif").into_iter().collect()
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    fn bold_candidates() -> Vec<PathBuf> {
        fc_match_file("sans-serif:bold").into_iter().collect()
    }

    #[cfg(not(any(windows, unix)))]
    fn regular_candidates() -> Vec<PathBuf> {
        Vec::new()
    }

    #[cfg(not(any(windows, unix)))]
    fn bold_candidates() -> Vec<PathBuf> {
        Vec::new()
    }
}
