//! `cargo xtask onenote-dump`: runs the `onenote_dump` example of `notecraft-onenote`.

use std::path::Path;
use std::process::Command;

/// Run the dump example with the given arguments.
pub fn dump(root: &Path, args: &[&str]) -> Result<(), String> {
    if args.is_empty() {
        return Err("usage: cargo xtask onenote-dump <file> [flags]".to_string());
    }
    let status = Command::new("cargo")
        .current_dir(root)
        .args([
            "run",
            "--quiet",
            "-p",
            "notecraft-onenote",
            "--example",
            "onenote_dump",
            "--",
        ])
        .args(args)
        .status()
        .map_err(|e| format!("cannot run cargo: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("onenote-dump failed".to_string())
    }
}
