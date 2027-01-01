// =============================================================================
// EH3D-COMMON - crates/auxnode/src/lib.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The client of EH3D-NODE-BUNGARD-AUX, the node on the drill head: what it says about itself (`GET /api/status`), the measure of the table under the head
//! (`POST /api/measure`) and the camera as MJPEG (`GET /stream`). The words are the ones the node builds in `core/protocol.hpp`. This crate reads them into
//! types, builds the requests, cuts the MJPEG stream into pictures and has a small blocking HTTP client on the standard library, so every program that talks to the
//! node does it the same way. Reaching the node through EH3D-SERVER uses the same types: the server hands over the same JSON.
//!
//! A host written `https://name` is spoken to over TLS with the certificate pinned by its fingerprint ([`Link::with_certificate`], the pinned TLS of
//! `eh3d-serverclient`): the request, and with it the token, is written only after the handshake showed that certificate, and there is no fall back to plain HTTP.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use eh3d_serverclient::settings::normalize_tls_pin;
use serde_json::Value;

/// How hot the spindle is, as the node judges it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heat {
    Unknown,
    Ok,
    Warm,
    Hot,
}

impl Heat {
    fn from_word(w: &str) -> Heat {
        match w {
            "ok" => Heat::Ok,
            "warm" => Heat::Warm,
            "hot" => Heat::Hot,
            _ => Heat::Unknown,
        }
    }
}

/// What the node says about itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub node: String,
    pub version: String,
    pub camera: bool,
    /// What the camera sensor says it is (`ov2640`, `ov5640`); empty when the node does not say or has no camera.
    pub camera_model: String,
    pub laser: bool,
    pub rpm_sensor: bool,
    pub rpm: f64,
    pub temp_c: Option<f64>,
    pub heat: Heat,
    /// The protect output is open: the spindle must stop.
    pub protect_open: bool,
    pub uptime_s: u64,
    /// The node has the ring of LEDs around the camera (older nodes do not say, and count as without it).
    pub light: bool,
    pub light_on: bool,
    pub light_level: u32,
}

impl Status {
    pub fn from_json(text: &str) -> Result<Status, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let flag = |k: &str| {
            v.get(k)
                .and_then(Value::as_bool)
                .ok_or_else(|| format!("no `{k}` in the status"))
        };
        // a node with a sensor says the speed: one that is missing is not a stopped spindle
        let rpm_sensor = flag("rpm_sensor")?;
        let rpm = v.get("rpm").and_then(Value::as_f64);
        if rpm_sensor && rpm.is_none() {
            return Err("no `rpm` in the status".to_string());
        }
        Ok(Status {
            node: v
                .get("node")
                .and_then(Value::as_str)
                .ok_or("no `node` in the status")?
                .to_string(),
            version: v
                .get("version")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            camera: flag("camera")?,
            camera_model: v
                .get("camera_model")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            laser: flag("laser")?,
            rpm_sensor,
            rpm: rpm.unwrap_or(0.0),
            temp_c: v.get("temp_c").and_then(Value::as_f64),
            heat: Heat::from_word(v.get("heat").and_then(Value::as_str).unwrap_or("")),
            protect_open: flag("protect_open")?,
            uptime_s: v.get("uptime_s").and_then(Value::as_u64).unwrap_or(0),
            light: v.get("light").and_then(Value::as_bool).unwrap_or(false),
            light_on: v.get("light_on").and_then(Value::as_bool).unwrap_or(false),
            light_level: v.get("light_level").and_then(Value::as_u64).unwrap_or(0) as u32,
        })
    }
}

/// The ring of LEDs around the camera, as the node says it.
#[derive(Debug, Clone, PartialEq)]
pub struct Light {
    pub on: bool,
    pub level: u32,
    /// The ceiling the node keeps, whatever is asked.
    pub max_level: u32,
    /// `white`, `cool`, `warm`, `red`, `green`, `blue` or `custom`.
    pub tone: String,
    /// Which eighths of the ring are lit (bit k is the k-th eighth).
    pub sectors: u8,
    pub leds: u32,
    /// Seconds before the light turns itself off; `None` when it does not.
    pub auto_off_s: Option<u32>,
    /// The colour as six hexadecimal digits.
    pub color: String,
    /// The signal the ring is giving (`ok`, `nok`, `busy`, `warn`, `alarm`) or `none`.
    pub cue: String,
}

impl Light {
    pub fn from_json(text: &str) -> Result<Light, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if let Some(e) = v.get("error").and_then(Value::as_str) {
            return Err(match v.get("key").and_then(Value::as_str) {
                Some(k) => format!("{e}: {k}"),
                None => e.to_string(),
            });
        }
        let num = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0) as u32;
        Ok(Light {
            on: v
                .get("on")
                .and_then(Value::as_bool)
                .ok_or("no `on` in the light")?,
            level: num("level"),
            max_level: num("max_level"),
            tone: v
                .get("tone")
                .and_then(Value::as_str)
                .unwrap_or("white")
                .to_string(),
            sectors: num("sectors").min(255) as u8,
            leds: num("leds"),
            auto_off_s: v
                .get("auto_off_s")
                .and_then(Value::as_i64)
                .filter(|s| *s >= 0)
                .map(|s| s as u32),
            color: v
                .get("color")
                .and_then(Value::as_str)
                .unwrap_or("ffffff")
                .to_string(),
            cue: v
                .get("cue")
                .and_then(Value::as_str)
                .unwrap_or("none")
                .to_string(),
        })
    }
}

/// A signal in colour that the ring gives for a while.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    Ok,
    NotOk,
    Busy,
    Warn,
    Alarm,
    None,
}

impl Cue {
    pub fn word(self) -> &'static str {
        match self {
            Cue::Ok => "ok",
            Cue::NotOk => "nok",
            Cue::Busy => "busy",
            Cue::Warn => "warn",
            Cue::Alarm => "alarm",
            Cue::None => "none",
        }
    }
}

/// What to ask of the ring: only what is set goes in the request, so the node keeps the rest as it was.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LightRequest {
    pub on: Option<bool>,
    pub level: Option<u32>,
    pub tone: Option<String>,
    /// Six hexadecimal digits (`ff8800`).
    pub color: Option<String>,
    /// A name (`all`, `front`, `right`, `back`, `left`, `front_back`, `left_right`) or `0x` and two hexadecimal digits.
    pub sectors: Option<String>,
    pub cue: Option<Cue>,
    pub cue_ms: Option<u32>,
}

impl LightRequest {
    /// The light on at a level, in the plain white of the camera.
    pub fn camera(level: u32) -> LightRequest {
        LightRequest {
            on: Some(true),
            level: Some(level),
            tone: Some("white".to_string()),
            sectors: Some("all".to_string()),
            ..Default::default()
        }
    }

    pub fn off() -> LightRequest {
        LightRequest {
            on: Some(false),
            ..Default::default()
        }
    }

    pub fn cue(cue: Cue, ms: Option<u32>) -> LightRequest {
        LightRequest {
            cue: Some(cue),
            cue_ms: ms,
            ..Default::default()
        }
    }

    /// The query of the request (`on=1&level=70`), without the question mark.
    pub fn query(&self) -> String {
        let mut q: Vec<String> = Vec::new();
        if let Some(on) = self.on {
            q.push(format!("on={}", u8::from(on)));
        }
        if let Some(l) = self.level {
            q.push(format!("level={l}"));
        }
        if let Some(t) = &self.tone {
            q.push(format!("tone={t}"));
        }
        if let Some(c) = &self.color {
            q.push(format!("color={}", c.trim_start_matches('#')));
        }
        if let Some(s) = &self.sectors {
            q.push(format!("sectors={s}"));
        }
        if let Some(c) = self.cue {
            q.push(format!("cue={}", c.word()));
        }
        if let Some(ms) = self.cue_ms {
            q.push(format!("cue_ms={ms}"));
        }
        q.join("&")
    }
}

/// One measure of the height of the table.
#[derive(Debug, Clone, PartialEq)]
pub struct Measure {
    pub ok: bool,
    /// `ok`, or why the node refused: `no_readings`, `out_of_range`, `too_few`, `too_noisy`.
    pub why: String,
    pub distance_mm: f64,
    pub sigma_mm: f64,
    pub asked: u32,
    pub used: u32,
    pub rejected: u32,
}

impl Measure {
    pub fn from_json(text: &str) -> Result<Measure, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let ok = v
            .get("ok")
            .and_then(Value::as_bool)
            .ok_or("no `ok` in the measure")?;
        // a measure the node accepts has its numbers: one that is missing is not zero millimetres
        if ok {
            for k in ["distance_mm", "sigma_mm", "asked", "used", "rejected"] {
                if v.get(k).and_then(Value::as_f64).is_none() {
                    return Err(format!("no `{k}` in the measure"));
                }
            }
        }
        let num = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        Ok(Measure {
            ok,
            why: v
                .get("why")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            distance_mm: num("distance_mm"),
            sigma_mm: num("sigma_mm"),
            asked: num("asked") as u32,
            used: num("used") as u32,
            rejected: num("rejected") as u32,
        })
    }

    /// The height of the table that this measure says (up is positive): the table is lower when it is farther. `None` when the node refused the measure.
    pub fn height_mm(&self) -> Option<f64> {
        self.ok.then_some(-self.distance_mm)
    }
}

/// The request for `method` and `path`, in plain HTTP/1.0 (the node closes the connection after the answer), with the token when there is one.
pub fn request_text(method: &str, host: &str, path: &str, token: &str) -> String {
    let mut r = format!("{method} {path} HTTP/1.0\r\nHost: {host}\r\n");
    if !token.is_empty() {
        r.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    r.push_str("Connection: close\r\nContent-Length: 0\r\n\r\n");
    r
}

/// The code and the body of an HTTP answer.
pub fn parse_response(bytes: &[u8]) -> Result<(u16, Vec<u8>), String> {
    let end = bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("the answer has no end of headers")?;
    let head = std::str::from_utf8(&bytes[..end]).map_err(|_| "the headers are not text")?;
    let code = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse::<u16>().ok())
        .ok_or("no status code in the answer")?;
    Ok((code, bytes[end + 4..].to_vec()))
}

/// The most bytes of one answer (a picture is the largest there is).
const MAX_ANSWER_BYTES: u64 = 16 * 1024 * 1024;

/// An answer that says its length and brought less was cut on the way.
fn whole_body(bytes: &[u8]) -> Result<(), String> {
    let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") else {
        return Ok(());
    };
    let said = said_length(&bytes[..end]);
    match said {
        Some(n) if bytes.len() - end - 4 < n => {
            Err("the answer of the node was cut short".to_string())
        }
        _ => Ok(()),
    }
}

/// What a connection to the node is read from and written to.
trait Wire: Read + Write + Send {}

impl<T: Read + Write + Send> Wire for T {}

/// A TLS connection that a node may close without the closing message of TLS: what arrived is the answer, and its length is judged apart.
struct Closing<T>(T);

impl<T: Read> Read for Closing<T> {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        match self.0.read(into) {
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(0),
            other => other,
        }
    }
}

impl<T: Write> Write for Closing<T> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

/// The camera stream of the node, ready to be read (see [`Link::open_stream`]).
pub struct NodeStream(Box<dyn Wire>);

impl std::fmt::Debug for NodeStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NodeStream")
    }
}

impl Read for NodeStream {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(into)
    }
}

/// An answer: up to the length it says (a node may keep the connection open), or else up to the close of the connection.
fn read_answer(stream: &mut dyn Read) -> Result<Vec<u8>, String> {
    let mut all = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    loop {
        let n = stream.read(&mut chunk).map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(all);
        }
        all.extend_from_slice(&chunk[..n]);
        if all.len() as u64 > MAX_ANSWER_BYTES {
            return Err("the answer of the node is too large".to_string());
        }
        if let Some(end) = all.windows(4).position(|w| w == b"\r\n\r\n") {
            if let Some(length) = said_length(&all[..end]) {
                if all.len() - end - 4 >= length {
                    all.truncate(end + 4 + length);
                    return Ok(all);
                }
            }
        }
    }
}

/// The `Content-Length` of the headers of an answer.
fn said_length(head: &[u8]) -> Option<usize> {
    String::from_utf8_lossy(head)
        .lines()
        .filter_map(|l| l.split_once(':'))
        .find(|(name, _)| name.trim().eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.trim().parse::<usize>().ok())
}

/// The fingerprint the node showed, when a [`Link`] refused it: `why` is the error of a request of an `https://` link whose certificate is not the saved one, or
/// that has none saved. `None` for any other failure.
pub fn refused_certificate(why: &str) -> Option<&str> {
    let (_, after) = why.split_once("(it shows the fingerprint ")?;
    let (shown, _) = after.split_once(')')?;
    (shown.len() == 64 && shown.bytes().all(|b| b.is_ascii_hexdigit())).then_some(shown)
}

/// The node (or the server in front of it) at an address, with its token.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub host: String,
    pub port: u16,
    pub token: String,
    pub timeout: Duration,
    /// Through EH3D-SERVER: the id of the machine whose node it is. Empty: the node itself.
    pub machine: String,
    /// Over TLS: the host was written `https://`.
    pub tls: bool,
    /// The SHA-256 fingerprint of the certificate that is taken over TLS (or a pairing code). Empty: nothing is sent over TLS.
    pub certificate: String,
}

impl Link {
    pub fn new(host: &str, port: u16, token: &str) -> Link {
        let trimmed = host.trim();
        let tls = trimmed
            .get(..8)
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"));
        let host = if tls {
            trimmed[8..].trim_end_matches('/')
        } else {
            host
        };
        Link {
            host: host.to_string(),
            // 80 is what a program fills in when the address says no port
            port: if tls && port == 80 { 443 } else { port },
            tls,
            certificate: String::new(),
            token: token.to_string(),
            timeout: Duration::from_millis(2500),
            machine: String::new(),
        }
    }

    /// The same link taking the certificate with this SHA-256 fingerprint (the panel of the node shows it), or one of several separated by commas; it counts for an
    /// `https://` host.
    pub fn with_certificate(mut self, certificate: &str) -> Link {
        self.certificate = certificate.trim().to_string();
        self
    }

    /// The node of a machine through EH3D-SERVER: the address and the token are the server's (a login or the token of a program), and the server holds the node's own.
    pub fn via_server(host: &str, port: u16, token: &str, machine: &str) -> Link {
        let mut l = Link::new(host, port, token);
        l.machine = machine.to_string();
        l
    }

    /// The path of a request of the node (`/api/status`, `/api/measure`, `/stream`) as this link asks for it: the same on the node, under the machine on the server.
    pub fn path(&self, node_path: &str) -> String {
        if self.machine.is_empty() {
            return node_path.to_string();
        }
        let base = format!("/api/v1/machines/{}/head", self.machine);
        let (path, query) = match node_path.split_once('?') {
            Some((p, q)) => (p, Some(q)),
            None => (node_path, None),
        };
        let tail = match path {
            "/api/status" => "/status",
            "/api/measure" => "/measure",
            "/api/light" => "/light",
            "/api/snapshot" => "/snapshot",
            "/stream" => "/stream",
            other => other,
        };
        match query {
            Some(q) => format!("{base}{tail}?{q}"),
            None => format!("{base}{tail}"),
        }
    }

    fn connect(&self) -> Result<Box<dyn Wire>, String> {
        let addresses = (self.host.as_str(), self.port)
            .to_socket_addrs()
            .map_err(|e| format!("{}: {e}", self.host))?;
        // every address of the name, one after another: the first may be one the node does not listen on
        let mut found = Err(format!("{}: no address", self.host));
        for addr in addresses {
            found = TcpStream::connect_timeout(&addr, self.timeout)
                .map_err(|e| format!("{}: {e}", self.host));
            if found.is_ok() {
                break;
            }
        }
        let s = found?;
        let _ = s.set_read_timeout(Some(self.timeout));
        let _ = s.set_write_timeout(Some(self.timeout));
        if !self.tls {
            return Ok(Box::new(s));
        }
        // one fingerprint, or several separated by commas as `server_tls_pin` holds them for a certificate that is being replaced
        let pins = self
            .certificate
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(normalize_tls_pin)
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| {
                "the certificate to take is not a SHA-256 fingerprint; nothing was sent".to_string()
            })?;
        let authority = format!("{}:{}", self.host, self.port);
        let tls = eh3d_serverclient::tls::secure(s, &authority, &pins, true)
            .map_err(|e| e.to_string())?;
        Ok(Box::new(Closing(tls)))
    }

    fn call(&self, method: &str, path: &str) -> Result<(u16, Vec<u8>), String> {
        let mut s = self.connect()?;
        s.write_all(request_text(method, &self.host, &self.path(path), &self.token).as_bytes())
            .and_then(|()| s.flush())
            .map_err(|e| e.to_string())?;
        let all = read_answer(&mut s)?;
        whole_body(&all)?;
        parse_response(&all)
    }

    pub fn status(&self) -> Result<Status, String> {
        let (code, body) = self.call("GET", "/api/status")?;
        if code != 200 {
            return Err(format!("the node answered {code}"));
        }
        Status::from_json(&String::from_utf8_lossy(&body))
    }

    /// One measure of the table under the head, from `samples` readings (0: the number the node has in its settings).
    pub fn measure(&self, samples: u32) -> Result<Measure, String> {
        let path = if samples == 0 {
            "/api/measure".to_string()
        } else {
            format!("/api/measure?samples={samples}")
        };
        let (code, body) = self.call("POST", &path)?;
        match code {
            200 => Measure::from_json(&String::from_utf8_lossy(&body)),
            401 => Err("the node refused the token".to_string()),
            c => Err(format!("the node answered {c}")),
        }
    }

    /// The ring of LEDs around the camera.
    pub fn light(&self) -> Result<Light, String> {
        let (code, body) = self.call("GET", "/api/light")?;
        Self::light_answer(code, &body)
    }

    /// Asks the ring for something (see [`LightRequest`]); the node answers with the light as it is now.
    pub fn set_light(&self, request: &LightRequest) -> Result<Light, String> {
        let q = request.query();
        let path = if q.is_empty() {
            "/api/light".to_string()
        } else {
            format!("/api/light?{q}")
        };
        let (code, body) = self.call("POST", &path)?;
        Self::light_answer(code, &body)
    }

    fn light_answer(code: u16, body: &[u8]) -> Result<Light, String> {
        match code {
            200 => Light::from_json(&String::from_utf8_lossy(body)),
            400 => Err(Light::from_json(&String::from_utf8_lossy(body))
                .err()
                .unwrap_or_else(|| "the node did not understand the request".to_string())),
            401 => Err("the node refused the token".to_string()),
            503 => Err("the node has no ring of LEDs".to_string()),
            c => Err(format!("the node answered {c}")),
        }
    }

    /// Gives the server the analyser profile of this machine (the tolerances of the quality check, as JSON), so the screen next to the machine checks with the same one. Only
    /// through the server: the node itself keeps no profile.
    pub fn put_inspect_profile(&self, json: &str) -> Result<(), String> {
        if self.machine.is_empty() {
            return Err("the profile is kept by the server".to_string());
        }
        let path = format!("/api/v1/machines/{}/head/inspect/profile", self.machine);
        let mut request = format!(
            "PUT {path} HTTP/1.0\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
            self.host,
            json.len()
        );
        if !self.token.is_empty() {
            request.push_str(&format!("Authorization: Bearer {}\r\n", self.token));
        }
        request.push_str("\r\n");
        request.push_str(json);
        let mut s = self.connect()?;
        s.write_all(request.as_bytes())
            .and_then(|()| s.flush())
            .map_err(|e| e.to_string())?;
        let all = read_answer(&mut s)?;
        match parse_response(&all)?.0 {
            200 => Ok(()),
            401 | 403 => Err("the server refused the login".to_string()),
            c => Err(format!("the server answered {c}")),
        }
    }

    /// One picture of the camera as JPEG (the bytes of the file).
    pub fn snapshot(&self) -> Result<Vec<u8>, String> {
        let (code, body) = self.call("GET", "/api/snapshot")?;
        match code {
            200 if body.starts_with(&[0xFF, 0xD8]) => Ok(body),
            200 => Err("the node did not send a picture".to_string()),
            401 => Err("the node refused the token".to_string()),
            503 => Err("the node has no camera working".to_string()),
            c => Err(format!("the node answered {c}")),
        }
    }

    /// Opens the camera stream: the connection is returned after the headers, ready to be read with an [`MjpegSplitter`].
    pub fn open_stream(&self) -> Result<NodeStream, String> {
        let mut s = self.connect()?;
        s.write_all(request_text("GET", &self.host, &self.path("/stream"), &self.token).as_bytes())
            .and_then(|()| s.flush())
            .map_err(|e| e.to_string())?;
        // the headers are read one byte at a time, so that nothing of the video is taken with them
        let started = std::time::Instant::now();
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            if head.len() > 8 * 1024 || started.elapsed() > self.timeout {
                return Err("the node did not finish its answer".to_string());
            }
            if s.read(&mut byte).map_err(|e| e.to_string())? == 0 {
                return Err("the node closed before the video".to_string());
            }
            head.push(byte[0]);
        }
        match parse_response(&head)?.0 {
            200 => Ok(NodeStream(s)),
            401 => Err("the node refused the token".to_string()),
            503 => Err("the node has no camera working".to_string()),
            c => Err(format!("the node answered {c}")),
        }
    }
}

/// Cuts an MJPEG stream into pictures: the bytes go in as they come, and each complete JPEG (from its start `FF D8` to its end `FF D9`) comes out. What comes before the
/// first picture (the headers, the boundary lines) is dropped.
#[derive(Debug, Default)]
pub struct MjpegSplitter {
    buf: Vec<u8>,
}

impl MjpegSplitter {
    pub fn new() -> MjpegSplitter {
        MjpegSplitter::default()
    }

    /// Adds bytes and returns the pictures that are complete now.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        loop {
            let Some(start) = self.buf.windows(2).position(|w| w == [0xFF, 0xD8]) else {
                // no start in sight: keep at most the last byte (it may be the first half of a start)
                let keep = self.buf.last().copied().filter(|b| *b == 0xFF);
                self.buf.clear();
                self.buf.extend(keep);
                break;
            };
            let Some(len) = self.buf[start + 2..]
                .windows(2)
                .position(|w| w == [0xFF, 0xD9])
            else {
                self.buf.drain(..start);
                // a picture that never ends must not fill the memory
                if self.buf.len() > 8 * 1024 * 1024 {
                    self.buf.clear();
                }
                break;
            };
            let end = start + 2 + len + 2;
            out.push(self.buf[start..end].to_vec());
            self.buf.drain(..end);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
    use rustls::{ServerConfig, ServerConnection, StreamOwned};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    const STATUS: &str = r#"{"node":"head-1","version":"0.0.1","camera":true,"camera_model":"ov5640","laser":true,"rpm_sensor":true,"rpm":23998,"temp_c":41.3,"heat":"ok","protect_open":false,"uptime_s":90}"#;
    const MEASURE: &str = r#"{"ok":true,"why":"ok","distance_mm":100.012,"sigma_mm":0.021,"asked":7,"used":6,"rejected":1}"#;

    #[test]
    fn an_answer_shorter_than_it_says_is_not_taken() {
        assert!(whole_body(b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\n0123456789").is_err());
        assert!(whole_body(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok").is_ok());
        assert!(whole_body(b"HTTP/1.1 200 OK\r\n\r\nok").is_ok());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut asked = [0u8; 1024];
            let _ = s.read(&mut asked);
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\n0123456789");
        });
        let why = Link::new("127.0.0.1", port, "t").call("GET", "/api/snapshot");
        assert!(why.unwrap_err().contains("cut short"));
        server.join().unwrap();
    }

    /// A node over TLS with a certificate of its own that answers each request with the status and keeps the connection open: its port, the fingerprint and what
    /// reached it.
    fn tls_node(connections: usize) -> (u16, String, Arc<Mutex<Vec<String>>>) {
        let made = rcgen::generate_simple_self_signed(vec!["localhost".to_string()]).unwrap();
        let der = made.cert.der().clone();
        let fingerprint = eh3d_serverclient::tls::fingerprint(der.as_ref());
        let key = PrivateKeyDer::from(PrivatePkcs8KeyDer::from(made.key_pair.serialize_der()));
        let config = Arc::new(
            ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(vec![der], key)
                .unwrap(),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for _ in 0..connections {
                let Ok((socket, _)) = listener.accept() else {
                    return;
                };
                let mut tls =
                    StreamOwned::new(ServerConnection::new(config.clone()).unwrap(), socket);
                let mut buf = [0u8; 2048];
                let n = tls.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    continue;
                }
                log.lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&buf[..n]).to_string());
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{STATUS}",
                    STATUS.len()
                );
                let _ = tls.write_all(reply.as_bytes());
                let _ = tls.flush();
                // open until the client leaves
                let _ = tls.read(&mut buf);
            }
        });
        (port, fingerprint, seen)
    }

    #[test]
    fn over_tls_the_node_with_the_saved_certificate_is_asked_and_no_other() {
        let (port, fingerprint, seen) = tls_node(3);
        let link = Link::new("https://127.0.0.1", port, "headtoken12");
        assert!(link.tls && link.host == "127.0.0.1");
        for certificate in ["".to_string(), "a".repeat(64)] {
            let why = link
                .clone()
                .with_certificate(&certificate)
                .status()
                .unwrap_err();
            assert!(why.contains(&fingerprint), "{why}");
            assert_eq!(
                refused_certificate(&why),
                Some(fingerprint.as_str()),
                "{why}"
            );
        }
        assert!(seen.lock().unwrap().is_empty(), "nothing was sent");
        let status = link.with_certificate(&fingerprint).status().unwrap();
        assert_eq!(status.node, "head-1");
        assert!(seen.lock().unwrap()[0].contains("Authorization: Bearer headtoken12\r\n"));
    }

    #[test]
    fn a_list_of_pins_takes_any_of_them_and_refuses_a_word_among_them() {
        let (port, fingerprint, seen) = tls_node(2);
        let link = Link::new("https://127.0.0.1", port, "headtoken12");
        let why = link
            .clone()
            .with_certificate(&format!("{fingerprint},word"))
            .status()
            .unwrap_err();
        assert!(why.contains("nothing was sent"), "{why}");
        let status = link
            .with_certificate(&format!("{}, {fingerprint}", "a".repeat(64)))
            .status()
            .unwrap();
        assert_eq!(status.node, "head-1");
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[test]
    fn an_https_host_has_its_own_port() {
        let link = Link::new("HTTPS://head.local/", 80, "");
        assert_eq!(
            (link.host.as_str(), link.port, link.tls),
            ("head.local", 443, true)
        );
        assert_eq!(Link::new("https://head.local", 8443, "").port, 8443);
        assert!(!Link::new("head.local", 80, "").tls);
    }

    #[test]
    fn the_status_and_the_measure_are_read() {
        let s = Status::from_json(STATUS).unwrap();
        assert_eq!((s.node.as_str(), s.version.as_str()), ("head-1", "0.0.1"));
        assert!(s.camera && s.laser && s.rpm_sensor && !s.protect_open);
        assert_eq!(s.camera_model, "ov5640");
        // an older node does not say which camera it has
        let old = STATUS.replace(r#""camera_model":"ov5640","#, "");
        assert_eq!(Status::from_json(&old).unwrap().camera_model, "");
        assert_eq!(
            (s.rpm, s.temp_c, s.heat, s.uptime_s),
            (23998.0, Some(41.3), Heat::Ok, 90)
        );
        let none = STATUS.replace("41.3", "null");
        assert_eq!(Status::from_json(&none).unwrap().temp_c, None);
        assert!(Status::from_json("{}").is_err() && Status::from_json("no json").is_err());

        let m = Measure::from_json(MEASURE).unwrap();
        assert!(m.ok && m.used == 6 && m.rejected == 1);
        assert_eq!(m.height_mm(), Some(-100.012));
        let refused = Measure::from_json(r#"{"ok":false,"why":"too_noisy","distance_mm":100.0,"sigma_mm":0.3,"asked":7,"used":7,"rejected":0}"#).unwrap();
        assert!(!refused.ok && refused.why == "too_noisy" && refused.height_mm().is_none());
    }

    #[test]
    fn a_request_carries_the_token_and_an_answer_gives_its_code_and_body() {
        let r = request_text("POST", "10.0.0.5", "/api/measure?samples=5", "abcdefgh12");
        assert!(r.starts_with("POST /api/measure?samples=5 HTTP/1.0\r\n"));
        assert!(r.contains("Authorization: Bearer abcdefgh12\r\n") && r.ends_with("\r\n\r\n"));
        assert!(!request_text("GET", "h", "/api/status", "").contains("Authorization"));
        let (code, body) =
            parse_response(b"HTTP/1.0 200 OK\r\nContent-Type: x\r\n\r\n{\"a\":1}").unwrap();
        assert_eq!((code, body), (200, b"{\"a\":1}".to_vec()));
        assert!(
            parse_response(b"nothing").is_err() && parse_response(b"HTTP/1.0\r\n\r\n").is_err()
        );
    }

    /// A node that answers one request with `answer` and closes; it gives back the request it got.
    fn fake_node(answer: String) -> (u16, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut got = Vec::new();
            let mut buf = [0u8; 512];
            while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = s.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                got.extend_from_slice(&buf[..n]);
            }
            s.write_all(answer.as_bytes()).unwrap();
            String::from_utf8_lossy(&got).to_string()
        });
        (port, handle)
    }

    #[test]
    fn an_incomplete_measure_is_not_zero_millimetres() {
        assert!(Measure::from_json(r#"{"ok":true}"#).is_err());
        assert!(Measure::from_json(r#"{"ok":false,"why":"no_readings"}"#).is_ok());
    }

    #[test]
    fn the_video_is_not_open_when_the_node_refuses_it() {
        let (port, node) = fake_node("HTTP/1.0 401 Unauthorized\r\n\r\n".to_string());
        assert!(Link::new("127.0.0.1", port, "wrong")
            .open_stream()
            .unwrap_err()
            .contains("token"));
        node.join().unwrap();

        let (port, node) = fake_node("HTTP/1.0 200 OK\r\n\r\nvideo".to_string());
        let mut s = Link::new("127.0.0.1", port, "").open_stream().unwrap();
        node.join().unwrap();
        let mut body = Vec::new();
        s.read_to_end(&mut body).unwrap();
        assert_eq!(body, b"video");
    }

    #[test]
    fn the_link_asks_the_node_over_the_network() {
        let (port, node) = fake_node(format!("HTTP/1.0 200 OK\r\n\r\n{STATUS}"));
        let s = Link::new("127.0.0.1", port, "").status().unwrap();
        assert_eq!(s.node, "head-1");
        assert!(node.join().unwrap().starts_with("GET /api/status HTTP/1.0"));

        let (port, node) = fake_node(format!("HTTP/1.0 200 OK\r\n\r\n{MEASURE}"));
        let m = Link::new("127.0.0.1", port, "abcdefgh12")
            .measure(5)
            .unwrap();
        assert!(m.ok && (m.distance_mm - 100.012).abs() < 1e-9);
        let request = node.join().unwrap();
        assert!(
            request.starts_with("POST /api/measure?samples=5 HTTP/1.0")
                && request.contains("Bearer abcdefgh12")
        );

        let (port, node) =
            fake_node("HTTP/1.0 401 Unauthorized\r\n\r\n{\"error\":\"unauthorized\"}".to_string());
        assert!(Link::new("127.0.0.1", port, "wrong")
            .measure(0)
            .unwrap_err()
            .contains("token"));
        node.join().unwrap();

        // nothing listens there
        let free = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        assert!(Link::new("127.0.0.1", free, "").status().is_err());
    }

    #[test]
    fn through_the_server_the_paths_are_the_ones_of_the_machine() {
        let node = Link::new("h", 80, "t");
        assert_eq!(node.path("/api/status"), "/api/status");
        let via = Link::via_server("srv", 18200, "login", "bench-1");
        assert_eq!(
            via.path("/api/status"),
            "/api/v1/machines/bench-1/head/status"
        );
        assert_eq!(
            via.path("/api/measure?samples=5"),
            "/api/v1/machines/bench-1/head/measure?samples=5"
        );
        assert_eq!(via.path("/stream"), "/api/v1/machines/bench-1/head/stream");
    }

    #[test]
    fn the_link_asks_the_server_for_the_node_of_a_machine() {
        let (port, node) = fake_node(format!("HTTP/1.0 200 OK\r\n\r\n{MEASURE}"));
        let m = Link::via_server("127.0.0.1", port, "login-token", "bench-1")
            .measure(0)
            .unwrap();
        assert!(m.ok);
        let request = node.join().unwrap();
        assert!(
            request.starts_with("POST /api/v1/machines/bench-1/head/measure HTTP/1.0")
                && request.contains("Bearer login-token")
        );
    }

    #[test]
    fn the_stream_is_cut_into_pictures_however_the_bytes_arrive() {
        let jpeg = |n: u8| vec![0xFF, 0xD8, n, n, 0xFF, 0xD9];
        let mut stream = b"HTTP/1.0 200 OK\r\nContent-Type: multipart/x-mixed-replace;boundary=frame\r\n\r\n--frame\r\nContent-Type: image/jpeg\r\nContent-Length: 6\r\n\r\n".to_vec();
        stream.extend(jpeg(1));
        stream.extend(b"\r\n--frame\r\nContent-Type: image/jpeg\r\n\r\n");
        stream.extend(jpeg(2));
        stream.extend(b"\r\n--frame\r\n\r\n");
        stream.extend(jpeg(3));
        // all at once
        let mut a = MjpegSplitter::new();
        assert_eq!(a.push(&stream), vec![jpeg(1), jpeg(2), jpeg(3)]);
        // one byte at a time
        let mut b = MjpegSplitter::new();
        let got: Vec<Vec<u8>> = stream.iter().flat_map(|x| b.push(&[*x])).collect();
        assert_eq!(got, vec![jpeg(1), jpeg(2), jpeg(3)]);
        // a picture that has not ended waits for its end
        let mut c = MjpegSplitter::new();
        assert!(c.push(&[0xFF, 0xD8, 9, 9]).is_empty());
        assert_eq!(
            c.push(&[0xFF, 0xD9]),
            vec![vec![0xFF, 0xD8, 9, 9, 0xFF, 0xD9]]
        );
    }

    const LIGHT: &str = r#"{"light":true,"on":true,"level":60,"max_level":80,"tone":"white","sectors":255,"leds":8,"auto_off_s":540,"color":"ffffff","cue":"none"}"#;

    #[test]
    fn the_light_is_read_and_asked_for() {
        let l = Light::from_json(LIGHT).unwrap();
        assert!(l.on && l.level == 60 && l.max_level == 80 && l.leds == 8);
        assert_eq!(
            (l.tone.as_str(), l.sectors, l.auto_off_s, l.color.as_str()),
            ("white", 255, Some(540), "ffffff")
        );
        assert_eq!(l.cue, "none");
        // a light that does not turn itself off says -1
        let never = LIGHT.replace("540", "-1");
        assert_eq!(Light::from_json(&never).unwrap().auto_off_s, None);
        // an error of the node keeps its words
        let e = Light::from_json(r#"{"error":"bad_request","key":"tone"}"#).unwrap_err();
        assert_eq!(e, "bad_request: tone");
        assert!(Light::from_json("{}").is_err());
        // an older node has no light and the status says so
        let old = Status::from_json(STATUS).unwrap();
        assert!(!old.light && !old.light_on && old.light_level == 0);
        let with = STATUS.replace(
            r#""uptime_s":90"#,
            r#""uptime_s":90,"light":true,"light_on":true,"light_level":55"#,
        );
        let s = Status::from_json(&with).unwrap();
        assert!(s.light && s.light_on && s.light_level == 55);
    }

    #[test]
    fn the_request_for_the_light_names_only_what_changes() {
        assert_eq!(LightRequest::default().query(), "");
        assert_eq!(LightRequest::off().query(), "on=0");
        assert_eq!(
            LightRequest::camera(70).query(),
            "on=1&level=70&tone=white&sectors=all"
        );
        let r = LightRequest {
            color: Some("#ff8800".to_string()),
            cue: Some(Cue::NotOk),
            cue_ms: Some(3000),
            ..Default::default()
        };
        assert_eq!(r.query(), "color=ff8800&cue=nok&cue_ms=3000");
        assert_eq!(LightRequest::cue(Cue::Ok, None).query(), "cue=ok");
        assert_eq!(Cue::Busy.word(), "busy");
        let via = Link::via_server("srv", 18200, "login", "bench-1");
        assert_eq!(
            via.path("/api/light?on=1"),
            "/api/v1/machines/bench-1/head/light?on=1"
        );
        assert_eq!(
            via.path("/api/snapshot"),
            "/api/v1/machines/bench-1/head/snapshot"
        );
    }

    #[test]
    fn the_link_turns_the_light_on_and_takes_a_picture() {
        let (port, node) = fake_node(format!("HTTP/1.0 200 OK\r\n\r\n{LIGHT}"));
        let l = Link::new("127.0.0.1", port, "abcdefgh12")
            .set_light(&LightRequest::camera(60))
            .unwrap();
        assert!(l.on);
        let request = node.join().unwrap();
        assert!(
            request.starts_with("POST /api/light?on=1&level=60&tone=white&sectors=all HTTP/1.0")
                && request.contains("Bearer abcdefgh12")
        );
        let (port, node) = fake_node(format!("HTTP/1.0 200 OK\r\n\r\n{LIGHT}"));
        assert!(Link::new("127.0.0.1", port, "").light().unwrap().on);
        assert!(node.join().unwrap().starts_with("GET /api/light HTTP/1.0"));
        // the node says what it did not understand, and that it has no ring
        let (port, node) = fake_node(
            "HTTP/1.0 400 Bad Request\r\n\r\n{\"error\":\"bad_request\",\"key\":\"level\"}"
                .to_string(),
        );
        let e = Link::new("127.0.0.1", port, "t")
            .set_light(&LightRequest {
                level: Some(500),
                ..Default::default()
            })
            .unwrap_err();
        assert_eq!(e, "bad_request: level");
        node.join().unwrap();
        let (port, node) = fake_node("HTTP/1.0 503 Service Unavailable\r\n\r\n{}".to_string());
        assert!(Link::new("127.0.0.1", port, "t")
            .set_light(&LightRequest::off())
            .unwrap_err()
            .contains("no ring"));
        node.join().unwrap();
        // a picture is a JPEG
        let (port, node) = fake_node("HTTP/1.0 200 OK\r\n\r\n\u{0}".to_string());
        assert!(Link::new("127.0.0.1", port, "t").snapshot().is_err());
        node.join().unwrap();
    }

    #[test]
    fn the_profile_goes_to_the_server_with_its_body() {
        let (port, node) = fake_node("HTTP/1.0 200 OK\r\n\r\n{}".to_string());
        Link::via_server("127.0.0.1", port, "login", "bench-1")
            .put_inspect_profile("{\"px_per_mm\":60}")
            .unwrap();
        let request = node.join().unwrap();
        assert!(
            request.starts_with("PUT /api/v1/machines/bench-1/head/inspect/profile HTTP/1.0")
                && request.contains("Bearer login")
                && request.contains("Content-Length: 16")
        );
        // the node itself keeps no profile
        assert!(Link::new("127.0.0.1", 1, "t")
            .put_inspect_profile("{}")
            .is_err());
    }

    #[test]
    fn a_status_without_its_speed_is_not_a_stopped_spindle() {
        let lost = STATUS.replace(r#""rpm":23998,"#, "");
        assert!(Status::from_json(&lost).is_err());
        // a node with no sensor has no speed to say
        let none = lost.replace(r#""rpm_sensor":true"#, r#""rpm_sensor":false"#);
        assert_eq!(Status::from_json(&none).unwrap().rpm, 0.0);
    }
}
