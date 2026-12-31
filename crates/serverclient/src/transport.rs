// =============================================================================
// EH3D-COMMON - crates/serverclient/src/transport.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! How a request reaches the server. The client talks to a [`Transport`], so the tests give it a server that lives in memory and a program may give it
//! its own (a tunnel, a proxy, a platform HTTP stack); [`TcpTransport`] is the plain one every program can use.

use crate::errors::TransportError;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

/// One request, already complete: the path starts with `/`, the token (when there is one) is in `bearer`.
#[derive(Clone, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub body: Option<String>,
    /// A body that is not text (the bytes of a file). At most one of `body` and `body_bytes` is set; a transport that only reads `body` does not see these
    /// bytes, so a program that sends bytes gives the client a transport that reads [`Request::payload`].
    pub body_bytes: Option<Vec<u8>>,
    /// The extra header lines (`If-Match`, `Content-Type`...), already checked by [`check_headers`]. The `Authorization` line is never here: it is `bearer`.
    pub headers: Vec<(String, String)>,
    /// True when the request must not be sent again after a time-out or a broken connection even if its method could be (a write made from a version).
    pub single_try: bool,
    /// The text of the token for the `Authorization: Bearer` line. It is part of the request on the wire and of nothing else: `Request` has no
    /// `Debug` output of it (nor has the body, which may hold a password).
    pub(crate) bearer: Option<String>,
    pub timeout: Duration,
    pub max_answer_bytes: u64,
}

impl std::fmt::Debug for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Request")
            .field("method", &self.method)
            .field("path", &self.path)
            .field("body", &self.body.as_ref().map(|_| "..."))
            .field("body_bytes", &self.body_bytes.as_ref().map(Vec::len))
            .field(
                "headers",
                &self
                    .headers
                    .iter()
                    .map(|(n, _)| n.as_str())
                    .collect::<Vec<_>>(),
            )
            .field("bearer", &self.bearer.as_ref().map(|_| "***"))
            .field("timeout", &self.timeout)
            .finish()
    }
}

impl Request {
    /// The token that goes in the `Authorization` line, for a transport that writes the request out. It must never be logged.
    pub fn bearer(&self) -> Option<&str> {
        self.bearer.as_deref()
    }

    /// The value of an extra header, by name (letter case does not matter).
    pub fn header(&self, name: &str) -> Option<&str> {
        header_value(&self.headers, name)
    }

    /// The bytes that go after the header lines: the bytes when there are, else the text.
    pub fn payload(&self) -> Vec<u8> {
        match (&self.body_bytes, &self.body) {
            (Some(b), _) => b.clone(),
            (None, Some(t)) => t.as_bytes().to_vec(),
            (None, None) => Vec::new(),
        }
    }

    /// Is there a body, empty or not?
    pub fn has_payload(&self) -> bool {
        self.body.is_some() || self.body_bytes.is_some()
    }
}

fn header_value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// The header lines a program may add to a request. Anything else (`Host`, `Content-Length`, `Transfer-Encoding`, `Connection`, `Authorization`...) is
/// written by the transport or refused, so a header cannot change how the request is framed.
pub const ALLOWED_HEADERS: [&str; 7] = [
    "accept",
    "accept-language",
    "content-type",
    "if-match",
    "if-none-match",
    "x-api-key",
    "x-request-id",
];
/// The most extra headers in one request.
pub const MAX_HEADERS: usize = 16;
/// The longest name of a header, in bytes.
pub const MAX_HEADER_NAME: usize = 40;
/// The longest value of a header, in bytes.
pub const MAX_HEADER_VALUE: usize = 512;
/// The largest body the client sends (the server has its own, smaller, limit for a file).
pub const MAX_BODY_BYTES: usize = 256 * 1_048_576;

/// Checks the extra headers of a request: only the allowed names, each once, a name of letters, digits and `-`, a value of printable ASCII (no line
/// break, no control character, nothing that is not ASCII), and the sizes bounded. The error says what is wrong and never repeats a value (it may be a key).
pub fn check_headers(headers: &[(String, String)]) -> Result<(), String> {
    if headers.len() > MAX_HEADERS {
        return Err(format!("more than {MAX_HEADERS} headers"));
    }
    for (i, (name, value)) in headers.iter().enumerate() {
        if name.is_empty()
            || name.len() > MAX_HEADER_NAME
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err("a header has a name that cannot be sent".to_string());
        }
        let lower = name.to_ascii_lowercase();
        if !ALLOWED_HEADERS.contains(&lower.as_str()) {
            return Err(format!("the header {lower} is not one a program may add"));
        }
        if headers[..i]
            .iter()
            .any(|(n, _)| n.eq_ignore_ascii_case(name))
        {
            return Err(format!("the header {lower} is given twice"));
        }
        if value.is_empty() || value.len() > MAX_HEADER_VALUE {
            return Err(format!("the value of {lower} is empty or too long"));
        }
        if !value.bytes().all(|b| (0x20..0x7f).contains(&b)) {
            return Err(format!(
                "the value of {lower} has a control character or a letter that cannot be sent"
            ));
        }
        if value.starts_with(' ') || value.ends_with(' ') {
            return Err(format!("the value of {lower} starts or ends with a space"));
        }
    }
    Ok(())
}

/// The extra parts of a request: header lines and a body that may be bytes. Made with the builder methods, checked by [`RequestParts::validate`] (the
/// client does it before it sends anything).
#[derive(Clone, Default, PartialEq, Eq)]
pub struct RequestParts {
    headers: Vec<(String, String)>,
    text: Option<String>,
    bytes: Option<Vec<u8>>,
    single_try: bool,
}

impl std::fmt::Debug for RequestParts {
    // the values of the headers (a key may be one) and the body are not written out
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RequestParts")
            .field(
                "headers",
                &self
                    .headers
                    .iter()
                    .map(|(n, _)| n.as_str())
                    .collect::<Vec<_>>(),
            )
            .field("text", &self.text.as_ref().map(String::len))
            .field("bytes", &self.bytes.as_ref().map(Vec::len))
            .field("single_try", &self.single_try)
            .finish()
    }
}

impl RequestParts {
    pub fn new() -> RequestParts {
        RequestParts::default()
    }

    /// Adds a header line (a second one of the same name is refused by `validate`).
    pub fn with_header(mut self, name: &str, value: &str) -> RequestParts {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    /// A text body (JSON unless `Content-Type` says otherwise). Replaces any bytes.
    pub fn with_text(mut self, body: &str) -> RequestParts {
        self.text = Some(body.to_string());
        self.bytes = None;
        self
    }

    /// A body of bytes (`application/octet-stream` unless `Content-Type` says otherwise). Replaces any text.
    pub fn with_bytes(mut self, body: Vec<u8>) -> RequestParts {
        self.bytes = Some(body);
        self.text = None;
        self
    }

    pub fn content_type(self, value: &str) -> RequestParts {
        self.with_header("Content-Type", value)
    }

    pub fn accept(self, value: &str) -> RequestParts {
        self.with_header("Accept", value)
    }

    /// `If-Match` with the tag of the version the write is made from (see [`crate::store::etag_header`]). A tag that cannot be sent leaves an empty
    /// value, which `validate` refuses.
    pub fn if_match(self, tag: &str) -> RequestParts {
        let value = crate::store::etag_header(tag).unwrap_or_default();
        self.with_header("If-Match", &value)
    }

    pub fn if_none_match(self, tag: &str) -> RequestParts {
        let value = crate::store::etag_header(tag).unwrap_or_default();
        self.with_header("If-None-Match", &value)
    }

    /// The request is not sent again after a time-out or a broken connection (the first try may have been applied).
    pub fn single_try(mut self) -> RequestParts {
        self.single_try = true;
        self
    }

    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }

    pub fn bytes(&self) -> Option<&[u8]> {
        self.bytes.as_deref()
    }

    pub fn is_single_try(&self) -> bool {
        self.single_try
    }

    /// Are the headers and the body fit to be sent?
    pub fn validate(&self) -> Result<(), String> {
        check_headers(&self.headers)?;
        let size =
            self.bytes.as_ref().map_or(0, Vec::len) + self.text.as_ref().map_or(0, String::len);
        if size > MAX_BODY_BYTES {
            return Err(format!(
                "the body is larger than {} MiB",
                MAX_BODY_BYTES / 1_048_576
            ));
        }
        Ok(())
    }
}

/// What the server answered: the status and the body as text (the body may be empty or not JSON).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    pub body: String,
}

impl Reply {
    pub fn json(&self) -> Option<crate::json::Json> {
        crate::json::Json::parse(&self.body).ok()
    }
}

impl Reply {
    /// An answer with a status and a text body.
    pub fn new(status: u16, body: impl Into<String>) -> Reply {
        Reply {
            status,
            body: body.into(),
        }
    }
}

/// The whole answer: the status, the header lines (`ETag`...) and the body as bytes. A [`Reply`] is what is left when the headers are not needed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FullReply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl FullReply {
    /// The value of a header, by name (letter case does not matter).
    pub fn header(&self, name: &str) -> Option<&str> {
        header_value(&self.headers, name)
    }

    /// The tag of the version: the `ETag` header without its quotes and without the weak mark.
    pub fn etag(&self) -> Option<String> {
        self.header("etag").map(crate::store::parse_etag)
    }

    /// The body as text (a byte that is not UTF-8 is replaced).
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).to_string()
    }

    /// The answer without its headers, with the body as text.
    pub fn into_reply(self) -> Reply {
        Reply {
            status: self.status,
            body: String::from_utf8_lossy(&self.body).into_owned(),
        }
    }
}

impl From<Reply> for FullReply {
    fn from(r: Reply) -> FullReply {
        FullReply {
            status: r.status,
            headers: Vec::new(),
            body: r.body.into_bytes(),
        }
    }
}

/// Sends a request and gives back the answer, or what went wrong on the network. A status of 4xx or 5xx is an answer, not an error here.
pub trait Transport: Send {
    fn send(&self, request: &Request) -> Result<Reply, TransportError>;

    /// The same with the headers and the body as bytes. The default calls [`Transport::send`] and has no headers, so a transport written before this
    /// existed keeps working; the transports of this crate (`TcpTransport`, `SimServer`) answer with the headers.
    fn send_full(&self, request: &Request) -> Result<FullReply, TransportError> {
        self.send(request).map(FullReply::from)
    }
}

/// The server an address stands for, in one spelling: `http://host:port` or `https://host:port` (an address with no scheme is HTTP, `https://` with no
/// port is 443, the host in lower case). `None` for an empty address and for one that names no server. A token, or anything else that belongs to one
/// server, is kept under this and sent only where it is the same.
pub fn server_origin(address: &str) -> Option<String> {
    let text = address.trim();
    if text.is_empty()
        || text
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '@' | '?' | '#'))
    {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    let (scheme, rest) = if let Some(r) = lower.strip_prefix("https://") {
        ("https", r)
    } else {
        ("http", lower.strip_prefix("http://").unwrap_or(&lower))
    };
    let rest = rest.trim_end_matches('/');
    if rest.contains('/') {
        return None;
    }
    let (host, port) = if let Some(inner) = rest.strip_prefix('[') {
        let (h, after) = inner.split_once(']')?;
        let h = format!("[{}]", h.parse::<std::net::Ipv6Addr>().ok()?);
        match after.strip_prefix(':') {
            Some(p) => (h, Some(p)),
            None if after.is_empty() => (h, None),
            None => return None,
        }
    } else {
        match rest.rsplit_once(':') {
            Some((h, p)) if !h.contains(':') => (h.trim_end_matches('.').to_string(), Some(p)),
            Some(_) => return None,
            None => (rest.trim_end_matches('.').to_string(), None),
        }
    };
    let port = match port {
        Some(p) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => {
            p.parse::<u16>().ok().filter(|p| *p > 0)?
        }
        Some(_) => return None,
        None if scheme == "https" => 443,
        None => return None,
    };
    if host.is_empty() {
        return None;
    }
    Some(format!("{scheme}://{host}:{port}"))
}

/// Every address of a name, in the order the system gives them, asked for at most `limit`: a resolver that does not answer must not hold the program.
pub(crate) fn resolve(authority: &str, limit: Duration) -> Result<Vec<SocketAddr>, TransportError> {
    let (send, receive) = std::sync::mpsc::channel();
    let name = authority.to_string();
    std::thread::spawn(move || {
        let found = name.to_socket_addrs().map(Iterator::collect::<Vec<_>>);
        let _ = send.send(found);
    });
    match receive.recv_timeout(limit) {
        Ok(Ok(found)) if !found.is_empty() => Ok(found),
        Ok(Ok(_)) => Err(TransportError::Connect(format!("{authority}: no address"))),
        Ok(Err(e)) => Err(TransportError::Connect(format!("{authority}: {e}"))),
        Err(_) => Err(TransportError::Connect(format!(
            "{authority}: the name was not found in time"
        ))),
    }
}

/// Connects to the first of the addresses that takes the connection; the time left is shared between the ones not tried yet.
pub(crate) fn connect_any(
    authority: &str,
    targets: &[SocketAddr],
    limit: Duration,
) -> Result<TcpStream, TransportError> {
    let until = Instant::now() + limit;
    let mut last = None;
    for (i, target) in targets.iter().enumerate() {
        let left = until.saturating_duration_since(Instant::now());
        let share = left / u32::try_from(targets.len() - i).unwrap_or(u32::MAX);
        match TcpStream::connect_timeout(target, share.max(Duration::from_millis(250))) {
            Ok(stream) => return Ok(stream),
            Err(e) => last = Some(e),
        }
    }
    Err(TransportError::Connect(match last {
        Some(e) => format!("{authority}: {e}"),
        None => format!("{authority}: no address"),
    }))
}

/// The slowest transfer that is still given more time: each byte that moves adds its own time at this rate to the limit of a try, so a large file is not
/// cut off while a server that sends a byte now and then is.
const SLOWEST_BYTES_PER_S: u64 = 65_536;

/// A socket with one limit for a whole try: the time left is set before every read and every write.
pub(crate) struct Deadline<'a> {
    socket: &'a TcpStream,
    until: Instant,
}

impl<'a> Deadline<'a> {
    pub(crate) fn new(socket: &'a TcpStream, limit: Duration) -> Deadline<'a> {
        Deadline {
            socket,
            until: Instant::now() + limit,
        }
    }

    fn left(&self) -> std::io::Result<Duration> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            Err(std::io::ErrorKind::TimedOut.into())
        } else {
            Ok(left)
        }
    }

    fn moved(&mut self, bytes: usize) {
        self.until += Duration::from_micros(bytes as u64 * 1_000_000 / SLOWEST_BYTES_PER_S);
    }
}

impl Read for Deadline<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        self.socket.set_read_timeout(Some(self.left()?))?;
        let n = (&mut &*self.socket).read(buffer)?;
        self.moved(n);
        Ok(n)
    }
}

impl Write for Deadline<'_> {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        self.socket.set_write_timeout(Some(self.left()?))?;
        let n = (&mut &*self.socket).write(buffer)?;
        self.moved(n);
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        (&mut &*self.socket).flush()
    }
}

/// Plain HTTP/1.1, one request per connection, as the server speaks it. The token travels in the clear: use it on a network that can be trusted or
/// through a tunnel (SSH, VPN); [`plain_token_warning`] says when an address deserves a warning.
pub struct TcpTransport {
    address: String,
    any_host: bool,
}

impl TcpTransport {
    /// Plain HTTP to `address`, only when it is this computer or an address of the local network (see [`local_address`]).
    pub fn new(address: impl Into<String>) -> TcpTransport {
        TcpTransport {
            address: address.into(),
            any_host: false,
        }
    }

    /// With `any` (the setting `server_plain_any_host`, off by default) plain HTTP may also go to an address outside the local network, where anybody on
    /// the way can read the token: for a server behind a tunnel the owner trusts.
    pub fn with_any_host(mut self, any: bool) -> TcpTransport {
        self.any_host = any;
        self
    }
}

/// Whether plain HTTP may go to `ip` without the switch: this computer, a private network (10/8, 172.16/12, 192.168/16), the shared space of a VPN
/// (100.64/10), link-local, or the IPv6 unique-local and link-local ranges.
pub fn local_address(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || (o[0] == 100 && (o[1] & 0xC0) == 64)
        }
        std::net::IpAddr::V6(v6) => {
            let first = v6.segments()[0];
            v6.is_loopback() || (first & 0xFE00) == 0xFC00 || (first & 0xFFC0) == 0xFE80
        }
    }
}

/// A part of a request line or header refuses a space, a control character or anything that is not ASCII (a line break would end the line and let the
/// rest pass for another header).
pub fn check_request_part(what: &str, text: &str) -> Result<(), String> {
    if text.bytes().any(|b| b <= b' ' || b == 0x7f || b >= 0x80) {
        return Err(format!(
            "{what} has a space, a control character or a letter that cannot be sent"
        ));
    }
    Ok(())
}

/// A name (a machine, a job) as one segment of a path: everything but letters, digits and `-._~` is written as `%XX`, so a slash, a question mark, a
/// space or a line break in a name cannot change where the request goes.
pub fn path_segment(name: &str) -> String {
    let mut out = String::new();
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

impl Transport for TcpTransport {
    fn send(&self, request: &Request) -> Result<Reply, TransportError> {
        self.send_full(request).map(FullReply::into_reply)
    }

    fn send_full(&self, request: &Request) -> Result<FullReply, TransportError> {
        let bad = |m: String| TransportError::Connect(m);
        check_request_part("the path", &request.path).map_err(bad)?;
        check_request_part("the address of the server", &self.address).map_err(bad)?;
        if let Some(t) = &request.bearer {
            check_request_part("the token", t).map_err(bad)?;
        }
        check_headers(&request.headers).map_err(bad)?;
        if request.body.is_some() && request.body_bytes.is_some() {
            return Err(bad(
                "a request has a text body and a body of bytes".to_string()
            ));
        }
        let authority = self
            .address
            .strip_prefix("http://")
            .unwrap_or(&self.address)
            .trim_end_matches('/')
            .to_string();
        let started = Instant::now();
        let mut targets = resolve(&authority, request.timeout)?;
        // the rule of plain HTTP is applied to every address: the ones outside the local network are not tried
        if !self.any_host {
            targets.retain(|t| local_address(t.ip()));
        }
        if targets.is_empty() {
            return Err(TransportError::Connect(format!(
                "{authority}: plain HTTP goes only to this computer or the local network (the token would travel in the clear); use a proxy with HTTPS on the local network, or server_plain_any_host = on for a tunnel you trust"
            )));
        }
        let left = request.timeout.saturating_sub(started.elapsed());
        let socket = connect_any(&authority, &targets, left.min(Duration::from_secs(5)))?;
        let io = |e: std::io::Error| match e.kind() {
            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => {
                TransportError::Timeout
            }
            _ => TransportError::Io(e.to_string()),
        };
        let mut stream = Deadline::new(&socket, request.timeout.saturating_sub(started.elapsed()));
        let payload = request.payload();
        let head = request_head(request, &authority, payload.len());
        let mut wire = head.into_bytes();
        wire.extend_from_slice(&payload);
        stream.write_all(&wire).map_err(io)?;
        let limit = request.max_answer_bytes;
        let mut raw = Vec::new();
        (&mut stream)
            .take(limit.saturating_add(1))
            .read_to_end(&mut raw)
            .map_err(io)?;
        if raw.len() as u64 > limit {
            return Err(TransportError::TooLarge);
        }
        parse_answer(&request.method, &raw)
    }
}

/// The request line and the header lines, ending with the empty line. The default `Accept` and `Content-Type` are written only when the program did not
/// give its own; `Content-Length` is always the transport's.
pub fn request_head(request: &Request, authority: &str, payload_len: usize) -> String {
    let mut head = format!(
        "{} {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n",
        request.method, request.path, authority
    );
    if request.header("accept").is_none() {
        head.push_str("Accept: application/json\r\n");
    }
    if let Some(t) = &request.bearer {
        head.push_str(&format!("Authorization: Bearer {t}\r\n"));
    }
    for (name, value) in &request.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    if request.has_payload() {
        if request.header("content-type").is_none() {
            let kind = if request.body_bytes.is_some() {
                "application/octet-stream"
            } else {
                "application/json"
            };
            head.push_str(&format!("Content-Type: {kind}\r\n"));
        }
        head.push_str(&format!("Content-Length: {payload_len}\r\n"));
    } else if request.method == "POST" || request.method == "PUT" {
        head.push_str("Content-Length: 0\r\n");
    }
    head.push_str("\r\n");
    head
}

/// The status and the body of an HTTP response (a body sent in chunks is put together).
pub fn parse_response(raw: &[u8]) -> Result<Reply, TransportError> {
    parse_response_full(raw).map(FullReply::into_reply)
}

/// The most header lines read from an answer; the rest are ignored.
const MAX_ANSWER_HEADERS: usize = 100;

/// The status, the header lines and the body of an HTTP response (a body sent in chunks is put together). A body shorter than the size the answer
/// announced is an error, never a short answer.
pub fn parse_response_full(raw: &[u8]) -> Result<FullReply, TransportError> {
    parse_answer("GET", raw)
}

/// [`parse_response_full`] for the answer to a request of this method: the answer to a `HEAD` has no body whatever size it names.
pub(crate) fn parse_answer(method: &str, raw: &[u8]) -> Result<FullReply, TransportError> {
    let cut = |m: &str| TransportError::Io(m.to_string());
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| cut("the answer of the server is incomplete"))?;
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let status: u16 = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| cut("the answer of the server has no status"))?;
    let headers: Vec<(String, String)> = head
        .lines()
        .skip(1)
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.trim().to_string(), v.trim().to_string()))
        .filter(|(n, _)| !n.is_empty())
        .take(MAX_ANSWER_HEADERS)
        .collect();
    let body = &raw[split + 4..];
    let chunked = headers.iter().any(|(n, v)| {
        n.eq_ignore_ascii_case("transfer-encoding") && v.to_ascii_lowercase().contains("chunked")
    });
    let announced = announced_length(&head)?;
    let no_body = method == "HEAD" || matches!(status, 100..=199 | 204 | 304);
    let body = if chunked {
        unchunk(body)?
    } else {
        match announced {
            Some(size) if !no_body => usize::try_from(size)
                .ok()
                .and_then(|size| body.get(..size))
                .ok_or_else(|| cut("the answer of the server was cut short"))?
                .to_vec(),
            _ => body.to_vec(),
        }
    };
    Ok(FullReply {
        status,
        headers,
        body,
    })
}

/// The size of the body the answer announces (`Content-Length`): digits only, and every such line must say the same.
fn announced_length(head: &str) -> Result<Option<u64>, TransportError> {
    let bad =
        || TransportError::Io("the answer of the server has a bad Content-Length".to_string());
    let mut found = None;
    for (name, value) in head.lines().skip(1).filter_map(|l| l.split_once(':')) {
        if !name.trim().eq_ignore_ascii_case("content-length") {
            continue;
        }
        let value = value.trim();
        if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
            return Err(bad());
        }
        let size: u64 = value.parse().map_err(|_| bad())?;
        if found.is_some_and(|f| f != size) {
            return Err(bad());
        }
        found = Some(size);
    }
    Ok(found)
}

/// Whether the answer says how long its body is (a size or chunks): only then can a connection that ends without warning be told from a cut one.
#[cfg(feature = "tls")]
pub(crate) fn answer_is_framed(raw: &[u8]) -> bool {
    let Some(split) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
        return false;
    };
    let head = String::from_utf8_lossy(&raw[..split]).to_ascii_lowercase();
    head.lines().skip(1).any(|l| {
        l.split_once(':').is_some_and(|(n, v)| {
            n.trim() == "content-length"
                || (n.trim() == "transfer-encoding" && v.contains("chunked"))
        })
    })
}

fn unchunk(mut rest: &[u8]) -> Result<Vec<u8>, TransportError> {
    let cut = || TransportError::Io("a chunk of the answer is cut".to_string());
    let mut out = Vec::new();
    loop {
        let eol = rest.windows(2).position(|w| w == b"\r\n").ok_or_else(cut)?;
        let size = usize::from_str_radix(String::from_utf8_lossy(&rest[..eol]).trim(), 16)
            .map_err(|_| TransportError::Io("a chunk of the answer has a bad size".to_string()))?;
        rest = &rest[eol + 2..];
        if size == 0 {
            return Ok(out);
        }
        if rest.len() < 2 || size > rest.len() - 2 {
            return Err(cut());
        }
        out.extend_from_slice(&rest[..size]);
        rest = &rest[size + 2..];
    }
}

/// True when the token would travel in the clear over a network that is not the user's own: an address that is not this computer (`127.x`, `::1`,
/// `localhost`) or a private network (`10.x`, `172.16` to `172.31`, `192.168.x`, link-local, unique-local, `.local` names). An address with `https://`
/// (a tunnel or a proxy in front of the server) and an empty address give no warning.
pub fn plain_token_warning(address: &str) -> bool {
    let text = address.trim();
    if text.is_empty() {
        return false;
    }
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("https://") {
        return false;
    }
    let rest = lower.strip_prefix("http://").unwrap_or(&lower);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let authority = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = if let Some(inner) = authority.strip_prefix('[') {
        inner.split(']').next().unwrap_or("")
    } else if authority.matches(':').count() > 1 {
        authority
    } else {
        authority.split(':').next().unwrap_or("")
    };
    let host = host.trim_end_matches('.');
    if host.is_empty() {
        return false;
    }
    if host == "localhost" || host.ends_with(".local") || host.ends_with(".localhost") {
        return false;
    }
    if let Ok(v4) = host.parse::<std::net::Ipv4Addr>() {
        return !(v4.is_loopback() || v4.is_private() || v4.is_link_local());
    }
    if let Ok(v6) = host.parse::<std::net::Ipv6Addr>() {
        let first = v6.segments()[0];
        let unique_local = first & 0xfe00 == 0xfc00;
        let link_local = first & 0xffc0 == 0xfe80;
        return !(v6.is_loopback() || unique_local || link_local);
    }
    true
}
