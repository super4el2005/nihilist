//! NIHILIST bridge. Standard library only: `rustc --edition 2021 bridge.rs -C opt-level=3 -o bridge`.
//! MCP is newline-delimited JSON-RPC on stdin/stdout.
//! The extension connects to ws://127.0.0.1:{port}/ws.

use std::collections::HashMap;
use std::env;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const MAX_MSG: usize = 1_000_000;

fn main() {
    let mut args = env::args().skip(1);
    let mut port: u16 = env::var("PORT").ok().and_then(|s| s.parse().ok()).unwrap_or(3920);
    while let Some(arg) = args.next() {
        if arg == "--self-test" {
            self_test();
            return;
        } else if arg == "--port" {
            port = args.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        } else if let Some(rest) = arg.strip_prefix("--port=") {
            port = rest.parse().unwrap_or(0);
        }
    }
    if port == 0 {
        eprintln!("nihilist bridge: bad port");
        std::process::exit(2);
    }
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("nihilist bridge: 127.0.0.1:{port} is busy ({err}). pick a free port");
            std::process::exit(2);
        }
    };
    let state = Arc::new(State {
        links: Mutex::new(Vec::new()),
        next_id: AtomicU64::new(1),
        snapshots: Mutex::new(HashMap::new()),
    });
    let accept_state = Arc::clone(&state);
    thread::spawn(move || accept_loop(listener, accept_state));
    eprintln!("nihilist bridge: ws://127.0.0.1:{port}/ws");
    mcp_loop(state);
}

fn self_test() {
    let hex: String = sha1(b"").iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(hex, "da39a3ee5e6b4b0d3255bfef95601890afd80709");
    let accept = b64(&sha1(b"dGhlIHNhbXBsZSBub25jZQ==258EAFA5-E914-47DA-95CA-C5AB0DC85B11"));
    assert_eq!(accept, "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    let parsed = parse_json(r#"{"a":1,"b":"x\"y","c":[true,null]}"#).expect("json");
    assert_eq!(parsed.get("b").and_then(J::as_str), Some("x\"y"));
    assert_eq!(parsed.get("a").and_then(J::as_u64), Some(1));
    println!("ok");
}

struct State {
    links: Mutex<Vec<Arc<Link>>>,
    next_id: AtomicU64,
    snapshots: Mutex<HashMap<String, String>>,
}

struct Link {
    host: Mutex<String>,
    write: Mutex<TcpStream>,
    pending: Mutex<HashMap<u64, String>>,
    cv: Condvar,
    alive: AtomicBool,
}

fn accept_loop(listener: TcpListener, state: Arc<State>) {
    for conn in listener.incoming() {
        let Ok(stream) = conn else { continue };
        let Ok(peer) = stream.peer_addr() else { continue };
        if !peer.ip().is_loopback() {
            continue;
        }
        let Ok(reader) = stream.try_clone() else { continue };
        let state = Arc::clone(&state);
        thread::spawn(move || {
            if let Err(err) = serve_conn(reader, stream, state) {
                eprintln!("nihilist bridge: connection closed ({err})");
            }
        });
    }
}

fn serve_conn(mut reader: TcpStream, writer: TcpStream, state: Arc<State>) -> io::Result<()> {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while head.len() < 8192 {
        if reader.read(&mut byte)? == 0 {
            return Ok(());
        }
        head.push(byte[0]);
        if head.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let text = String::from_utf8_lossy(&head);
    let first = text.lines().next().unwrap_or("");
    if !first.starts_with("GET /ws ") {
        let _ = write_all(&writer, b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return Ok(());
    }
    let key = header_value(&text, "sec-websocket-key");
    if key.is_empty() {
        return Ok(());
    }
    let mut material = key.into_bytes();
    material.extend_from_slice(GUID.as_bytes());
    let accept = b64(&sha1(&material));
    let response = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    write_all(&writer, response.as_bytes())?;
    let link = Arc::new(Link {
        host: Mutex::new(String::new()),
        write: Mutex::new(writer),
        pending: Mutex::new(HashMap::new()),
        cv: Condvar::new(),
        alive: AtomicBool::new(true),
    });
    state.links.lock().unwrap().push(Arc::clone(&link));
    let result = read_frames(&mut reader, &link);
    link.alive.store(false, Ordering::Relaxed);
    state.links.lock().unwrap().retain(|item| item.alive.load(Ordering::Relaxed));
    result
}

fn header_value(head: &str, name: &str) -> String {
    head.lines()
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            if key.eq_ignore_ascii_case(name) {
                Some(value.trim().to_string())
            } else {
                None
            }
        })
        .unwrap_or_default()
}

fn write_all(stream: &TcpStream, bytes: &[u8]) -> io::Result<()> {
    let mut stream = stream;
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    (&mut stream).write_all(bytes)?;
    (&mut stream).flush()
}

fn read_frames(reader: &mut TcpStream, link: &Link) -> io::Result<()> {
    loop {
        let Some(text) = read_text_frame(reader, link)? else {
            return Ok(());
        };
        let value = parse_json(&text).unwrap_or(J::Null);
        let kind = value.get("type").and_then(J::as_str).unwrap_or("");
        if kind == "hello" {
            if let Some(host) = value.get("host").and_then(J::as_str) {
                *link.host.lock().unwrap() = host.to_string();
            }
        } else if kind == "reply" {
            if let Some(id) = value.get("id").and_then(J::as_u64) {
                link.pending.lock().unwrap().insert(id, write_json(&value));
                link.cv.notify_all();
            }
        }
    }
}

fn read_text_frame(reader: &mut TcpStream, link: &Link) -> io::Result<Option<String>> {
    let mut acc = Vec::new();
    loop {
        let mut hdr = [0u8; 2];
        if !read_full(reader, &mut hdr)? {
            return Ok(None);
        }
        let opcode = hdr[0] & 0x0f;
        let fin = hdr[0] & 0x80 != 0;
        let masked = hdr[1] & 0x80 != 0;
        let mut len = (hdr[1] & 0x7f) as usize;
        if len == 126 {
            let mut ext = [0u8; 2];
            reader.read_exact(&mut ext)?;
            len = u16::from_be_bytes(ext) as usize;
        } else if len == 127 {
            let mut ext = [0u8; 8];
            reader.read_exact(&mut ext)?;
            len = u64::from_be_bytes(ext) as usize;
        }
        if len > MAX_MSG {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "frame too large"));
        }
        let mut mask = [0u8; 4];
        if masked {
            reader.read_exact(&mut mask)?;
        }
        let mut payload = vec![0u8; len];
        if len > 0 {
            reader.read_exact(&mut payload)?;
            if masked {
                for (i, byte) in payload.iter_mut().enumerate() {
                    *byte ^= mask[i % 4];
                }
            }
        }
        if opcode == 8 {
            return Ok(None);
        }
        if opcode == 9 {
            let mut frame = Vec::with_capacity(payload.len() + 2);
            frame.push(0x8A);
            push_len(&mut frame, payload.len());
            frame.extend_from_slice(&payload);
            if let Ok(write) = link.write.lock() {
                let _ = write_all(&write, &frame);
            }
            continue;
        }
        if opcode == 1 || opcode == 0 {
            acc.extend_from_slice(&payload);
        }
        if fin {
            return Ok(Some(String::from_utf8_lossy(&acc).into_owned()));
        }
    }
}

fn read_full(reader: &mut TcpStream, buf: &mut [u8]) -> io::Result<bool> {
    let mut off = 0;
    while off < buf.len() {
        match reader.read(&mut buf[off..]) {
            Ok(0) => return Ok(false),
            Ok(n) => off += n,
            Err(err) => return Err(err),
        }
    }
    Ok(true)
}

fn push_len(frame: &mut Vec<u8>, len: usize) {
    if len < 126 {
        frame.push(len as u8);
    } else if len <= 65535 {
        frame.push(126);
        frame.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        frame.push(127);
        frame.extend_from_slice(&(len as u64).to_be_bytes());
    }
}

fn write_text(stream: &TcpStream, text: &str) -> io::Result<()> {
    let mut frame = Vec::with_capacity(text.len() + 10);
    frame.push(0x81);
    push_len(&mut frame, text.len());
    frame.extend_from_slice(text.as_bytes());
    write_all(stream, &frame)
}

fn mcp_loop(state: Arc<State>) {
    let stdin = io::stdin();
    let mut reader = BufReader::new(stdin.lock());
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) if n > MAX_MSG => continue,
            Ok(_) => {}
        }
        if buf.last() == Some(&b'\n') {
            buf.pop();
        }
        if buf.last() == Some(&b'\r') {
            buf.pop();
        }
        let Ok(line) = std::str::from_utf8(&buf) else { continue };
        if line.trim().is_empty() {
            continue;
        }
        if let Some(out) = handle_mcp(line, &state) {
            println!("{out}");
            let _ = io::stdout().flush();
        }
    }
}

fn handle_mcp(line: &str, state: &State) -> Option<String> {
    let msg = parse_json(line)?;
    let method = msg.get("method").and_then(J::as_str).unwrap_or("");
    if method.starts_with("notifications/") {
        return None;
    }
    let id = msg.get("id")?.clone();
    let result = match method {
        "initialize" => {
            let version = msg
                .get("params")
                .and_then(|params| params.get("protocolVersion"))
                .and_then(J::as_str)
                .filter(|v| v.starts_with("202"))
                .unwrap_or("2024-11-05");
            Ok(J::obj([
                ("protocolVersion", J::str(version)),
                ("capabilities", J::obj([("tools", J::obj([]))])),
                ("serverInfo", J::obj([("name", J::str("nihilist-bridge")), ("version", J::str("0.1.0"))])),
            ]))
        }
        "ping" => Ok(J::obj([])),
        "tools/list" => Ok(J::obj([("tools", tool_list())])),
        "tools/call" => {
            let params = msg.get("params");
            let name = params.and_then(|p| p.get("name")).and_then(J::as_str).unwrap_or("");
            let args = params.and_then(|p| p.get("arguments")).cloned().unwrap_or_else(|| J::obj([]));
            match call_tool(name, &args, state) {
                Ok(text) => Ok(tool_result(&text, false)),
                Err(message) => Ok(tool_result(&message, true)),
            }
        }
        _ => Err("unknown method".to_string()),
    };
    Some(match result {
        Ok(value) => rpc_ok(id, value),
        Err(message) => rpc_err(id, message),
    })
}

fn rpc_ok(id: J, result: J) -> String {
    write_json(&J::obj([("jsonrpc", J::str("2.0")), ("id", id), ("result", result)]))
}

fn rpc_err(id: J, message: String) -> String {
    write_json(&J::obj([
        ("jsonrpc", J::str("2.0")),
        ("id", id),
        ("error", J::obj([("code", J::Num(-32603.0)), ("message", J::str(message))])),
    ]))
}

fn tool_result(text: &str, is_error: bool) -> J {
    J::obj([
        ("content", J::Arr(vec![J::obj([("type", J::str("text")), ("text", J::str(text))])])),
        ("isError", J::Bool(is_error)),
    ])
}

fn tool_list() -> J {
    J::Arr(vec![
        tool("list_platforms", "Known showcase hosts, plus * for any site.", &[]),
        tool("snapshot", "Read the open tab through the extension.", &[("host", "Hostname to prefer. Empty uses the latest tab.")]),
        tool("get_resource", "One stylesheet, or outline, from the last snapshot.", &[("url", "Stylesheet URL, or outline.")]),
        tool(
            "apply",
            "Replace the open page frontend now. Set replaceStyles true to drop the site CSS.",
            &[
                ("host", "Tab hostname."),
                ("css", "Replacement CSS."),
                ("js", "Optional page script."),
                ("replaceStyles", "true or false."),
                ("replacements", "Array of {match,type,body}."),
            ],
        ),
        tool(
            "save_preset",
            "Store the preset on nihilist.site. The person must be logged in through the extension.",
            &[
                ("name", "Preset name."),
                ("host", "Hostname or *."),
                ("description", "Short description."),
                ("css", "CSS."),
                ("js", "Optional script."),
                ("replaceStyles", "true or false."),
                ("replacements", "Array of {match,type,body}."),
                ("public", "true or false."),
            ],
        ),
    ])
}

fn tool(name: &str, description: &str, props: &[(&str, &str)]) -> J {
    let properties = J::Obj(
        props
            .iter()
            .map(|(key, desc)| {
                (
                    (*key).to_string(),
                    J::obj([("type", J::str("string")), ("description", J::str(*desc))]),
                )
            })
            .collect(),
    );
    J::obj([
        ("name", J::str(name)),
        ("description", J::str(description)),
        ("inputSchema", J::obj([("type", J::str("object")), ("properties", properties)])),
    ])
}

fn call_tool(name: &str, args: &J, state: &State) -> Result<String, String> {
    match name {
        "list_platforms" => Ok(r#"["music.yandex.ru","vk.com","open.spotify.com","web.telegram.org","www.youtube.com","*"]"#.to_string()),
        "snapshot" => {
            let host = args.get("host").and_then(J::as_str).unwrap_or("");
            let reply = call_ext(state, host, "snapshot", args)?;
            if let Some(data) = parse_json(&reply).and_then(|v| v.get("data").cloned()) {
                let key = data.get("host").and_then(J::as_str).unwrap_or(host).to_string();
                state.snapshots.lock().unwrap().insert(key, write_json(&data));
            }
            Ok(reply)
        }
        "get_resource" => {
            let url = args.get("url").and_then(J::as_str).unwrap_or("");
            let snaps = state.snapshots.lock().unwrap();
            for snap in snaps.values() {
                let Some(value) = parse_json(snap) else { continue };
                if url == "outline" {
                    if let Some(text) = value.get("outline").and_then(J::as_str) {
                        return Ok(text.to_string());
                    }
                }
                if let Some(styles) = value.get("styles").and_then(J::as_arr) {
                    for style in styles {
                        if style.get("href").and_then(J::as_str) == Some(url) {
                            return Ok(style.get("text").and_then(J::as_str).unwrap_or("").to_string());
                        }
                    }
                }
            }
            Err("resource not in the last snapshot".to_string())
        }
        "apply" => call_ext(state, args.get("host").and_then(J::as_str).unwrap_or(""), "apply", args),
        "save_preset" => call_ext(state, args.get("host").and_then(J::as_str).unwrap_or(""), "save", args),
        _ => Err("unknown tool".to_string()),
    }
}

fn call_ext(state: &State, host: &str, kind: &str, extra: &J) -> Result<String, String> {
    let link = {
        let links = state.links.lock().unwrap();
        links
            .iter()
            .filter(|link| link.alive.load(Ordering::Relaxed))
            .find(|link| host.is_empty() || link.host.lock().unwrap().eq_ignore_ascii_case(host))
            .cloned()
            .or_else(|| links.iter().rev().find(|link| link.alive.load(Ordering::Relaxed)).cloned())
    };
    let Some(link) = link else {
        return Err("extension not connected".to_string());
    };
    let id = state.next_id.fetch_add(1, Ordering::Relaxed);
    let mut pairs = vec![
        ("type".to_string(), J::str(kind)),
        ("id".to_string(), J::Num(id as f64)),
    ];
    if let J::Obj(more) = extra {
        for (key, value) in more {
            if key != "type" && key != "id" {
                pairs.push((key.clone(), value.clone()));
            }
        }
    }
    let payload = write_json(&J::Obj(pairs));
    {
        let write = link.write.lock().unwrap();
        write_text(&write, &payload).map_err(|_| "extension disconnected".to_string())?;
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    let mut pending = link.pending.lock().unwrap();
    loop {
        if let Some(body) = pending.remove(&id) {
            if let Some(reply) = parse_json(&body) {
                if matches!(reply.get("ok"), Some(J::Bool(false))) {
                    return Err(reply.get("error").and_then(J::as_str).filter(|error| !error.is_empty())
                        .unwrap_or("extension operation failed").to_owned());
                }
            }
            return Ok(body);
        }
        let now = std::time::Instant::now();
        if now >= deadline || !link.alive.load(Ordering::Relaxed) {
            return Err("extension not connected".to_string());
        }
        let (guard, timeout) = link
            .cv
            .wait_timeout(pending, deadline.saturating_duration_since(now))
            .map_err(|_| "extension not connected".to_string())?;
        pending = guard;
        if timeout.timed_out() && !pending.contains_key(&id) {
            return Err("extension not connected".to_string());
        }
    }
}

#[derive(Clone)]
enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    fn str(value: impl Into<String>) -> J {
        J::Str(value.into())
    }
    fn obj<const N: usize>(pairs: [(&str, J); N]) -> J {
        J::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }
    fn get(&self, key: &str) -> Option<&J> {
        match self {
            J::Obj(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    fn as_str(&self) -> Option<&str> {
        match self {
            J::Str(value) => Some(value),
            _ => None,
        }
    }
    fn as_u64(&self) -> Option<u64> {
        match self {
            J::Num(value) if value.is_finite() && *value >= 0.0 && value.fract() == 0.0 => Some(*value as u64),
            _ => None,
        }
    }
    fn as_arr(&self) -> Option<&[J]> {
        match self {
            J::Arr(items) => Some(items),
            _ => None,
        }
    }
}

fn parse_json(input: &str) -> Option<J> {
    let mut parser = Parser { bytes: input.as_bytes(), i: 0 };
    let value = parser.value()?;
    parser.skip();
    if parser.i == parser.bytes.len() { Some(value) } else { None }
}

struct Parser<'a> {
    bytes: &'a [u8],
    i: usize,
}

impl<'a> Parser<'a> {
    fn skip(&mut self) {
        while matches!(self.bytes.get(self.i), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.i += 1;
        }
    }
    fn value(&mut self) -> Option<J> {
        self.skip();
        match self.bytes.get(self.i)? {
            b'n' => self.eat(b"null").map(|_| J::Null),
            b't' => self.eat(b"true").map(|_| J::Bool(true)),
            b'f' => self.eat(b"false").map(|_| J::Bool(false)),
            b'"' => self.string().map(J::Str),
            b'[' => self.array(),
            b'{' => self.object(),
            b'-' | b'0'..=b'9' => self.number(),
            _ => None,
        }
    }
    fn eat(&mut self, lit: &[u8]) -> Option<()> {
        if self.bytes[self.i..].starts_with(lit) {
            self.i += lit.len();
            Some(())
        } else {
            None
        }
    }
    fn string(&mut self) -> Option<String> {
        self.i += 1;
        let mut raw = Vec::new();
        loop {
            let byte = self.bytes.get(self.i).copied()?;
            self.i += 1;
            match byte {
                b'"' => return String::from_utf8(raw).ok(),
                b'\\' => {
                    let esc = self.bytes.get(self.i).copied()?;
                    self.i += 1;
                    let ch = match esc {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{0008}',
                        b'f' => '\u{000c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let hex = self.bytes.get(self.i..self.i + 4)?;
                            self.i += 4;
                            let code = u32::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?;
                            char::from_u32(code).unwrap_or('\u{fffd}')
                        }
                        _ => return None,
                    };
                    raw.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
                }
                byte => raw.push(byte),
            }
        }
    }
    fn number(&mut self) -> Option<J> {
        let start = self.i;
        if self.bytes.get(self.i) == Some(&b'-') {
            self.i += 1;
        }
        while matches!(self.bytes.get(self.i), Some(b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')) {
            self.i += 1;
        }
        let text = std::str::from_utf8(&self.bytes[start..self.i]).ok()?;
        Some(J::Num(text.parse().ok()?))
    }
    fn array(&mut self) -> Option<J> {
        self.i += 1;
        let mut items = Vec::new();
        self.skip();
        if self.bytes.get(self.i) == Some(&b']') {
            self.i += 1;
            return Some(J::Arr(items));
        }
        loop {
            items.push(self.value()?);
            self.skip();
            match self.bytes.get(self.i)? {
                b']' => {
                    self.i += 1;
                    return Some(J::Arr(items));
                }
                b',' => self.i += 1,
                _ => return None,
            }
        }
    }
    fn object(&mut self) -> Option<J> {
        self.i += 1;
        let mut pairs = Vec::new();
        self.skip();
        if self.bytes.get(self.i) == Some(&b'}') {
            self.i += 1;
            return Some(J::Obj(pairs));
        }
        loop {
            self.skip();
            if self.bytes.get(self.i) != Some(&b'"') {
                return None;
            }
            let key = self.string()?;
            self.skip();
            if self.bytes.get(self.i) != Some(&b':') {
                return None;
            }
            self.i += 1;
            pairs.push((key, self.value()?));
            self.skip();
            match self.bytes.get(self.i)? {
                b'}' => {
                    self.i += 1;
                    return Some(J::Obj(pairs));
                }
                b',' => self.i += 1,
                _ => return None,
            }
        }
    }
}

fn write_json(value: &J) -> String {
    let mut out = String::new();
    write_value(value, &mut out);
    out
}

fn write_value(value: &J, out: &mut String) {
    match value {
        J::Null => out.push_str("null"),
        J::Bool(true) => out.push_str("true"),
        J::Bool(false) => out.push_str("false"),
        J::Num(number) => {
            if number.fract() == 0.0 && number.is_finite() && number.abs() < (u64::MAX as f64) {
                out.push_str(&format!("{}", *number as i64));
            } else {
                out.push_str(&format!("{number}"));
            }
        }
        J::Str(text) => {
            out.push('"');
            for ch in text.chars() {
                match ch {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
                    ch => out.push(ch),
                }
            }
            out.push('"');
        }
        J::Arr(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(item, out);
            }
            out.push(']');
        }
        J::Obj(pairs) => {
            out.push('{');
            for (i, (key, item)) in pairs.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(&J::Str(key.clone()), out);
                out.push(':');
                write_value(item, out);
            }
            out.push('}');
        }
    }
}

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h = [0x67452301u32, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let bit_len = (data.len() as u64).saturating_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        for i in 0..80 {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let temp = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(w[i]);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn b64(data: &[u8]) -> String {
    const TAB: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        let n = ((data[i] as u32) << 16) | ((data[i + 1] as u32) << 8) | data[i + 2] as u32;
        out.push(TAB[((n >> 18) & 63) as usize] as char);
        out.push(TAB[((n >> 12) & 63) as usize] as char);
        out.push(TAB[((n >> 6) & 63) as usize] as char);
        out.push(TAB[(n & 63) as usize] as char);
        i += 3;
    }
    if i < data.len() {
        let left = data.len() - i;
        let mut n = (data[i] as u32) << 16;
        if left == 2 {
            n |= (data[i + 1] as u32) << 8;
        }
        out.push(TAB[((n >> 18) & 63) as usize] as char);
        out.push(TAB[((n >> 12) & 63) as usize] as char);
        if left == 2 {
            out.push(TAB[((n >> 6) & 63) as usize] as char);
            out.push('=');
        } else {
            out.push('=');
            out.push('=');
        }
    }
    out
}
