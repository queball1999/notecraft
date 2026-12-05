//! The ribbon: a tab strip over a body of groups, rendered from the data in [`spec`]. Every
//! button runs a command by id; the ribbon returns what was clicked and the shell dispatches
//! it (AGENTS.md section 4). A button whose command is Coming Soon says so in its tooltip, and
//! clicking it shows the Coming Soon toast.
//!
//! The chevron at the body's lower right opens Ribbon Display Options, as in OneNote: the
//! classic or the simplified layout ([`simplified`], `view.ribbon.layout`), and how much shows
//! (`view.ribbon.show`): always, tabs only, or nothing until the pointer reaches the top of
//! the window (full-screen mode). Ctrl+F1 and a double click on a tab switch between always
//! and tabs only. With tabs only, clicking a tab shows its groups over the page until a button
//! is used or the user clicks elsewhere. Key tips are in [`keytips`].

mod backstage;
mod button;
mod combo;
mod gallery;
mod group;
pub(crate) mod keytips;
mod menus;
mod picker;
pub(crate) mod qat;
mod shapes;
mod simplified;
pub mod spec;
mod tab;
pub(crate) mod tools;

pub(crate) use button::style as button_style;
pub(crate) use menus::{recent_colors, set_recent_colors};
pub(crate) use tools::{eyedropper_active, set_eyedropper};

use crate::i18n::{tr, tr_args};
use craft_ui::buttons::IconButton;
use egui::{
    Id, Key, Order, Popup, PopupCloseBehavior, Rect, Sense, SetOpenCommand, Stroke, Ui, UiBuilder,
};
use notecraft_engine::cmd::{ids, CommandId, Registry, Value};
use notecraft_engine::recent::Recents;
use notecraft_engine::view::{RibbonLayout, RibbonShow};

use crate::about::AppInfo;
use crate::themes::ThemeTokens;
use keytips::{Action, KeyTips, Mode};
use spec::{str_arg, tab_at, Arg, Button, TabKind, CONTEXT_TABS, TABS};

/// Height of the tab strip, in points.
pub const TAB_STRIP_HEIGHT: f32 = 26.0;
/// Height of the classic body under the tab strip, in points.
pub const BODY_HEIGHT: f32 = 96.0;
/// Total height of the classic ribbon.
pub const HEIGHT: f32 = qat::HEIGHT + TAB_STRIP_HEIGHT + BODY_HEIGHT;
/// Room kept at the right of the body for the display options chevron.
const CHEVRON_WIDTH: f32 = 28.0;
/// How close to the top of the window the pointer must come to show a full-screen ribbon.
const REVEAL_EDGE: f32 = 6.0;

/// Height of the body for `layout`.
pub fn body_height(layout: RibbonLayout) -> f32 {
    match layout {
        RibbonLayout::Classic => BODY_HEIGHT,
        RibbonLayout::Simplified => simplified::BODY_HEIGHT,
    }
}

/// Height the ribbon takes from the window for `layout` and `show`.
pub fn height(layout: RibbonLayout, show: RibbonShow) -> f32 {
    match show {
        RibbonShow::Always => qat::HEIGHT + TAB_STRIP_HEIGHT + body_height(layout),
        RibbonShow::TabsOnly => qat::HEIGHT + TAB_STRIP_HEIGHT,
        RibbonShow::FullScreen => 0.0,
    }
}

/// What the ribbon needs to draw itself.
#[derive(Clone, Copy)]
pub struct Look<'a> {
    pub tokens: &'a ThemeTokens,
    pub registry: &'a Registry,
    /// The installed font families for the font box; empty until they are known.
    pub fonts: &'a [String],
    /// The rule lines style of the current page (its `view.rule_lines` id), marked in the Rule
    /// Lines menu.
    pub rule_lines: &'static str,
    /// Whether new pages start with rule lines (`draw.always_rule_lines`), checked in the Format
    /// Background menu.
    pub always_rule_lines: bool,
    /// The pen in use (the Draw tab's Pen is the tool): its color as 0xRRGGBB and its width in
    /// points. The pen, color, and thickness menus mark the entry that matches.
    pub pen: Option<ActivePen>,
    /// The Draw tab's pens and highlighters, in order, and the one in use.
    pub tools: &'a [ToolView],
    pub selected_tool: Option<usize>,
    /// Whether Undo and Redo have a step; the quick access buttons are disabled when not.
    pub can_undo: bool,
    pub can_redo: bool,
    /// Whether Back and Forward have a page to go to.
    pub can_back: bool,
    pub can_forward: bool,
    /// The command ids on the Quick Access Toolbar, in order.
    pub quick_access: &'a [String],
    /// The Quick Access Toolbar is shown below the ribbon instead of above it.
    pub quick_access_below: bool,
    /// The page shown is a `.notecraft` page that can be converted to markdown; the File Info
    /// page then offers the Convert to Markdown button.
    pub can_convert: bool,
    /// How the notebook shown is stored: `Some(true)` for OneNote format, `Some(false)` for a
    /// Markdown folder, `None` for a sample notebook (the File Info page offers the format
    /// switch only for a notebook on disk).
    pub storage_onenote: Option<bool>,
    /// Drawing is not available (the notebook shown is stored in OneNote format): the Draw
    /// tab is disabled, with a tooltip that says why.
    pub drawing_blocked: bool,
    /// The note tags of the gallery in their order (default and custom, hidden ones left out):
    /// the Tags gallery and its list are built from these.
    pub tags: &'a [notecraft_markdown::TagDef],
    /// The id of the shape preset the shape tool draws, while the shape tool is in use. The
    /// Shapes gallery marks that cell.
    pub shape: Option<&'static str>,
    /// The ruler is shown (the Ruler button is raised).
    pub ruler: bool,
    /// Draw with Touch is on (its button is raised).
    pub draw_with_touch: bool,
    /// Ink to Shape is on (its button is raised).
    pub ink_to_shape: bool,
    /// An Ink Replay is running (its button is raised).
    pub replay: bool,
    /// The Lasso Select tool is in use.
    pub lasso: bool,
    /// The Insert Space tool is in use.
    pub insert_space: bool,
    /// View > Snap to Grid is on.
    pub snap_to_grid: bool,
    /// View > Alignment Guides is on.
    pub alignment_guides: bool,
    /// The caret is in a table: the Table Layout tab shows, and `header` says whether the
    /// table has a header row (the Header Row button is raised).
    pub table: Option<TableLook>,
    /// Spelling check is on (the Spelling button is raised).
    pub spelling: bool,
}

/// What the Table Layout tab needs to know about the table around the caret.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableLook {
    pub header: bool,
}

/// One pen or highlighter of the Draw tab's list, as the ribbon draws it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolView {
    pub highlighter: bool,
    /// RGBA.
    pub color: [u8; 4],
    pub width_pt: f32,
    /// The pencil or a textured pen; plain for the rest.
    pub texture: notecraft_core::InkTexture,
}

/// The pen the Draw tab has selected, for marking it in the menus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActivePen {
    pub tool: ActiveTool,
    /// The color as 0xRRGGBB and the width in points; unused by the eraser.
    pub color: u32,
    pub width_pt: f32,
    /// The id of the texture of the pen (empty for a plain pen, a highlighter, and the eraser).
    pub texture: &'static str,
}

/// Which Draw tab tool is in use, for marking its menu entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveTool {
    Pen,
    Highlighter,
    /// The eraser, with its mode id (`stroke` or `point`) and its size id.
    Eraser(&'static str, &'static str),
}

/// A command a ribbon button or menu item asked to run.
#[derive(Clone, Debug, PartialEq)]
pub struct Clicked {
    pub command: CommandId,
    pub args: Value,
}

impl Clicked {
    fn new(command: CommandId, args: &[Arg]) -> Self {
        Self {
            command,
            args: spec::args_value(args),
        }
    }
}

/// Key tip state for one frame of the body: the codes to draw and a button a code pressed.
struct KeyFrame {
    tips: Vec<(&'static Button, String)>,
    press: Option<&'static Button>,
}

impl KeyFrame {
    fn tip(&self, button: &'static Button) -> Option<&str> {
        self.tips
            .iter()
            .find(|(b, _)| std::ptr::eq(*b, button))
            .map(|(_, code)| code.as_str())
    }

    fn pressed(&self, button: &'static Button) -> bool {
        self.press.is_some_and(|b| std::ptr::eq(b, button))
    }
}

/// Ribbon state: the selected tab, the File backstage, the collapsed-ribbon peek, and key
/// tips.
#[derive(Debug)]
pub struct Ribbon {
    /// Index into [`TABS`] of the selected group tab.
    selected: usize,
    /// The highlighted backstage entry while the File backstage is open.
    backstage: Option<usize>,
    /// While collapsed: the selected tab's groups show over the page.
    peek: bool,
    /// In full-screen mode: the ribbon shows over the page.
    revealed: bool,
    /// The layout and show mode of the frame being drawn, for the display options menu.
    layout: RibbonLayout,
    show_mode: RibbonShow,
    keytips: KeyTips,
}

/// The index of the Home tab: the first tab with groups.
fn home_tab() -> usize {
    TABS.iter()
        .position(|tab| matches!(tab.kind, TabKind::Groups(_)))
        .unwrap_or(0)
}

impl Default for Ribbon {
    fn default() -> Self {
        Self {
            selected: home_tab(),
            backstage: None,
            peek: false,
            revealed: false,
            layout: RibbonLayout::default(),
            show_mode: RibbonShow::default(),
            keytips: KeyTips::default(),
        }
    }
}

impl Ribbon {
    pub fn new() -> Self {
        Self::default()
    }

    /// The name of the selected tab.
    pub fn selected(&self) -> String {
        tab_at(self.selected).map_or_else(String::new, |tab| tab.title())
    }

    /// Select a group tab by name. Returns false for unknown names and for File.
    pub fn select(&mut self, name: &str) -> bool {
        match TABS.iter().chain(CONTEXT_TABS).position(|tab| {
            (tab.name == name || tab.title() == name) && matches!(tab.kind, TabKind::Groups(_))
        }) {
            Some(index) => {
                self.selected = index;
                true
            }
            None => false,
        }
    }

    pub fn backstage_open(&self) -> bool {
        self.backstage.is_some()
    }

    pub fn open_backstage(&mut self) {
        self.backstage = Some(0);
        self.peek = false;
    }

    pub fn close_backstage(&mut self) {
        self.backstage = None;
    }

    /// Whether the groups show over the page while the ribbon is collapsed.
    pub fn peeking(&self) -> bool {
        self.peek
    }

    /// Whether key tips are showing.
    pub fn key_tips_showing(&self) -> bool {
        self.keytips.mode != Mode::Off
    }

    /// Whether a full-screen ribbon is showing over the page.
    pub fn revealed(&self) -> bool {
        self.revealed
    }

    /// Draw the ribbon into `ui`, [`height`] tall. In full-screen mode it takes no room: it
    /// shows over the page while the pointer is at the top of `window` or over the ribbon.
    /// Returns the commands clicked this frame.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        look: Look<'_>,
        layout: RibbonLayout,
        show: RibbonShow,
    ) -> Vec<Clicked> {
        // More Colors opens the Colors dialog, which stays up after its menu closes.
        let mut dialog = Vec::new();
        menus::colors_dialog(ui.ctx(), look, &mut dialog);
        let mut out = self.show_bar(ui, look, layout, show);
        out.extend(dialog);
        out
    }

    fn show_bar(
        &mut self,
        ui: &mut Ui,
        look: Look<'_>,
        layout: RibbonLayout,
        show: RibbonShow,
    ) -> Vec<Clicked> {
        self.layout = layout;
        self.show_mode = show;
        if show != RibbonShow::FullScreen {
            self.revealed = false;
            return self.draw(ui, look, show == RibbonShow::TabsOnly);
        }
        self.peek = false;
        let ctx = ui.ctx().clone();
        let window = ctx.content_rect();
        let pointer = ctx.input(|input| input.pointer.latest_pos());
        if pointer.is_some_and(|pos| pos.y <= window.min.y + REVEAL_EDGE) {
            self.revealed = true;
        }
        if !self.revealed {
            return Vec::new();
        }
        let size = egui::vec2(
            window.width(),
            qat::HEIGHT + TAB_STRIP_HEIGHT + body_height(layout),
        );
        let mut out = Vec::new();
        let area = egui::Area::new(Id::new("ribbon_reveal"))
            .order(Order::Foreground)
            .fixed_pos(window.min)
            .show(&ctx, |ui| {
                let rect = Rect::from_min_size(ui.max_rect().min, size);
                ui.painter().rect_filled(rect, 0.0, look.tokens.ribbon_bg);
                ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                    out = self.draw(ui, look, false);
                });
                ui.allocate_rect(rect, Sense::hover());
            });
        // It stays while the pointer is over it or one of its menus is open, and goes once a
        // command runs or on Esc.
        let over = pointer.is_some_and(|pos| area.response.rect.contains(pos));
        let menu_open = Popup::is_any_open(&ctx);
        let escape = ctx.input(|input| input.key_pressed(Key::Escape));
        if escape || !(over || menu_open) || (!out.is_empty() && !menu_open) {
            self.revealed = false;
        }
        out
    }

    /// The tab strip and, unless `collapsed`, the body; with `collapsed`, a peek over the page.
    fn draw(&mut self, ui: &mut Ui, look: Look<'_>, collapsed: bool) -> Vec<Clicked> {
        let mut out = Vec::new();
        let ctx = ui.ctx().clone();
        if !collapsed {
            self.peek = false;
        }
        // A contextual tab goes away with its context.
        if look.table.is_none() && self.selected >= TABS.len() {
            self.selected = home_tab();
            self.peek = false;
        }
        let mut press = None;
        match self.keytips.update(&ctx, self.selected) {
            Some(Action::OpenBackstage) => self.open_backstage(),
            Some(Action::SelectTab(index)) => {
                self.selected = index;
                self.peek = collapsed;
            }
            Some(Action::Press(button)) => press = Some(button),
            None => {}
        }

        // The toolbar strip sits above the tabs, or below the body (below the tabs when the
        // ribbon is collapsed to its tabs); the ribbon takes the same height either way.
        let full = ui.max_rect();
        let strip_size = |height: f32| egui::vec2(full.width(), height);
        let (qat_strip, strip) = if look.quick_access_below {
            let strip = Rect::from_min_size(full.min, strip_size(TAB_STRIP_HEIGHT));
            let qat_top = if collapsed {
                strip.max.y
            } else {
                full.max.y - qat::HEIGHT
            };
            let qat_strip =
                Rect::from_min_size(egui::pos2(full.min.x, qat_top), strip_size(qat::HEIGHT));
            (qat_strip, strip)
        } else {
            let qat_strip = Rect::from_min_size(full.min, strip_size(qat::HEIGHT));
            let strip = Rect::from_min_size(
                egui::pos2(full.min.x, qat_strip.max.y),
                strip_size(TAB_STRIP_HEIGHT),
            );
            (qat_strip, strip)
        };
        // The bottom of what shows when only the tabs do.
        let chrome = strip.union(qat_strip);
        let selected = (!collapsed || self.peek).then_some(self.selected);
        let tab_tips = self.keytips.mode == Mode::Tabs;
        if let Some(event) = tab::show_strip(ui, strip, selected, tab_tips, look) {
            if event.double_clicked {
                out.push(Clicked::new(ids::VIEW_RIBBON_TOGGLE, &[]));
                self.peek = false;
            } else if event.file {
                self.open_backstage();
            } else {
                // Clicking the open tab of a collapsed ribbon closes the peek.
                self.peek = collapsed && !(self.peek && event.index == self.selected);
                self.selected = event.index;
            }
        }

        out.extend(qat::show(ui, qat_strip, look));

        let keys = KeyFrame {
            tips: match self.keytips.mode {
                Mode::Buttons(_) => keytips::tips_for_tab(self.selected),
                _ => Vec::new(),
            },
            press,
        };
        if !collapsed {
            let bottom = if look.quick_access_below {
                qat_strip.min.y
            } else {
                full.max.y
            };
            let body = Rect::from_min_max(
                egui::pos2(full.min.x, strip.max.y),
                egui::pos2(full.max.x, bottom),
            );
            self.body(ui, body, look, &keys, &mut out);
        } else if self.peek {
            let area = egui::Area::new(Id::new("ribbon_peek"))
                .order(Order::Foreground)
                .fixed_pos(chrome.left_bottom())
                .show(&ctx, |ui| {
                    let body = Rect::from_min_size(
                        ui.max_rect().min,
                        egui::vec2(strip.width(), body_height(self.layout)),
                    );
                    self.body(ui, body, look, &keys, &mut out);
                    ui.allocate_rect(body, Sense::hover());
                });
            let inside = area.response.rect.union(chrome);
            let clicked_outside = ctx.input(|input| {
                input.pointer.any_pressed()
                    && input
                        .pointer
                        .interact_pos()
                        .is_some_and(|pos| !inside.contains(pos))
            });
            let escape = ctx.input(|input| input.key_pressed(Key::Escape));
            if !out.is_empty() || clicked_outside || escape {
                self.peek = false;
            }
        }
        ui.advance_cursor_after_rect(if collapsed {
            Rect::from_min_max(full.min, chrome.max)
        } else {
            full
        });
        out
    }

    /// The selected tab's groups and the collapse chevron, drawn into `body`.
    fn body(
        &mut self,
        ui: &mut Ui,
        body: Rect,
        look: Look<'_>,
        keys: &KeyFrame,
        out: &mut Vec<Clicked>,
    ) {
        let tokens = look.tokens;
        ui.painter().rect_filled(body, 0.0, tokens.ribbon_bg);
        ui.painter().hline(
            body.x_range(),
            body.max.y - 0.5,
            Stroke::new(1.0, tokens.border),
        );
        let groups = match tab_at(self.selected).map(|tab| tab.kind) {
            Some(TabKind::Groups(groups)) => groups,
            _ => &[],
        };
        let mut inner = body.shrink2(egui::vec2(6.0, 3.0));
        inner.max.x -= CHEVRON_WIDTH;
        let blocked = look.drawing_blocked
            && tab_at(self.selected).is_some_and(|tab| tab.name == "ribbon-tab-draw");
        let layout = self.layout;
        let shown = ui.add_enabled_ui(!blocked, |ui| match layout {
            RibbonLayout::Classic => {
                // Groups that do not fit collapse from the right (see `group`); only when
                // even all of them collapsed are too wide does the row scroll.
                let widths = group::all_widths(ui, groups, look);
                let more_width = group::overflow_width(ui);
                let levels = group::fit(&widths, inner.width(), more_width);
                let total: f32 = widths
                    .iter()
                    .zip(&levels)
                    .filter(|(_, level)| **level != group::Level::Overflow)
                    .map(|(w, level)| group::at(w, *level) + group::SEPARATOR)
                    .sum::<f32>()
                    + if levels.contains(&group::Level::Overflow) {
                        more_width
                    } else {
                        0.0
                    };
                ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
                    egui::ScrollArea::horizontal()
                        .id_salt("ribbon_body")
                        .show(ui, |ui| {
                            let (row, _) = ui.allocate_exact_size(
                                egui::vec2(total.max(inner.width()), BODY_HEIGHT - 6.0),
                                Sense::hover(),
                            );
                            let mut x = row.min.x;
                            let mut hidden = Vec::new();
                            for ((group, level), w) in groups.iter().zip(levels).zip(&widths) {
                                if level == group::Level::Overflow {
                                    hidden.push(group);
                                    continue;
                                }
                                let w = group::at(w, level);
                                let rect = Rect::from_min_size(
                                    egui::pos2(x, row.min.y),
                                    egui::vec2(w, row.height()),
                                );
                                group::show(ui, group, level, rect, look, keys, out);
                                x += w + 4.0;
                                ui.painter().vline(
                                    x,
                                    (row.min.y + 4.0)..=(row.max.y - 2.0),
                                    Stroke::new(1.0, tokens.border),
                                );
                                x += group::SEPARATOR - 4.0;
                            }
                            if !hidden.is_empty() {
                                let area = Rect::from_min_size(
                                    egui::pos2(x, row.min.y),
                                    egui::vec2(more_width, row.height()),
                                );
                                group::overflow(ui, &hidden, area, look, keys, out);
                            }
                        });
                });
            }
            RibbonLayout::Simplified => simplified::show(ui, inner, groups, look, keys, out),
        });
        if blocked {
            shown.response.on_hover_text(tr("ribbon-draw-blocked-tip"));
        }

        // While peeking, pin the ribbon open; otherwise open Ribbon Display Options.
        let peeking = self.peek;
        let label = if peeking {
            tr("ribbon-pin")
        } else {
            tr("ribbon-display-options")
        };
        let chevron = Rect::from_min_size(
            egui::pos2(body.max.x - CHEVRON_WIDTH + 2.0, body.max.y - 24.0),
            egui::vec2(22.0, 20.0),
        );
        let style = button::style(tokens);
        let response = ui
            .scope_builder(UiBuilder::new().max_rect(chevron), |ui| {
                IconButton::new(&label, chevron.size(), &style).show(ui, |ui, rect, color| {
                    let c = rect.center();
                    let points = if peeking {
                        // A pin: head and point.
                        vec![
                            c + egui::vec2(-4.0, -2.0),
                            c + egui::vec2(4.0, -2.0),
                            c + egui::vec2(0.0, -2.0),
                            c + egui::vec2(0.0, 5.0),
                        ]
                    } else {
                        // A down chevron, as in OneNote.
                        vec![
                            c + egui::vec2(-4.0, -2.0),
                            c + egui::vec2(0.0, 2.0),
                            c + egui::vec2(4.0, -2.0),
                        ]
                    };
                    ui.painter()
                        .add(egui::Shape::line(points, Stroke::new(1.5, color)));
                })
            })
            .inner;
        let response = crate::a11y::plain_button(response);
        if peeking {
            if response
                .on_hover_text(tr_args(
                    "ribbon-pin-tooltip",
                    &[("label", label.as_str().into())],
                ))
                .clicked()
            {
                out.push(Clicked::new(
                    ids::VIEW_RIBBON_SHOW,
                    &[str_arg("mode", "always")],
                ));
                self.peek = false;
            }
            return;
        }
        let toggle = response.clicked().then_some(SetOpenCommand::Toggle);
        let response = response.on_hover_text(label);
        let (layout, show) = (self.layout, self.show_mode);
        Popup::menu(&response)
            .open_memory(toggle)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| display_options(ui, layout, show, look, out));
    }

    /// Draw the File backstage over the whole window. Returns the commands clicked.
    pub fn show_backstage(
        &mut self,
        ui: &mut Ui,
        look: Look<'_>,
        recents: &Recents,
        about: &AppInfo,
    ) -> Vec<Clicked> {
        let mut out = Vec::new();
        backstage::show(self, ui, look, recents, about, &mut out);
        out
    }

    /// Open the File backstage on the entry that runs `command`, if it has one.
    pub fn open_backstage_on(&mut self, command: CommandId) {
        self.backstage = Some(backstage::index_of(command).unwrap_or(0));
    }
}

/// Ribbon Display Options: Ribbon Layout and Show Ribbon, the current choices checked.
fn display_options(
    ui: &mut Ui,
    layout: RibbonLayout,
    show: RibbonShow,
    look: Look<'_>,
    out: &mut Vec<Clicked>,
) {
    ui.spacing_mut().item_spacing.y = 1.0;
    menus::heading(ui, &tr("ribbon-layout-heading"));
    for (choice, label) in [
        (RibbonLayout::Classic, tr("ribbon-layout-classic")),
        (RibbonLayout::Simplified, tr("ribbon-layout-simplified")),
    ] {
        if menus::choice(ui, &label, layout == choice, look).clicked() {
            out.push(Clicked::new(
                ids::VIEW_RIBBON_LAYOUT,
                &[str_arg("layout", choice.id())],
            ));
            ui.close();
        }
    }
    ui.separator();
    menus::heading(ui, &tr("ribbon-show-heading"));
    for (choice, label) in [
        (RibbonShow::FullScreen, tr("ribbon-show-full-screen")),
        (RibbonShow::TabsOnly, tr("ribbon-show-tabs-only")),
        (RibbonShow::Always, tr("ribbon-show-always")),
    ] {
        if menus::choice(ui, &label, show == choice, look).clicked() {
            out.push(Clicked::new(
                ids::VIEW_RIBBON_SHOW,
                &[str_arg("mode", choice.id())],
            ));
            ui.close();
        }
    }
}
