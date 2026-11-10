//! The Model Context Protocol over stdio, written directly on `serde_json`: newline-delimited
//! JSON-RPC 2.0 messages, the `initialize` handshake, `ping`, tools, and resources. No MCP
//! crate is used: the protocol surface here is small, and the crates found either need an
//! async runtime or are far larger than this file.
//!
//! Everything is bounded: a request line over [`MAX_LINE_BYTES`] is skipped and answered with an
//! error, a batch holds at most [`MAX_BATCH`] messages, and a handler that panics becomes an
//! `internal` error. Malformed JSON and unknown methods get JSON-RPC errors, never a crash.

use std::io::{self, BufRead, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Instant;

use serde_json::{json, Map, Value};

use super::tools::{CallError, Server, ToolError, ToolOutput};

/// Longest request line accepted, in bytes.
pub const MAX_LINE_BYTES: usize = 1 << 20;
/// Most messages in one JSON-RPC batch.
pub const MAX_BATCH: usize = 32;

/// Protocol versions the server speaks, newest first.
pub const PROTOCOL_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

// JSON-RPC error codes.
const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const INTERNAL_ERROR: i64 = -32603;
/// MCP: the resource does not exist.
const RESOURCE_NOT_FOUND: i64 = -32002;

/// One line read from the input.
#[derive(Debug, PartialEq, Eq)]
enum Line {
    Eof,
    Text(Vec<u8>),
    /// The line was over the limit; the rest of it was skipped.
    TooLong,
}

/// Read one line of at most `max` bytes. A longer line is dropped as it streams in, so memory
/// stays bounded however much a client sends.
fn read_line<R: BufRead>(input: &mut R, max: usize) -> io::Result<Line> {
    let mut buf: Vec<u8> = Vec::new();
    let mut too_long = false;
    let mut seen_any = false;
    loop {
        let available = match input.fill_buf() {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if available.is_empty() {
            return Ok(if too_long {
                Line::TooLong
            } else if seen_any {
                Line::Text(buf)
            } else {
                Line::Eof
            });
        }
        seen_any = true;
        let newline = available.iter().position(|&b| b == b'\n');
        let take = newline.unwrap_or(available.len());
        if !too_long {
            if buf.len() + take > max {
                too_long = true;
                buf = Vec::new();
            } else {
                buf.extend_from_slice(available.get(..take).unwrap_or_default());
            }
        }
        let used = newline.map_or(take, |i| i + 1);
        input.consume(used);
        if newline.is_some() {
            return Ok(if too_long {
                Line::TooLong
            } else {
                Line::Text(buf)
            });
        }
    }
}

/// A JSON-RPC error response.
fn error_response(id: Value, code: i64, message: &str, stable: Option<&str>) -> Value {
    let mut error = json!({ "code": code, "message": message });
    if let (Some(stable), Some(map)) = (stable, error.as_object_mut()) {
        map.insert("data".to_owned(), json!({ "code": stable }));
    }
    json!({ "jsonrpc": "2.0", "id": id, "error": error })
}

fn result_response(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

/// The protocol state of one connection.
pub struct Rpc {
    server: Server,
    initialized: bool,
    /// Log tool names and timing to stderr.
    log: bool,
}

impl Rpc {
    pub fn new(server: Server, log: bool) -> Self {
        Self {
            server,
            initialized: false,
            log,
        }
    }

    /// Serve until the input ends. Returns an error only when the output cannot be written.
    pub fn serve<R: BufRead, W: Write>(&mut self, mut input: R, mut output: W) -> io::Result<()> {
        loop {
            let reply = match read_line(&mut input, MAX_LINE_BYTES)? {
                Line::Eof => return Ok(()),
                Line::TooLong => Some(error_response(
                    Value::Null,
                    INVALID_REQUEST,
                    &format!("request is over {MAX_LINE_BYTES} bytes"),
                    Some("limit_exceeded"),
                )),
                Line::Text(bytes) => self.handle_line(&bytes),
            };
            if let Some(reply) = reply {
                writeln!(output, "{reply}")?;
                output.flush()?;
            }
        }
    }

    /// The reply to one line, or none for a notification or an empty line.
    fn handle_line(&mut self, bytes: &[u8]) -> Option<Value> {
        let text = match std::str::from_utf8(bytes) {
            Ok(text) => text.trim(),
            Err(_) => {
                return Some(error_response(
                    Value::Null,
                    PARSE_ERROR,
                    "request is not valid UTF-8",
                    None,
                ))
            }
        };
        if text.is_empty() {
            return None;
        }
        let value: Value = match serde_json::from_str(text) {
            Ok(value) => value,
            Err(e) => {
                return Some(error_response(
                    Value::Null,
                    PARSE_ERROR,
                    &format!("parse error: {e}"),
                    None,
                ))
            }
        };
        match value {
            Value::Array(items) => {
                if items.is_empty() {
                    return Some(error_response(
                        Value::Null,
                        INVALID_REQUEST,
                        "empty batch",
                        None,
                    ));
                }
                if items.len() > MAX_BATCH {
                    return Some(error_response(
                        Value::Null,
                        INVALID_REQUEST,
                        &format!("a batch holds at most {MAX_BATCH} messages"),
                        Some("limit_exceeded"),
                    ));
                }
                let replies: Vec<Value> = items
                    .into_iter()
                    .filter_map(|item| self.handle_message(item))
                    .collect();
                (!replies.is_empty()).then_some(Value::Array(replies))
            }
            other => self.handle_message(other),
        }
    }

    /// The reply to one message object.
    fn handle_message(&mut self, message: Value) -> Option<Value> {
        let Value::Object(mut object) = message else {
            return Some(error_response(
                Value::Null,
                INVALID_REQUEST,
                "a message must be a JSON object",
                None,
            ));
        };
        let id = object.remove("id");
        if let Some(id) = &id {
            if !(id.is_string() || id.is_number() || id.is_null()) {
                return Some(error_response(
                    Value::Null,
                    INVALID_REQUEST,
                    "id must be a string or a number",
                    None,
                ));
            }
        }
        let method = match object.remove("method") {
            Some(Value::String(method)) => method,
            Some(_) => {
                return Some(error_response(
                    id.unwrap_or(Value::Null),
                    INVALID_REQUEST,
                    "method must be a string",
                    None,
                ))
            }
            // A response from the client (to a request we never sent): ignored.
            None if object.contains_key("result") || object.contains_key("error") => return None,
            None => {
                return Some(error_response(
                    id.unwrap_or(Value::Null),
                    INVALID_REQUEST,
                    "message has no method",
                    None,
                ))
            }
        };
        let params = match object.remove("params") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(map)) => map,
            Some(_) => {
                return id
                    .map(|id| error_response(id, INVALID_PARAMS, "params must be an object", None))
            }
        };
        // No id: a notification, which never gets a reply.
        let Some(id) = id else {
            self.notification(&method);
            return None;
        };
        let started = Instant::now();
        let outcome = self.request(&method, params);
        if self.log {
            let label = outcome.1.as_deref().unwrap_or(&method);
            crate::err(&format!(
                "notecraft-cli: mcp: {label} {} {} ms",
                if outcome.0.is_ok() { "ok" } else { "error" },
                started.elapsed().as_millis()
            ));
        }
        Some(match outcome.0 {
            Ok(result) => result_response(id, result),
            Err(failure) => error_response(id, failure.code, &failure.message, failure.stable),
        })
    }

    fn notification(&mut self, method: &str) {
        // `notifications/initialized` and `notifications/cancelled` need no action: every
        // call is short and runs to completion.
        let _ = method;
    }

    /// Run a request. The second value names the request for the log (the tool called, never
    /// its arguments or any page content).
    fn request(
        &mut self,
        method: &str,
        params: Map<String, Value>,
    ) -> (Result<Value, Failure>, Option<String>) {
        if !self.initialized && !matches!(method, "initialize" | "ping") {
            return (
                Err(Failure::new(
                    INVALID_REQUEST,
                    "send `initialize` first",
                    Some("invalid_args"),
                )),
                None,
            );
        }
        match method {
            "initialize" => (self.initialize(&params), None),
            "ping" => (Ok(json!({})), None),
            "tools/list" => (Ok(json!({ "tools": self.server.tool_list() })), None),
            "tools/call" => {
                let name = params
                    .get("name")
                    .and_then(Value::as_str)
                    .map(|n| format!("tools/call {}", n.chars().take(64).collect::<String>()));
                (self.call_tool(&params), name)
            }
            "resources/list" => (self.list_resources(&params), None),
            "resources/templates/list" => (
                Ok(json!({ "resourceTemplates": [{
                    "uriTemplate": "notecraft://page/{id}",
                    "name": "NoteCraft page",
                    "description": "A page of the notebook as markdown; {id} is the page id.",
                    "mimeType": "text/markdown",
                }] })),
                None,
            ),
            "resources/read" => (self.read_resource(&params), None),
            other => (
                Err(Failure::new(
                    METHOD_NOT_FOUND,
                    &format!(
                        "unknown method `{}`",
                        other.chars().take(64).collect::<String>()
                    ),
                    None,
                )),
                None,
            ),
        }
    }

    fn initialize(&mut self, params: &Map<String, Value>) -> Result<Value, Failure> {
        let asked = params.get("protocolVersion").and_then(Value::as_str);
        let version = match asked {
            Some(asked) if PROTOCOL_VERSIONS.contains(&asked) => asked,
            _ => PROTOCOL_VERSIONS[0],
        };
        self.initialized = true;
        Ok(json!({
            "protocolVersion": version,
            "capabilities": {
                "tools": { "listChanged": false },
                "resources": { "subscribe": false, "listChanged": false },
            },
            "serverInfo": {
                "name": "notecraft",
                "title": "NoteCraft",
                "version": env!("CARGO_PKG_VERSION"),
            },
            "instructions": "NoteCraft notebook server. Pages are markdown files; use list_pages \
                and read_page to read, create_note and edit_note to write, search_notes to \
                search. Every call saves its changes. Destructive tools are off unless the \
                server was started with --allow-destructive.",
        }))
    }

    fn call_tool(&mut self, params: &Map<String, Value>) -> Result<Value, Failure> {
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return Err(Failure::new(
                INVALID_PARAMS,
                "tools/call needs a tool `name`",
                Some("invalid_args"),
            ));
        };
        let arguments = match params.get("arguments") {
            None | Some(Value::Null) => Value::Object(Map::new()),
            Some(value @ Value::Object(_)) => value.clone(),
            Some(_) => {
                return Err(Failure::new(
                    INVALID_PARAMS,
                    "`arguments` must be an object",
                    Some("invalid_args"),
                ))
            }
        };
        let server = &self.server;
        let called = catch_unwind(AssertUnwindSafe(|| server.call_tool(name, &arguments)));
        match called {
            Err(_) => Ok(tool_error(&ToolError::new(
                "internal",
                "the tool failed unexpectedly; nothing was saved",
            ))),
            Ok(Err(CallError::Unknown)) => Err(Failure::new(
                INVALID_PARAMS,
                &format!(
                    "unknown tool `{}`",
                    name.chars().take(64).collect::<String>()
                ),
                Some("not_found"),
            )),
            Ok(Err(CallError::Args(error))) => Err(Failure::new(
                INVALID_PARAMS,
                &error.message,
                Some("invalid_args"),
            )),
            Ok(Err(CallError::Tool(error))) => Ok(tool_error(&error)),
            Ok(Ok(output)) => Ok(tool_result(&output)),
        }
    }

    fn list_resources(&mut self, params: &Map<String, Value>) -> Result<Value, Failure> {
        let cursor = params.get("cursor").and_then(Value::as_str);
        match self.server.list_resources(cursor) {
            Ok((resources, next)) => {
                let mut result = json!({ "resources": resources });
                if let (Some(next), Some(map)) = (next, result.as_object_mut()) {
                    map.insert("nextCursor".to_owned(), Value::String(next));
                }
                Ok(result)
            }
            Err(error) => Err(resource_failure(&error)),
        }
    }

    fn read_resource(&mut self, params: &Map<String, Value>) -> Result<Value, Failure> {
        let Some(uri) = params.get("uri").and_then(Value::as_str) else {
            return Err(Failure::new(
                INVALID_PARAMS,
                "resources/read needs a `uri`",
                Some("invalid_args"),
            ));
        };
        match self.server.read_resource(uri) {
            Ok(contents) => Ok(json!({ "contents": [contents] })),
            Err(error) => Err(resource_failure(&error)),
        }
    }
}

/// A failed request: the JSON-RPC code, message, and stable `data.code`.
struct Failure {
    code: i64,
    message: String,
    stable: Option<&'static str>,
}

impl Failure {
    fn new(code: i64, message: &str, stable: Option<&'static str>) -> Self {
        Self {
            code,
            message: message.to_owned(),
            stable,
        }
    }
}

fn resource_failure(error: &ToolError) -> Failure {
    let code = match error.code {
        "not_found" => RESOURCE_NOT_FOUND,
        "invalid_args" => INVALID_PARAMS,
        _ => INTERNAL_ERROR,
    };
    Failure {
        code,
        message: error.message.clone(),
        stable: Some(error.code),
    }
}

/// A tool call that ran and failed: a normal result with `isError`, so the model sees why.
fn tool_error(error: &ToolError) -> Value {
    let body = json!({ "error": { "code": error.code, "message": error.message } });
    json!({
        "content": [{ "type": "text", "text": body.to_string() }],
        "structuredContent": body,
        "isError": true,
    })
}

fn tool_result(output: &ToolOutput) -> Value {
    json!({ "content": output.content, "isError": false })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn lines_are_split_and_long_ones_dropped() {
        let mut input = Cursor::new(b"abc\n\nxxxxxxxxxx\nlast".to_vec());
        assert_eq!(
            read_line(&mut input, 5).unwrap(),
            Line::Text(b"abc".to_vec())
        );
        assert_eq!(read_line(&mut input, 5).unwrap(), Line::Text(Vec::new()));
        assert_eq!(read_line(&mut input, 5).unwrap(), Line::TooLong);
        assert_eq!(
            read_line(&mut input, 5).unwrap(),
            Line::Text(b"last".to_vec())
        );
        assert_eq!(read_line(&mut input, 5).unwrap(), Line::Eof);
    }
}
