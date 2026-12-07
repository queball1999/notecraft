//! The page canvas: the page the user pans and zooms, below the section tabs. Phase 0 draws
//! the paper and the page title area; content and ink arrive in Phase 1.
//!
//! The zoom lives in the session (`view.zoom` and friends), so every zoom, including Ctrl+wheel
//! and pinch, is a command. The scroll position is front-end state kept here.

mod editing;
#[cfg(test)]
mod editing_tests;
#[cfg(test)]
mod empty_page_tests;
mod flow;
#[cfg(test)]
mod formatting_tests;
mod ink;
pub(crate) use ink::paint_pen_sample;
#[cfg(test)]
mod ink_tests;
mod keymap;
pub(crate) mod link_picker;
mod links;
mod multiply;
pub(crate) mod paper;
#[doc(hidden)]
pub mod perf;
mod picture_ui;
pub(crate) mod pictures;
pub(crate) mod preview;
mod rawtext;
mod ruler_ui;
mod select_ui;
mod shape_ui;
mod spell_ui;
mod stroke_menu;
mod tag_view;
mod textures;
mod title;
mod touch_ui;
mod widget;
mod zpaint;

use notecraft_canvas::viewport::{self, Viewport};
use notecraft_core::Vec2;

pub use multiply::install as install_multiply;
pub use widget::show;

/// The egui memory id of the flag that is true while the user types in the canvas.
pub(crate) fn typing_flag() -> egui::Id {
    egui::Id::new("notecraft.canvas.typing")
}

/// The egui memory id of the table the caret is in: `Some(has_header)`, or `None` outside a
/// table. The canvas sets it each frame; the shell reads it ([`take_table`]) for the Table
/// Layout tab.
fn table_flag() -> egui::Id {
    egui::Id::new("notecraft.canvas.table")
}

/// The table the caret is in as the canvas saw it last frame: `Some(has_header)`, or `None`.
/// Reading clears it, so a frame the canvas does not draw in leaves no table.
pub(crate) fn take_table(ctx: &egui::Context) -> Option<bool> {
    ctx.data_mut(|d| d.remove_temp::<Option<bool>>(table_flag()))
        .flatten()
}

/// The egui memory id of the flag that asks the canvas to take keyboard focus next frame.
fn focus_flag() -> egui::Id {
    egui::Id::new("notecraft.canvas.focus")
}

/// Ask the canvas to take keyboard focus (after a dialog closes, so typing goes to the page).
pub(crate) fn request_focus(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(focus_flag(), true));
    ctx.request_repaint();
}

/// A page parsed for display and editing.
#[derive(Debug)]
pub(crate) struct Parsed {
    pub doc: notecraft_markdown::Document,
    pub runs: Vec<notecraft_markdown::ContainerRun>,
    /// The page text without markdown syntax, for screen readers.
    pub plain: String,
    /// The paragraphs with note tags or check boxes, for the tag icons.
    pub tagged: Vec<notecraft_markdown::tags::TaggedItem>,
}

/// Canvas state kept between frames.
#[derive(Debug)]
pub struct CanvasUi {
    viewport: Viewport,
    /// The session zoom last applied to `viewport`, in percent.
    seen_percent: u16,
    /// Push the viewport origin into the scroll area on the next frame (after a zoom or a
    /// drag pan); otherwise the scroll area owns the scroll position.
    force_offset: bool,
    /// The parsed page shown now, with the page id and source revision it was parsed for.
    parsed: Option<(String, u64, std::sync::Arc<Parsed>)>,
    /// Pointer and keyboard editing state.
    edit: editing::EditUi,
    /// Spell checking results and the suggestion menu.
    spell: spell_ui::SpellUi,
    /// The menu of an ink stroke (Replay from Here).
    stroke_menu: stroke_menu::StrokeMenu,
    /// The stroke being drawn and the stroke mesh cache.
    ink: ink::InkUi,
    /// Touch gestures and palm rejection (PR 3.10).
    touch: touch_ui::TouchUi,
    /// Textures of the pictures on the page shown.
    pictures: pictures::PictureCache,
    /// Shapes being drawn or edited.
    shapes: shape_ui::ShapeUi,
    /// The ruler being dragged.
    ruler: ruler_ui::RulerUi,
    /// The lasso, the rubber band, and the selection being dragged.
    select: select_ui::SelectUi,
    /// The page title being edited in place.
    title: Option<title::TitleEdit>,
    /// Where page points land on screen in the last frame, and the canvas area.
    last_map: Option<(PageToScreen, egui::Rect)>,
    /// Where the next inserted picture or file goes: the page and the page point of the last
    /// click on it (below the note container the click was in).
    insert_at: Option<(String, Vec2)>,
    /// The find scroll request last followed (`FindState::scroll`).
    seen_find_scroll: u64,
    /// The pages page links resolve against, with the session fingerprint they were built for.
    link_index: Option<(u64, std::sync::Arc<notecraft_markdown::LinkIndex>)>,
    /// What the last frame laid out and painted (tests).
    #[cfg(test)]
    seen: Seen,
}

/// What the last frame did, for tests: where the pictures, files, and containers were laid out,
/// and how the page was painted.
#[cfg(test)]
#[derive(Debug, Default)]
pub(crate) struct Seen {
    pub boxes: Vec<notecraft_engine::selection::LayoutBox>,
    /// The passes drawn after the text that flows: `None` for the default order.
    pub passes: Option<usize>,
    /// Strokes and shapes drawn moving by a drag, and how far.
    pub live_ink: Option<(usize, usize, Vec2)>,
}

impl Default for CanvasUi {
    fn default() -> Self {
        Self {
            viewport: Viewport::default(),
            seen_percent: 100,
            force_offset: false,
            parsed: None,
            edit: editing::EditUi::default(),
            spell: spell_ui::SpellUi::default(),
            stroke_menu: stroke_menu::StrokeMenu::default(),
            ink: ink::InkUi::default(),
            touch: touch_ui::TouchUi::default(),
            pictures: pictures::PictureCache::default(),
            shapes: shape_ui::ShapeUi::default(),
            ruler: ruler_ui::RulerUi::default(),
            select: select_ui::SelectUi::default(),
            title: None,
            last_map: None,
            insert_at: None,
            seen_find_scroll: 0,
            link_index: None,
            #[cfg(test)]
            seen: Seen::default(),
        }
    }
}

impl CanvasUi {
    /// The page point under the screen point `screen`, or `None` when it is outside the canvas
    /// (a file dropped on the ribbon, say) or nothing was drawn yet.
    pub fn page_point_at(&self, screen: egui::Pos2) -> Option<Vec2> {
        let (map, area) = self.last_map?;
        area.contains(screen).then(|| map.page(screen))
    }

    /// Where a picture or file inserted into `page` now should go: the last click on that
    /// page, when that click was on empty canvas. `None` when the last click was inside a
    /// note (the caret is there, so the object goes inline at the caret) or the page was not
    /// clicked since it was shown.
    pub fn insert_point(&self, page: &str) -> Option<Vec2> {
        self.insert_at
            .as_ref()
            .filter(|(owner, _)| owner == page)
            .map(|(_, at)| *at)
    }

    /// Move the insert point down and right, so the next object does not cover the last.
    pub fn step_insert_point(&mut self, by: f32) {
        if let Some((_, at)) = self.insert_at.as_mut() {
            *at = Vec2::new(at.x + by, at.y + by);
        }
    }

    /// Remember a click on `page` at the page point `at`.
    fn remember_click(&mut self, page: &str, at: Vec2, flow: &flow::Flow) {
        let inside = flow
            .containers
            .iter()
            .find(|b| b.rect.contains(egui::pos2(at.x, at.y)) && b.rect.height() > 0.0);
        self.insert_at = match inside {
            Some(_) => None,
            None => Some((page.to_owned(), at)),
        };
    }

    /// The screen point of a page point in the last frame (tests).
    #[cfg(test)]
    pub(crate) fn screen_point_of(&self, page: Vec2) -> Option<egui::Pos2> {
        self.last_map.map(|(map, _)| map.pos(page))
    }

    /// What the last frame laid out and painted (tests).
    #[cfg(test)]
    pub(crate) fn seen(&self) -> &Seen {
        &self.seen
    }

    /// Pictures decoded and pictures that could not be shown, on the page shown (tests).
    #[cfg(test)]
    pub(crate) fn picture_counts(&self) -> (usize, usize) {
        self.pictures.counts()
    }

    /// The parsed document for `source`, parsing again only when the page or its text changed.
    fn document(&mut self, source: notecraft_engine::PageSource<'_>) -> std::sync::Arc<Parsed> {
        let kept = self
            .parsed
            .take()
            .filter(|(id, rev, _)| id == source.page_id && *rev == source.revision);
        let entry = kept.unwrap_or_else(|| {
            let doc = notecraft_markdown::parse(source.visible_text());
            let runs = notecraft_markdown::split_containers(source.visible_text(), &doc);
            let plain = doc.plain_text();
            let tagged = notecraft_markdown::tags::tagged_items(source.visible_text(), &doc);
            let parsed = Parsed {
                doc,
                runs,
                plain,
                tagged,
            };
            (
                source.page_id.to_owned(),
                source.revision,
                std::sync::Arc::new(parsed),
            )
        });
        self.parsed.insert(entry).2.clone()
    }

    /// The resolver for page links in the notebook shown. Built again only when the session's
    /// fingerprint of the notebook's pages changes.
    fn link_index(
        &mut self,
        session: &notecraft_engine::Session,
    ) -> std::sync::Arc<notecraft_markdown::LinkIndex> {
        let fingerprint = session.link_fingerprint();
        if let Some((seen, index)) = &self.link_index {
            if *seen == fingerprint {
                return index.clone();
            }
        }
        let index = std::sync::Arc::new(session.link_index());
        self.link_index = Some((fingerprint, index.clone()));
        index
    }

    /// The plain text of the page shown, for screen readers.
    fn reader_text(&self) -> &str {
        self.parsed.as_ref().map_or("", |(_, _, p)| &p.plain)
    }

    /// Where the canvas looks now.
    pub fn viewport(&self) -> Viewport {
        self.viewport
    }

    /// Follow a zoom set by a command. A command zoom keeps the top-left corner of the
    /// canvas on the same page point, so Page Width at the left edge fills the width.
    fn follow_session(&mut self, percent: u16) {
        if percent == self.seen_percent {
            return;
        }
        self.seen_percent = percent;
        if self.viewport.percent() != percent {
            self.viewport
                .zoom_about(Vec2::ZERO, f32::from(percent) / 100.0);
            self.force_offset = true;
        }
    }

    /// Scroll so the page rectangle `target` is in view, if it is not already: centered
    /// vertically, and moved sideways only when it is off to one side. `view` is the size of
    /// the canvas in page units.
    fn scroll_to(&mut self, target: egui::Rect, view: Vec2) {
        const MARGIN: f32 = 24.0;
        let origin = self.viewport.origin();
        let inside = target.min.x >= origin.x + MARGIN
            && target.max.x <= origin.x + view.x - MARGIN
            && target.min.y >= origin.y + MARGIN
            && target.max.y <= origin.y + view.y - MARGIN;
        if inside {
            return;
        }
        let y = (target.center().y - view.y / 2.0).max(0.0);
        let x = if target.min.x < origin.x + MARGIN || target.max.x > origin.x + view.x - MARGIN {
            (target.min.x - 2.0 * MARGIN).max(0.0)
        } else {
            origin.x
        };
        self.viewport.set_origin(Vec2::new(x, y));
        self.force_offset = true;
    }

    /// Zoom by `factor` about `anchor` (canvas screen point), as Ctrl+wheel or a pinch does.
    /// Returns the new percent when it differs from the session's, for `view.zoom`. A factor
    /// that is not finite and positive is ignored.
    fn zoom_gesture(&mut self, anchor: Vec2, factor: f32) -> Option<u16> {
        if !(factor.is_finite() && factor > 0.0) {
            return None;
        }
        let zoom = self.viewport.zoom() * factor;
        self.viewport.zoom_about(anchor, viewport::clamp_zoom(zoom));
        self.force_offset = true;
        let percent = self.viewport.percent();
        (percent != self.seen_percent).then(|| {
            self.seen_percent = percent;
            percent
        })
    }
}

/// Where page units land on screen this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PageToScreen {
    /// Screen position of page point (0, 0).
    pub origin: egui::Pos2,
    pub zoom: f32,
}

impl PageToScreen {
    pub fn pos(self, page: Vec2) -> egui::Pos2 {
        self.origin + egui::vec2(page.x, page.y) * self.zoom
    }

    pub fn page(self, screen: egui::Pos2) -> Vec2 {
        let v = (screen - self.origin) / self.zoom;
        Vec2::new(v.x, v.y)
    }

    /// The page area inside `screen`, as top-left and bottom-right page points.
    pub fn page_rect(self, screen: egui::Rect) -> (Vec2, Vec2) {
        (self.page(screen.min), self.page(screen.max))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_zoom_is_followed_once() {
        let mut canvas = CanvasUi::default();
        canvas.follow_session(200);
        assert_eq!(canvas.viewport().percent(), 200);
        assert!(canvas.force_offset);
        canvas.force_offset = false;
        canvas.follow_session(200);
        assert!(!canvas.force_offset);
    }

    #[test]
    fn gestures_report_only_percent_changes() {
        let mut canvas = CanvasUi::default();
        assert_eq!(canvas.zoom_gesture(Vec2::new(50.0, 50.0), 1.5), Some(150));
        // A tiny pinch that rounds to the same percent is not sent again.
        assert_eq!(canvas.zoom_gesture(Vec2::new(50.0, 50.0), 1.001), None);
        // The session then reports what the gesture sent: nothing to redo.
        canvas.follow_session(150);
        assert_eq!(canvas.zoom_gesture(Vec2::ZERO, 100.0), Some(400));
        assert_eq!(canvas.zoom_gesture(Vec2::ZERO, 0.001), Some(10));
        assert_eq!(canvas.zoom_gesture(Vec2::ZERO, f32::NAN), None);
        assert_eq!(canvas.zoom_gesture(Vec2::ZERO, -2.0), None);
        assert_eq!(canvas.viewport().percent(), 10);
    }

    #[test]
    fn page_to_screen_round_trips() {
        let map = PageToScreen {
            origin: egui::pos2(100.0, 40.0),
            zoom: 2.0,
        };
        let page = Vec2::new(12.0, 30.0);
        assert_eq!(map.pos(page), egui::pos2(124.0, 100.0));
        assert_eq!(map.page(map.pos(page)), page);
    }
}
