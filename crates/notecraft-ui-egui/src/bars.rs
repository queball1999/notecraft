//! The bar above the page for questions the user must answer (PR 1.7): unsaved text found
//! from the last session (restore or discard), and a page that changed outside NoteCraft
//! while it had unsaved changes (keep mine or use the outside version). The buttons run
//! commands (`file.restore_unsaved`, `file.discard_unsaved`, `file.keep_my_version`,
//! `file.use_outside_version`), and links that can be updated after a rename made outside
//! NoteCraft (`links.fix_after_rename`, `links.fix_dismiss`), and a pasted `notecraft://` link
//! that can become a page link (`links.convert_pasted_url`, `links.keep_pasted_url`); nothing here
//! changes the session itself.

use crate::i18n::{tr, tr_args};
use egui::{Align, Layout, Rect, RichText, Ui};
use notecraft_engine::cmd::{ids, CommandId, Value};
use notecraft_engine::{PageEncoding, Session};

use crate::ribbon::Clicked;
use crate::themes::ThemeTokens;

/// Height of the bar when it shows.
pub const BAR_HEIGHT: f32 = 34.0;

/// What the bar asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar {
    /// Unsaved text from the last session: how many pages.
    Recovery(usize),
    /// The page shown changed outside NoteCraft.
    Conflict,
    /// The same, in a notebook stored in OneNote format: OneNote changed the section file
    /// (docs/onenote-write.md section 32).
    OneNoteConflict,
    /// The ink and layout data of the page shown did not parse; the page is read-only until a
    /// fresh block replaces it (`page.repair_canvas`).
    CanvasUnreadable,
    /// The page file is not UTF-8 text; it is read-only until converted (`page.convert_encoding`).
    NotUtf8(PageEncoding),
    /// A page was renamed outside NoteCraft and this many links to it can be updated
    /// (`links.fix_after_rename`).
    LinkRename(usize),
    /// A link to a page of this notebook was pasted as a `notecraft://` URL; it can become a
    /// page link (`links.convert_pasted_url`).
    PastedUrl,
    /// Saving the page in OneNote format would lose something (`notebook.onenote_confirm_save`
    /// or `notebook.onenote_cancel_save`): how many kinds of things.
    OneNoteLoss(usize),
}

/// The bars to show now, top to bottom: the global recovery question first, then the shown
/// page's own questions. A recovery question never hides a conflict.
pub fn all(session: &Session) -> Vec<Bar> {
    let mut bars = Vec::new();
    let pending = session.pending_recovery().len();
    if pending > 0 {
        bars.push(Bar::Recovery(pending));
    }
    if session.current_conflict().is_some() {
        bars.push(conflict_bar(session.current_is_onenote()));
    }
    if let Some(encoding) = session.current_page_legacy_encoding() {
        bars.push(Bar::NotUtf8(encoding));
    }
    if session.can_repair_canvas() {
        bars.push(Bar::CanvasUnreadable);
    }
    if let Some(offer) = session.link_fix_offer() {
        bars.push(Bar::LinkRename(offer.links));
    }
    if session.url_paste_offer().is_some() {
        bars.push(Bar::PastedUrl);
    }
    if let Some(lines) = onenote_loss(session) {
        bars.push(Bar::OneNoteLoss(lines.len()));
    }
    bars
}

/// The conflict bar for a notebook in OneNote format or a Markdown notebook: the same
/// buttons, but the OneNote one names OneNote.
pub fn conflict_bar(onenote: bool) -> Bar {
    if onenote {
        Bar::OneNoteConflict
    } else {
        Bar::Conflict
    }
}

/// What saving the page shown in OneNote format would lose, when the person has to say yes.
pub fn onenote_loss(session: &Session) -> Option<&[String]> {
    let page = session.selection().page.as_deref()?;
    session.onenote_pending(page).filter(|l| !l.is_empty())
}

/// The room the bars take: a row each, or 0 with none.
pub fn height(session: &Session) -> f32 {
    all(session).len() as f32 * BAR_HEIGHT
}

/// The bar's message.
pub fn message(bar: Bar) -> String {
    match bar {
        Bar::Recovery(n) => tr_args("bar-recovery", &[("count", n.into())]),
        Bar::Conflict => tr("bar-conflict"),
        Bar::OneNoteConflict => tr("bar-conflict-onenote"),
        Bar::NotUtf8(encoding) => tr_args("bar-not-utf8", &[("encoding", encoding.label().into())]),
        Bar::CanvasUnreadable => tr("bar-canvas-unreadable"),
        Bar::PastedUrl => tr("bar-pasted-url"),
        Bar::LinkRename(n) => tr_args("bar-link-rename", &[("count", n.into())]),
        Bar::OneNoteLoss(n) => tr_args("bar-onenote-loss", &[("count", n.into())]),
    }
}

fn buttons(bar: Bar) -> Vec<(String, CommandId)> {
    match bar {
        Bar::CanvasUnreadable => vec![(tr("bar-repair"), ids::PAGE_REPAIR_CANVAS)],
        Bar::LinkRename(_) => vec![
            (tr("bar-update-links"), ids::LINKS_FIX_AFTER_RENAME),
            (tr("bar-not-now"), ids::LINKS_FIX_DISMISS),
        ],
        Bar::PastedUrl => vec![
            (tr("bar-make-page-link"), ids::LINKS_CONVERT_PASTED_URL),
            (tr("bar-keep-as-link"), ids::LINKS_KEEP_PASTED_URL),
        ],
        Bar::NotUtf8(_) => vec![(tr("bar-convert-to-utf8"), ids::PAGE_CONVERT_ENCODING)],
        Bar::OneNoteLoss(_) => vec![
            (
                tr("bar-onenote-save-anyway"),
                ids::NOTEBOOK_ONENOTE_CONFIRM_SAVE,
            ),
            (tr("bar-keep-editing"), ids::NOTEBOOK_ONENOTE_CANCEL_SAVE),
        ],
        Bar::Recovery(_) => vec![
            (tr("dialog-restore"), ids::FILE_RESTORE_UNSAVED),
            (tr("bar-discard"), ids::FILE_DISCARD_UNSAVED),
        ],
        Bar::Conflict | Bar::OneNoteConflict => vec![
            (tr("bar-keep-my-version"), ids::FILE_KEEP_MY_VERSION),
            (tr("bar-use-outside-version"), ids::FILE_USE_OUTSIDE_VERSION),
        ],
    }
}

/// Draw the bars in `rect` (as tall as [`height`]), one row each.
pub fn show(
    ui: &mut Ui,
    rect: Rect,
    session: &Session,
    tokens: &ThemeTokens,
    out: &mut Vec<Clicked>,
) {
    for (row, bar) in all(session).into_iter().enumerate() {
        let top = rect.min.y + row as f32 * BAR_HEIGHT;
        let row_rect = Rect::from_min_size(
            egui::pos2(rect.min.x, top),
            egui::vec2(rect.width(), BAR_HEIGHT),
        );
        show_one(ui, row_rect, bar, tokens, out);
    }
}

fn show_one(ui: &mut Ui, rect: Rect, bar: Bar, tokens: &ThemeTokens, out: &mut Vec<Clicked>) {
    ui.painter().rect_filled(rect, 0.0, tokens.badge_bg);
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.add_space(10.0);
            ui.label(
                RichText::new(message(bar))
                    .size(13.0)
                    .color(tokens.badge_text),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(10.0);
                // Right to left, so the last entry draws leftmost.
                for (label, command) in buttons(bar).into_iter().rev() {
                    if ui.button(label).clicked() {
                        out.push(Clicked {
                            command,
                            args: Value::Null,
                        });
                    }
                }
            });
        });
    });
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn no_bar_without_a_question() {
        let session = Session::new();
        assert!(all(&session).is_empty());
        assert_eq!(height(&session), 0.0);
    }

    #[test]
    fn messages_are_plain_ascii() {
        for bar in [
            Bar::Recovery(1),
            Bar::Recovery(3),
            Bar::Conflict,
            Bar::OneNoteConflict,
            Bar::CanvasUnreadable,
            Bar::LinkRename(1),
            Bar::LinkRename(4),
            Bar::PastedUrl,
            Bar::OneNoteLoss(1),
            Bar::OneNoteLoss(3),
            Bar::NotUtf8(PageEncoding::Windows1252),
            Bar::NotUtf8(PageEncoding::Utf16Le),
        ] {
            assert!(message(bar).is_ascii());
        }
    }

    /// A session whose page `Sec/A.md` has a conflict, plus unsaved text offered from the
    /// last session.
    pub(crate) fn conflict_and_recovery() -> (tempfile::TempDir, Session) {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::create_dir_all(dir.path().join("Sec")).unwrap();
        let file = dir.path().join("Sec/A.md");
        std::fs::write(&file, "one\n").unwrap();
        let mut session = Session::new();
        let opened = notecraft_engine::open::open_folder(dir.path()).unwrap();
        let id = opened.notebook.id.clone();
        session.open_notebook(opened.notebook);
        session.set_notebook_root(&id, dir.path());
        session.load_current_page();
        let page = session.selection().page.clone().unwrap();
        session.edit_page_text(&page, 0, 0, "mine ", false);
        std::fs::write(&file, "theirs\n").unwrap();
        session.save_page(&page);
        assert!(session.current_conflict().is_some());
        session.offer_recovery(vec![notecraft_engine::RecoveryEntry {
            path: file,
            text: "from the last session\n".to_owned(),
        }]);
        assert_eq!(session.pending_recovery().len(), 1);
        (dir, session)
    }

    #[test]
    fn the_conflict_bar_names_onenote_only_in_onenote_format() {
        assert_eq!(conflict_bar(false), Bar::Conflict);
        assert_eq!(conflict_bar(true), Bar::OneNoteConflict);
        assert_eq!(
            message(Bar::Conflict),
            "This page was changed outside NoteCraft. Your version is still open."
        );
        assert_eq!(
            message(Bar::OneNoteConflict),
            "OneNote changed this section while it was open here. Your version is still open."
        );
        assert_eq!(buttons(Bar::OneNoteConflict), buttons(Bar::Conflict));
    }

    #[test]
    fn recovery_and_conflict_bars_stack() {
        let (_dir, session) = conflict_and_recovery();
        assert_eq!(all(&session), vec![Bar::Recovery(1), Bar::Conflict]);
        assert_eq!(height(&session), 2.0 * BAR_HEIGHT);
    }

    #[test]
    fn both_bars_are_drawn_with_their_buttons() {
        use egui_kittest::kittest::Queryable;
        let (_dir, session) = conflict_and_recovery();
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 200.0))
            .build_ui_state(
                |ui, session: &mut Session| {
                    let tokens = ThemeTokens::for_variant(session.view().theme_preset, false);
                    let rect = Rect::from_min_size(
                        ui.max_rect().min,
                        egui::vec2(ui.max_rect().width(), height(session)),
                    );
                    show(ui, rect, session, &tokens, &mut Vec::new());
                },
                session,
            );
        harness.run();
        let _ = harness.get_by_label(&message(Bar::Recovery(1)));
        let _ = harness.get_by_label(&message(Bar::Conflict));
        let _ = harness.get_by_label("Restore");
        let _ = harness.get_by_label("Keep my version");
    }

    #[test]
    fn an_unreadable_canvas_block_shows_the_repair_bar() {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::create_dir_all(dir.path().join("Sec")).unwrap();
        let text = "Words

```notecraft-canvas
{ \"ink\": [ 
```
";
        std::fs::write(dir.path().join("Sec/A.notecraft"), text).unwrap();
        let mut session = Session::new();
        let opened = notecraft_engine::open::open_folder(dir.path()).unwrap();
        let id = opened.notebook.id.clone();
        session.open_notebook(opened.notebook);
        session.set_notebook_root(&id, dir.path());
        session.load_current_page();
        assert_eq!(all(&session), vec![Bar::CanvasUnreadable]);
        assert!(height(&session) > 0.0);
        let labels = buttons(Bar::CanvasUnreadable);
        assert_eq!(labels, vec![(tr("bar-repair"), ids::PAGE_REPAIR_CANVAS)]);
    }

    #[test]
    fn the_link_rename_bar_comes_last_and_its_buttons_run_the_commands() {
        use egui_kittest::kittest::Queryable;
        let (_dir, mut session) = conflict_and_recovery();
        session.offer_link_fix(notecraft_engine::LinkFixOffer {
            notebook: "nb".to_owned(),
            moves: vec![("Sec/Old.md".to_owned(), "Sec/New.md".to_owned())],
            links: 3,
        });
        assert_eq!(
            all(&session),
            vec![Bar::Recovery(1), Bar::Conflict, Bar::LinkRename(3)]
        );
        assert_eq!(
            message(Bar::LinkRename(3)),
            "This page was renamed outside NoteCraft. Update 3 links to it?"
        );
        assert_eq!(
            buttons(Bar::LinkRename(3)),
            vec![
                (tr("bar-update-links"), ids::LINKS_FIX_AFTER_RENAME),
                (tr("bar-not-now"), ids::LINKS_FIX_DISMISS)
            ]
        );
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 200.0))
            .build_ui_state(
                |ui, session: &mut Session| {
                    let tokens = ThemeTokens::for_variant(session.view().theme_preset, false);
                    let rect = Rect::from_min_size(
                        ui.max_rect().min,
                        egui::vec2(ui.max_rect().width(), height(session)),
                    );
                    show(ui, rect, session, &tokens, &mut Vec::new());
                },
                session,
            );
        harness.run();
        let _ = harness.get_by_label(&message(Bar::LinkRename(3)));
        let _ = harness.get_by_label("Update links");
        let _ = harness.get_by_label("Not now");
    }

    #[test]
    fn a_non_utf8_page_shows_the_convert_bar() {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::create_dir_all(dir.path().join("Sec")).unwrap();
        std::fs::write(dir.path().join("Sec/A.md"), b"caf\xe9\n").unwrap();
        let mut session = Session::new();
        let opened = notecraft_engine::open::open_folder(dir.path()).unwrap();
        let id = opened.notebook.id.clone();
        session.open_notebook(opened.notebook);
        session.set_notebook_root(&id, dir.path());
        session.load_current_page();
        assert_eq!(all(&session), vec![Bar::NotUtf8(PageEncoding::Windows1252)]);
        assert!(message(Bar::NotUtf8(PageEncoding::Windows1252)).contains("Windows-1252"));
        assert_eq!(
            buttons(Bar::NotUtf8(PageEncoding::Windows1252)),
            vec![(tr("bar-convert-to-utf8"), ids::PAGE_CONVERT_ENCODING)]
        );
    }
}
