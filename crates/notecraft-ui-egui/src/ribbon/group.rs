//! One ribbon group: its columns of buttons and the group name under them. A group that does
//! not fit the window collapses, as in OneNote: large buttons become small buttons with
//! labels, then small icon-only buttons, then the whole group becomes one dropdown button
//! showing its name that opens the group's controls in a popup. Groups collapse from the right
//! and expand again as the window widens ([`fit`]).

use craft_ui::buttons::IconButton;
use egui::{Align, Align2, FontId, Id, Layout, Order, Popup, Rect, Ui, UiBuilder, Vec2};

use super::button::{self, SMALL_HEIGHT};
use super::gallery;
use super::spec::{Button, Column, Gallery, Group, Size};
use super::{tools, Clicked, KeyFrame, Look, BODY_HEIGHT};
use crate::icons::IconColors;

/// Height of the group name row.
const NAME_HEIGHT: f32 = 16.0;
/// Space between buttons and columns.
const GAP: f32 = 2.0;
/// Space a group takes after its content: the gap, the separator line, and the gap after it.
pub(super) const SEPARATOR: f32 = 9.0;
/// Least width of a group, so its name has room.
const MIN_WIDTH: f32 = 40.0;
/// Room kept at each side of a group name.
const NAME_PAD: f32 = 8.0;

/// Height of the buttons area of a group.
pub(super) const CONTENT_HEIGHT: f32 = BODY_HEIGHT - NAME_HEIGHT - 8.0;

/// How far a group has collapsed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Level {
    /// As designed.
    Full,
    /// Large buttons are small buttons with labels.
    Small,
    /// Every button is icon-only.
    Icons,
    /// The whole group is one dropdown button.
    Dropdown,
    /// Not on the ribbon: the group is in the More Options button's popup, as a dropdown.
    Overflow,
}

impl Level {
    pub(super) const ALL: [Level; 4] = [Level::Full, Level::Small, Level::Icons, Level::Dropdown];
}

/// A column as drawn at some level.
enum Col {
    Gallery(&'static Gallery),
    Tools { compact: bool },
    Stack(Vec<(&'static Button, Size)>),
    Rows(Vec<Vec<(&'static Button, Size)>>),
    Large(&'static Button),
}

/// The columns of `group` at `level` (not [`Level::Dropdown`], which draws them as Full in
/// its popup).
fn columns(group: &'static Group, level: Level, look: Look<'_>) -> Vec<Col> {
    let shrink = match level {
        Level::Full | Level::Dropdown | Level::Overflow => None,
        Level::Small => Some(Size::Small),
        Level::Icons => Some(Size::IconOnly),
    };
    let icons = level == Level::Icons;
    let mut out = Vec::new();
    // Large buttons that became small ones stack up to three to a column.
    let mut pending: Vec<(&'static Button, Size)> = Vec::new();
    let flush = |out: &mut Vec<Col>, pending: &mut Vec<(&'static Button, Size)>| {
        if !pending.is_empty() {
            out.push(Col::Stack(std::mem::take(pending)));
        }
    };
    for column in group.columns {
        match column {
            Column::Gallery(gallery) => {
                flush(&mut out, &mut pending);
                out.push(Col::Gallery(gallery));
            }
            Column::Tools => {
                flush(&mut out, &mut pending);
                if !look.tools.is_empty() {
                    out.push(Col::Tools { compact: icons });
                }
            }
            Column::Large(large) => match shrink {
                None => {
                    flush(&mut out, &mut pending);
                    out.push(Col::Large(large));
                }
                Some(size) => {
                    pending.push((large, size));
                    if pending.len() == 3 {
                        flush(&mut out, &mut pending);
                    }
                }
            },
            Column::Stack(buttons) => {
                flush(&mut out, &mut pending);
                out.push(Col::Stack(
                    buttons
                        .iter()
                        .take(3)
                        .map(|b| (b, if icons { Size::IconOnly } else { b.size }))
                        .collect(),
                ));
            }
            Column::Rows(rows) => {
                flush(&mut out, &mut pending);
                out.push(Col::Rows(
                    rows.iter()
                        .take(3)
                        .map(|row| {
                            row.iter()
                                .map(|b| (b, if icons { Size::IconOnly } else { b.size }))
                                .collect()
                        })
                        .collect(),
                ));
            }
        }
    }
    flush(&mut out, &mut pending);
    out
}

fn col_width(ui: &Ui, col: &Col, look: Look<'_>) -> f32 {
    match col {
        Col::Gallery(g) => gallery::width(g),
        Col::Tools { compact } => tools::width(look, *compact),
        Col::Large(b) => button::width(ui, b, Size::Large),
        Col::Stack(buttons) => buttons
            .iter()
            .map(|(b, size)| button::width(ui, b, *size))
            .fold(0.0, f32::max),
        Col::Rows(rows) => rows
            .iter()
            .map(|row| {
                let widths: f32 = row
                    .iter()
                    .map(|(b, size)| button::width(ui, b, *size))
                    .sum();
                widths + (row.len().saturating_sub(1)) as f32
            })
            .fold(0.0, f32::max),
    }
}

/// Width of the columns, side by side.
fn cols_width(ui: &Ui, cols: &[Col], look: Look<'_>) -> f32 {
    let sum: f32 = cols.iter().map(|col| col_width(ui, col, look)).sum();
    sum + cols.len().saturating_sub(1) as f32 * GAP
}

/// The dropdown button of a collapsed group: its size and its laid out name.
fn dropdown_size(ui: &Ui, group: &Group) -> (Vec2, std::sync::Arc<egui::Galley>) {
    let galley = button::large_label(ui, group.title());
    let width = button::large_width(galley.size().x);
    (egui::vec2(width, CONTENT_HEIGHT), galley)
}

/// Width of `group` at `level`, without the separator after it: its buttons, but at least as
/// wide as its name.
pub(super) fn width(ui: &Ui, group: &'static Group, level: Level, look: Look<'_>) -> f32 {
    let content = if level == Level::Dropdown {
        dropdown_size(ui, group).0.x
    } else {
        cols_width(ui, &columns(group, level, look), look)
    };
    let name = ui
        .painter()
        .layout_no_wrap(
            group.title(),
            FontId::proportional(11.0),
            egui::Color32::PLACEHOLDER,
        )
        .size()
        .x;
    content.max(name + NAME_PAD).max(MIN_WIDTH)
}

/// The level of each group so that all of them fit `available` points. When even all
/// dropdowns are too wide, the groups from the right go to the More Options button, which
/// takes `more_width`. `widths[i][l]` is the
/// width of group `i` at level `l` (separator not counted). Groups collapse one step at a
/// time from the right: first every group that can goes to small buttons, then to icons,
/// then to a dropdown, each pass from the rightmost group and only while the row is too wide
/// and the step makes the group narrower.
pub(super) fn fit(widths: &[[f32; 4]], available: f32, more_width: f32) -> Vec<Level> {
    let mut levels = vec![Level::Full; widths.len()];
    let mut total: f32 = widths.iter().map(|w| at(w, Level::Full) + SEPARATOR).sum();
    for step in [Level::Small, Level::Icons, Level::Dropdown] {
        for (w, level) in widths.iter().zip(levels.iter_mut()).rev() {
            if total <= available {
                return levels;
            }
            let (now, next) = (at(w, *level), at(w, step));
            if next < now {
                total -= now - next;
                *level = step;
            }
        }
    }
    if total > available {
        let budget = available - more_width - SEPARATOR;
        for (w, level) in widths.iter().zip(levels.iter_mut()).rev() {
            if total <= budget {
                break;
            }
            total -= at(w, *level) + SEPARATOR;
            *level = Level::Overflow;
        }
    }
    levels
}

/// The width in `widths` for `level` (nothing for a group in More Options).
pub(super) fn at(widths: &[f32; 4], level: Level) -> f32 {
    widths.get(level as usize).copied().unwrap_or(0.0)
}

/// Width of every group of `groups` at every level.
pub(super) fn all_widths(ui: &Ui, groups: &'static [Group], look: Look<'_>) -> Vec<[f32; 4]> {
    groups
        .iter()
        .map(|group| Level::ALL.map(|level| width(ui, group, level, look)))
        .collect()
}

/// Width of the More Options button.
pub(super) fn overflow_width(ui: &Ui) -> f32 {
    button::large_width(
        button::large_label(ui, crate::i18n::tr("ribbon-more-options"))
            .size()
            .x,
    )
}

/// The More Options button of a ribbon too narrow for its groups, drawn into `area`: its
/// popup shows the `hidden` groups, each as the dropdown it would be on the ribbon.
pub(super) fn overflow(
    ui: &mut Ui,
    hidden: &[&'static Group],
    area: Rect,
    look: Look<'_>,
    keys: &KeyFrame,
    out: &mut Vec<Clicked>,
) {
    let label = crate::i18n::tr("ribbon-more-options");
    let galley = button::large_label(ui, label.clone());
    let size = egui::vec2(button::large_width(galley.size().x), CONTENT_HEIGHT);
    let rect = Rect::from_min_size(area.min, size);
    let style = button::style(look.tokens);
    let response = ui
        .push_id("ribbon_more_groups", |ui| {
            ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                IconButton::new(&label, size, &style).show(ui, |ui, rect, color| {
                    for dx in [-8.0, 0.0, 8.0] {
                        ui.painter().circle_filled(
                            egui::pos2(rect.center().x + dx, rect.min.y + 22.0),
                            2.0,
                            color,
                        );
                    }
                    let pos =
                        egui::pos2(rect.center().x - galley.size().x / 2.0, rect.min.y + 42.0);
                    ui.painter().galley(pos, galley.clone(), color);
                })
            })
            .inner
        })
        .inner;
    let response = crate::a11y::plain_button(response);
    let names: Vec<String> = hidden.iter().map(|group| group.title()).collect();
    let description = names.join(", ");
    response.ctx.accesskit_node_builder(response.id, |node| {
        node.set_description(description);
    });
    // A key tip code for a button in a hidden group runs a plain command, or opens the popup.
    let mut open = response.clicked();
    if let Some(button) = hidden
        .iter()
        .flat_map(|group| group.buttons())
        .find(|b| keys.pressed(b))
    {
        if button.menu.is_none() || button.menu.is_split() {
            out.push(Clicked::new(button.command, button.args));
        } else {
            open = true;
        }
    }
    let before = out.len();
    let response = response.on_hover_text(label);
    let max_width = (ui.ctx().content_rect().width() - 24.0).max(200.0);
    flyout(ui, &response, open, |ui| {
        // The hidden groups as they are with room, wrapped into rows.
        let widths: Vec<f32> = hidden
            .iter()
            .map(|group| width(ui, group, Level::Full, look))
            .collect();
        let row_height = CONTENT_HEIGHT + NAME_HEIGHT + 4.0;
        let (mut x, mut y, mut across) = (0.0_f32, 0.0_f32, 0.0_f32);
        let mut places = Vec::new();
        for w in &widths {
            if x > 0.0 && x + w > max_width {
                x = 0.0;
                y += row_height;
            }
            places.push((x, y));
            x += w + SEPARATOR;
            across = across.max(x);
        }
        let size = egui::vec2(across, y + row_height);
        let (area, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        for ((group, w), (x, y)) in hidden.iter().zip(widths).zip(places) {
            let slot = Rect::from_min_size(area.min + egui::vec2(x, y), egui::vec2(w, row_height));
            show(ui, group, Level::Full, slot, look, keys, out);
        }
        out.len() > before
    });
}

/// Draw `group` at `level` into `rect` (as wide as [`width`] said, [`BODY_HEIGHT`] tall at
/// most).
pub(super) fn show(
    ui: &mut Ui,
    group: &'static Group,
    level: Level,
    rect: Rect,
    look: Look<'_>,
    keys: &KeyFrame,
    out: &mut Vec<Clicked>,
) {
    ui.push_id(("ribbon_group", group.name), |ui| {
        let content = Rect::from_min_size(rect.min, egui::vec2(rect.width(), CONTENT_HEIGHT));
        if level == Level::Dropdown {
            dropdown(ui, group, content, look, keys, out);
        } else {
            let cols = columns(group, level, look);
            draw_columns(ui, &cols, content, look, keys, out);
        }
        let name = Rect::from_min_size(
            egui::pos2(rect.min.x, content.max.y + GAP),
            egui::vec2(rect.width(), NAME_HEIGHT),
        );
        ui.painter().text(
            name.center(),
            Align2::CENTER_CENTER,
            group.title(),
            FontId::proportional(11.0),
            look.tokens.text_muted,
        );
    });
}

/// Draw `cols` centered in `area`, each at its computed place.
fn draw_columns(
    ui: &mut Ui,
    cols: &[Col],
    area: Rect,
    look: Look<'_>,
    keys: &KeyFrame,
    out: &mut Vec<Clicked>,
) {
    let mut x = area.min.x + ((area.width() - cols_width(ui, cols, look)) / 2.0).max(0.0);
    for col in cols {
        let w = col_width(ui, col, look);
        let slot = Rect::from_min_size(egui::pos2(x, area.min.y), egui::vec2(w, area.height()));
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(slot)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
                draw_column(ui, col, look, keys, out);
            },
        );
        x += w + GAP;
    }
}

fn draw_column(ui: &mut Ui, col: &Col, look: Look<'_>, keys: &KeyFrame, out: &mut Vec<Clicked>) {
    match col {
        Col::Gallery(gallery) => gallery::show(ui, gallery, look, keys, out),
        Col::Tools { compact } => {
            ui.horizontal_top(|ui| {
                if *compact {
                    tools::show_compact(ui, look, out);
                } else {
                    tools::show(ui, look, CONTENT_HEIGHT, out);
                }
            });
        }
        Col::Large(large) => {
            button::show_sized(ui, large, Size::Large, look, keys, CONTENT_HEIGHT, out);
        }
        Col::Stack(buttons) => {
            for (b, size) in buttons {
                button::show_sized(ui, b, *size, look, keys, SMALL_HEIGHT, out);
            }
        }
        Col::Rows(rows) => {
            for row in rows {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    for (b, size) in row {
                        button::show_sized(ui, b, *size, look, keys, SMALL_HEIGHT, out);
                    }
                });
            }
        }
    }
}

/// A collapsed group: one button with the group's icon and name, and a popup with the
/// group's controls as they are when there is room.
fn dropdown(
    ui: &mut Ui,
    group: &'static Group,
    area: Rect,
    look: Look<'_>,
    keys: &KeyFrame,
    out: &mut Vec<Clicked>,
) {
    let (size, galley) = dropdown_size(ui, group);
    let rect = Rect::from_center_size(egui::pos2(area.center().x, area.min.y + size.y / 2.0), size);
    let icon = group.buttons().next().map(|b| b.icon);
    let style = button::style(look.tokens);
    let response = ui
        .scope_builder(UiBuilder::new().max_rect(rect), |ui| {
            IconButton::new(&group.title(), size, &style).show(ui, |ui, rect, color| {
                let colors = IconColors {
                    fg: color,
                    accent: look.tokens.accent,
                };
                if let Some(icon) = icon {
                    let slot = Rect::from_center_size(
                        egui::pos2(rect.center().x, rect.min.y + 6.0 + 16.0),
                        Vec2::splat(32.0),
                    );
                    crate::icons::paint(ui.painter(), slot, icon, colors);
                }
                let galley_size = galley.size();
                let pos = egui::pos2(rect.center().x - galley_size.x / 2.0, rect.min.y + 42.0);
                let mut arrow = egui::pos2(rect.center().x, rect.max.y - 7.0);
                if let Some(last) = galley.rows.last() {
                    let line = last.rect().translate(pos.to_vec2());
                    arrow = egui::pos2(line.max.x + 7.0, line.center().y);
                }
                ui.painter().galley(pos, galley.clone(), color);
                button::chevron(ui, arrow, color);
            })
        })
        .inner;
    let response = crate::a11y::plain_button(response);
    // A screen reader hears the controls the popup holds.
    let names: Vec<String> = group.buttons().map(Button::text).collect();
    if !names.is_empty() {
        let description = names.join(", ");
        response.ctx.accesskit_node_builder(response.id, |node| {
            node.set_description(description);
        });
    }

    // A key tip code for a button inside runs a plain command at once, and opens the popup
    // for a button that has a menu.
    let mut open = response.clicked();
    if let Some(button) = group.buttons().find(|b| keys.pressed(b)) {
        if button.menu.is_none() || button.menu.is_split() {
            out.push(Clicked::new(button.command, button.args));
        } else {
            open = true;
        }
    }
    if !keys.tips.is_empty() {
        let codes: Vec<&str> = group.buttons().filter_map(|b| keys.tip(b)).collect();
        if !codes.is_empty() {
            super::keytips::paint_tip(ui, response.rect.center_bottom(), &codes.join(" "), look);
        }
    }
    let before = out.len();
    let response = response.on_hover_text(group.title());
    flyout(ui, &response, open, |ui| {
        let cols = columns(group, Level::Full, look);
        let width = cols_width(ui, &cols, look);
        let (area, _) =
            ui.allocate_exact_size(egui::vec2(width, CONTENT_HEIGHT), egui::Sense::hover());
        draw_columns(ui, &cols, area, look, keys, out);
        out.len() > before
    });
}

/// The ribbon flyout open now, if any: the id of the button it hangs from.
fn open_flyout(ctx: &egui::Context) -> Option<Id> {
    ctx.data(|data| data.get_temp::<Option<Id>>(Id::new("ribbon_flyout")))
        .flatten()
}

fn set_flyout(ctx: &egui::Context, id: Option<Id>) {
    ctx.data_mut(|data| data.insert_temp(Id::new("ribbon_flyout"), id));
}

/// A panel under `anchor` that `toggle` opens and closes, holding `content`. It is a plain
/// area, not a menu popup, because the buttons inside open menu popups of their own and egui
/// keeps only one of those open at a time. `content` returns true once something ran, which
/// closes the flyout; so do Esc and a click outside it (while no menu inside is open).
fn flyout(ui: &Ui, anchor: &egui::Response, toggle: bool, content: impl FnOnce(&mut Ui) -> bool) {
    let ctx = ui.ctx();
    let id = anchor.id;
    let mut open = open_flyout(ctx) == Some(id);
    if toggle {
        open = !open;
        set_flyout(ctx, open.then_some(id));
    }
    if !open {
        return;
    }
    let menu_was_open = Popup::is_any_open(ctx);
    let mut done = false;
    let area = egui::Area::new(id.with("flyout"))
        .order(Order::Foreground)
        .fixed_pos(anchor.rect.left_bottom())
        .constrain(true)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style())
                .show(ui, |ui| done = content(ui))
                .response
        });
    let pressed_outside = ctx.input(|input| {
        input.pointer.any_pressed()
            && input
                .pointer
                .interact_pos()
                .is_some_and(|pos| !area.response.rect.contains(pos) && !anchor.rect.contains(pos))
    });
    let escape = ctx.input(|input| input.key_pressed(egui::Key::Escape));
    if done || escape || (pressed_outside && !menu_was_open) {
        set_flyout(ctx, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: [[f32; 4]; 3] = [
        [100.0, 80.0, 60.0, 50.0],
        [100.0, 100.0, 70.0, 50.0],
        [100.0, 70.0, 70.0, 50.0],
    ];

    fn total(levels: &[Level]) -> f32 {
        W.iter()
            .zip(levels)
            .filter(|(_, l)| **l != Level::Overflow)
            .map(|(w, l)| at(w, *l) + SEPARATOR)
            .sum()
    }

    #[test]
    fn everything_stays_full_when_it_fits() {
        assert_eq!(fit(&W, 1000.0, 40.0), vec![Level::Full; 3]);
    }

    #[test]
    fn groups_collapse_from_the_right_and_expand_with_width() {
        let mut last = vec![Level::Full; 3];
        let mut width = 1000.0;
        while width > 0.0 {
            let levels = fit(&W, width, 40.0);
            // Narrower never expands a group.
            assert!(levels.iter().zip(&last).all(|(a, b)| a >= b), "{width}");
            // It fits whenever it can, and the leftmost group is the last to collapse.
            if total(&[Level::Dropdown; 3]) <= width {
                assert!(total(&levels) <= width, "{width}");
            } else {
                // Too narrow: what shows plus the More Options button fits, if anything does.
                let shown = levels.iter().filter(|l| **l != Level::Overflow).count();
                assert!(
                    shown == 0 || total(&levels) + 40.0 + SEPARATOR <= width,
                    "{width}"
                );
            }
            last = levels;
            width -= 5.0;
        }
        let levels = fit(&W, 330.0, 40.0);
        assert!(levels.windows(2).all(|pair| pair[1] >= pair[0]));
    }

    #[test]
    fn groups_that_cannot_fit_go_to_more_options_from_the_right() {
        let levels = fit(&W, 120.0, 40.0);
        assert_eq!(
            levels,
            vec![Level::Dropdown, Level::Overflow, Level::Overflow]
        );
    }

    #[test]
    fn a_step_that_does_not_shrink_is_skipped() {
        let levels = fit(&W, 300.0, 40.0);
        // The middle group's small step would not shrink it.
        assert_ne!(levels.get(1), Some(&Level::Small));
    }
}
