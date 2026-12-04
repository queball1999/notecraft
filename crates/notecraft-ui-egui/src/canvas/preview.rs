//! Read-only drawing of a page read from file text (ST-10, ST-11): an earlier version in the
//! Page Versions pane, and the thumbnail of a template in the Templates pane.
//!
//! It reuses what the canvas draws with: the paper, the page title area, flow layout of the
//! text with container places and placed pictures, shapes, and ink. Nothing here takes the
//! pointer or the keyboard, and nothing can be edited or saved; the page is a
//! [`notecraft_engine::PageView`], not the session's page.
//!
//! Paint order follows the canvas: paper, highlighter ink, title, text, and then the page's
//! paint order (`zpaint::plan_for`, docs/markdown.md section 3.4): the default is pictures,
//! shapes, then pen ink; a page with a `z` list is drawn in its passes.

use egui::{Pos2, Rect, Sense, Ui};
use notecraft_engine::{PageView, Session};
use notecraft_model::Container;

use super::flow::{self, Flow};
use super::ink::{self, InkUi};
use super::pictures::{PictureCache, PictureLoader, PictureSource, Shown};
use super::{paper, shape_ui, title, zpaint, PageToScreen};
use crate::themes::ThemeTokens;

/// Width of a page without a fixed paper size, in page units (8.5 inches).
const DEFAULT_PAGE_WIDTH: f32 = 816.0;
/// Shortest preview of a page, in page units.
const MIN_PAGE_HEIGHT: f32 = 320.0;
/// Space below the content, in page units.
const BOTTOM_PAD: f32 = 24.0;

/// A source with no pictures: every picture is a placeholder. Thumbnails use it, because the
/// pictures a template keeps are not in the folder of any page.
struct NoPictures;

impl PictureSource for NoPictures {
    fn picture(&mut self, _link: &str) -> Shown {
        Shown::Failed(String::new())
    }
}

/// A layout kept between frames, for a thumbnail.
struct Laid {
    key: String,
    zoom_bits: u32,
    pixels_bits: u32,
    flow: Flow,
}

/// What one preview keeps between frames: the ink meshes, the pictures of the page, and, for a
/// thumbnail, the laid-out text.
#[derive(Default)]
pub(crate) struct PreviewUi {
    ink: InkUi,
    pictures: PictureCache,
    laid: Option<Laid>,
}

impl std::fmt::Debug for PreviewUi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreviewUi").finish_non_exhaustive()
    }
}

/// The width of the page in page units: the paper's own, or 8.5 inches.
fn page_width(view: &PageView) -> f32 {
    view.style
        .paper_size
        .size()
        .map_or(DEFAULT_PAGE_WIDTH, |size| size.x.max(1.0))
}

/// How far right and down the page's content reaches, in page units: the laid-out text, the
/// ink strokes, the shapes, and the placed pictures.
fn content_extent(view: &PageView, flow: &Flow) -> (f32, f32) {
    let (mut right, mut bottom) = (flow.width, flow.height);
    let mut grow = |x: f32, y: f32| {
        if x.is_finite() && y.is_finite() {
            right = right.max(x);
            bottom = bottom.max(y);
        }
    };
    if let Some(layer) = view.ink.as_deref() {
        for stroke in layer.strokes() {
            if let Some(bounds) = stroke.bounds() {
                grow(bounds.max.x, bounds.max.y);
            }
        }
    }
    if let Some(shapes) = view.shapes.as_deref() {
        for shape in shapes.shapes() {
            let bounds = notecraft_canvas::shape::bounds(shape);
            grow(bounds.max.x, bounds.max.y);
        }
    }
    (right, bottom)
}

/// Lay out the text of `view` at `zoom`.
fn lay_out(
    ui: &Ui,
    view: &PageView,
    zoom: f32,
    tokens: &ThemeTokens,
    session: &Session,
    pictures: &mut dyn PictureSource,
) -> Flow {
    let doc = notecraft_markdown::parse(&view.text);
    let runs = notecraft_markdown::split_containers(&view.text, &doc);
    let geometry: Vec<Container> = runs.iter().map(|run| view.container(&run.id)).collect();
    let tagged = notecraft_markdown::tags::tagged_items(&view.text, &doc);
    let input = flow::Input {
        text: &view.text,
        doc: &doc,
        runs: &runs,
        geometry: &geometry,
        cursor: None,
        preedit: "",
        objects: &view.objects,
        links: None,
        tags: Some(super::tag_view::TagInput {
            set: session.tags(),
            items: &tagged,
        }),
    };
    flow::layout(ui.painter(), &input, zoom, tokens, pictures)
}

impl PreviewUi {
    /// Draw `view` as one tall page, as wide as `ui` is, to be scrolled in the parent scroll
    /// area. `title` is the page's name. Pictures come from the folder of the page shown, so
    /// this is for a version of that page. Returns the response of the drawn page, named for
    /// screen readers (`label`) and holding the page's plain text.
    pub(crate) fn show_page(
        &mut self,
        ui: &mut Ui,
        view: &PageView,
        title: &str,
        label: &str,
        tokens: &ThemeTokens,
        session: &Session,
    ) -> egui::Response {
        let tokens = paper::page_tokens(view.style, tokens);
        let width = ui.available_width().max(80.0);
        let mut zoom = width / page_width(view);
        self.pictures
            .begin_frame(session.selection().page.as_deref());
        let flow = {
            let mut loader = PictureLoader {
                cache: &mut self.pictures,
                ctx: ui.ctx(),
                session,
            };
            let mut flow = lay_out(ui, view, zoom, &tokens, session, &mut loader);
            // Content placed past the edge of the paper: shrink the page to show all of it.
            let (right, _) = content_extent(view, &flow);
            if right * zoom > width * 1.02 && right.is_finite() {
                zoom = width / right;
                flow = lay_out(ui, view, zoom, &tokens, session, &mut loader);
            }
            flow
        };
        let (_, bottom) = content_extent(view, &flow);
        let height = (bottom.max(MIN_PAGE_HEIGHT) + BOTTOM_PAD) * zoom;
        let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Other, true, label.to_owned())
        });
        let plain = notecraft_markdown::parse(&view.text).plain_text();
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_value(plain.clone());
        });
        if ui.is_rect_visible(rect) {
            let ink = &mut self.ink;
            paint_page(
                ink,
                ui,
                rect,
                zoom,
                view,
                Some(title),
                "version",
                &flow,
                &tokens,
            );
        }
        response
    }

    /// Draw `view` as a thumbnail `size` points large: the top of the page, scaled to the
    /// width. The text layout is kept between frames (until `key`, the zoom, or the display
    /// scale changes), and nothing is laid out while the thumbnail is off screen.
    pub(crate) fn show_thumbnail(
        &mut self,
        ui: &mut Ui,
        key: &str,
        view: &PageView,
        size: egui::Vec2,
        tokens: &ThemeTokens,
        session: &Session,
    ) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let tokens = paper::page_tokens(view.style, tokens);
        let zoom = (size.x / page_width(view)).max(0.01);
        let pixels_bits = ui.ctx().pixels_per_point().to_bits();
        let fresh = self.laid.as_ref().is_some_and(|laid| {
            laid.key == key && laid.zoom_bits == zoom.to_bits() && laid.pixels_bits == pixels_bits
        });
        if !fresh {
            let flow = lay_out(ui, view, zoom, &tokens, session, &mut NoPictures);
            self.laid = Some(Laid {
                key: key.to_owned(),
                zoom_bits: zoom.to_bits(),
                pixels_bits,
                flow,
            });
        }
        if let Some(laid) = &self.laid {
            let flow = &laid.flow;
            paint_page(
                &mut self.ink,
                ui,
                rect,
                zoom,
                view,
                None,
                key,
                flow,
                &tokens,
            );
        }
        ui.painter().rect_stroke(
            rect,
            2.0,
            egui::Stroke::new(1.0, tokens.border),
            egui::StrokeKind::Inside,
        );
        response
    }
}

/// Paint the page whose top-left corner is `rect.min`, clipped to `rect`.
#[allow(clippy::too_many_arguments)]
fn paint_page(
    ink: &mut InkUi,
    ui: &Ui,
    rect: Rect,
    zoom: f32,
    view: &PageView,
    page_title: Option<&str>,
    key: &str,
    flow: &Flow,
    tokens: &ThemeTokens,
) {
    let painter = ui.painter_at(rect);
    let map = PageToScreen {
        origin: Pos2::new(rect.min.x, rect.min.y),
        zoom,
    };
    let visible = ink::visible_box(map, painter.clip_rect());
    let layer = view.ink.as_deref();
    paper::draw(&painter, rect, map, view.style, tokens);
    let paper_color = paper::paper_color(view.style, tokens);
    ink.paint_highlights(&painter, map, visible, Some(key), layer, None, paper_color);
    if let Some(text) = page_title {
        title::draw(&painter, map, text, ("", ""), tokens);
    }
    match zpaint::plan_for(&view.paint_order()) {
        None => {
            flow::paint(&painter, map, flow, tokens);
            if let Some(shapes) = view.shapes.as_deref() {
                for shape in shapes.shapes_in(visible) {
                    shape_ui::paint_shape(&painter, map, shape);
                }
            }
            ink.paint_pens(&painter, map, visible, Some(key), layer, None);
        }
        Some(plan) => {
            flow::paint_flow(&painter, map, flow, tokens, &plan.listed);
            let owners = flow.owner_ranges();
            for pass in &plan.passes {
                match pass {
                    zpaint::Pass::Layout(list) => {
                        for owner in list {
                            if let Some(ranges) = owners.get(owner) {
                                flow::paint_owner(&painter, map, flow, tokens, ranges);
                            }
                        }
                    }
                    zpaint::Pass::Shapes(ids) => {
                        if let Some(shapes) = view.shapes.as_deref() {
                            for shape in shapes.shapes_in(visible).filter(|s| ids.contains(&s.id)) {
                                shape_ui::paint_shape(&painter, map, shape);
                            }
                        }
                    }
                    zpaint::Pass::Ink(ids) => {
                        ink.draw_only(Some(ids.clone()), true);
                        ink.paint_pens(&painter, map, visible, Some(key), layer, None);
                        ink.draw_only(None, true);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passes(z: &str) -> Option<Vec<&'static str>> {
        let text = format!("Hi\n\n```notecraft-canvas\n{{\"format\":1,\"containers\":{{\"c1\":{{\"x\":10,\"y\":20,\"w\":300}}}},\"ink\":[{{\"id\":\"s1\",\"tool\":\"pen\",\"color\":\"#112233\",\"width\":2,\"points\":[[1,1,0.5],[5,5,0.5]]}}],{z}\"shapes\":[]}}\n```\n");
        let view = PageView::from_text(&text);
        zpaint::plan_for(&view.paint_order()).map(|plan| {
            plan.passes
                .iter()
                .map(|p| match p {
                    zpaint::Pass::Layout(_) => "layout",
                    zpaint::Pass::Shapes(_) => "shapes",
                    zpaint::Pass::Ink(_) => "ink",
                })
                .collect()
        })
    }

    #[test]
    fn a_version_or_thumbnail_follows_the_pages_z_list() {
        // The same plan the canvas draws: none for the default order.
        assert_eq!(passes(""), None);
        assert_eq!(
            passes("\"z\":[\"s1\",\"c1\"],"),
            Some(vec!["ink", "layout"])
        );
    }
}
