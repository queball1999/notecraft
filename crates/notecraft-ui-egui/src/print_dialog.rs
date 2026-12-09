//! The Print dialog (PR 3.7, docs/printing.md section 2): what to print, how it sits on the
//! paper, a preview of the sheets, and where it goes.
//!
//! The printer, copies, two-sided, and black and white controls are the print settings of
//! `craft-ui` (`craft_ui::printing::State`), so the dialog looks and behaves like the other
//! craft apps. Everything else is NoteCraft's: the scope (page, section, or some pages of it),
//! paper size, orientation, scale, and what to include.
//!
//! The dialog never prints by itself. Print and Save as PDF hand `file.print` arguments back to
//! the shell as [`PrintAction`] values, and the shell runs the command like any other. The
//! engine builds the PDF and queues the job; the shell gives the queued job to the
//! [`PrintHost`], which the desktop app implements with `craft-print`. The preview is drawn from
//! the same layout and cut points as the PDF (`notecraft_engine::export::preview_sheets`),
//! because there is no practical pure-Rust PDF rasterizer to draw the PDF itself.

use crate::i18n::{tr, tr_args};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver};

use craft_ui::printing::{Discover, Duplex, Feedback, Labels, Printer, State, Submission};
use egui::{Context, Id, RichText};
use notecraft_canvas::PaperSize;
use notecraft_engine::cmd::{Map, Value};
use notecraft_engine::export::{Fit, Orientation, PdfFonts, PdfOptions, PreviewOp, PreviewSheet};
use notecraft_engine::session::{parse_page_range, PdfScope, PrintDuplex, PrintJob, Session};

use crate::themes::ThemeTokens;

/// Title of the dialog window, which is also what a screen reader announces.
/// The window title.
pub fn title() -> String {
    tr("print-title")
}

/// Most sheets the preview holds.
const PREVIEW_SHEETS: usize = 32;
/// Most pages of a job the preview lays out (a long section previews its first pages only, so
/// changing a setting stays quick).
const PREVIEW_PAGES: usize = 12;
/// Width of the preview sheet on screen, in points.
const PREVIEW_WIDTH: f32 = 320.0;

/// How the app sends a finished job to the operating system. The desktop app implements it with
/// `craft-print`; tests use a fake. Both calls return at once; the work happens on a thread.
pub trait PrintHost: std::fmt::Debug {
    /// The printers the system knows, found in the background.
    fn discover(&self) -> Receiver<Vec<Printer>>;
    /// Send the job. The receiver gets the spooler's receipt or a short reason it failed.
    fn submit(&self, job: PrintJob) -> Submission;
}

/// A host with no printers, for a window that cannot print (tests, headless runs). Print to a
/// PDF file still works.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoPrintHost;

impl PrintHost for NoPrintHost {
    fn discover(&self) -> Receiver<Vec<Printer>> {
        let (send, receive) = channel();
        let _ = send.send(Vec::new());
        receive
    }

    fn submit(&self, _job: PrintJob) -> Submission {
        let (send, receive) = channel();
        let _ = send.send(Err(tr("print-unavailable")));
        receive
    }
}

/// What the dialog asks the shell to do.
#[derive(Debug, PartialEq)]
pub(crate) enum PrintAction {
    /// Run `file.print` with these arguments (they name the printer).
    Print(Map<String, Value>),
    /// Ask where to save, add `path`, and run `file.print` (print to a PDF file).
    ToFile(Map<String, Value>),
}

/// What one frame of the dialog produced.
#[derive(Debug, Default)]
pub(crate) struct Outcome {
    pub actions: Vec<PrintAction>,
    /// The spooler took the job; the text is its receipt. The dialog has closed.
    pub sent: Option<String>,
    /// The spooler refused a job sent while the dialog was closed; the text is why.
    pub failed: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Destination {
    Printer,
    File,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pages {
    Current,
    Section,
    Some,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scale {
    Fit,
    Actual,
    Percent,
}

/// The choices on the dialog that shape the PDF.
#[derive(Clone, Debug, PartialEq)]
struct Form {
    destination: Destination,
    pages: Pages,
    /// The page range typed for [`Pages::Some`].
    range: String,
    paper: PaperSize,
    landscape: bool,
    scale: Scale,
    percent: u32,
    title: bool,
    paper_lines: bool,
    page_color: bool,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            destination: Destination::Printer,
            pages: Pages::Current,
            range: String::new(),
            paper: PaperSize::Auto,
            landscape: false,
            scale: Scale::Fit,
            percent: 100,
            title: true,
            paper_lines: false,
            page_color: false,
        }
    }
}

impl Form {
    fn scope(&self) -> PdfScope {
        match self.pages {
            Pages::Current => PdfScope::Page,
            Pages::Section | Pages::Some => PdfScope::Section,
        }
    }

    fn options(&self) -> PdfOptions {
        PdfOptions {
            paper: (self.paper != PaperSize::Auto).then_some(self.paper),
            orientation: if self.landscape {
                Orientation::Landscape
            } else {
                Orientation::Portrait
            },
            fit: match self.scale {
                Scale::Fit => Fit::Width,
                Scale::Actual => Fit::Actual,
                Scale::Percent => Fit::Percent(self.percent.clamp(10, 400) as f32),
            },
            include_title: self.title,
            paper_lines: self.paper_lines,
            page_color: self.page_color,
            footer: true,
        }
    }

    /// The `file.print` arguments for everything but the destination.
    fn args(&self) -> Map<String, Value> {
        let mut args = Map::new();
        args.insert("scope".to_owned(), Value::from(self.scope().id()));
        if self.pages == Pages::Some {
            args.insert("pages".to_owned(), Value::from(self.range.trim()));
        }
        args.insert("paper".to_owned(), Value::from(self.paper.id()));
        args.insert(
            "orientation".to_owned(),
            Value::from(if self.landscape {
                "landscape"
            } else {
                "portrait"
            }),
        );
        match self.scale {
            Scale::Fit => {
                args.insert("scale".to_owned(), Value::from("fit"));
            }
            Scale::Actual => {
                args.insert("scale".to_owned(), Value::from("actual"));
            }
            Scale::Percent => {
                args.insert("scale".to_owned(), Value::from("percent"));
                args.insert(
                    "percent".to_owned(),
                    Value::from(self.percent.clamp(10, 400)),
                );
            }
        }
        args.insert("include_title".to_owned(), Value::from(self.title));
        args.insert("paper_lines".to_owned(), Value::from(self.paper_lines));
        args.insert("page_color".to_owned(), Value::from(self.page_color));
        args
    }
}

/// The sheets shown on the right, for the settings in `key`.
#[derive(Default)]
struct Preview {
    key: String,
    sheets: Vec<PreviewSheet>,
    /// Why there is nothing to show (a bad page range, no page).
    problem: Option<String>,
    /// Pages in the whole job.
    pages: usize,
    /// The sheet shown, 0-based.
    index: usize,
    /// Whether only the first pages of the job are previewed.
    partial: bool,
}

/// The dialog's state while it is open.
pub(crate) struct PrintDialog {
    open: bool,
    host: Rc<dyn PrintHost>,
    discover: Discover,
    state: State,
    form: Form,
    fonts: Option<PdfFonts>,
    preview: Preview,
    /// The printer the running job was sent to, for the toast.
    sending_to: String,
}

impl std::fmt::Debug for PrintDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PrintDialog")
            .field("open", &self.open)
            .field("form", &self.form)
            .finish_non_exhaustive()
    }
}

impl PrintDialog {
    pub(crate) fn new(host: Rc<dyn PrintHost>) -> Self {
        let for_discovery = host.clone();
        Self {
            open: false,
            host,
            discover: Box::new(move || for_discovery.discover()),
            state: State::default(),
            form: Form::default(),
            fonts: None,
            preview: Preview::default(),
            sending_to: String::new(),
        }
    }

    /// Use `host` to find printers and send jobs.
    pub(crate) fn set_host(&mut self, host: Rc<dyn PrintHost>) {
        *self = Self::new(host);
    }

    #[cfg(test)]
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn close(&mut self) {
        self.open = false;
    }

    /// Open the dialog, with the page choice that fits what is shown, and look for printers
    /// again.
    pub(crate) fn open(&mut self, session: &Session) {
        if self.state.busy() {
            self.open = true;
            return;
        }
        self.open = true;
        self.form.pages = if session.current_page().is_some() {
            Pages::Current
        } else {
            Pages::Section
        };
        self.preview.key.clear();
        self.state.message = None;
        self.state.refresh(&self.discover);
    }

    /// Hand a queued job to the host. The dialog shows the progress and closes when the
    /// spooler took it.
    pub(crate) fn send(&mut self, job: PrintJob) {
        self.sending_to = job.printer.clone();
        let receiver = self.host.submit(job);
        // A job already running refuses a second one; the new receiver is dropped.
        let _ = self.state.begin(receiver);
    }

    /// The state of the craft-ui settings, for tests.
    #[cfg(test)]
    pub(crate) fn settings(&self) -> &craft_ui::printing::Settings {
        &self.state.settings
    }

    #[cfg(test)]
    pub(crate) fn preview_sheet_count(&self) -> usize {
        self.preview.sheets.len()
    }

    /// Draw the dialog if it is open.
    pub(crate) fn show(&mut self, ctx: &Context, t: &ThemeTokens, session: &Session) -> Outcome {
        let mut outcome = Outcome::default();
        // A job sent while the dialog is closed (from the control channel) still reports.
        if self.state.busy() {
            self.state.poll(ctx);
        }
        if !self.state.busy() {
            match &self.state.message {
                Some(Feedback::Submitted(receipt)) => {
                    outcome.sent = Some(receipt.clone());
                    self.state.message = None;
                    self.open = false;
                    return outcome;
                }
                Some(Feedback::Failed(why)) if !self.open => {
                    outcome.failed = Some(why.clone());
                    self.state.message = None;
                    return outcome;
                }
                _ => {}
            }
        }
        if !self.open {
            return outcome;
        }
        self.state.poll(ctx);
        self.refresh_preview(session);
        let mut close = !self.state.busy()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let mut open = true;
        egui::Window::new(title())
            .id(Id::new("print_dialog"))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(270.0);
                        self.controls(ui, session);
                        ui.add_space(8.0);
                        self.footer(ui, t, session, &mut outcome, &mut close);
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.set_width(PREVIEW_WIDTH + 8.0);
                        self.preview_pane(ui, t);
                    });
                });
            });
        if (close || !open) && !self.state.busy() {
            self.open = false;
            crate::canvas::request_focus(ctx);
        }
        outcome
    }

    fn controls(&mut self, ui: &mut egui::Ui, session: &Session) {
        let busy = self.state.busy();
        ui.add_enabled_ui(!busy, |ui| {
            // Where it goes.
            ui.label(RichText::new(tr("print-print-to")).strong());
            ui.horizontal(|ui| {
                ui.radio_value(
                    &mut self.form.destination,
                    Destination::Printer,
                    tr("print-printer"),
                );
                ui.radio_value(
                    &mut self.form.destination,
                    Destination::File,
                    tr("print-pdf-file"),
                );
            });
        });
        if self.form.destination == Destination::Printer {
            let (printer, select_printer, refresh, copies) = (
                tr("print-printer"),
                tr("print-choose-a-printer"),
                tr("print-refresh"),
                tr("print-copies"),
            );
            let (printer_default, duplex, one_sided) = (
                tr("print-printer-default"),
                tr("print-two-sided"),
                tr("print-one-sided"),
            );
            let (long_edge, short_edge, grayscale) = (
                tr("print-flip-long-edge"),
                tr("print-flip-short-edge"),
                tr("print-black-and-white"),
            );
            let labels = Labels {
                printer: &printer,
                select_printer: &select_printer,
                refresh: &refresh,
                copies: &copies,
                printer_default: &printer_default,
                duplex: &duplex,
                one_sided: &one_sided,
                long_edge: &long_edge,
                short_edge: &short_edge,
                grayscale: &grayscale,
            };
            self.state
                .show(ui, Id::new("print_settings"), &self.discover, &labels);
        }
        ui.add_enabled_ui(!busy, |ui| {
            ui.add_space(6.0);
            ui.label(RichText::new(tr("print-pages")).strong());
            let has_page = session.current_page().is_some();
            let has_section = session.section_page_count() > 0;
            ui.add_enabled_ui(has_page, |ui| {
                ui.radio_value(
                    &mut self.form.pages,
                    Pages::Current,
                    tr("print-current-page"),
                );
            });
            ui.add_enabled_ui(has_section, |ui| {
                ui.radio_value(
                    &mut self.form.pages,
                    Pages::Section,
                    tr("print-current-section"),
                );
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.form.pages, Pages::Some, tr("print-pages"));
                    let edit = ui.add_enabled(
                        self.form.pages == Pages::Some,
                        egui::TextEdit::singleline(&mut self.form.range)
                            .hint_text("1-3, 5")
                            .desired_width(110.0),
                    );
                    edit.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::TextEdit,
                            true,
                            tr("print-page-range"),
                        )
                    });
                });
            });
            ui.add_space(6.0);
            ui.label(RichText::new(tr("print-paper")).strong());
            ui.horizontal(|ui| {
                let label = ui.label(tr("print-size"));
                egui::ComboBox::from_id_salt("print_paper")
                    .selected_text(paper_label(self.form.paper))
                    .show_ui(ui, |ui| {
                        for size in PaperSize::ALL {
                            ui.selectable_value(&mut self.form.paper, size, paper_label(size));
                        }
                    })
                    .response
                    .labelled_by(label.id);
            });
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.form.landscape, false, tr("print-portrait"));
                ui.radio_value(&mut self.form.landscape, true, tr("print-landscape"));
            });
            ui.horizontal(|ui| {
                let label = ui.label(tr("print-scale"));
                egui::ComboBox::from_id_salt("print_scale")
                    .selected_text(scale_label(self.form.scale))
                    .show_ui(ui, |ui| {
                        for scale in [Scale::Fit, Scale::Actual, Scale::Percent] {
                            ui.selectable_value(&mut self.form.scale, scale, scale_label(scale));
                        }
                    })
                    .response
                    .labelled_by(label.id);
                if self.form.scale == Scale::Percent {
                    let field = ui.add(
                        egui::DragValue::new(&mut self.form.percent)
                            .range(10..=400)
                            .suffix("%"),
                    );
                    field.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::DragValue,
                            true,
                            tr("print-scale-percent"),
                        )
                    });
                }
            });
            ui.add_space(6.0);
            ui.label(RichText::new(tr("print-include")).strong());
            ui.checkbox(&mut self.form.title, tr("print-page-title-and-date"));
            ui.checkbox(&mut self.form.paper_lines, tr("print-rule-lines"));
            ui.checkbox(&mut self.form.page_color, tr("print-page-color"));
        });
    }

    /// The message line and the buttons.
    fn footer(
        &mut self,
        ui: &mut egui::Ui,
        t: &ThemeTokens,
        session: &Session,
        outcome: &mut Outcome,
        close: &mut bool,
    ) {
        if let Some(text) = self.message_text() {
            ui.label(RichText::new(text).color(t.text_muted).size(12.0));
        }
        let range_problem = self.range_problem(session);
        // The preview pane says what is wrong with the range; here it only blocks printing.
        let nothing = self.preview.problem.is_some() || self.preview.pages == 0;
        let to_file = self.form.destination == Destination::File;
        let can_send = !self.state.busy()
            && range_problem.is_none()
            && !nothing
            && (to_file || self.state.ready());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(
                    !self.state.busy(),
                    egui::Button::new(tr("dialog-cancel")).min_size(egui::vec2(72.0, 28.0)),
                )
                .clicked()
            {
                *close = true;
            }
            let label = if to_file {
                tr("print-save-as-pdf")
            } else {
                tr("print-button")
            };
            let go = ui.add_enabled(
                can_send,
                egui::Button::new(RichText::new(label).color(t.accent_text))
                    .fill(t.accent)
                    .min_size(egui::vec2(96.0, 28.0)),
            );
            if go.clicked() {
                let mut args = self.form.args();
                if to_file {
                    outcome.actions.push(PrintAction::ToFile(args));
                } else {
                    let settings = &self.state.settings;
                    args.insert("printer".to_owned(), Value::from(settings.printer.as_str()));
                    args.insert("copies".to_owned(), Value::from(settings.copies));
                    args.insert(
                        "duplex".to_owned(),
                        Value::from(duplex_of(settings.duplex).id()),
                    );
                    args.insert("grayscale".to_owned(), Value::from(settings.grayscale));
                    outcome.actions.push(PrintAction::Print(args));
                }
            }
        });
    }

    /// The craft-ui feedback in NoteCraft's words.
    fn message_text(&self) -> Option<String> {
        if self.form.destination == Destination::File {
            return None;
        }
        Some(match self.state.message.as_ref()? {
            Feedback::FindingPrinters => tr("print-finding-printers"),
            Feedback::NoPrinters => tr("print-no-printers"),
            Feedback::DiscoveryFailed => tr("print-discovery-failed"),
            Feedback::Submitting => tr_args(
                "print-sending-to",
                &[("printer", self.sending_to.as_str().into())],
            ),
            Feedback::Submitted(receipt) => {
                tr_args("print-sent", &[("receipt", receipt.as_str().into())])
            }
            Feedback::Failed(why) => tr_args("print-failed", &[("why", why.as_str().into())]),
            Feedback::WorkerStopped => tr("print-worker-stopped"),
        })
    }

    /// Why the page range cannot be used, if it cannot.
    fn range_problem(&self, session: &Session) -> Option<String> {
        if self.form.pages != Pages::Some {
            return None;
        }
        parse_page_range(&self.form.range, session.section_page_count()).err()
    }

    /// Rebuild the preview when the settings changed.
    fn refresh_preview(&mut self, session: &Session) {
        let key = format!(
            "{:?}|{}|{}|{}",
            self.form,
            session.section_page_count(),
            session.current_page().map_or("", |p| p.id.as_str()),
            session.current_section().map_or("", |s| s.id.as_str()),
        );
        if key == self.preview.key {
            return;
        }
        let keep = self.preview.index;
        self.preview = Preview {
            key,
            ..Preview::default()
        };
        let picked = if self.form.pages == Pages::Some {
            match parse_page_range(&self.form.range, session.section_page_count()) {
                Ok(picked) => Some(picked),
                Err(why) => {
                    self.preview.problem = Some(why);
                    return;
                }
            }
        } else {
            None
        };
        let mut job = match session.pdf_job_pages(self.form.scope(), picked.as_deref()) {
            Ok(job) => job,
            Err(why) => {
                self.preview.problem = Some(why);
                return;
            }
        };
        self.preview.pages = job.pages.len();
        if job.pages.len() > PREVIEW_PAGES {
            job.pages.truncate(PREVIEW_PAGES);
            self.preview.partial = true;
        }
        let fonts = self.fonts.get_or_insert_with(PdfFonts::system);
        match job.preview(session.tags(), fonts, &self.form.options(), PREVIEW_SHEETS) {
            Ok(sheets) => {
                self.preview.index = keep.min(sheets.len().saturating_sub(1));
                self.preview.sheets = sheets;
            }
            Err(err) => self.preview.problem = Some(err.to_string()),
        }
    }

    fn preview_pane(&mut self, ui: &mut egui::Ui, t: &ThemeTokens) {
        ui.label(RichText::new(tr("print-preview")).strong());
        if let Some(problem) = &self.preview.problem {
            ui.label(RichText::new(problem).color(t.text_muted));
            return;
        }
        let count = self.preview.sheets.len();
        let Some(sheet) = self.preview.sheets.get(self.preview.index) else {
            ui.label(RichText::new(tr("print-nothing-to-preview")).color(t.text_muted));
            return;
        };
        let scale = PREVIEW_WIDTH / sheet.width_pt.max(1.0);
        let size = egui::vec2(PREVIEW_WIDTH, sheet.height_pt * scale);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Image,
                true,
                tr_args(
                    "print-preview-of-sheet",
                    &[
                        ("number", sheet.number.into()),
                        ("total", sheet.total.into()),
                    ],
                ),
            )
        });
        draw_sheet(&ui.painter_at(rect), rect, sheet, scale, t);
        ui.horizontal(|ui| {
            let index = &mut self.preview.index;
            if ui
                .add_enabled(*index > 0, egui::Button::new(tr("print-previous")))
                .clicked()
            {
                *index = index.saturating_sub(1);
            }
            ui.label(tr_args(
                "print-sheet-of",
                &[
                    ("number", (*index + 1).into()),
                    ("total", sheet.total.into()),
                ],
            ));
            if ui
                .add_enabled(*index + 1 < count, egui::Button::new(tr("print-next")))
                .clicked()
            {
                *index += 1;
            }
        });
        let pages = self.preview.pages;
        ui.label(
            RichText::new(tr_args("print-pages-to-print", &[("pages", pages.into())]))
                .color(t.text_muted)
                .size(12.0),
        );
        if self.preview.partial {
            ui.label(
                RichText::new(tr_args(
                    "print-preview-first-pages",
                    &[("count", PREVIEW_PAGES.into())],
                ))
                .color(t.text_muted)
                .size(12.0),
            );
        } else if count >= PREVIEW_SHEETS && sheet.total > count {
            ui.label(
                RichText::new(tr_args(
                    "print-preview-first-sheets",
                    &[("count", count.into())],
                ))
                .color(t.text_muted)
                .size(12.0),
            );
        }
    }
}

fn paper_label(size: PaperSize) -> String {
    match size {
        PaperSize::Auto => tr("print-paper-same-as-page"),
        PaperSize::Letter => "Letter".to_owned(),
        PaperSize::Legal => "Legal".to_owned(),
        PaperSize::A4 => "A4".to_owned(),
        PaperSize::A5 => "A5".to_owned(),
    }
}

fn scale_label(scale: Scale) -> String {
    match scale {
        Scale::Fit => tr("print-scale-fit"),
        Scale::Actual => tr("print-scale-actual"),
        Scale::Percent => tr("print-scale-custom"),
    }
}

fn duplex_of(duplex: Option<Duplex>) -> PrintDuplex {
    match duplex {
        None => PrintDuplex::PrinterDefault,
        Some(Duplex::Off) => PrintDuplex::Off,
        Some(Duplex::LongEdge) => PrintDuplex::LongEdge,
        Some(Duplex::ShortEdge) => PrintDuplex::ShortEdge,
    }
}

fn color(c: [u8; 3]) -> egui::Color32 {
    egui::Color32::from_rgb(c[0], c[1], c[2])
}

/// Draw one sheet of the preview into `rect`; `scale` is screen points per paper point.
fn draw_sheet(
    painter: &egui::Painter,
    rect: egui::Rect,
    sheet: &PreviewSheet,
    scale: f32,
    t: &ThemeTokens,
) {
    let paper = sheet.paper.map_or(egui::Color32::WHITE, color);
    painter.rect_filled(rect, 0.0, paper);
    let at = |x: f32, y: f32| rect.min + egui::vec2(x * scale, y * scale);
    let [cl, ct, cr, cb] = sheet.clip;
    let clipped =
        painter.with_clip_rect(egui::Rect::from_min_max(at(cl, ct), at(cr, cb)).intersect(rect));
    for op in &sheet.ops {
        match op {
            PreviewOp::Rect {
                rect: r,
                fill,
                stroke,
            } => {
                let r = egui::Rect::from_min_max(at(r[0], r[1]), at(r[2], r[3]));
                if let Some(f) = fill {
                    clipped.rect_filled(r, 0.0, color(*f));
                }
                if let Some((c, w)) = stroke {
                    clipped.rect_stroke(
                        r,
                        0.0,
                        egui::Stroke::new((w * scale).max(0.5), color(*c)),
                        egui::StrokeKind::Inside,
                    );
                }
            }
            PreviewOp::Line {
                from,
                to,
                color: c,
                width,
            } => {
                clipped.line_segment(
                    [at(from[0], from[1]), at(to[0], to[1])],
                    egui::Stroke::new((width * scale).max(0.5), color(*c)),
                );
            }
            PreviewOp::Disc {
                center,
                radius,
                color: c,
            } => {
                clipped.circle_filled(
                    at(center[0], center[1]),
                    (radius * scale).max(0.5),
                    color(*c),
                );
            }
            PreviewOp::Poly {
                points,
                closed,
                fill,
                stroke,
            } => {
                let pts: Vec<egui::Pos2> = points.iter().map(|p| at(p[0], p[1])).collect();
                if pts.len() < 2 {
                    continue;
                }
                let stroke = stroke.map_or(egui::Stroke::NONE, |(c, w)| {
                    egui::Stroke::new((w * scale).max(0.5), color(c))
                });
                if *closed && pts.len() >= 3 {
                    clipped.add(egui::Shape::convex_polygon(
                        pts,
                        fill.map_or(egui::Color32::TRANSPARENT, color),
                        stroke,
                    ));
                } else {
                    clipped.add(egui::Shape::line(pts, stroke));
                }
            }
            PreviewOp::Picture { rect: r } => {
                let r = egui::Rect::from_min_max(at(r[0], r[1]), at(r[2], r[3]));
                clipped.rect_filled(r, 0.0, egui::Color32::from_gray(232));
                clipped.rect_stroke(
                    r,
                    0.0,
                    egui::Stroke::new(0.5, egui::Color32::from_gray(170)),
                    egui::StrokeKind::Inside,
                );
            }
            PreviewOp::Ink {
                triangles,
                color: c,
                opacity,
                ..
            } => {
                let tint = egui::Color32::from_rgba_unmultiplied(
                    c[0],
                    c[1],
                    c[2],
                    (opacity.clamp(0.0, 1.0) * 255.0) as u8,
                );
                let mut mesh = egui::Mesh::default();
                for [a, b, d] in triangles {
                    let base = mesh.vertices.len() as u32;
                    for p in [a, b, d] {
                        mesh.colored_vertex(at(p[0], p[1]), tint);
                    }
                    mesh.add_triangle(base, base + 1, base + 2);
                }
                clipped.add(egui::Shape::mesh(mesh));
            }
            PreviewOp::Text {
                x,
                y,
                size,
                color: c,
                centered,
                text,
                ..
            } => {
                let px = size * scale;
                let pos = at(*x, *y);
                // Page n of m sits below the content clip.
                let target = if *centered { painter } else { &clipped };
                if px < 4.5 {
                    // Too small to read: a bar of the text's color stands in for the line.
                    let width = text.chars().count() as f32 * px * 0.5;
                    let left = if *centered {
                        pos.x - width / 2.0
                    } else {
                        pos.x
                    };
                    let bar = egui::Rect::from_min_size(
                        egui::pos2(left, pos.y - px * 0.6),
                        egui::vec2(width, px * 0.5),
                    );
                    target.rect_filled(bar, 0.0, color(*c).gamma_multiply(0.45));
                } else {
                    let (anchor, top) = if *centered {
                        (egui::Align2::CENTER_TOP, pos.y - px * 0.8)
                    } else {
                        (egui::Align2::LEFT_TOP, pos.y - px * 0.8)
                    };
                    target.text(
                        egui::pos2(pos.x, top),
                        anchor,
                        text,
                        egui::FontId::proportional(px),
                        color(*c),
                    );
                }
            }
        }
    }
    painter.rect_stroke(
        rect,
        0.0,
        egui::Stroke::new(1.0, t.border),
        egui::StrokeKind::Inside,
    );
}

/// The dialog as an agent sees it (docs/control-protocol.md 3.2). An agent prints with
/// `file.print` and its arguments, so the only button here is Cancel.
impl PrintDialog {
    pub(crate) fn agent_view(&self) -> Option<crate::agent::AgentDialog> {
        self.open
            .then(|| crate::agent::AgentDialog::new("print", title(), &["cancel"]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_form_turns_into_command_arguments_and_pdf_options() {
        let form = Form {
            pages: Pages::Some,
            range: " 2-3 ".to_owned(),
            paper: PaperSize::A4,
            landscape: true,
            scale: Scale::Percent,
            percent: 75,
            title: false,
            paper_lines: true,
            page_color: true,
            ..Form::default()
        };
        let args = form.args();
        assert_eq!(args["scope"], "section");
        assert_eq!(args["pages"], "2-3");
        assert_eq!(args["paper"], "a4");
        assert_eq!(args["orientation"], "landscape");
        assert_eq!(args["scale"], "percent");
        assert_eq!(args["percent"], 75);
        assert_eq!(args["include_title"], false);
        assert_eq!(args["paper_lines"], true);
        assert_eq!(args["page_color"], true);
        let options = form.options();
        assert_eq!(options.paper, Some(PaperSize::A4));
        assert_eq!(options.orientation, Orientation::Landscape);
        assert_eq!(options.fit, Fit::Percent(75.0));
        assert!(!options.include_title && options.paper_lines && options.page_color);
        // The defaults: the page's own paper, fit to width, the whole current page.
        let plain = Form::default();
        assert_eq!(plain.args()["scope"], "page");
        assert!(plain.args().get("pages").is_none());
        assert_eq!(plain.options().paper, None);
        assert_eq!(plain.options().fit, Fit::Width);
    }

    #[test]
    fn two_sided_choices_map_to_the_command_values() {
        assert_eq!(duplex_of(None), PrintDuplex::PrinterDefault);
        assert_eq!(duplex_of(Some(Duplex::Off)), PrintDuplex::Off);
        assert_eq!(duplex_of(Some(Duplex::LongEdge)).id(), "long");
        assert_eq!(duplex_of(Some(Duplex::ShortEdge)).id(), "short");
    }
}
