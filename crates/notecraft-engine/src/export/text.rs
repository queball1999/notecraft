//! Flow text for the PDF: inline runs become words, words are wrapped greedily to a width, and
//! each line becomes text runs with their backgrounds, underlines, and link rectangles.
//!
//! The rules follow the canvas (`canvas/flow.rs` in the egui front end): the same sizes for
//! code, sub- and superscripts, the same colors for highlights, links, and code backgrounds.
//! A line is never split between two PDF pages because every line's extent is recorded in
//! `Laid::text_bands` and pagination only cuts between them.

use notecraft_markdown::{Align, Math, Run, Script};

use super::display::{mix, palette, rgb, Item, LinkTarget, PlacedGlyph, Rect, Rgb, TextRun};
use super::fonts::{Glyph, Style};
use super::layout::{Formula, Layout};

/// Size of code relative to the text around it.
const CODE_SCALE: f32 = 0.92;
/// Size of sub- and superscripts relative to the text around them.
const SCRIPT_SCALE: f32 = 0.7;
/// Most atoms (words and spaces) laid out for one paragraph.
const MAX_ATOMS: usize = 200_000;

/// How a paragraph is laid out.
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub size: f32,
    pub bold: bool,
    pub color: Rgb,
    pub align: Align,
    /// Show every run as code (a code block).
    pub mono: bool,
}

/// The look of one run of text.
#[derive(Clone, Debug, PartialEq)]
struct Sty {
    size: f32,
    color: Rgb,
    style: Style,
    underline: bool,
    strike: bool,
    background: Option<Rgb>,
    link: Option<LinkTarget>,
    /// How far the baseline moves down (negative is up).
    dy: f32,
}

#[derive(Clone, Debug)]
struct Cluster {
    /// The characters this glyph stands for: one, or several for a ligature.
    text: String,
    glyph: Glyph,
    /// Width in page units.
    width: f32,
}

#[derive(Clone, Debug)]
enum Kind {
    Word,
    Space,
    Newline,
    Formula(Formula),
}

#[derive(Clone, Debug)]
struct Atom {
    kind: Kind,
    sty: usize,
    clusters: Vec<Cluster>,
    width: f32,
}

impl Atom {
    fn is_space(&self) -> bool {
        matches!(self.kind, Kind::Space)
    }
}

impl Layout<'_> {
    /// Lay out `runs` at (`x`, `y`) wrapped to `width`. Returns the height used.
    pub(super) fn text(&mut self, runs: &[Run], spec: Spec, x: f32, y: f32, width: f32) -> f32 {
        if runs.is_empty() || self.full() {
            return 0.0;
        }
        let width = width.max(8.0);
        let mut stys: Vec<Sty> = Vec::new();
        let atoms = self.atoms(runs, spec, &mut stys);
        let lines = wrap(atoms, width);
        let mut top = y;
        for line in &lines {
            top += self.emit_line(line, &stys, spec.align, x, top, width);
        }
        top - y
    }

    /// The runs as words, spaces, line breaks, and formulas.
    fn atoms(&mut self, runs: &[Run], spec: Spec, stys: &mut Vec<Sty>) -> Vec<Atom> {
        let mut atoms: Vec<Atom> = Vec::new();
        for run in runs {
            if atoms.len() >= MAX_ATOMS {
                break;
            }
            if run.math == Math::Inline {
                if let Some(atom) = self.formula_atom(run, spec, stys) {
                    atoms.push(atom);
                    continue;
                }
            }
            let source;
            let run = if run.math == Math::None {
                run
            } else {
                // A formula that is not drawn is shown as its source text.
                source = Run {
                    text: notecraft_markdown::math::wrap(&run.text, run.math),
                    code: true,
                    ..Run::default()
                };
                &source
            };
            let sty = self.sty_of(run, spec);
            let index = match stys.iter().position(|s| *s == sty) {
                Some(i) => i,
                None => {
                    stys.push(sty.clone());
                    stys.len() - 1
                }
            };
            self.tokenize(&run.text, index, &sty, &mut atoms);
        }
        atoms
    }

    fn sty_of(&self, run: &Run, spec: Spec) -> Sty {
        let mono = run.code || spec.mono;
        let mut size = if run.code && !spec.mono {
            spec.size * CODE_SCALE
        } else {
            spec.size
        };
        if let Some(points) = run.size_pt {
            size *= f32::from(points) / 11.0;
        }
        let mut dy = 0.0;
        match run.script {
            Script::None => {}
            Script::Sup => {
                dy = -size * 0.35;
                size *= SCRIPT_SCALE;
            }
            Script::Sub => {
                dy = size * 0.15;
                size *= SCRIPT_SCALE;
            }
        }
        let link = self.link_of(run);
        let mut color = run.color.map_or(spec.color, rgb);
        let mut underline = run.underline;
        if let Some((_, link_color)) = &link {
            color = *link_color;
            underline = true;
        }
        let background = if let Some(value) = run.highlight {
            Some(mix(palette::PAPER, rgb(value), 0.7))
        } else if run.code && !spec.mono {
            Some(mix(palette::PAPER, palette::TEXT, 0.09))
        } else {
            None
        };
        Sty {
            size,
            color,
            style: Style {
                bold: spec.bold || run.bold,
                italic: run.italic,
                mono,
            },
            underline,
            strike: run.strike,
            background,
            link: link.and_then(|(target, _)| target),
            dy,
        }
    }

    /// Words and spaces of `text`, each measured in the face for `sty`. A word is shaped as a
    /// whole, so kerning and ligatures change its width (and a ligature is one cluster that
    /// stands for two or more characters).
    fn tokenize(&mut self, text: &str, index: usize, sty: &Sty, atoms: &mut Vec<Atom>) {
        let mut current: Option<(bool, Vec<char>)> = None;
        let flush =
            |this: &mut Self, current: &mut Option<(bool, Vec<char>)>, atoms: &mut Vec<Atom>| {
                let Some((space, chars)) = current.take() else {
                    return;
                };
                let clusters: Vec<Cluster> = if space {
                    chars
                        .iter()
                        .map(|c| {
                            let glyph = this.faces.glyph(*c, sty.style);
                            Cluster {
                                text: c.to_string(),
                                glyph,
                                width: glyph.advance * sty.size,
                            }
                        })
                        .collect()
                } else {
                    this.faces
                        .shape(&chars, sty.style)
                        .into_iter()
                        .map(|shaped| Cluster {
                            text: chars
                                .get(shaped.chars.clone())
                                .unwrap_or_default()
                                .iter()
                                .collect(),
                            glyph: shaped.glyph,
                            width: shaped.glyph.advance * sty.size,
                        })
                        .collect()
                };
                let width = clusters.iter().map(|c| c.width).sum();
                atoms.push(Atom {
                    kind: if space { Kind::Space } else { Kind::Word },
                    sty: index,
                    clusters,
                    width,
                });
            };
        for ch in text.chars() {
            match ch {
                '\n' | '\r' => {
                    flush(self, &mut current, atoms);
                    if ch == '\n' {
                        atoms.push(Atom {
                            kind: Kind::Newline,
                            sty: index,
                            clusters: Vec::new(),
                            width: 0.0,
                        });
                    }
                }
                _ => {
                    let (space, ch) = match ch {
                        '\t' => (true, ' '),
                        c if c.is_whitespace() => (true, ' '),
                        c if c.is_control() => continue,
                        c => (false, c),
                    };
                    match &mut current {
                        Some((s, chars)) if *s == space => chars.push(ch),
                        _ => {
                            flush(self, &mut current, atoms);
                            current = Some((space, vec![ch]));
                        }
                    }
                }
            }
        }
        flush(self, &mut current, atoms);
    }

    fn formula_atom(&mut self, run: &Run, spec: Spec, stys: &mut Vec<Sty>) -> Option<Atom> {
        let sty = self.sty_of(
            &Run {
                color: run.color,
                ..Run::default()
            },
            spec,
        );
        let color = sty.color;
        let formula = self.formula(&run.text, false, sty.size, color)?;
        let index = match stys.iter().position(|s| *s == sty) {
            Some(i) => i,
            None => {
                stys.push(sty);
                stys.len() - 1
            }
        };
        let width = formula.width;
        Some(Atom {
            kind: Kind::Formula(formula),
            sty: index,
            clusters: Vec::new(),
            width,
        })
    }

    /// Emit one wrapped line; returns its height.
    fn emit_line(
        &mut self,
        line: &[Atom],
        stys: &[Sty],
        align: Align,
        x: f32,
        top: f32,
        width: f32,
    ) -> f32 {
        let default_sty = Sty {
            size: super::layout::BODY_SIZE,
            color: palette::TEXT,
            style: Style {
                bold: false,
                italic: false,
                mono: false,
            },
            underline: false,
            strike: false,
            background: None,
            link: None,
            dy: 0.0,
        };
        let sty_of = |a: &Atom| stys.get(a.sty).unwrap_or(&default_sty);
        // Room above and below the baseline.
        let (mut above, mut below) = (0.0_f32, 0.0_f32);
        for atom in line {
            let sty = sty_of(atom);
            let (a, b) = match &atom.kind {
                Kind::Formula(f) => (f.ascent + 1.0, f.descent + 1.0),
                _ => {
                    let lh = self.faces.line_height_em(sty.style);
                    let base = self.faces.baseline_em(sty.style);
                    (
                        sty.size * base - sty.dy.min(0.0),
                        sty.size * (lh - base) + sty.dy.max(0.0),
                    )
                }
            };
            above = above.max(a);
            below = below.max(b);
        }
        if line.is_empty() {
            // An empty line (a blank line in code): one line of body text.
            let style = Style {
                bold: false,
                italic: false,
                mono: false,
            };
            let lh = self.faces.line_height_em(style);
            let base = self.faces.baseline_em(style);
            above = super::layout::BODY_SIZE * base;
            below = super::layout::BODY_SIZE * (lh - base);
        }
        let height = above + below;
        let baseline = top + above;
        let line_width: f32 = line.iter().map(|a| a.width).sum();
        let start = match align {
            Align::Center => x + ((width - line_width) / 2.0).max(0.0),
            Align::Right => x + (width - line_width).max(0.0),
            _ => x,
        };
        self.laid.text_bands.push((top, top + height));

        let mut backgrounds = Vec::new();
        let mut texts = Vec::new();
        let mut decor = Vec::new();
        let mut links = Vec::new();
        // Segments of equal style, for backgrounds, underlines, and link rectangles.
        let mut segment: Option<(usize, f32, f32)> = None;
        let mut cursor = start;
        let mut run_state: Option<(usize, usize, bool, bool, TextRun)> = None;
        let finish_segment = |segment: &mut Option<(usize, f32, f32)>,
                              backgrounds: &mut Vec<Item>,
                              decor: &mut Vec<Item>,
                              links: &mut Vec<Item>| {
            let Some((index, from, to)) = segment.take() else {
                return;
            };
            let Some(sty) = stys.get(index) else {
                return;
            };
            if let Some(color) = sty.background {
                backgrounds.push(Item::Fill {
                    rect: Rect::new(from, top, to, top + height),
                    color,
                });
            }
            let b = baseline + sty.dy;
            if sty.underline {
                decor.push(Item::Line {
                    from: (from, b + sty.size * 0.13),
                    to: (to, b + sty.size * 0.13),
                    color: sty.color,
                    width: (sty.size * 0.06).max(0.6),
                });
            }
            if sty.strike {
                decor.push(Item::Line {
                    from: (from, b - sty.size * 0.28),
                    to: (to, b - sty.size * 0.28),
                    color: sty.color,
                    width: (sty.size * 0.06).max(0.6),
                });
            }
            if let Some(target) = &sty.link {
                links.push(Item::Link {
                    rect: Rect::new(from, top, to, top + height),
                    target: target.clone(),
                });
            }
        };
        for atom in line {
            let Some(sty) = stys.get(atom.sty) else {
                continue;
            };
            match &segment {
                Some((index, _, _)) if *index == atom.sty => {}
                _ => {
                    finish_segment(&mut segment, &mut backgrounds, &mut decor, &mut links);
                    segment = Some((atom.sty, cursor, cursor));
                }
            }
            match &atom.kind {
                Kind::Formula(f) => {
                    let rect = Rect::from_size(
                        cursor,
                        baseline + sty.dy - f.ascent,
                        f.width,
                        f.ascent + f.descent,
                    );
                    texts.push(Item::Image {
                        rect,
                        bitmap: f.bitmap.clone(),
                    });
                    if let Some(state) = run_state.take() {
                        texts.push(Item::Text(state.4));
                    }
                }
                Kind::Newline => {}
                Kind::Word | Kind::Space => {
                    let mut pen = cursor;
                    for cluster in &atom.clusters {
                        let g = cluster.glyph;
                        let same = run_state
                            .as_ref()
                            .is_some_and(|(sty_index, face, b, i, _)| {
                                *sty_index == atom.sty
                                    && *face == g.face
                                    && *b == g.synth_bold
                                    && *i == g.synth_italic
                            });
                        if !same {
                            if let Some(state) = run_state.take() {
                                texts.push(Item::Text(state.4));
                            }
                            run_state = Some((
                                atom.sty,
                                g.face,
                                g.synth_bold,
                                g.synth_italic,
                                TextRun {
                                    x: pen,
                                    baseline: baseline + sty.dy,
                                    size: sty.size,
                                    face: g.face,
                                    color: sty.color,
                                    synth_bold: g.synth_bold,
                                    synth_italic: g.synth_italic,
                                    text: String::new(),
                                    glyphs: Vec::new(),
                                    top,
                                    bottom: top + height,
                                },
                            ));
                        }
                        if let Some((_, _, _, _, run)) = run_state.as_mut() {
                            let start = run.text.len();
                            run.text.push_str(&cluster.text);
                            run.glyphs.push(PlacedGlyph {
                                id: g.id,
                                advance: g.advance,
                                range: start..run.text.len(),
                            });
                        }
                        pen += cluster.width;
                    }
                }
            }
            cursor += atom.width;
            if let Some(seg) = segment.as_mut() {
                seg.2 = cursor;
            }
        }
        if let Some(state) = run_state.take() {
            texts.push(Item::Text(state.4));
        }
        finish_segment(&mut segment, &mut backgrounds, &mut decor, &mut links);
        self.laid.items.extend(backgrounds);
        self.laid.items.extend(texts);
        self.laid.items.extend(decor);
        self.laid.items.extend(links);
        height
    }
}

/// Fit atoms to lines no wider than `width`. Spaces at a wrap are dropped; a word wider than
/// the line is split between characters.
fn wrap(atoms: Vec<Atom>, width: f32) -> Vec<Vec<Atom>> {
    let mut lines: Vec<Vec<Atom>> = Vec::new();
    let mut line: Vec<Atom> = Vec::new();
    let mut used = 0.0_f32;
    let mut at_start = true;
    let trim = |line: &mut Vec<Atom>| {
        while line.last().is_some_and(Atom::is_space) {
            line.pop();
        }
    };
    let finish = |lines: &mut Vec<Vec<Atom>>, line: &mut Vec<Atom>| {
        trim(line);
        lines.push(std::mem::take(line));
    };
    for atom in atoms {
        match atom.kind {
            Kind::Newline => {
                finish(&mut lines, &mut line);
                used = 0.0;
                at_start = true;
            }
            Kind::Space => {
                if line.is_empty() && !at_start {
                    continue;
                }
                if used + atom.width > width && !line.is_empty() {
                    // A space that does not fit ends the line and is dropped.
                    finish(&mut lines, &mut line);
                    used = 0.0;
                    continue;
                }
                used += atom.width;
                line.push(atom);
            }
            Kind::Word | Kind::Formula(_) => {
                let mut pending = Some(atom);
                while let Some(atom) = pending.take() {
                    if used + atom.width <= width || (line.is_empty() && atom.clusters.len() <= 1) {
                        used += atom.width;
                        line.push(atom);
                        at_start = false;
                        continue;
                    }
                    if !line.is_empty() {
                        finish(&mut lines, &mut line);
                        used = 0.0;
                        pending = Some(atom);
                        continue;
                    }
                    // A word wider than the whole line: take as many characters as fit.
                    let mut taken = 0.0;
                    let mut count = 0;
                    for cluster in &atom.clusters {
                        if taken + cluster.width > width && count > 0 {
                            break;
                        }
                        taken += cluster.width;
                        count += 1;
                    }
                    let mut head = atom.clone();
                    head.clusters.truncate(count);
                    head.width = taken;
                    let mut tail = atom;
                    tail.clusters.drain(..count);
                    tail.width = tail.clusters.iter().map(|c| c.width).sum();
                    line.push(head);
                    finish(&mut lines, &mut line);
                    used = 0.0;
                    if !tail.clusters.is_empty() {
                        pending = Some(tail);
                    }
                    at_start = false;
                }
            }
        }
    }
    if !line.is_empty() || lines.is_empty() {
        finish(&mut lines, &mut line);
    }
    lines
}
