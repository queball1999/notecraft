//! The tab strip above the ribbon body.

use craft_ui::tabs::Tab;
use egui::{Color32, CornerRadius, FontId, Rect, Stroke, Ui};

use super::spec::{TabKind, CONTEXT_TABS, TABS};
use super::{keytips, Look};
use crate::themes::contrast::{contrast_ratio, AA_NORMAL_TEXT};
use crate::themes::mix;

const TAB_PADDING: f32 = 12.0;

/// A click on a tab.
pub(super) struct TabEvent {
    pub(super) index: usize,
    pub(super) file: bool,
    pub(super) double_clicked: bool,
}

/// Draw the tab strip. `selected` is the tab drawn as open, if any; `tips` shows each tab's
/// key tip letter.
pub(super) fn show_strip(
    ui: &mut Ui,
    strip: Rect,
    selected: Option<usize>,
    tips: bool,
    look: Look<'_>,
) -> Option<TabEvent> {
    let t = look.tokens;
    ui.painter().rect_filled(strip, 0.0, t.ribbon_tab_bg);
    // On a colored strip (OneNote 2016 and 2019) the tab names use the accent text color.
    let colored_strip = contrast_ratio(t.ribbon_text, t.ribbon_tab_bg) < AA_NORMAL_TEXT;
    let strip_text = if colored_strip {
        t.accent_text
    } else {
        t.ribbon_text
    };
    let radius = t.radius;
    let top_corners = CornerRadius {
        nw: radius,
        ne: radius,
        sw: 0,
        se: 0,
    };

    let mut event = None;
    let mut x = strip.min.x + 4.0;
    let context: &[super::spec::Tab] = if look.table.is_some() {
        CONTEXT_TABS
    } else {
        &[]
    };
    for (index, tab) in TABS.iter().chain(context).enumerate() {
        let contextual = index >= TABS.len();
        let galley = ui.painter().layout_no_wrap(
            tab.title(),
            FontId::proportional(13.0),
            Color32::PLACEHOLDER,
        );
        let width = galley.size().x + 2.0 * TAB_PADDING;
        let rect = Rect::from_min_size(
            egui::pos2(x, strip.min.y + 3.0),
            egui::vec2(width, strip.height() - 3.0),
        );
        x += width + 2.0;

        let is_file = matches!(tab.kind, TabKind::Backstage(_));
        let selected = !is_file && selected == Some(index);
        let id = ui.id().with(("ribbon_tab", index));
        let response = Tab::new(id, &tab.title(), selected)
            .focus_stroke(Stroke::new(1.5, t.accent))
            .show_at(ui, rect, |ui, response| {
                // File is plain text like the other tabs, as in OneNote for Microsoft 365, in
                // every preset.
                let (fill, text) = if selected {
                    (t.ribbon_bg, t.ribbon_text)
                } else if response.hovered() {
                    (mix(t.ribbon_tab_bg, strip_text, 0.12), strip_text)
                } else {
                    (Color32::TRANSPARENT, strip_text)
                };
                let painter = ui.painter();
                painter.rect_filled(rect, top_corners, fill);
                if contextual {
                    // A contextual tab wears the accent along its top edge.
                    painter.rect_filled(
                        Rect::from_min_size(rect.min, egui::vec2(rect.width(), 3.0)),
                        top_corners,
                        t.accent,
                    );
                }
                let size = galley.size();
                let pos = rect.center() - size / 2.0;
                painter.galley(pos, galley, text);
                if selected && !colored_strip {
                    let y = rect.max.y - 1.5;
                    let half = (size.x / 2.0).min(rect.width() / 2.0);
                    painter.hline(
                        (rect.center().x - half)..=(rect.center().x + half),
                        y,
                        Stroke::new(2.0, t.accent),
                    );
                }
            });
        if tips && !tab.key.is_empty() {
            keytips::paint_tip(ui, rect.center_bottom(), tab.key, look);
        }
        if response.double_clicked() && !is_file {
            event = Some(TabEvent {
                index,
                file: false,
                double_clicked: true,
            });
        } else if response.clicked() {
            event = Some(TabEvent {
                index,
                file: is_file,
                double_clicked: false,
            });
        }
    }
    event
}
