//! Spell checking on the canvas (PR 3.4): a red wavy line under misspelled words, and a menu on
//! right click with suggestions, Ignore All, and Add to Dictionary. Only the text on screen is
//! checked, results are cached by text, and a frame does a bounded amount of new work.
//!
//! Styled text is checked from the laid-out pieces (code, links, equations, and pictures are
//! left out through each piece's skip ranges); the raw markdown under the caret is checked from
//! its source with the markdown scanner. The word being typed at the caret is not flagged.

use crate::i18n::tr;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;

use egui::{Color32, Pos2, Rect, Stroke};
use notecraft_engine::cmd::{ids, Map, Value};
use notecraft_engine::{DrawTool, Session, SpellHit};
use notecraft_markdown::spell;

use super::editing::{self, Frame};
use super::flow::{galley_rects, Flow};
use super::PageToScreen;
use crate::ribbon::Clicked;

/// Color of the wavy line.
const SQUIGGLE: Color32 = Color32::from_rgb(0xD1, 0x34, 0x38);
/// Most cached results.
const MAX_CACHE: usize = 4096;
/// Most pieces of text checked for the first time in one frame.
const MAX_NEW_PER_FRAME: usize = 48;
/// Largest raw region that is checked, in bytes.
const MAX_RAW_BYTES: usize = 32 * 1024;

/// A misspelled word on screen.
pub(super) struct SpellMark {
    /// Where it is, in page units (one rectangle per row of text).
    pub rects: Vec<Rect>,
    pub word: String,
}

#[derive(Debug)]
struct Menu {
    /// Screen position of the menu.
    pos: Pos2,
    word: String,
    hit: Option<SpellHit>,
}

/// Spell checking state kept between frames.
#[derive(Debug, Default)]
pub(super) struct SpellUi {
    /// Misspellings by text: character ranges and the words.
    cache: HashMap<u64, Vec<(Range<usize>, String)>>,
    revision: u64,
    menu: Option<Menu>,
}

fn key(text: &str, skip: &[Range<usize>]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    for r in skip {
        (r.start, r.end).hash(&mut hasher);
    }
    hasher.finish()
}

/// `text` with the characters in `skip` turned into spaces, so they are not words.
fn blanked(text: &str, skip: &[Range<usize>]) -> String {
    if skip.is_empty() {
        return text.to_owned();
    }
    text.chars()
        .enumerate()
        .map(|(i, c)| {
            if skip.iter().any(|r| r.start <= i && i < r.end) {
                ' '
            } else {
                c
            }
        })
        .collect()
}

impl SpellUi {
    /// The suggestion menu is open.
    pub(super) fn menu_open(&self) -> bool {
        self.menu.is_some()
    }

    /// The misspelled words in the part of the page that shows (`visible`, in page units).
    /// `caret` is the caret's page offset, whose word is left alone. Asks for another frame
    /// when it had more new text than one frame checks.
    pub(super) fn marks(
        &mut self,
        ctx: &egui::Context,
        flow: &Flow,
        session: &Session,
        visible: Rect,
        caret: Option<usize>,
    ) -> Vec<SpellMark> {
        let mut out = Vec::new();
        if !session.spelling_enabled() {
            return out;
        }
        let speller = session.speller();
        if self.revision != session.speller_revision() {
            self.cache.clear();
            self.revision = session.speller_revision();
        }
        let zoom = flow.zoom().max(0.01);
        let mut fresh = 0;
        let mut more = false;
        for unit in &flow.units {
            let size = unit.galley.size() / zoom;
            if !Rect::from_min_size(unit.pos, size).intersects(visible) {
                continue;
            }
            if unit.spell_skip.iter().any(|r| r.end == usize::MAX) {
                continue;
            }
            let text = unit.galley.job.text.as_str();
            let id = key(text, &unit.spell_skip);
            if !self.cache.contains_key(&id) {
                if fresh >= MAX_NEW_PER_FRAME {
                    more = true;
                    continue;
                }
                fresh += 1;
                let plain = blanked(text, &unit.spell_skip);
                let found = spell::misspellings(speller, &plain, false)
                    .into_iter()
                    .filter_map(|r| {
                        let from = plain.get(..r.start)?.chars().count();
                        let to = from + plain.get(r.clone())?.chars().count();
                        Some((from..to, plain.get(r)?.to_owned()))
                    })
                    .collect();
                if self.cache.len() >= MAX_CACHE {
                    self.cache.clear();
                }
                self.cache.insert(id, found);
            }
            for (chars, word) in self.cache.get(&id).into_iter().flatten() {
                let rects = galley_rects(&unit.galley, unit.pos, zoom, chars.start, chars.end);
                if !rects.is_empty() {
                    out.push(SpellMark {
                        rects,
                        word: word.clone(),
                    });
                }
            }
        }
        for raw in &flow.raws {
            if raw.text.len() > MAX_RAW_BYTES || !raw.rect().intersects(visible) {
                continue;
            }
            for r in spell::misspellings(speller, &raw.text, true) {
                let (start, end) = (raw.span.start + r.start, raw.span.start + r.end);
                if caret.is_some_and(|c| start <= c && c <= end) {
                    continue;
                }
                let rects = raw.selection_rects(start, end);
                if let Some(word) = raw.text.get(r) {
                    out.push(SpellMark {
                        rects,
                        word: word.to_owned(),
                    });
                }
            }
        }
        if more {
            ctx.request_repaint();
        }
        out
    }
}

/// Draw the wavy lines.
pub(super) fn paint(painter: &egui::Painter, map: PageToScreen, marks: &[SpellMark]) {
    let clip = painter.clip_rect();
    for mark in marks {
        for rect in &mark.rects {
            let a = map.pos(notecraft_core::Vec2::new(rect.min.x, rect.max.y));
            let b = map.pos(notecraft_core::Vec2::new(rect.max.x, rect.max.y));
            if !Rect::from_two_pos(a, b).expand(4.0).intersects(clip) {
                continue;
            }
            let step = 2.5 * map.zoom.clamp(0.6, 2.0);
            let amp = 1.2 * map.zoom.clamp(0.6, 2.0);
            let y = a.y - amp - 0.5;
            let mut points = Vec::new();
            let mut x = a.x;
            let mut up = false;
            while x < b.x && points.len() < 400 {
                points.push(Pos2::new(x, if up { y - amp } else { y + amp }));
                x += step;
                up = !up;
            }
            points.push(Pos2::new(b.x, if up { y - amp } else { y + amp }));
            painter.add(egui::Shape::line(points, Stroke::new(1.0, SQUIGGLE)));
        }
    }
}

fn command(id: notecraft_engine::cmd::CommandId, args: &[(&str, Value)]) -> Clicked {
    let mut map = Map::new();
    for (name, value) in args {
        map.insert((*name).to_owned(), value.clone());
    }
    Clicked {
        command: id,
        args: Value::Object(map),
    }
}

/// Open the menu on a right click over a misspelling, draw it, and send what is chosen.
pub(super) fn interact(
    ui: &egui::Ui,
    response: &egui::Response,
    frame: &Frame<'_>,
    marks: &[SpellMark],
    state: &mut SpellUi,
    clicked: &mut Vec<Clicked>,
) {
    let session = frame.session;
    let editable = session.page_is_editable(frame.page)
        && session.ink().tool() == DrawTool::Type
        && session.spelling_enabled();
    if !editable {
        state.menu = None;
        return;
    }
    if response.secondary_clicked() {
        state.menu = None;
        if let Some(screen) = response.interact_pointer_pos() {
            let page = frame.map.page(screen);
            let at = Pos2::new(page.x, page.y);
            let mark = marks
                .iter()
                .find(|m| m.rects.iter().any(|r| r.expand(1.0).contains(at)));
            if let Some(mark) = mark {
                let offset = editing::offset_at(frame, ui.painter(), at);
                let hit = offset
                    .and_then(|o| session.misspelling_at(o))
                    .filter(|h| h.word.eq_ignore_ascii_case(&mark.word));
                state.menu = Some(Menu {
                    pos: screen,
                    word: mark.word.clone(),
                    hit,
                });
            }
        }
    }
    let Some(menu) = &state.menu else {
        return;
    };
    let ctx = ui.ctx();
    let mut close = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    let area = egui::Area::new(egui::Id::new("spell_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(menu.pos)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_min_width(180.0);
                match &menu.hit {
                    Some(hit) if !hit.suggestions.is_empty() => {
                        for suggestion in &hit.suggestions {
                            let text = egui::RichText::new(suggestion).strong();
                            if ui.button(text).clicked() {
                                clicked.push(command(
                                    ids::SPELL_REPLACE,
                                    &[
                                        ("at", Value::from(hit.range.start)),
                                        ("replacement", Value::from(suggestion.as_str())),
                                    ],
                                ));
                                close = true;
                            }
                        }
                    }
                    _ => {
                        ui.add_enabled(
                            false,
                            egui::Label::new(tr("canvas-no-spelling-suggestions")),
                        );
                    }
                }
                ui.separator();
                if ui.button(tr("canvas-ignore-all")).clicked() {
                    clicked.push(command(
                        ids::SPELL_IGNORE,
                        &[("word", Value::from(menu.word.as_str()))],
                    ));
                    close = true;
                }
                if ui.button(tr("canvas-add-to-dictionary")).clicked() {
                    clicked.push(command(
                        ids::SPELL_ADD,
                        &[("word", Value::from(menu.word.as_str()))],
                    ));
                    close = true;
                }
            });
        });
    let outside = ctx.input(|i| {
        i.pointer.any_pressed()
            && i.pointer
                .interact_pos()
                .is_some_and(|p| !area.response.rect.contains(p))
    });
    if close || outside {
        state.menu = None;
    }
}
