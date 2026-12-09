//! Extra windows (View > New Window, CV-12). Each one is an egui viewport that shows the same
//! session as the main window: a page list, the section tabs, and the canvas, with its own
//! choice of page. The session swaps in the window's selection while it is drawn and while the
//! commands it sends run (`Session::enter_window`), so every edit lands in the one shared text
//! and undo history, and the main window sees it at once. Where the integration cannot open
//! native windows (tests, the browser build) egui draws the window inside the main one.

use crate::i18n::{tr, tr_args};
use egui::{Rect, RichText, Ui};
use notecraft_engine::cmd::{ids, Map, Value};
use notecraft_engine::Session;

use crate::canvas::{self, CanvasUi};
use crate::nav::{self, NavUi};
use crate::ribbon::Clicked;
use crate::themes::ThemeTokens;
use crate::{bars, find_bar};

/// Width of the page list in an extra window, in points.
const SIDE_WIDTH: f32 = 200.0;
/// Height of the strip with the page name and the Close Window button.
const HEADER_HEIGHT: f32 = 28.0;

/// What an extra window remembers between frames besides its selection.
#[derive(Debug, Default)]
pub(crate) struct WindowUi {
    nav: NavUi,
    canvas: CanvasUi,
}

/// The title of the window: the page name and the notebook.
pub(crate) fn title(session: &Session) -> String {
    let page = session.current_page().map_or("", |p| p.title.as_str());
    let notebook = session.current_notebook().map_or("", |nb| nb.name.as_str());
    match (page.is_empty(), notebook.is_empty()) {
        (false, false) => tr_args(
            "window-title-page-notebook",
            &[("page", page.into()), ("notebook", notebook.into())],
        ),
        (false, true) => tr_args("window-title-page", &[("page", page.into())]),
        _ => tr("window-title"),
    }
}

/// The main window's title: the page shown, as OneNote shows "<Page> - OneNote", or just
/// NoteCraft with no page.
pub(crate) fn main_title(session: &Session) -> String {
    match session.current_page().map(|p| p.title.trim()) {
        Some(page) if !page.is_empty() => tr_args("window-title-page", &[("page", page.into())]),
        _ => tr("window-title"),
    }
}

/// Draw window `id` into `ui`, with its selection already in place in `session`. Pushes the
/// commands clicked onto `clicked`.
pub(crate) fn show(
    ui: &mut Ui,
    id: u32,
    session: &Session,
    state: &mut WindowUi,
    tokens: &ThemeTokens,
    clicked: &mut Vec<Clicked>,
) {
    let full = ui.max_rect();
    ui.painter().rect_filled(full, 0.0, tokens.canvas_bg);
    let header = Rect::from_min_size(full.min, egui::vec2(full.width(), HEADER_HEIGHT));
    ui.painter().rect_filled(header, 0.0, tokens.ribbon_bg);
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(header.shrink2(egui::vec2(8.0, 2.0))),
        |ui| {
            ui.horizontal_centered(|ui| {
                let name = session.current_page().map_or("", |p| p.title.as_str());
                ui.label(RichText::new(name).strong().color(tokens.ribbon_text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(tr("window-close-window")).clicked() {
                        let mut args = Map::new();
                        args.insert("id".to_owned(), Value::from(id));
                        clicked.push(Clicked {
                            command: ids::WINDOW_CLOSE,
                            args: Value::Object(args),
                        });
                    }
                });
            });
        },
    );
    let side = Rect::from_min_max(
        egui::pos2(full.min.x, header.max.y),
        egui::pos2((full.min.x + SIDE_WIDTH).min(full.max.x), full.max.y),
    );
    ui.painter().rect_filled(side, 0.0, tokens.sidebar_bg);
    ui.scope_builder(egui::UiBuilder::new().max_rect(side), |ui| {
        nav::page_list(ui, session, &mut state.nav, tokens, clicked);
    });
    let main = Rect::from_min_max(egui::pos2(side.max.x, header.max.y), full.max);
    let strip = Rect::from_min_size(
        main.min,
        egui::vec2(main.width(), nav::SECTION_STRIP_HEIGHT),
    );
    nav::section_tabs(ui, strip, session, &mut state.nav, tokens, clicked);
    let bar = Rect::from_min_size(
        egui::pos2(main.min.x, strip.max.y),
        egui::vec2(main.width(), bars::height(session)),
    );
    bars::show(ui, bar, session, tokens, clicked);
    let find = Rect::from_min_size(
        egui::pos2(main.min.x, bar.max.y),
        egui::vec2(main.width(), find_bar::height(session)),
    );
    find_bar::show(ui, find, session, tokens, clicked);
    let page = Rect::from_min_max(egui::pos2(main.min.x, find.max.y), main.max);
    canvas::show(ui, page, session, &mut state.canvas, tokens, clicked);
}
