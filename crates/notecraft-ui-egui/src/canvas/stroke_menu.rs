//! The menu of an ink stroke (IN-13): a right click on a stroke opens a small menu with Replay
//! from Here, which runs `draw.ink_replay { from: <stroke id> }`: the strokes before it are
//! already drawn and the replay plays on from it, as OneNote's Replay from Here does.

use egui::{Area, Frame, Id, Order, Pos2};
use notecraft_engine::cmd::{ids, Map, Value};
use notecraft_engine::Session;

use super::PageToScreen;
use crate::i18n::tr;
use crate::ribbon::Clicked;

/// How far from a stroke's edge a right click still picks it, in screen points.
const REACH: f32 = 5.0;

/// The open menu: where it is and the stroke it is for.
#[derive(Debug)]
struct Open {
    pos: Pos2,
    stroke: String,
}

/// State kept between frames.
#[derive(Debug, Default)]
pub(super) struct StrokeMenu {
    open: Option<Open>,
}

/// The topmost stroke of `page` at the screen point `screen`, if any.
fn stroke_at(session: &Session, page: &str, map: PageToScreen, screen: Pos2) -> Option<String> {
    let layer = session.ink().layer(page)?;
    let radius = REACH / map.zoom.max(0.01);
    layer
        .topmost_at(map.page(screen), radius)
        .map(str::to_owned)
}

/// Open the menu on a right click over a stroke, draw it, and send what is chosen. `other_menu`
/// says that another menu took this click.
pub(super) fn interact(
    ui: &egui::Ui,
    response: &egui::Response,
    session: &Session,
    page: &str,
    map: PageToScreen,
    other_menu: bool,
    state: &mut StrokeMenu,
    clicked: &mut Vec<Clicked>,
) {
    if response.secondary_clicked() {
        state.open = None;
        if let (false, Some(screen)) = (other_menu, response.interact_pointer_pos()) {
            if let Some(stroke) = stroke_at(session, page, map, screen) {
                state.open = Some(Open {
                    pos: screen,
                    stroke,
                });
            }
        }
    }
    let Some(open) = &state.open else {
        return;
    };
    let ctx = ui.ctx();
    let mut close = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    let area = Area::new(Id::new("stroke_menu"))
        .order(Order::Foreground)
        .fixed_pos(open.pos)
        .show(ctx, |ui| {
            Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_min_width(160.0);
                if ui.button(tr("canvas-replay-from-here")).clicked() {
                    let mut args = Map::new();
                    args.insert("enabled".to_owned(), Value::from(true));
                    args.insert("from".to_owned(), Value::from(open.stroke.as_str()));
                    clicked.push(Clicked {
                        command: ids::DRAW_INK_REPLAY,
                        args: Value::Object(args),
                    });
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
        state.open = None;
    }
}
