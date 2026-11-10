//! Printing for the desktop app (PR 3.7): the [`PrintHost`] the Print dialog talks to, built on
//! `craft-print`, which wraps the Windows print API and CUPS (macOS and Linux). This is the one
//! place NoteCraft reaches the operating system's printers; the engine only builds the PDF.
//!
//! Finding printers and sending a job both run `craft-print` on a worker thread, because they
//! start `lpstat` and `lp` (or call the Windows spooler) and may take a while. The window is
//! woken when the answer is ready.

use std::sync::mpsc::{channel, Receiver};

use craft_ui::printing::{Printer, Submission};
use notecraft_engine::session::{PrintDuplex, PrintJob};
use notecraft_ui_egui::PrintHost;

/// Prints through `craft-print`.
#[derive(Clone, Debug, Default)]
pub struct CraftPrintHost {
    /// Woken when a worker has an answer; `None` in tests.
    ctx: Option<egui::Context>,
}

impl CraftPrintHost {
    pub fn new(ctx: egui::Context) -> Self {
        Self { ctx: Some(ctx) }
    }

    fn wake(ctx: &Option<egui::Context>) {
        if let Some(ctx) = ctx {
            ctx.request_repaint();
        }
    }
}

/// The `craft-print` job for a job the engine queued. The PDF is already cut for its paper, so
/// it is sent at its own size (`Scaling::Exact`).
pub fn craft_job(job: &PrintJob) -> craft_print::Job {
    craft_print::Job {
        printer: Some(job.printer.clone()),
        copies: job.copies.clamp(1, 999),
        collate: true,
        duplex: match job.duplex {
            PrintDuplex::PrinterDefault => None,
            PrintDuplex::Off => Some(craft_print::Duplex::Off),
            PrintDuplex::LongEdge => Some(craft_print::Duplex::LongEdge),
            PrintDuplex::ShortEdge => Some(craft_print::Duplex::ShortEdge),
        },
        scaling: craft_print::Scaling::Exact,
        grayscale: job.grayscale,
        title: format!("NoteCraft: {}", job.title),
        options: Vec::new(),
    }
}

impl PrintHost for CraftPrintHost {
    fn discover(&self) -> Receiver<Vec<Printer>> {
        let (send, receive) = channel();
        let ctx = self.ctx.clone();
        let worker = std::thread::Builder::new()
            .name("notecraft-printers".to_owned())
            .spawn(move || {
                let printers = craft_print::printers()
                    .into_iter()
                    .map(|p| Printer {
                        name: p.name,
                        default: p.default,
                    })
                    .collect();
                let _ = send.send(printers);
                Self::wake(&ctx);
            });
        if let Err(err) = worker {
            // The sender went with the closure: the receiver reports a failed search.
            tracing::warn!(error = %err, "could not start the printer search");
        }
        receive
    }

    fn submit(&self, job: PrintJob) -> Submission {
        let (send, receive) = channel();
        let ctx = self.ctx.clone();
        let worker = std::thread::Builder::new()
            .name("notecraft-print".to_owned())
            .spawn(move || {
                let result = craft_print::submit(&job.pdf, &craft_job(&job));
                match &result {
                    Ok(receipt) => {
                        tracing::info!(printer = %job.printer, %receipt, "print job sent")
                    }
                    Err(err) => {
                        tracing::warn!(printer = %job.printer, error = %err, "print job failed")
                    }
                }
                let _ = send.send(result.map_err(|err| err.to_string()));
                Self::wake(&ctx);
            });
        if let Err(err) = worker {
            tracing::warn!(error = %err, "could not start the print job");
        }
        receive
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use std::rc::Rc;
    use std::time::Duration;

    use notecraft_ui_egui::AppShell;
    use serde_json::json;

    use super::*;

    fn job() -> PrintJob {
        PrintJob {
            pdf: b"%PDF-1.7\n".to_vec(),
            title: "Meeting notes".to_owned(),
            printer: "Office".to_owned(),
            copies: 2,
            duplex: PrintDuplex::LongEdge,
            grayscale: true,
            pages: 1,
            sheets: 1,
        }
    }

    #[test]
    fn the_job_handed_to_craft_print_carries_the_dialog_settings() {
        let made = craft_job(&job());
        assert_eq!(made.printer.as_deref(), Some("Office"));
        assert_eq!(made.copies, 2);
        assert_eq!(made.duplex, Some(craft_print::Duplex::LongEdge));
        assert!(made.grayscale);
        assert!(made.collate);
        assert_eq!(made.scaling, craft_print::Scaling::Exact);
        assert_eq!(made.title, "NoteCraft: Meeting notes");
        let mut plain = job();
        plain.duplex = PrintDuplex::PrinterDefault;
        assert_eq!(craft_job(&plain).duplex, None);
        plain.duplex = PrintDuplex::Off;
        assert_eq!(craft_job(&plain).duplex, Some(craft_print::Duplex::Off));
        plain.duplex = PrintDuplex::ShortEdge;
        assert_eq!(
            craft_job(&plain).duplex,
            Some(craft_print::Duplex::ShortEdge)
        );
        plain.copies = 5000;
        assert_eq!(craft_job(&plain).copies, 999);
    }

    #[test]
    fn craft_print_would_send_that_job_to_the_named_printer() {
        // `command_preview` describes the job without starting a process or making a file, so
        // it is the same check on every operating system (lp on macOS and Linux, the in-process
        // XPS path on Windows).
        let preview = craft_print::command_preview(&craft_job(&job())).unwrap();
        let text = preview.join(" ");
        assert!(text.contains("Office"), "{text}");
        if cfg!(windows) {
            assert!(text.contains("copies=2"), "{text}");
            assert!(text.contains("two-sided-long-edge"), "{text}");
            assert!(text.contains("color=monochrome"), "{text}");
        } else {
            assert!(text.contains("-n 2"), "{text}");
            assert!(text.contains("sides=two-sided-long-edge"), "{text}");
            assert!(text.contains("print-color-mode=monochrome"), "{text}");
        }
    }

    #[test]
    fn a_printer_that_does_not_exist_fails_with_a_reason_and_no_panic() {
        let mut missing = job();
        missing.printer = "NoteCraft-No-Such-Printer-7f3a".to_owned();
        let receipt = CraftPrintHost::default()
            .submit(missing)
            .recv_timeout(Duration::from_secs(60))
            .expect("the worker answers");
        let why = receipt.expect_err("no printer has that name");
        assert!(!why.trim().is_empty());
    }

    #[test]
    fn looking_for_printers_answers_even_when_there_are_none() {
        let printers = CraftPrintHost::default()
            .discover()
            .recv_timeout(Duration::from_secs(60))
            .expect("the worker answers");
        // Whatever this machine has; at most one printer is marked default.
        assert!(printers.iter().filter(|p| p.default).count() <= 1);
    }

    #[test]
    fn print_to_file_works_through_the_real_host_on_every_os() {
        let dir = tempfile::TempDir::new().unwrap();
        let notebook = dir.path().join("nb");
        std::fs::create_dir_all(notebook.join("Notes")).unwrap();
        std::fs::write(notebook.join("Notes/First.md"), "# First\n\nHello print.\n").unwrap();
        let mut shell = AppShell::empty().with_print_host(Rc::new(CraftPrintHost::default()));
        assert!(shell.dispatch(
            "file.open_notebook",
            json!({ "path": notebook.to_string_lossy() })
        ));
        let out = dir.path().join("printed.pdf");
        assert!(shell.dispatch(
            "file.print",
            json!({ "path": out.to_string_lossy(), "scope": "page" })
        ));
        let bytes = std::fs::read(&out).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        let doc = lopdf::Document::load_mem(&bytes).unwrap();
        assert_eq!(doc.get_pages().len(), 1);
        let text = doc.extract_text(&[1]).unwrap_or_default();
        assert!(text.contains("Hello print"), "{text}");
    }
}
