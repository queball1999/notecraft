//! Open a big notebook the way the app does, headless, and report the time and the peak memory.
//!
//! ```text
//! cargo run --release -p notecraft-engine --example perf_open -- generate /tmp/nb1000
//! cargo run --release -p notecraft-engine --example perf_open -- open /tmp/nb1000
//! ```
//!
//! `generate` writes 20 sections of 50 pages and builds the index. `open` runs `file.open_notebook`
//! in a fresh process (so the peak memory is the open alone) and prints the open time and, on
//! Linux, the peak resident set size from `/proc/self/status` (`VmHWM`). A developer tool: not
//! shipped, and it prints to stdout on purpose.

use std::path::PathBuf;
use std::time::Instant;

use notecraft_engine::cmd::Registry;
use notecraft_engine::search::index_notebook;
use notecraft_engine::Session;
use serde_json::json;

#[path = "../benches/support/mod.rs"]
mod support;

/// A line of `/proc/self/status` in kibibytes, on Linux.
fn proc_kib(key: &str) -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with(key))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

fn report_memory(label: &str) {
    match (proc_kib("VmRSS:"), proc_kib("VmHWM:")) {
        (Some(now), Some(peak)) => println!(
            "{label}: resident {:.1} MiB, peak {:.1} MiB",
            now as f64 / 1024.0,
            peak as f64 / 1024.0
        ),
        _ => println!("{label}: memory is only read on Linux (use the task manager elsewhere)"),
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(mode), Some(dir)) = (args.next(), args.next().map(PathBuf::from)) else {
        println!("usage: perf_open generate|open <folder>");
        return;
    };
    match mode.as_str() {
        "generate" => {
            support::build_notebook(&dir, 20, 50);
            let started = Instant::now();
            match index_notebook(&dir, true) {
                Ok(summary) => println!(
                    "generated {} pages, indexed in {:.0} ms",
                    summary.pages,
                    started.elapsed().as_secs_f64() * 1000.0
                ),
                Err(err) => println!("indexing failed: {err}"),
            }
        }
        "open" => {
            report_memory("before");
            let started = Instant::now();
            let registry = Registry::builtin();
            let mut session = Session::new();
            let setup = started.elapsed();
            let opened = registry.run(
                &mut session,
                "file.open_notebook",
                json!({ "path": dir.to_string_lossy() }),
            );
            let total = started.elapsed();
            let pages: usize = session
                .notebooks()
                .iter()
                .flat_map(|nb| notecraft_model::section::sections(&nb.sections))
                .map(|section| section.pages.len())
                .sum();
            println!(
                "file.open_notebook: {} ({} pages in the tree), session setup {:.1} ms, open {:.1} ms",
                if opened.is_ok() { "ok" } else { "failed" },
                pages,
                setup.as_secs_f64() * 1000.0,
                (total - setup).as_secs_f64() * 1000.0
            );
            report_memory("after open");
        }
        _ => println!("usage: perf_open generate|open <folder>"),
    }
}
