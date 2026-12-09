//! Command-line arguments: `notecraft [--version] [--help] [--control <port>] [--perf-log] [--new-instance] [<notebook folder, page file, or notecraft:// link>]`.
//!
//! Parsing works on `OsString` so a path that is not valid UTF-8 is carried through intact.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
pub enum Cli {
    /// Start the app, opening `open` first if given, and serving the control channel on
    /// `control` (a 127.0.0.1 port) if given.
    Launch {
        open: Option<PathBuf>,
        /// A `notecraft://` link to open after the app starts (the operating system hands one
        /// over when a link is clicked).
        url: Option<String>,
        control: Option<u16>,
        /// Log the start-up time and the frame times (docs/architecture.md section 17).
        perf_log: bool,
        /// Start a new process even if NoteCraft is already running (`--new-instance`).
        new_instance: bool,
    },
    /// Print the version line and exit.
    Version,
    /// Print the usage text and exit.
    Help,
}

/// A command line the app does not accept.
#[derive(Debug, PartialEq, Eq)]
pub enum ArgError {
    UnknownFlag(String),
    TooManyPaths,
    /// `--control` was given no port.
    MissingPort,
    /// The `--control` value is not a port from 1 to 65535.
    BadPort(String),
}

impl std::fmt::Display for ArgError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownFlag(flag) => write!(f, "unknown option: {flag}"),
            Self::TooManyPaths => write!(f, "only one notebook folder or page file can be opened"),
            Self::MissingPort => write!(f, "--control needs a port number"),
            Self::BadPort(port) => write!(f, "not a port from 1 to 65535: {port}"),
        }
    }
}

/// The text printed by `--help` and after an argument error.
pub const USAGE: &str = "Usage: notecraft [OPTIONS] [PATH]

Open a notebook folder, a page file (.md, .notecraft), or a notecraft:// link at launch.
With no PATH, the notebook or page open at the last exit reopens.

Options:
  -h, --help     Print this help and exit
  -V, --version  Print version and build info and exit
      --control PORT
                 Serve the control channel on 127.0.0.1:PORT, so tests, scripts, and AI
                 agents can drive this window (off by default; see Control channel below)
      --new-instance
                 Start a new process even when NoteCraft is already running (by default
                 a path or notecraft:// link is handed to the running app, which opens it)
      --perf-log Log the time to the first frame and per-second frame statistics to the
                 log file (for measuring start-up and frame rate; off by default)

Control channel (--control PORT):
  Newline-delimited JSON-RPC 2.0 over TCP, on 127.0.0.1 only. At start the app writes a
  random token (64 hex characters) to control.token in the settings folder, readable only
  by you, and deletes it at exit. The first request on a connection must be:
    {\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"auth\",\"params\":{\"token\":\"<control.token>\"}}
  Any other first request, or a wrong token, closes the connection. Then:
    help                     every method with its params and result
    command.list             every command with the JSON Schema of its args
    command.find             search commands: {\"query\":\"table\",\"limit\":10}
    command.run              run a command by id: {\"id\":\"view.zoom\",\"args\":{\"percent\":150}}
    state.get                notebook, section, page, caret, selection, dialogs, toasts,
                             unsaved pages; {\"path\":\"page.id\"} for one value
    wait.idle                wait until nothing is left to repaint
    screenshot               the next frame as a base64 PNG
  Dialogs are answered with the commands dialog.answer and dialog.close.
  Full reference: docs/control-protocol.md.
";

/// Parse the arguments after the program name. `--help` and `--version` win over everything
/// else on the line; `--` ends the options so a path may start with a dash.
pub fn parse<I>(args: I) -> Result<Cli, ArgError>
where
    I: IntoIterator<Item = OsString>,
{
    let mut path: Option<PathBuf> = None;
    let mut url: Option<String> = None;
    let mut version = false;
    let mut help = false;
    let mut control = None;
    let mut perf_log = false;
    let mut new_instance = false;
    let mut options_done = false;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if !options_done {
            if arg == OsStr::new("--") {
                options_done = true;
                continue;
            }
            if arg == OsStr::new("--version") || arg == OsStr::new("-V") {
                version = true;
                continue;
            }
            if arg == OsStr::new("--help") || arg == OsStr::new("-h") {
                help = true;
                continue;
            }
            if arg == OsStr::new("--new-instance") {
                new_instance = true;
                continue;
            }
            if arg == OsStr::new("--perf-log") {
                perf_log = true;
                continue;
            }
            if arg == OsStr::new("--control") {
                let value = args.next().ok_or(ArgError::MissingPort)?;
                control = Some(parse_port(&value)?);
                continue;
            }
            if let Some(value) = arg.to_string_lossy().strip_prefix("--control=") {
                control = Some(parse_port(OsStr::new(value))?);
                continue;
            }
            if arg.to_string_lossy().starts_with('-') && arg != OsStr::new("-") {
                return Err(ArgError::UnknownFlag(arg.to_string_lossy().into_owned()));
            }
        }
        if path.is_some() || url.is_some() {
            return Err(ArgError::TooManyPaths);
        }
        let text = arg.to_string_lossy();
        if text
            .get(..12)
            .is_some_and(|head| head.eq_ignore_ascii_case("notecraft://"))
        {
            url = Some(text.into_owned());
        } else {
            path = Some(PathBuf::from(arg));
        }
    }
    Ok(if help {
        Cli::Help
    } else if version {
        Cli::Version
    } else {
        Cli::Launch {
            open: path,
            url,
            control,
            perf_log,
            new_instance,
        }
    })
}

/// A TCP port from 1 to 65535 (0 would mean "any", which a client could not find).
fn parse_port(value: &OsStr) -> Result<u16, ArgError> {
    let text = value.to_string_lossy();
    match text.parse::<u16>() {
        Ok(port) if port != 0 => Ok(port),
        _ => Err(ArgError::BadPort(text.chars().take(32).collect())),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Result<Cli, ArgError> {
        parse(args.iter().map(OsString::from))
    }

    #[test]
    fn no_arguments_launches_plain() {
        assert_eq!(
            p(&[]),
            Ok(Cli::Launch {
                open: None,
                url: None,
                control: None,
                perf_log: false,
                new_instance: false
            })
        );
    }

    #[test]
    fn perf_log_is_off_unless_given() {
        let log = |args: &[&str]| match p(args) {
            Ok(Cli::Launch { perf_log, .. }) => perf_log,
            _ => false,
        };
        assert!(!log(&[]));
        assert!(!log(&["Notes"]));
        assert!(log(&["--perf-log"]));
        assert!(log(&["--perf-log", "Notes"]));
        assert!(log(&["Notes", "--perf-log", "--control", "9000"]));
    }

    #[test]
    fn new_instance_is_off_unless_given() {
        let flag = |args: &[&str]| match p(args) {
            Ok(Cli::Launch { new_instance, .. }) => new_instance,
            _ => false,
        };
        assert!(!flag(&["Notes"]));
        assert!(flag(&["--new-instance"]));
        assert!(flag(&[
            "--new-instance",
            "notecraft://open?notebook=a&page=b"
        ]));
        assert!(flag(&["Notes", "--new-instance"]));
    }

    #[test]
    fn version_and_help_flags() {
        assert_eq!(p(&["--version"]), Ok(Cli::Version));
        assert_eq!(p(&["-V"]), Ok(Cli::Version));
        assert_eq!(p(&["--help"]), Ok(Cli::Help));
        assert_eq!(p(&["-h"]), Ok(Cli::Help));
        assert_eq!(p(&["-V", "--help"]), Ok(Cli::Help));
    }

    #[test]
    fn one_path_is_opened() {
        assert_eq!(
            p(&["Notes/Work"]),
            Ok(Cli::Launch {
                open: Some(PathBuf::from("Notes/Work")),
                url: None,
                control: None,
                perf_log: false,
                new_instance: false
            })
        );
    }

    #[test]
    fn double_dash_allows_a_dashed_path() {
        assert_eq!(
            p(&["--", "-odd"]),
            Ok(Cli::Launch {
                open: Some(PathBuf::from("-odd")),
                url: None,
                control: None,
                perf_log: false,
                new_instance: false
            })
        );
    }

    #[test]
    fn a_notecraft_link_is_opened_as_a_link_not_a_path() {
        let link = "notecraft://open?notebook=nb_1&page=pg_2";
        assert_eq!(
            p(&[link]),
            Ok(Cli::Launch {
                open: None,
                url: Some(link.to_owned()),
                control: None,
                perf_log: false,
                new_instance: false
            })
        );
        assert!(matches!(
            p(&["NoteCraft://open?notebook=x"]),
            Ok(Cli::Launch {
                url: Some(_),
                open: None,
                ..
            })
        ));
        assert_eq!(p(&[link, "Notes"]), Err(ArgError::TooManyPaths));
        assert_eq!(p(&["Notes", link]), Err(ArgError::TooManyPaths));
        // Short or odd text is just a path.
        assert!(matches!(
            p(&["notecraft:/x"]),
            Ok(Cli::Launch {
                open: Some(_),
                url: None,
                ..
            })
        ));
        assert!(matches!(
            p(&["\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}"]),
            Ok(Cli::Launch { url: None, .. })
        ));
    }

    #[test]
    fn two_paths_are_an_error() {
        assert_eq!(p(&["a", "b"]), Err(ArgError::TooManyPaths));
    }

    #[test]
    fn unknown_flag_is_an_error() {
        assert_eq!(
            p(&["--wat"]),
            Err(ArgError::UnknownFlag("--wat".to_owned()))
        );
        assert!(p(&["a", "-x"]).is_err());
    }

    fn launch_control(args: &[&str]) -> Result<Option<u16>, ArgError> {
        match p(args)? {
            Cli::Launch { control, .. } => Ok(control),
            other => panic!("not a launch: {other:?}"),
        }
    }

    #[test]
    fn control_is_off_unless_given() {
        assert_eq!(launch_control(&[]), Ok(None));
        assert_eq!(launch_control(&["Notes"]), Ok(None));
    }

    #[test]
    fn control_takes_a_port() {
        assert_eq!(launch_control(&["--control", "47830"]), Ok(Some(47830)));
        assert_eq!(launch_control(&["--control=47830"]), Ok(Some(47830)));
        assert_eq!(launch_control(&["--control", "65535"]), Ok(Some(65535)));
        assert_eq!(launch_control(&["--control", "1"]), Ok(Some(1)));
        assert_eq!(
            p(&["--control", "9000", "Notes"]),
            Ok(Cli::Launch {
                open: Some(PathBuf::from("Notes")),
                url: None,
                control: Some(9000),
                perf_log: false,
                new_instance: false
            })
        );
    }

    #[test]
    fn bad_control_ports_are_errors() {
        assert_eq!(p(&["--control"]), Err(ArgError::MissingPort));
        for bad in [
            "0",
            "65536",
            "-1",
            "abc",
            "",
            "80.5",
            "99999999999999999999",
        ] {
            assert_eq!(
                p(&["--control", bad]),
                Err(ArgError::BadPort(bad.to_owned())),
                "{bad}"
            );
        }
        assert_eq!(p(&["--control=x"]), Err(ArgError::BadPort("x".to_owned())));
    }

    #[cfg(windows)]
    #[test]
    fn non_utf8_path_survives() {
        use std::os::windows::ffi::OsStringExt;
        let odd = OsString::from_wide(&[0x4e, 0xD800, 0x6f]);
        assert_eq!(
            parse([odd.clone()]),
            Ok(Cli::Launch {
                open: Some(PathBuf::from(odd)),
                url: None,
                control: None,
                perf_log: false,
                new_instance: false
            })
        );
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_path_survives() {
        use std::os::unix::ffi::OsStringExt;
        let odd = OsString::from_vec(vec![b'N', 0xff, b'o']);
        assert_eq!(
            parse([odd.clone()]),
            Ok(Cli::Launch {
                open: Some(PathBuf::from(odd)),
                url: None,
                control: None,
                perf_log: false,
                new_instance: false
            })
        );
    }
}
