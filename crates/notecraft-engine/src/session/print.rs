//! The print outbox (PR 3.7): `file.print` builds the PDF and parks it here, and the app takes it
//! and hands it to the operating system (the engine never talks to a printer, so it stays
//! free of OS code and builds for the browser).

use super::Session;

/// Two-sided printing, as the print dialog offers it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrintDuplex {
    /// Whatever the printer does by default.
    #[default]
    PrinterDefault,
    /// One-sided.
    Off,
    LongEdge,
    ShortEdge,
}

impl PrintDuplex {
    /// The `duplex` argument value of `file.print`.
    pub fn id(self) -> &'static str {
        match self {
            Self::PrinterDefault => "default",
            Self::Off => "off",
            Self::LongEdge => "long",
            Self::ShortEdge => "short",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "default" => Some(Self::PrinterDefault),
            "off" => Some(Self::Off),
            "long" => Some(Self::LongEdge),
            "short" => Some(Self::ShortEdge),
            _ => None,
        }
    }
}

/// A finished print-ready PDF and how to send it.
#[derive(Clone, Debug, PartialEq)]
pub struct PrintJob {
    pub pdf: Vec<u8>,
    /// The name the spooler shows for the job.
    pub title: String,
    /// The printer's name.
    pub printer: String,
    /// 1 to 999.
    pub copies: u32,
    pub duplex: PrintDuplex,
    pub grayscale: bool,
    /// Pages of the notebook printed, and sheets (PDF pages) of paper they take.
    pub pages: usize,
    pub sheets: usize,
}

impl Session {
    pub(crate) fn queue_print(&mut self, job: PrintJob) {
        self.print_outbox = Some(job);
    }

    /// The print job `file.print` queued, if any. The caller sends it to the printer.
    pub fn take_print_job(&mut self) -> Option<PrintJob> {
        self.print_outbox.take()
    }

    /// Whether a print job is waiting to be sent.
    pub fn has_print_job(&self) -> bool {
        self.print_outbox.is_some()
    }
}
