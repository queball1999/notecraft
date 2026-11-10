//! `mcp`: a Model Context Protocol server over stdio (docs/mcp.md). It is headless: it opens the
//! notebook folder in private sessions of the same engine the other subcommands use, and every
//! tool either reads the notebook or runs registry commands. The bridge to a running app
//! (`--connect`) is post-parity (docs/post-parity.md).

use std::process::ExitCode;

use crate::{bad_args, fail, notebook, Globals};

mod guard;
mod rpc;
mod tools;

#[cfg(test)]
mod tests;

/// `mcp [--allow-destructive]` on the `--notebook` (or the current folder, if it is one).
pub fn mcp(globals: &Globals, rest: &[String]) -> ExitCode {
    let mut allow_destructive = false;
    for arg in rest {
        match arg.as_str() {
            "--allow-destructive" => allow_destructive = true,
            "--connect" => {
                return bad_args(
                    "--connect (the bridge to a running app) is not available yet; see docs/post-parity.md",
                )
            }
            other => return bad_args(&format!("unknown option `{other}` for mcp")),
        }
    }
    let root = match notebook::locate(globals.notebook.as_deref()) {
        Ok(root) => root,
        Err(failure) => return fail(globals, &failure),
    };
    let log = matches!(
        globals.log_level.as_deref(),
        Some("info" | "debug" | "trace")
    );
    let server = tools::Server::new(root, allow_destructive);
    let mut rpc = rpc::Rpc::new(server, log);
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    match rpc.serve(stdin.lock(), stdout.lock()) {
        Ok(()) => ExitCode::SUCCESS,
        // The client went away while a reply was being written.
        Err(_) => ExitCode::from(crate::code::ERROR),
    }
}
