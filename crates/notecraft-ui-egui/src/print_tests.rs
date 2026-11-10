//! Harness tests for File > Print (PR 3.7): the dialog, its preview, the job handed to the print
//! host, and print to file. The host and the save dialog are fakes, so no printer is needed and
//! the tests run the same on every operating system.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::rc::Rc;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};

use craft_ui::printing::{Printer, Submission};
use egui_kittest::kittest::Queryable;
use notecraft_engine::cmd::ids;
use notecraft_engine::session::{PrintDuplex, PrintJob};

use crate::print_dialog::PrintHost;
use crate::{AppShell, FilePicker};

const WINDOW: egui::Vec2 = egui::vec2(1280.0, 900.0);

/// A print host that lists two printers and records every job it is given.
#[derive(Debug, Clone)]
struct FakeHost {
    printers: Vec<Printer>,
    jobs: Arc<Mutex<Vec<PrintJob>>>,
    /// The answer to a job; `Err` is the spooler's reason.
    answer: Result<String, String>,
}

impl FakeHost {
    fn new() -> Self {
        Self {
            printers: vec![
                Printer {
                    name: "Lab".to_owned(),
                    default: false,
                },
                Printer {
                    name: "Office".to_owned(),
                    default: true,
                },
            ],
            jobs: Arc::new(Mutex::new(Vec::new())),
            answer: Ok("request id is Office-7".to_owned()),
        }
    }
}

impl PrintHost for FakeHost {
    fn discover(&self) -> std::sync::mpsc::Receiver<Vec<Printer>> {
        let (send, receive) = channel();
        let _ = send.send(self.printers.clone());
        receive
    }

    fn submit(&self, job: PrintJob) -> Submission {
        self.jobs.lock().unwrap().push(job);
        let (send, receive) = channel();
        let _ = send.send(self.answer.clone());
        receive
    }
}

#[derive(Debug, Default, Clone)]
struct Fake {
    folder: Option<String>,
    save_to: Option<String>,
}

impl FilePicker for Fake {
    fn pick_folder(&mut self, _title: &str) -> Option<String> {
        self.folder.clone()
    }
    fn pick_file(&mut self, _title: &str) -> Option<String> {
        None
    }
    fn save_pdf(&mut self, _title: &str, _file_name: &str) -> Option<String> {
        self.save_to.clone()
    }
}

struct Setup {
    dir: tempfile::TempDir,
    harness: egui_kittest::Harness<'static, AppShell>,
    jobs: Arc<Mutex<Vec<PrintJob>>>,
}

fn setup_with(host: FakeHost, save: Option<&str>) -> Setup {
    let dir = tempfile::TempDir::new().unwrap();
    let notebook = dir.path().join("nb");
    std::fs::create_dir_all(notebook.join("Notes")).unwrap();
    for (name, text) in [
        ("A", "# First\n\nHello print.\n"),
        ("B", "# Second\n\nMore words.\n"),
        ("C", "# Third\n\nLast page.\n"),
    ] {
        std::fs::write(notebook.join(format!("Notes/{name}.md")), text).unwrap();
    }
    let jobs = host.jobs.clone();
    let fake = Fake {
        folder: Some(notebook.to_string_lossy().into_owned()),
        save_to: save.map(|name| dir.path().join(name).to_string_lossy().into_owned()),
    };
    let shell = AppShell::empty()
        .with_picker(Box::new(fake))
        .with_print_host(Rc::new(host));
    let mut harness = egui_kittest::Harness::builder()
        .with_size(WINDOW)
        .build_ui_state(
            |ui, shell: &mut AppShell| {
                shell.logic(ui.ctx());
                shell.ui(ui);
            },
            shell,
        );
    harness.run();
    harness.get_by_label("Open Notebook").click();
    harness.run();
    Setup { dir, harness, jobs }
}

fn setup() -> Setup {
    setup_with(FakeHost::new(), None)
}

fn open_dialog(s: &mut Setup) {
    s.harness.get_by_label("File").click();
    s.harness.run();
    s.harness.get_by_label("Print").click();
    s.harness.run_steps(4);
}

fn toasts(s: &Setup) -> Vec<String> {
    s.harness
        .state()
        .toasts()
        .texts()
        .map(str::to_owned)
        .collect()
}

fn pdf_page_count(bytes: &[u8]) -> usize {
    lopdf::Document::load_mem(bytes).unwrap().get_pages().len()
}

fn media_box_width(bytes: &[u8]) -> f32 {
    let doc = lopdf::Document::load_mem(bytes).unwrap();
    let id = *doc.get_pages().values().next().unwrap();
    let media = doc
        .get_object(id)
        .unwrap()
        .as_dict()
        .unwrap()
        .get(b"MediaBox")
        .unwrap()
        .as_array()
        .unwrap()
        .clone();
    media[2].as_float().unwrap()
}

#[test]
fn print_opens_the_dialog_with_a_preview_and_no_coming_soon() {
    let mut s = setup();
    open_dialog(&mut s);
    assert!(s.harness.state().print_dialog().is_open());
    // The File page closed behind it.
    assert!(!s.harness.state().ribbon().backstage_open());
    assert!(toasts(&s).iter().all(|t| !t.contains("Coming Soon")));
    for label in [
        "Print to",
        "Current page",
        "Current section",
        "Landscape",
        "Page title and date",
        "Sheet 1 of 1",
    ] {
        let _ = s.harness.get_by_label(label);
    }
    assert!(s.harness.state().print_dialog().preview_sheet_count() >= 1);
    // The first printer marked default is chosen.
    assert_eq!(
        s.harness.state().print_dialog().settings().printer,
        "Office"
    );
    // Cancel closes it and nothing was sent.
    s.harness.get_by_label("Cancel").click();
    s.harness.run_steps(2);
    assert!(!s.harness.state().print_dialog().is_open());
    assert!(s.jobs.lock().unwrap().is_empty());
}

#[test]
fn print_sends_the_pdf_and_settings_to_the_host() {
    let mut s = setup();
    open_dialog(&mut s);
    s.harness.get_by_label("Landscape").click();
    s.harness.run_steps(2);
    click_print(&mut s);
    s.harness.run_steps(6);
    let jobs = s.jobs.lock().unwrap().clone();
    assert_eq!(jobs.len(), 1, "{:?}", toasts(&s));
    let job = &jobs[0];
    assert_eq!(job.printer, "Office");
    assert_eq!(job.copies, 1);
    assert_eq!(job.duplex, PrintDuplex::PrinterDefault);
    assert!(!job.grayscale);
    assert_eq!((job.pages, job.sheets), (1, 1));
    assert!(job.pdf.starts_with(b"%PDF-"));
    // Landscape Letter is 792 points wide.
    assert!((media_box_width(&job.pdf) - 792.0).abs() < 0.5);
    // The spooler took it: the dialog closed and said so.
    assert!(!s.harness.state().print_dialog().is_open());
    assert!(
        toasts(&s)
            .iter()
            .any(|t| t.starts_with("Sent to the printer.") && t.contains("Office-7")),
        "{:?}",
        toasts(&s)
    );
}

#[test]
fn the_section_scope_sends_every_page() {
    let mut s = setup();
    open_dialog(&mut s);
    s.harness.get_by_label("Current section").click();
    s.harness.run_steps(3);
    let _ = s.harness.get_by_label("Sheet 1 of 3");
    s.harness.get_by_label("Next").click();
    s.harness.run_steps(2);
    let _ = s.harness.get_by_label("Sheet 2 of 3");
    click_print(&mut s);
    s.harness.run_steps(6);
    let jobs = s.jobs.lock().unwrap().clone();
    assert_eq!(jobs.len(), 1);
    assert_eq!((jobs[0].pages, jobs[0].sheets), (3, 3));
    assert_eq!(pdf_page_count(&jobs[0].pdf), 3);
}

#[test]
fn a_page_range_limits_the_job_and_a_bad_range_blocks_printing() {
    let mut s = setup();
    open_dialog(&mut s);
    click_pages_radio(&mut s);
    s.harness.run_steps(2);
    // An empty range cannot print.
    let _ = s
        .harness
        .get_by_label("Type the pages to print, for example 1-3, 5.");
    s.harness.get_by_label("Page range").click();
    s.harness.get_by_label("Page range").type_text("2-3");
    s.harness.run_steps(4);
    assert_eq!(s.harness.state().print_dialog().preview_sheet_count(), 2);
    click_print(&mut s);
    s.harness.run_steps(6);
    let jobs = s.jobs.lock().unwrap().clone();
    assert_eq!(jobs.len(), 1, "{:?}", toasts(&s));
    assert_eq!(jobs[0].pages, 2);
    assert_eq!(pdf_page_count(&jobs[0].pdf), 2);
}

#[test]
fn a_page_range_past_the_section_is_refused() {
    let mut s = setup();
    open_dialog(&mut s);
    click_pages_radio(&mut s);
    s.harness.run_steps(2);
    s.harness.get_by_label("Page range").click();
    s.harness.get_by_label("Page range").type_text("9");
    s.harness.run_steps(4);
    let _ = s
        .harness
        .get_by_label("Page 9 is not in this section (1 to 3).");
    assert_eq!(s.harness.state().print_dialog().preview_sheet_count(), 0);
    assert!(s.jobs.lock().unwrap().is_empty());
}

#[test]
fn a_refused_job_keeps_the_dialog_open_and_says_why() {
    let mut host = FakeHost::new();
    host.answer = Err("lp: The printer is not accepting jobs.".to_owned());
    let mut s = setup_with(host, None);
    open_dialog(&mut s);
    click_print(&mut s);
    s.harness.run_steps(6);
    assert!(s.harness.state().print_dialog().is_open());
    let _ = s
        .harness
        .get_by_label("The job was not sent: lp: The printer is not accepting jobs.");
}

#[test]
fn print_to_pdf_file_asks_for_a_path_and_writes_the_pdf_without_a_printer() {
    let mut s = setup_with(FakeHost::new(), Some("printed.pdf"));
    open_dialog(&mut s);
    s.harness.get_by_label("PDF file").click();
    s.harness.run_steps(2);
    s.harness.get_by_label("Save as PDF...").click();
    s.harness.run_steps(6);
    let bytes = std::fs::read(s.dir.path().join("printed.pdf")).expect("the pdf was written");
    assert!(bytes.starts_with(b"%PDF-"));
    assert_eq!(pdf_page_count(&bytes), 1);
    // No job went to the host, the dialog closed, and the shell said where the file is.
    assert!(s.jobs.lock().unwrap().is_empty());
    assert!(!s.harness.state().print_dialog().is_open());
    assert!(
        toasts(&s)
            .iter()
            .any(|t| t.starts_with("Printed 1 sheet to a PDF file:")),
        "{:?}",
        toasts(&s)
    );
}

#[test]
fn canceling_the_save_dialog_keeps_the_print_dialog_open() {
    let mut s = setup_with(FakeHost::new(), None);
    open_dialog(&mut s);
    s.harness.get_by_label("PDF file").click();
    s.harness.run_steps(2);
    s.harness.get_by_label("Save as PDF...").click();
    s.harness.run_steps(4);
    assert!(s.harness.state().print_dialog().is_open());
    assert!(!s.dir.path().join("printed.pdf").exists());
}

#[test]
fn the_commands_work_without_the_dialog() {
    let mut s = setup();
    // With a printer named, the command queues a job for the host and reports it.
    assert!(s.harness.state_mut().dispatch(
        ids::FILE_PRINT.as_str(),
        serde_json::json!({ "printer": "Lab", "copies": 2, "duplex": "short", "grayscale": true }),
    ));
    s.harness.run_steps(6);
    let jobs = s.jobs.lock().unwrap().clone();
    assert_eq!(jobs.len(), 1);
    assert_eq!(
        (
            jobs[0].printer.as_str(),
            jobs[0].copies,
            jobs[0].duplex,
            jobs[0].grayscale
        ),
        ("Lab", 2, PrintDuplex::ShortEdge, true)
    );
    assert!(!s.harness.state().print_dialog().is_open());
    assert!(
        toasts(&s)
            .iter()
            .any(|t| t.starts_with("Sent to the printer.")),
        "{:?}",
        toasts(&s)
    );
    // Print Preview with no arguments opens the same dialog.
    assert!(!s
        .harness
        .state_mut()
        .dispatch(ids::FILE_PRINT_PREVIEW.as_str(), serde_json::Value::Null));
    s.harness.run_steps(3);
    assert!(s.harness.state().print_dialog().is_open());
}

/// The Print button (the window title has the same label).
fn click_print(s: &mut Setup) {
    s.harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Print")
        .click();
}

/// The "Pages" choice (the page list pane has a label with the same text).
fn click_pages_radio(s: &mut Setup) {
    s.harness
        .get_by_role_and_label(egui::accesskit::Role::RadioButton, "Pages")
        .click();
}
