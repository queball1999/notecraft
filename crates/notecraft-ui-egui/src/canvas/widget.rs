//! The canvas widget: scroll bars and the mouse wheel scroll the page; middle-drag and
//! Space+drag pan it; Ctrl+wheel and pinch zoom about the pointer.

use crate::i18n::tr;
use egui::containers::scroll_area::{DragScroll, ScrollSource};
use egui::{CursorIcon, PointerButton, Rect, ScrollArea, Sense, UiBuilder};
use notecraft_core::{Gesture, Vec2};
use notecraft_engine::cmd::{ids, Map, Value};
use notecraft_engine::selection::ObjectRef;
use notecraft_engine::{DrawTool, Session};

use super::{
    editing, flow, ink, link_picker, links, paper, picture_ui, pictures, ruler_ui, select_ui,
    shape_ui, title, touch_ui, zpaint, CanvasUi, PageToScreen,
};
use super::{spell_ui, stroke_menu};
use crate::ribbon::Clicked;
use crate::themes::ThemeTokens;

/// Top of the page notice, in page units: under the title area, above the text.
const NOTICE_TOP: f32 = 96.0;

/// The accessible name of the canvas, which UI tests look up.
pub fn label() -> String {
    tr("region-canvas")
}

/// Draw the canvas in `rect`. Zoom gestures are pushed onto `clicked` as `view.zoom`
/// commands. Returns the canvas width in points, for `view.zoom_page_width`.
pub fn show(
    ui: &mut egui::Ui,
    rect: Rect,
    session: &Session,
    state: &mut CanvasUi,
    tokens: &ThemeTokens,
    clicked: &mut Vec<Clicked>,
) -> f32 {
    state.follow_session(session.view().zoom_percent);
    let draw_with_touch = session.ink().draw_with_touch();
    let touch = apply_touch(ui, rect, session, state, clicked);
    let touch_busy = state.touch.busy();
    zoom_gestures(ui, rect, state, clicked);

    let zoom = state.viewport.zoom();
    let view_size = Vec2::new(rect.width(), rect.height()) / zoom;
    let style = session.page_style();
    // Text with no color of its own is Automatic: it reads on whatever color the page is.
    let page_tokens = paper::page_tokens(style, tokens);
    let tokens = &page_tokens;
    // The page text, laid out in flow layout (read-only). One seam: the page source text.
    let mut cache = std::mem::take(&mut state.pictures);
    cache.begin_frame(session.selection().page.as_deref());
    // A drag of the selection shows its pictures, files, and containers moving live.
    let live = state.select.live_move();
    cache.live = live.clone();
    // The strokes and shapes of that drag are drawn moving, by a pass of their own.
    let live_ink = state.select.live_ink();
    // Page links resolve against the pages of the notebook shown.
    let link_pages = state.link_index(session);
    let link_from = session.current_page_path().unwrap_or_default();
    // A notebook that is not a folder of pages (the sample notebooks) has no pages to point
    // at, and its links are drawn as ordinary links.
    let link_context = (!link_pages.is_empty()).then_some(flow::LinkContext {
        index: &link_pages,
        from: &link_from,
    });
    let page = session.current_page_source().map(|source| {
        let parsed = state.document(source);
        let mut geometry = state.edit.geometry(session, source.page_id, &parsed.runs);
        if let Some(live) = &live {
            for (container, run) in geometry.iter_mut().zip(&parsed.runs) {
                if let Some(pos) = live.pos_of(&ObjectRef::Container(run.id.clone())) {
                    container.pos = Some(notecraft_model::container::clamp_pos(pos));
                }
            }
        }
        let cursor = session.text_cursor();
        let preedit = if cursor.is_some() {
            state.edit.preedit.clone()
        } else {
            String::new()
        };
        let input = flow::Input {
            text: source.visible_text(),
            doc: &parsed.doc,
            runs: &parsed.runs,
            geometry: &geometry,
            cursor,
            preedit: &preedit,
            objects: session.page_objects(source.page_id),
            links: link_context,
            tags: Some(super::tag_view::TagInput {
                set: session.tags(),
                items: &parsed.tagged,
            }),
        };
        let mut loader = pictures::PictureLoader {
            cache: &mut cache,
            ctx: ui.ctx(),
            session,
        };
        let laid = flow::layout(ui.painter(), &input, zoom, tokens, &mut loader);
        (source.page_id, source.visible_text(), parsed, laid)
    });
    state.pictures = cache;
    let flow = page.as_ref().map(|(_, _, _, laid)| laid);
    // The paint order across kinds: `None` for the default (text, then shapes, then ink).
    let zplan = zpaint::plan(session);
    #[cfg(test)]
    {
        state.seen.boxes = match (&page, flow) {
            (Some((_, _, parsed, _)), Some(flow)) => select_ui::layout_boxes(flow, &parsed.runs),
            _ => Vec::new(),
        };
        state.seen.passes = zplan.as_ref().map(|plan| plan.passes.len());
        state.seen.live_ink = live_ink
            .as_ref()
            .map(|l| (l.sets.strokes.len(), l.sets.shapes.len(), l.delta));
    }
    // Find on page: the matches on screen, and a scroll to the current one when asked.
    let find = find_hits(session, flow);
    let scroll = session.find().scroll;
    if flow.is_some() && scroll != state.seen_find_scroll {
        state.seen_find_scroll = scroll;
        let target = find.current.and_then(|i| find.hits.get(i));
        if let Some(rect) = target.and_then(|rects| rects.first()) {
            state.scroll_to(*rect, view_size);
        }
    }
    let origin = state.viewport.origin();
    let extent = page_extent(
        content_extent(origin, view_size, style.paper_size.size()),
        flow.map(|flow| Vec2::new(flow.width, flow.height)),
    );
    let extent = extent * zoom;
    let notice = session.current_page_notice().map(|n| n.text.clone());
    let reader_text = match (&notice, &flow) {
        (Some(notice), Some(_)) => Some(format!("{notice}\n{}", state.reader_text())),
        (Some(notice), None) => Some(notice.clone()),
        (None, Some(_)) => Some(state.reader_text().to_owned()),
        (None, None) => None,
    };

    let mut area = ScrollArea::both()
        .id_salt("canvas")
        .auto_shrink(false)
        .content_margin(0.0)
        .scroll_source(ScrollSource {
            scroll_bar: true,
            drag: DragScroll::Never,
            mouse_wheel: true,
        });
    if std::mem::take(&mut state.force_offset) {
        let offset = origin * zoom;
        area = area.scroll_offset(egui::vec2(offset.x, offset.y));
    }
    let output = ui
        .scope_builder(UiBuilder::new().max_rect(rect), |ui| {
            area.show_viewport(ui, |ui, visible| {
                let content =
                    Rect::from_min_size(ui.max_rect().min, egui::vec2(extent.x, extent.y));
                let response = ui.allocate_rect(content, Sense::click_and_drag());
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Other, true, label())
                });
                let map = PageToScreen {
                    origin: content.min,
                    zoom,
                };
                state.last_map = Some((map, rect));
                let screen = visible.translate(content.min.to_vec2());
                // Screen readers get the visible part of the page, not the whole scrollable
                // content, so their highlight and their click land on screen.
                let shown = screen.intersect(ui.clip_rect());
                ui.ctx().accesskit_node_builder(response.id, |node| {
                    node.set_bounds(egui::accesskit::Rect {
                        x0: shown.min.x.into(),
                        y0: shown.min.y.into(),
                        x1: shown.max.x.into(),
                        y1: shown.max.y.into(),
                    });
                    if let Some(text) = &reader_text {
                        node.set_value(text.clone());
                    }
                });
                let paper_color = paper::paper_color(style, tokens);
                // While an Ink Replay runs, the ink drawn is the part of it replayed so far;
                // the page's own strokes are not touched.
                let replay_layer = session
                    .replay_strokes()
                    .map(notecraft_canvas::ink::InkLayer::from_strokes);
                let ink_layer = replay_layer.as_ref().or_else(|| session.current_ink());
                let frame = capture_ink(
                    ui,
                    &response,
                    session,
                    state,
                    map,
                    shown,
                    clicked,
                    touch_ui::TouchGate {
                        draw_with_touch,
                        roles: &touch.roles,
                    },
                    PageColors {
                        flow,
                        text: tokens.text,
                        paper: paper_color,
                    },
                );
                paper::draw(ui.painter(), screen, map, style, tokens);
                // Highlighter ink multiplies over the page content when the app installed the
                // paint callback (drawn after the text, below). Without it, the ink is an
                // opaque pre-blend above the paper and under the text.
                let multiply =
                    ink::InkUi::can_multiply(ui.ctx(), ink_layer, ink::visible_box(map, shown));
                if !multiply {
                    let paper = Some(paper_color);
                    paint_highlights(ui, session, state, map, shown, (&frame, ink_layer), paper);
                }
                // Dragged objects snap to the rule lines and to each other.
                let runs: &[notecraft_markdown::ContainerRun] =
                    page.as_ref().map_or(&[], |(_, _, parsed, _)| &parsed.runs);
                let pointer = ui
                    .input(|input| input.pointer.press_origin().or(input.pointer.hover_pos()))
                    .map(|at| map.page(at));
                let snap = select_ui::SnapContext::new(
                    ui,
                    session,
                    flow,
                    runs,
                    (zoom, ink::visible_box(map, shown)),
                    pointer,
                );
                let locked = session.selected_objects();
                // The ruler and the shapes get the pointer before the page text does.
                let replaying = session.replay().is_some();
                let ruler_took = !replaying
                    && ruler_ui::interact(
                        ui,
                        &response,
                        map,
                        session,
                        &mut state.ruler,
                        ink::visible_box(map, shown),
                        touch.twist(),
                        clicked,
                    );
                let took_pointer = ruler_took
                    || (!replaying
                        && !touch_busy
                        && shape_ui::interact(
                            ui,
                            &response,
                            map,
                            session,
                            &mut state.shapes,
                            &snap,
                            clicked,
                        ));
                if let Some(page) = session.current_page() {
                    let editable = session.page_is_editable(&page.id)
                        && session.ink().tool() == DrawTool::Type;
                    // The page's own created time, in local time (blank when it has none).
                    let created = session.page_created_display(&page.id).unwrap_or_default();
                    let into_body = title::show(
                        ui,
                        map,
                        (&page.id, &page.title),
                        editable,
                        &mut state.title,
                        (created.0.as_str(), created.1.as_str()),
                        tokens,
                        clicked,
                    );
                    if into_body {
                        // Enter or Down in the title: the caret goes to the body, which
                        // takes the keyboard.
                        response.request_focus();
                    }
                }
                if let Some((page_id, text, parsed, flow)) = &page {
                    paint_find(ui.painter(), map, &find, tokens);
                    match &zplan {
                        Some(plan) => {
                            flow::paint_flow(ui.painter(), map, flow, tokens, &plan.listed)
                        }
                        None => flow::paint(ui.painter(), map, flow, tokens),
                    }
                    let type_tool = session.ink().tool() == DrawTool::Type;
                    picture_ui::files(
                        ui,
                        map,
                        flow,
                        &mut state.pictures,
                        type_tool && session.page_is_editable(page_id),
                        &snap,
                        &locked,
                        clicked,
                    );
                    let on_picture = type_tool
                        && picture_ui::show(
                            ui,
                            map,
                            flow,
                            &mut state.pictures,
                            session.page_is_editable(page_id),
                            &snap,
                            &locked,
                            tokens,
                            clicked,
                        );
                    if response.clicked() && !on_picture {
                        state.pictures.selected = None;
                    }
                    if type_tool && !on_picture && (response.clicked() || response.double_clicked())
                    {
                        if let Some(pos) = response.interact_pointer_pos() {
                            state.remember_click(page_id, map.page(pos), flow);
                        }
                    }
                    let link_click = links::interact(ui, &response, session, flow, map, clicked);
                    let frame = editing::Frame {
                        session,
                        parsed,
                        text,
                        page: page_id,
                        flow,
                        map,
                        tokens,
                        panning: space_held(ui) || touch_busy,
                        link_click,
                    };
                    editing::publish_table(ui.ctx(), &frame);
                    let visible = {
                        let clip = ui.clip_rect();
                        let (a, b) = (map.page(clip.min), map.page(clip.max));
                        egui::Rect::from_min_max(egui::pos2(a.x, a.y), egui::pos2(b.x, b.y))
                    };
                    let caret = session.text_cursor().map(|c| c.head);
                    let marks = state.spell.marks(ui.ctx(), flow, session, visible, caret);
                    spell_ui::paint(ui.painter(), map, &marks);
                    spell_ui::interact(ui, &response, &frame, &marks, &mut state.spell, clicked);
                    stroke_menu::interact(
                        ui,
                        &response,
                        session,
                        page_id,
                        map,
                        state.spell.menu_open(),
                        &mut state.stroke_menu,
                        clicked,
                    );
                    let select_took = !took_pointer
                        && select_ui::interact(
                            ui,
                            &response,
                            map,
                            session,
                            flow,
                            &parsed.runs,
                            space_held(ui) || touch_busy,
                            &mut state.select,
                            clicked,
                        );
                    if !took_pointer && !select_took {
                        editing::interact(ui, &response, &frame, &mut state.edit, clicked);
                    }
                    if response.has_focus() {
                        editing::paint_caret(ui.painter(), map, flow, tokens);
                    }
                    link_picker::show(ui, session, flow, map, tokens, clicked);
                }
                if let Some(text) = &notice {
                    // A read-only or error line under the title (the page could not be read
                    // cleanly).
                    ui.painter().text(
                        map.pos(Vec2::new(flow::LEFT, NOTICE_TOP)),
                        egui::Align2::LEFT_TOP,
                        text,
                        egui::FontId::proportional(flow::BODY_SIZE * zoom),
                        tokens.accent,
                    );
                }
                state
                    .ink
                    .skip_strokes(live_ink.as_ref().map(|l| l.sets.strokes.clone()));
                let skip_shapes = live_ink.as_ref().map(|l| l.sets.shapes.clone());
                match &zplan {
                    None => {
                        shape_ui::paint_shapes(
                            ui,
                            map,
                            ink::visible_box(map, shown),
                            session,
                            &state.shapes,
                            (None, skip_shapes.as_deref()),
                        );
                        shape_ui::paint_overlay(ui, map, session, &state.shapes, tokens);
                        if multiply {
                            paint_highlights(
                                ui,
                                session,
                                state,
                                map,
                                shown,
                                (&frame, ink_layer),
                                None,
                            );
                        }
                        paint_pens(
                            ui,
                            &response,
                            session,
                            state,
                            map,
                            shown,
                            (&frame, ink_layer),
                            tokens,
                        );
                    }
                    Some(plan) => {
                        let flow = page.as_ref().map(|(_, _, _, laid)| laid);
                        paint_passes(
                            ui,
                            &response,
                            session,
                            state,
                            (map, shown),
                            (&frame, ink_layer),
                            (plan, flow, multiply),
                            skip_shapes.as_deref(),
                            tokens,
                        );
                    }
                }
                state.ink.skip_strokes(None);
                if let Some(live) = &live_ink {
                    paint_live_ink(
                        (ui, &response),
                        session,
                        state,
                        (map, shown),
                        (&frame, ink_layer, multiply),
                        (live, tokens),
                    );
                }
                select_ui::paint(ui, map, session, flow, runs, &state.select, tokens, shown);
                ruler_ui::paint(ui, map, session, tokens);
                if response.has_focus() {
                    // Keyboard focus: a ring just inside the visible part of the page.
                    let stroke = egui::Stroke::new(2.0, tokens.accent);
                    ui.painter().rect_stroke(
                        screen.shrink(1.0),
                        0.0,
                        stroke,
                        egui::StrokeKind::Inside,
                    );
                }
                response
            })
        })
        .inner;
    name_scroll_bars(ui.ctx(), output.id);

    // The scroll area owns the scroll position unless this frame pans by dragging.
    let offset = output.state.offset;
    state
        .viewport
        .set_origin(Vec2::new(offset.x, offset.y) / zoom);
    let response = output.inner;
    let space = space_held(ui);
    let panning = response.dragged_by(PointerButton::Middle)
        || (space && response.dragged_by(PointerButton::Primary));
    if panning {
        let delta = response.drag_delta();
        state.viewport.pan_by(Vec2::new(delta.x, delta.y));
        state.force_offset = true;
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    } else if space && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
    output.inner_rect.width()
}

/// Draw the passes of a page whose paint order is not the default (docs/markdown.md section
/// 3.4): each run of containers, pictures, and files; shapes; or ink in turn. The text that
/// flows was drawn before the page's overlays; the stroke being drawn, the eraser circle, and
/// the selected shape's handles go over everything.
#[allow(clippy::too_many_arguments)]
fn paint_passes(
    ui: &egui::Ui,
    response: &egui::Response,
    session: &Session,
    state: &mut CanvasUi,
    (map, shown): (PageToScreen, Rect),
    (frame, layer): (&InkFrame, Option<&notecraft_canvas::ink::InkLayer>),
    (plan, flow, multiply): (&zpaint::Plan, Option<&flow::Flow>, bool),
    skip_shapes: Option<&std::collections::HashSet<String>>,
    tokens: &ThemeTokens,
) {
    let visible = ink::visible_box(map, shown);
    let owner_ranges = flow.map(flow::Flow::owner_ranges).unwrap_or_default();
    let last_ink = plan
        .passes
        .iter()
        .rposition(|pass| matches!(pass, zpaint::Pass::Ink(_)));
    for (n, pass) in plan.passes.iter().enumerate() {
        match pass {
            zpaint::Pass::Layout(owners) => {
                let Some(flow) = flow else {
                    continue;
                };
                for owner in owners {
                    if let Some(ranges) = owner_ranges.get(owner) {
                        flow::paint_owner(ui.painter(), map, flow, tokens, ranges);
                    }
                }
            }
            zpaint::Pass::Shapes(ids) => {
                shape_ui::paint_shapes(
                    ui,
                    map,
                    visible,
                    session,
                    &state.shapes,
                    (Some(ids), skip_shapes),
                );
            }
            zpaint::Pass::Ink(ids) => {
                let last = last_ink == Some(n);
                state.ink.draw_only(Some(ids.clone()), last);
                if multiply {
                    paint_highlights(ui, session, state, map, shown, (frame, layer), None);
                }
                paint_pens(
                    ui,
                    response,
                    session,
                    state,
                    map,
                    shown,
                    (frame, layer),
                    tokens,
                );
                state.ink.draw_only(None, true);
            }
        }
    }
    if last_ink.is_none() {
        // No ink pass: still draw the stroke being drawn and the eraser circle.
        state.ink.draw_only(Some(Default::default()), true);
        if multiply {
            paint_highlights(ui, session, state, map, shown, (frame, layer), None);
        }
        paint_pens(
            ui,
            response,
            session,
            state,
            map,
            shown,
            (frame, layer),
            tokens,
        );
        state.ink.draw_only(None, true);
    }
    shape_ui::paint_overlay(ui, map, session, &state.shapes, tokens);
}

/// The strokes and shapes a drag moves, drawn where the drag would leave them: the page shifted
/// by the drag, with only those objects (the pass before skipped them). They are over the rest
/// while they move; none of them crosses the others' paint order, because they move together.
fn paint_live_ink(
    (ui, response): (&egui::Ui, &egui::Response),
    session: &Session,
    state: &mut CanvasUi,
    (map, shown): (PageToScreen, Rect),
    (frame, layer, multiply): (&InkFrame, Option<&notecraft_canvas::ink::InkLayer>, bool),
    (live, tokens): (&select_ui::LiveInk, &ThemeTokens),
) {
    let shifted = PageToScreen {
        origin: map.origin + egui::vec2(live.delta.x, live.delta.y) * map.zoom,
        zoom: map.zoom,
    };
    let visible = ink::visible_box(shifted, shown);
    shape_ui::paint_shapes(
        ui,
        shifted,
        visible,
        session,
        &state.shapes,
        (Some(&live.sets.shapes), None),
    );
    state.ink.draw_only(Some(live.sets.strokes.clone()), false);
    if multiply {
        paint_highlights(ui, session, state, shifted, shown, (frame, layer), None);
    }
    paint_pens(
        ui,
        response,
        session,
        state,
        shifted,
        shown,
        (frame, layer),
        tokens,
    );
    state.ink.draw_only(None, true);
}

/// The find on page matches on screen this frame.
struct FindHits {
    /// Each match as the page rectangles it covers.
    hits: Vec<Vec<Rect>>,
    /// Index of the current match.
    current: Option<usize>,
}

/// The matches of the find bar's query, when the bar is open.
fn find_hits(session: &Session, flow: Option<&flow::Flow>) -> FindHits {
    let state = session.find();
    let hits = match flow {
        Some(flow) if state.open && !state.query.is_empty() => flow.find_rects(&state.query),
        _ => Vec::new(),
    };
    let current = state.current_of(hits.len());
    FindHits { hits, current }
}

/// Highlight every match, and mark the current one more strongly. Under the text.
fn paint_find(painter: &egui::Painter, map: PageToScreen, find: &FindHits, tokens: &ThemeTokens) {
    let clip = painter.clip_rect();
    let others = crate::themes::mix(tokens.canvas_bg, tokens.accent, 0.3);
    let current = crate::themes::mix(tokens.canvas_bg, tokens.accent, 0.7);
    for (index, rects) in find.hits.iter().enumerate() {
        let is_current = find.current == Some(index);
        for rect in rects {
            let screen = Rect::from_min_max(
                map.pos(Vec2::new(rect.min.x, rect.min.y)),
                map.pos(Vec2::new(rect.max.x, rect.max.y)),
            );
            if !screen.intersects(clip) {
                continue;
            }
            let fill = if is_current { current } else { others };
            painter.rect_filled(screen, 2.0, fill);
            if is_current {
                painter.rect_stroke(
                    screen,
                    2.0,
                    egui::Stroke::new(1.5, tokens.accent),
                    egui::StrokeKind::Outside,
                );
            }
        }
    }
}

/// What one frame of ink capture found, for the two paint passes.
struct InkFrame {
    tool: DrawTool,
    /// The pen or highlighter style while one is drawing.
    style: Option<notecraft_engine::PenStyle>,
    /// The stroke being drawn, if any.
    preview: Option<Vec<notecraft_core::InkPoint>>,
}

/// Capture strokes and eraser drags. The tools work only while they are the active tool; Space
/// held means the user is panning, so none of them starts.
#[allow(clippy::too_many_arguments)]
fn capture_ink(
    ui: &egui::Ui,
    response: &egui::Response,
    session: &Session,
    state: &mut CanvasUi,
    map: PageToScreen,
    shown: Rect,
    clicked: &mut Vec<Clicked>,
    gate: touch_ui::TouchGate<'_>,
    colors: PageColors<'_>,
) -> InkFrame {
    let tool = session.ink().tool();
    let style = match tool {
        DrawTool::Pen => Some(session.ink().pen()),
        DrawTool::Highlighter => Some(session.ink().highlighter()),
        DrawTool::Type
        | DrawTool::Eraser
        | DrawTool::Shape
        | DrawTool::Lasso
        | DrawTool::InsertSpace => None,
    };
    let capture_tool = match (tool, style) {
        // A replay is view-only: no pen, eraser, or shape starts while it runs.
        _ if space_held(ui) || session.replay().is_some() => ink::Tool::Off,
        (DrawTool::Eraser, _) => ink::Tool::Erase(
            session.ink().eraser().id(),
            session.ink().eraser_size().id(),
        ),
        (_, Some(style)) => ink::Tool::Draw(style),
        _ => ink::Tool::Off,
    };
    let layer_id = ui.layer_id();
    let ctx = ui.ctx().clone();
    if crate::ribbon::eyedropper_active(&ctx) {
        // The Eyedropper takes the next click on the page: ink under it gives its color.
        // Escape or a click elsewhere ends it.
        ctx.set_cursor_icon(CursorIcon::Crosshair);
        let escape = ctx.input(|input| input.key_pressed(egui::Key::Escape));
        if escape {
            crate::ribbon::set_eyedropper(&ctx, false);
        } else if response.clicked() {
            if let Some(at) = response.interact_pointer_pos() {
                let page = map.page(at);
                clicked.push(eyedropper_click(page, map.zoom, &colors));
                crate::ribbon::set_eyedropper(&ctx, false);
            }
        }
        return InkFrame {
            tool,
            style: None,
            preview: None,
        };
    }
    // A press on the ruler's body moves the ruler; a stroke starts beside it.
    let can_start = |at: egui::Pos2| {
        shown.contains(at)
            && ctx.layer_id_at(at) == Some(layer_id)
            && !ruler_ui::body_contains(session, map, at)
    };
    let capture = state
        .ink
        .capture(ui, map, capture_tool, can_start, &gate, clicked);
    if tool != DrawTool::Type && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
    }
    // The stroke in progress is drawn the way the ruler will lay it down.
    let preview = capture
        .preview
        .map(|points| ruler_ui::snapped_preview(session, map, points));
    InkFrame {
        tool,
        style,
        preview,
    }
}

/// What the Eyedropper can read besides ink: the laid out page text and the paper color.
struct PageColors<'a> {
    flow: Option<&'a flow::Flow>,
    /// The color of text with no color of its own.
    text: egui::Color32,
    paper: egui::Color32,
}

/// The `draw.eyedropper` command for a click at page position `page`. The reach is a few
/// screen pixels, so thin ink is easy to hit at any zoom.
fn eyedropper_click(page: Vec2, zoom: f32, colors: &PageColors<'_>) -> Clicked {
    let round = |v: f32| (f64::from(v) * 100.0).round() / 100.0;
    let mut args = notecraft_engine::cmd::Map::new();
    args.insert("x".to_owned(), round(page.x).into());
    args.insert("y".to_owned(), round(page.y).into());
    args.insert("radius".to_owned(), round(4.0 / zoom.max(0.01)).into());
    // With no ink there, the page gives its color: the text under the point, else the paper.
    let under = colors
        .flow
        .and_then(|flow| flow.text_color_at(page, colors.text))
        .unwrap_or(colors.paper);
    let text = format!("#{:02X}{:02X}{:02X}", under.r(), under.g(), under.b());
    args.insert("page_color".to_owned(), text.into());
    Clicked {
        command: notecraft_engine::cmd::ids::DRAW_EYEDROPPER,
        args: notecraft_engine::cmd::Value::Object(args),
    }
}

/// The highlighter pass: under the page text.
fn paint_highlights(
    ui: &egui::Ui,
    session: &Session,
    state: &mut CanvasUi,
    map: PageToScreen,
    shown: Rect,
    (frame, layer): (&InkFrame, Option<&notecraft_canvas::ink::InkLayer>),
    paper: Option<egui::Color32>,
) {
    let preview = frame
        .preview
        .as_deref()
        .zip(frame.style)
        .filter(|_| frame.tool == DrawTool::Highlighter);
    let visible = ink::visible_box(map, shown);
    let page = session.selection().page.as_deref();
    match paper {
        Some(paper) => {
            state
                .ink
                .paint_highlights(ui.painter(), map, visible, page, layer, preview, paper)
        }
        None => {
            state
                .ink
                .paint_highlights_multiply(ui.painter(), map, visible, page, layer, preview)
        }
    }
}

/// The pen pass: over the page text, and the eraser's circle at the pointer.
fn paint_pens(
    ui: &egui::Ui,
    response: &egui::Response,
    session: &Session,
    state: &mut CanvasUi,
    map: PageToScreen,
    shown: Rect,
    (frame, layer): (&InkFrame, Option<&notecraft_canvas::ink::InkLayer>),
    tokens: &ThemeTokens,
) {
    let preview = frame
        .preview
        .as_deref()
        .zip(frame.style)
        .filter(|_| frame.tool == DrawTool::Pen);
    state.ink.paint_pens(
        ui.painter(),
        map,
        ink::visible_box(map, shown),
        session.selection().page.as_deref(),
        layer,
        preview,
    );
    if frame.tool == DrawTool::Eraser
        && state.ink.finishing()
        && response.hovered()
        && !space_held(ui)
    {
        let hover = ui.input(|input| input.pointer.hover_pos());
        if let Some(at) = hover.filter(|at| shown.contains(*at)) {
            let radius = ink::eraser_reach_px(
                session.ink().eraser().id(),
                session.ink().eraser_size().id(),
            );
            ui.painter()
                .circle_stroke(at, radius, egui::Stroke::new(1.0, tokens.text));
        }
    }
}

/// Ctrl+wheel and pinch over the canvas zoom about the pointer.
fn zoom_gestures(ui: &egui::Ui, rect: Rect, state: &mut CanvasUi, clicked: &mut Vec<Clicked>) {
    // Two fingers on a touch screen are the touch recognizer's: egui's own multi-touch zoom
    // would zoom a second time.
    if ui.input(|input| input.multi_touch().is_some()) {
        return;
    }
    let (factor, pointer) = ui.input(|input| (input.zoom_delta(), input.pointer.hover_pos()));
    let Some(pointer) = pointer.filter(|_| factor != 1.0 && ui.rect_contains_pointer(rect)) else {
        return;
    };
    let anchor = pointer - rect.min;
    if let Some(percent) = state.zoom_gesture(Vec2::new(anchor.x, anchor.y), factor) {
        push_zoom(clicked, percent);
    }
}

fn push_zoom(clicked: &mut Vec<Clicked>, percent: u16) {
    let mut args = Map::new();
    args.insert("percent".to_owned(), Value::from(percent));
    clicked.push(Clicked {
        command: ids::VIEW_ZOOM,
        args: Value::Object(args),
    });
}

/// Read this frame's touches (PR 3.10) and apply the pan and pinch zoom they ask for, before
/// the page is laid out. The ruler's twist is left in the returned frame for the ruler.
fn apply_touch(
    ui: &egui::Ui,
    rect: Rect,
    session: &Session,
    state: &mut CanvasUi,
    clicked: &mut Vec<Clicked>,
) -> touch_ui::TouchFrame {
    let map = state.last_map.map(|(map, _)| map);
    // A finger that lands on the ruler is the ruler's (it drags it), and two fingers on it
    // twist it.
    let on_ruler =
        |at: egui::Pos2| map.is_some_and(|map| ruler_ui::body_contains(session, map, at));
    let draw = session.ink().draw_with_touch();
    let frame = state.touch.begin_frame(ui, rect, draw, on_ruler, on_ruler);
    for gesture in &frame.gestures {
        match *gesture {
            Gesture::Pan { delta } => {
                state.viewport.pan_by(delta);
                state.force_offset = true;
            }
            Gesture::Zoom { factor, center } => {
                let anchor = Vec2::new(center.x - rect.min.x, center.y - rect.min.y);
                if let Some(percent) = state.zoom_gesture(anchor, factor) {
                    push_zoom(clicked, percent);
                }
            }
            Gesture::Twist { .. } | Gesture::Tap { .. } | Gesture::Cancel => {}
        }
    }
    if !frame.gestures.is_empty() {
        ui.ctx().request_repaint();
    }
    frame
}

/// Name the scroll bars, which egui leaves unlabeled, so a screen reader says which one it is.
/// egui gives the bar for axis `d` (0 horizontal, 1 vertical) the id `area.with(d)`; a bar not
/// shown this frame is skipped so no empty node is made for it.
fn name_scroll_bars(ctx: &egui::Context, area: egui::Id) {
    for (axis, name) in [
        (0_usize, tr("a11y-scroll-horizontal")),
        (1, tr("a11y-scroll-vertical")),
    ] {
        let id = area.with(axis);
        if ctx.read_response(id).is_some() {
            ctx.accesskit_node_builder(id, |node| node.set_label(name.as_str()));
        }
    }
}

/// Space is down and no text field has focus (Space+drag pans). The canvas itself may have
/// focus: a Space typed in the text still types, and a drag with Space down pans.
fn space_held(ui: &egui::Ui) -> bool {
    !ui.ctx().text_edit_focused() && ui.input(|input| input.key_down(egui::Key::Space))
}

/// How far the scroll bars reach, in page units: the paper, if it has a fixed size, and
/// always one screen beyond what is shown, so the page can grow right and down as in
/// OneNote.
fn content_extent(origin: Vec2, view: Vec2, paper: Option<Vec2>) -> Vec2 {
    let paper = paper.unwrap_or_default();
    Vec2::new(
        paper.x.max(origin.x + 2.0 * view.x),
        paper.y.max(origin.y + 2.0 * view.y),
    )
}

/// The scroll extent once the content is known: it grows to the right and bottom edge of
/// the content, even past the paper (CV-06).
fn page_extent(base: Vec2, content: Option<Vec2>) -> Vec2 {
    match content {
        Some(c) => Vec2::new(base.x.max(c.x), base.y.max(c.y)),
        None => base,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_grows_past_the_paper_with_a_container_placed_beyond_it() {
        let view = Vec2::new(800.0, 600.0);
        let paper = Some(Vec2::new(816.0, 1344.0));
        let base = content_extent(Vec2::ZERO, view, paper);
        assert_eq!(base, Vec2::new(1600.0, 1344.0));
        let grown = page_extent(base, Some(Vec2::new(2100.0, 3000.0)));
        assert_eq!(grown, Vec2::new(2100.0, 3000.0));
        // Content inside the paper changes nothing.
        assert_eq!(page_extent(base, Some(Vec2::new(300.0, 400.0))), base);
        assert_eq!(page_extent(base, None), base);
    }

    #[test]
    fn content_reaches_one_screen_past_the_view_or_the_paper() {
        let view = Vec2::new(800.0, 600.0);
        assert_eq!(
            content_extent(Vec2::ZERO, view, None),
            Vec2::new(1600.0, 1200.0)
        );
        assert_eq!(
            content_extent(Vec2::new(100.0, 0.0), view, Some(Vec2::new(816.0, 1344.0))),
            Vec2::new(1700.0, 1344.0)
        );
    }
}
