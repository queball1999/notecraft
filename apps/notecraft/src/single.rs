//! Single-instance handling (docs/markdown.md section 5.5, docs/architecture.md section 19).
//!
//! A running NoteCraft listens on a random port of 127.0.0.1 and writes the port and a random
//! token to `instance.json` in the settings folder (mode 0600 on Unix; on Windows the file
//! keeps the permissions of `%APPDATA%\NoteCraft`). A second launch that names a path or a
//! `notecraft://` link reads that file, sends one line with the token and the request, and
//! exits when the running app answers `ok`. If nothing answers in a short time the new process
//! starts normally; `--new-instance` skips all of this.
//!
//! Only two requests exist, `open url` and `open path`. Everything that arrives is untrusted:
//! the line is bounded, the token must match, the JSON is read leniently, and the URL or path
//! is validated again here before the UI thread sees it. The UI thread runs the request
//! through the same `AppShell::open_url` and `AppShell::open_path` the command line uses.

use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, TrySendError};
use std::sync::Arc;
use std::time::Duration;

/// Name of the file in the settings folder that tells a second launch where to knock.
pub const INSTANCE_FILE: &str = "instance.json";
/// The longest message line accepted, newline included.
pub const MAX_MESSAGE: usize = 8 * 1024;
/// The longest path accepted, in bytes.
const MAX_PATH_BYTES: usize = 4096;
/// The longest instance file read.
const MAX_FILE: u64 = 4 * 1024;
/// Most requests waiting for the UI thread; more are refused as busy.
const QUEUE: usize = 16;
/// Most connections served at once; more are dropped on accept.
const MAX_CLIENTS: usize = 4;
/// How long a client may take to send its line.
const READ_TIMEOUT: Duration = Duration::from_secs(2);
/// How long a second launch waits to connect and for the answer before it starts normally.
pub const FORWARD_TIMEOUT: Duration = Duration::from_millis(1500);
/// Most requests the UI thread runs per frame.
pub const PER_FRAME: usize = 8;

/// What a second launch asks the running app to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Open a `notecraft://` link.
    Url(String),
    /// Open a notebook folder or page file (an absolute path).
    Path(PathBuf),
}

/// Why a message was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    TooLong,
    NotJson,
    BadToken,
    BadRequest,
    Busy,
}

impl Refusal {
    fn text(self) -> &'static str {
        match self {
            Self::TooLong => "message too long",
            Self::NotJson => "not a request",
            Self::BadToken => "not allowed",
            Self::BadRequest => "not a valid url or path",
            Self::Busy => "busy",
        }
    }
}

/// The request for the command line, if there is one worth forwarding: a link, or a path made
/// absolute against the current directory. A path that is not valid UTF-8 cannot travel as
/// JSON, so it gives `None` and the new process opens it itself.
pub fn request_for(open: Option<&Path>, url: Option<&str>) -> Option<Request> {
    if let Some(url) = url {
        return Some(Request::Url(url.to_owned()));
    }
    let path = open?;
    let full = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    full.to_str()?;
    Some(Request::Path(full))
}

/// One request as the line a client sends (no trailing newline).
pub fn encode(token: &str, request: &Request) -> String {
    let open = match request {
        Request::Url(url) => json!({ "url": url }),
        Request::Path(path) => json!({ "path": path.to_string_lossy() }),
    };
    json!({ "token": token, "open": open }).to_string()
}

/// Whether two tokens are equal, without stopping at the first difference.
fn same_token(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = a.len() ^ b.len();
    for (x, y) in a.iter().zip(b) {
        diff |= usize::from(x ^ y);
    }
    diff == 0
}

#[derive(Deserialize)]
struct Message {
    token: Option<String>,
    open: Option<Open>,
}

#[derive(Deserialize)]
struct Open {
    url: Option<String>,
    path: Option<String>,
}

/// Read one message line: the token must match and the request must be a valid link or an
/// absolute path. Unknown keys are ignored.
pub fn parse_message(line: &[u8], token: &str) -> Result<Request, Refusal> {
    if line.len() > MAX_MESSAGE {
        return Err(Refusal::TooLong);
    }
    let message: Message = serde_json::from_slice(line).map_err(|_| Refusal::NotJson)?;
    if !message
        .token
        .as_deref()
        .is_some_and(|sent| same_token(sent, token))
    {
        return Err(Refusal::BadToken);
    }
    let open = message.open.ok_or(Refusal::BadRequest)?;
    match (open.url, open.path) {
        (Some(url), None) => {
            if notecraft_markdown::url::NoteCraftUrl::parse(&url).is_some() {
                Ok(Request::Url(url))
            } else {
                Err(Refusal::BadRequest)
            }
        }
        (None, Some(path)) => {
            let bad = path.is_empty()
                || path.len() > MAX_PATH_BYTES
                || path.chars().any(char::is_control)
                || !Path::new(&path).is_absolute();
            if bad {
                Err(Refusal::BadRequest)
            } else {
                Ok(Request::Path(PathBuf::from(path)))
            }
        }
        _ => Err(Refusal::BadRequest),
    }
}

/// The contents of `instance.json`.
#[derive(Deserialize)]
struct InstanceFile {
    port: Option<u16>,
    token: Option<String>,
}

fn read_instance(path: &Path) -> Option<(String, u16, String)> {
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_FILE)
        .read_to_string(&mut text)
        .ok()?;
    let file: InstanceFile = serde_json::from_str(&text).ok()?;
    let port = file.port.filter(|port| *port != 0)?;
    let token = file.token.filter(|t| !t.is_empty() && t.len() <= 256)?;
    Some((text, port, token))
}

/// What a second launch found out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    /// The running app took the request; this process should exit.
    Delivered,
    /// No running app answered; start normally.
    NotRunning,
}

/// Hand `request` to the running app named by `dir/instance.json`. A file nobody listens for
/// (the app crashed) is removed; a file whose app did not answer in time is kept.
pub fn forward(dir: &Path, request: &Request, timeout: Duration) -> Delivery {
    let file = dir.join(INSTANCE_FILE);
    let Some((text, port, token)) = read_instance(&file) else {
        return Delivery::NotRunning;
    };
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = match TcpStream::connect_timeout(&addr, timeout) {
        Ok(stream) => stream,
        Err(e) => {
            if e.kind() != std::io::ErrorKind::TimedOut {
                remove_if_unchanged(&file, &text);
            }
            return Delivery::NotRunning;
        }
    };
    let _ = stream.set_write_timeout(Some(timeout));
    let _ = stream.set_read_timeout(Some(timeout));
    let mut line = encode(&token, request);
    line.push('\n');
    if stream
        .write_all(line.as_bytes())
        .and_then(|()| stream.flush())
        .is_err()
    {
        return Delivery::NotRunning;
    }
    let mut reply = Vec::new();
    let mut reader = BufReader::new(stream).take(1024);
    if reader.read_until(b'\n', &mut reply).is_err() {
        return Delivery::NotRunning;
    }
    let ok = serde_json::from_slice::<Value>(&reply)
        .ok()
        .and_then(|v| v.get("ok").and_then(Value::as_bool))
        .unwrap_or(false);
    if ok {
        Delivery::Delivered
    } else {
        Delivery::NotRunning
    }
}

fn remove_if_unchanged(file: &Path, text: &str) {
    let mut now = String::new();
    let same = std::fs::File::open(file)
        .and_then(|f| f.take(MAX_FILE).read_to_string(&mut now))
        .is_ok()
        && now == text;
    if same {
        let _ = std::fs::remove_file(file);
    }
}

/// The listening half, in the running app.
pub struct Listener {
    jobs: Receiver<Request>,
    file: PathBuf,
    content: String,
    #[cfg_attr(not(test), allow(dead_code))]
    addr: SocketAddr,
}

impl Listener {
    /// Listen on a random loopback port and write `dir/instance.json`, replacing a file left by
    /// an app that crashed. `wake` is called after each request is queued.
    pub fn start(dir: &Path, wake: Arc<dyn Fn() + Send + Sync>) -> Result<Self, String> {
        let token = crate::control::new_token().map_err(|e| format!("no token: {e}"))?;
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
            .map_err(|e| format!("could not listen: {e}"))?;
        let addr = listener
            .local_addr()
            .map_err(|e| format!("no local address: {e}"))?;
        let content = json!({ "port": addr.port(), "token": token }).to_string();
        let file = dir.join(INSTANCE_FILE);
        crate::control::write_token(&file, &content)
            .map_err(|e| format!("could not write {}: {e}", file.display()))?;
        let (tx, jobs) = mpsc::sync_channel(QUEUE);
        let clients = Arc::new(AtomicUsize::new(0));
        std::thread::Builder::new()
            .name("single-instance".to_owned())
            .spawn(move || {
                for stream in listener.incoming() {
                    let Ok(stream) = stream else { continue };
                    if clients.fetch_add(1, Ordering::SeqCst) >= MAX_CLIENTS {
                        clients.fetch_sub(1, Ordering::SeqCst);
                        continue;
                    }
                    let (tx, token, wake, slot) =
                        (tx.clone(), token.clone(), wake.clone(), clients.clone());
                    let spawned = std::thread::Builder::new()
                        .name("single-instance-client".to_owned())
                        .spawn(move || {
                            serve(stream, &token, &tx, &*wake);
                            slot.fetch_sub(1, Ordering::SeqCst);
                        });
                    if spawned.is_err() {
                        clients.fetch_sub(1, Ordering::SeqCst);
                    }
                }
            })
            .map_err(|e| format!("could not start the listener thread: {e}"))?;
        Ok(Self {
            jobs,
            file,
            content,
            addr,
        })
    }

    /// Where it listens.
    #[cfg(test)]
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// The next waiting request, if any. Never blocks.
    pub fn try_request(&self) -> Option<Request> {
        self.jobs.try_recv().ok()
    }

    /// Remove `instance.json` (best effort), unless a newer app already replaced it.
    pub fn shutdown(&self) {
        remove_if_unchanged(&self.file, &self.content);
    }
}

fn reply(stream: &mut TcpStream, result: Result<(), Refusal>) {
    let body = match result {
        Ok(()) => json!({ "ok": true }),
        Err(refusal) => json!({ "ok": false, "error": refusal.text() }),
    };
    let _ = stream
        .write_all(format!("{body}\n").as_bytes())
        .and_then(|()| stream.flush());
}

/// Serve one client: read one bounded line, check it, queue the request, answer.
fn serve(
    mut stream: TcpStream,
    token: &str,
    jobs: &mpsc::SyncSender<Request>,
    wake: &(dyn Fn() + Sync),
) {
    let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
    let _ = stream.set_write_timeout(Some(READ_TIMEOUT));
    let Ok(read_half) = stream.try_clone() else {
        return;
    };
    let mut line = Vec::new();
    let limit = u64::try_from(MAX_MESSAGE).unwrap_or(8192).saturating_add(1);
    let mut reader = BufReader::new(read_half).take(limit);
    if reader.read_until(b'\n', &mut line).is_err() {
        return;
    }
    if line.last() == Some(&b'\n') {
        line.pop();
    } else if line.len() > MAX_MESSAGE {
        reply(&mut stream, Err(Refusal::TooLong));
        return;
    }
    let result = parse_message(&line, token).and_then(|request| match jobs.try_send(request) {
        Ok(()) => Ok(()),
        Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => Err(Refusal::Busy),
    });
    if result.is_ok() {
        wake();
    }
    reply(&mut stream, result);
}

/// Ask the window system to show the window and give it the focus.
pub fn bring_to_front(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    ctx.request_repaint();
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    const URL: &str = "notecraft://open?notebook=nb1&page=pg1";

    fn abs() -> PathBuf {
        std::env::temp_dir().join("Notes").join("a.md")
    }

    fn start(dir: &Path) -> (Listener, Arc<AtomicBool>) {
        let woke = Arc::new(AtomicBool::new(false));
        let flag = woke.clone();
        let listener = Listener::start(
            dir,
            Arc::new(move || {
                flag.store(true, Ordering::SeqCst);
            }),
        )
        .unwrap();
        (listener, woke)
    }

    fn wait_request(listener: &Listener) -> Option<Request> {
        for _ in 0..200 {
            if let Some(request) = listener.try_request() {
                return Some(request);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        None
    }

    /// Send raw bytes to the listener and return the reply line.
    fn raw(addr: SocketAddr, bytes: &[u8]) -> String {
        let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        // A refused oversize message may reset the connection while we are still writing.
        let _ = stream.write_all(bytes);
        let _ = stream.flush();
        let mut reply = String::new();
        let _ = BufReader::new(stream).read_line(&mut reply);
        reply
    }

    fn token_of(dir: &Path) -> String {
        read_instance(&dir.join(INSTANCE_FILE)).unwrap().2
    }

    #[test]
    fn round_trip_delivers_a_url_and_a_path() {
        let dir = tempfile::tempdir().unwrap();
        let (listener, woke) = start(dir.path());
        let url = Request::Url(URL.to_owned());
        assert_eq!(
            forward(dir.path(), &url, Duration::from_secs(2)),
            Delivery::Delivered
        );
        assert!(woke.load(Ordering::SeqCst));
        assert_eq!(wait_request(&listener), Some(url));
        let path = Request::Path(abs());
        assert_eq!(
            forward(dir.path(), &path, Duration::from_secs(2)),
            Delivery::Delivered
        );
        assert_eq!(wait_request(&listener), Some(path));
        assert_eq!(listener.try_request(), None);
    }

    #[test]
    fn the_instance_file_is_private_and_shutdown_removes_it() {
        let dir = tempfile::tempdir().unwrap();
        let (listener, _) = start(dir.path());
        let file = dir.path().join(INSTANCE_FILE);
        assert!(file.exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        listener.shutdown();
        assert!(!file.exists());
    }

    #[test]
    fn shutdown_keeps_a_file_written_by_a_newer_app() {
        let dir = tempfile::tempdir().unwrap();
        let (listener, _) = start(dir.path());
        let (newer, _) = start(dir.path());
        listener.shutdown();
        assert!(dir.path().join(INSTANCE_FILE).exists());
        newer.shutdown();
        assert!(!dir.path().join(INSTANCE_FILE).exists());
    }

    #[test]
    fn a_wrong_token_is_refused_and_queues_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (listener, _) = start(dir.path());
        let line = format!(
            "{}\n",
            encode("not-the-token", &Request::Url(URL.to_owned()))
        );
        let reply = raw(listener.addr(), line.as_bytes());
        assert!(reply.contains("\"ok\":false"), "{reply}");
        assert_eq!(wait_request(&listener), None);
    }

    #[test]
    fn malformed_messages_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (listener, _) = start(dir.path());
        let token = token_of(dir.path());
        let cases = [
            "not json at all".to_owned(),
            "{}".to_owned(),
            "[]".to_owned(),
            format!(r#"{{"token":"{token}"}}"#),
            format!(r#"{{"token":"{token}","open":{{}}}}"#),
            format!(r#"{{"token":"{token}","open":{{"url":"https://example.com"}}}}"#),
            format!(r#"{{"token":"{token}","open":{{"url":"notecraft://open"}}}}"#),
            format!(r#"{{"token":"{token}","open":{{"path":"relative/page.md"}}}}"#),
            format!(r#"{{"token":"{token}","open":{{"path":""}}}}"#),
            format!(r#"{{"token":"{token}","open":{{"url":"{URL}","path":"/tmp/x"}}}}"#),
            format!(r#"{{"token":"{token}","run":"file.quit"}}"#),
        ];
        for case in cases {
            let reply = raw(listener.addr(), format!("{case}\n").as_bytes());
            assert!(reply.contains("\"ok\":false"), "{case} -> {reply}");
        }
        assert_eq!(wait_request(&listener), None);
        // The listener still works afterwards.
        let url = Request::Url(URL.to_owned());
        assert_eq!(
            forward(dir.path(), &url, Duration::from_secs(2)),
            Delivery::Delivered
        );
    }

    #[test]
    fn an_oversize_message_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (listener, _) = start(dir.path());
        let mut big = vec![b'a'; MAX_MESSAGE * 4];
        big.push(b'\n');
        let reply = raw(listener.addr(), &big);
        assert!(reply.is_empty() || reply.contains("too long"), "{reply}");
        assert_eq!(wait_request(&listener), None);
        // Just over the limit, with a valid token inside, is also refused.
        let token = token_of(dir.path());
        let pad = " ".repeat(MAX_MESSAGE);
        let line = format!(r#"{{"token":"{token}","open":{{"url":"{URL}"}}}}{pad}"#);
        let reply = raw(listener.addr(), format!("{line}\n").as_bytes());
        assert!(reply.is_empty() || reply.contains("too long"), "{reply}");
        assert_eq!(wait_request(&listener), None);
    }

    #[test]
    fn parse_message_is_lenient_about_unknown_keys() {
        let line = format!(r#"{{"extra":1,"token":"t","open":{{"url":"{URL}","more":[]}}}}"#);
        assert_eq!(
            parse_message(line.as_bytes(), "t"),
            Ok(Request::Url(URL.to_owned()))
        );
        assert_eq!(parse_message(line.as_bytes(), "u"), Err(Refusal::BadToken));
        let long = vec![b' '; MAX_MESSAGE + 1];
        assert_eq!(parse_message(&long, "t"), Err(Refusal::TooLong));
        let ctrl = r#"{"token":"t","open":{"path":"/tmp/a\u0000b"}}"#;
        assert_eq!(
            parse_message(ctrl.as_bytes(), "t"),
            Err(Refusal::BadRequest)
        );
    }

    #[test]
    fn a_stale_file_from_a_crashed_app_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        // A port nobody listens on: bind, note the port, close.
        let port = {
            let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            l.local_addr().unwrap().port()
        };
        let file = dir.path().join(INSTANCE_FILE);
        std::fs::write(&file, format!(r#"{{"port":{port},"token":"old"}}"#)).unwrap();
        let url = Request::Url(URL.to_owned());
        assert_eq!(
            forward(dir.path(), &url, Duration::from_secs(1)),
            Delivery::NotRunning
        );
        assert!(!file.exists());
        // A new app then starts and writes a fresh file.
        let (listener, _) = start(dir.path());
        assert!(file.exists());
        assert_eq!(
            forward(dir.path(), &url, Duration::from_secs(2)),
            Delivery::Delivered
        );
        assert_eq!(wait_request(&listener), Some(url));
    }

    #[test]
    fn a_new_app_replaces_a_stale_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(INSTANCE_FILE),
            r#"{"port":1,"token":"old"}"#,
        )
        .unwrap();
        let (listener, _) = start(dir.path());
        assert_eq!(token_of(dir.path()).len(), 64);
        assert_eq!(
            read_instance(&dir.path().join(INSTANCE_FILE)).map(|f| f.1),
            Some(listener.addr().port())
        );
    }

    #[test]
    fn no_file_or_a_broken_file_means_not_running() {
        let dir = tempfile::tempdir().unwrap();
        let url = Request::Url(URL.to_owned());
        assert_eq!(
            forward(dir.path(), &url, Duration::from_secs(1)),
            Delivery::NotRunning
        );
        for junk in ["", "{", "[]", r#"{"port":0,"token":"x"}"#, r#"{"port":5}"#] {
            std::fs::write(dir.path().join(INSTANCE_FILE), junk).unwrap();
            assert_eq!(
                forward(dir.path(), &url, Duration::from_secs(1)),
                Delivery::NotRunning,
                "{junk}"
            );
        }
    }

    #[test]
    fn an_app_that_does_not_answer_times_out_and_keeps_the_file() {
        let dir = tempfile::tempdir().unwrap();
        // Accepts connections but never replies, like a frozen app.
        let silent = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = silent.local_addr().unwrap().port();
        let file = dir.path().join(INSTANCE_FILE);
        std::fs::write(&file, format!(r#"{{"port":{port},"token":"t"}}"#)).unwrap();
        let started = std::time::Instant::now();
        let url = Request::Url(URL.to_owned());
        assert_eq!(
            forward(dir.path(), &url, Duration::from_millis(300)),
            Delivery::NotRunning
        );
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(file.exists());
        drop(silent);
    }

    #[test]
    fn a_refusing_app_means_start_normally() {
        let dir = tempfile::tempdir().unwrap();
        let (_listener, _) = start(dir.path());
        // The file now holds a token the listener does not know.
        let port = read_instance(&dir.path().join(INSTANCE_FILE)).unwrap().1;
        std::fs::write(
            dir.path().join(INSTANCE_FILE),
            format!(r#"{{"port":{port},"token":"wrong"}}"#),
        )
        .unwrap();
        let url = Request::Url(URL.to_owned());
        assert_eq!(
            forward(dir.path(), &url, Duration::from_secs(2)),
            Delivery::NotRunning
        );
    }

    #[test]
    fn the_queue_is_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let (listener, _) = start(dir.path());
        let url = Request::Url(URL.to_owned());
        let mut delivered = 0;
        for _ in 0..QUEUE + 4 {
            if forward(dir.path(), &url, Duration::from_secs(2)) == Delivery::Delivered {
                delivered += 1;
            }
        }
        assert_eq!(delivered, QUEUE);
        let mut queued = 0;
        while listener.try_request().is_some() {
            queued += 1;
        }
        assert_eq!(queued, QUEUE);
    }

    #[test]
    fn arguments_become_requests() {
        assert_eq!(request_for(None, None), None);
        assert_eq!(
            request_for(None, Some(URL)),
            Some(Request::Url(URL.to_owned()))
        );
        assert_eq!(request_for(Some(&abs()), None), Some(Request::Path(abs())));
        let relative = request_for(Some(Path::new("Notes/a.md")), None);
        match relative {
            Some(Request::Path(path)) => assert!(path.is_absolute()),
            other => panic!("{other:?}"),
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_path_that_is_not_utf8_is_not_forwarded() {
        use std::os::unix::ffi::OsStrExt;
        let odd = Path::new(std::ffi::OsStr::from_bytes(b"/tmp/\xff\xfe.md"));
        assert_eq!(request_for(Some(odd), None), None);
    }

    #[test]
    fn bring_to_front_sends_the_window_commands() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| bring_to_front(ui.ctx()));
        output.textures_delta.clear();
        let commands: Vec<_> = output
            .viewport_output
            .values()
            .flat_map(|v| v.commands.iter().cloned())
            .collect();
        assert!(commands.contains(&egui::ViewportCommand::Focus));
        assert!(commands.contains(&egui::ViewportCommand::Minimized(false)));
    }
}
