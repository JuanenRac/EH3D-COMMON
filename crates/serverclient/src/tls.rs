// =============================================================================
// EH3D-COMMON - crates/serverclient/src/tls.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! HTTPS to the server with the certificate **pinned**: the address starts with `https://` and the SHA-256 fingerprint of the certificate the server
//! shows must be one of `server_tls_pin` (the fingerprint `GET /auth/keys` tells, or the one the reverse proxy in front of the server shows). The
//! fingerprint is compared before any byte of the request is written; the proof that the server holds the key of that certificate (the signature of
//! the handshake) is checked by the library with its normal algorithms. The chain of authorities, the name and the dates are not checked, on purpose:
//! the pinned certificate is the identity, and a server on the workshop network usually has a certificate it made itself.
//!
//! A pin may also be the pairing code of the phones (`eh3d-pin:...`): the SHA-256 of the public key of that certificate, which stays the same when
//! the certificate is renewed with the same key. A code that names a host counts for that host only.
//!
//! `server_tls_pinning = off` (a bench only) takes any certificate: the traffic is still encrypted, but whoever answers at the address is believed. With
//! the pinning on and no fingerprint written, no connection is made. A refusal says the fingerprint that was shown, so the person can compare it with
//! what the server says and pin it; the client never pins it by itself.
//!
//! TLS is `rustls` with the `ring` backend (no system library), behind the feature `tls` of this crate (on by default).

use std::io::{Read, Write};
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{verify_tls12_signature, verify_tls13_signature, WebPkiSupportedAlgorithms};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, Error as TlsError, SignatureScheme,
    StreamOwned,
};

use crate::errors::TransportError;
use crate::settings::PAIRING_PREFIX;
use crate::transport::{
    answer_is_framed, check_headers, check_request_part, connect_any, parse_answer, request_head,
    resolve, Deadline, FullReply, Reply, Request, Transport,
};

/// The SHA-256 fingerprint of a certificate (DER) as 64 lowercase hexadecimal digits.
pub fn fingerprint(der: &[u8]) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, der);
    digest.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// Two fingerprints compared in constant time.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut n = 0u32;
        for i in 0..3 {
            n = (n << 8) | u32::from(chunk.get(i).copied().unwrap_or(0));
        }
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(ALPHABET[(n >> (18 - 6 * i)) as usize & 63]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The SHA-256, in base64, of the public key (SubjectPublicKeyInfo) of a certificate (DER): what the pairing code holds. `None` when the
/// certificate cannot be read.
pub fn key_pin(der: &[u8]) -> Option<String> {
    let certificate = CertificateDer::from(der);
    let parsed = rustls::server::ParsedCertificate::try_from(&certificate).ok()?;
    let digest = ring::digest::digest(
        &ring::digest::SHA256,
        parsed.subject_public_key_info().as_ref(),
    );
    Some(base64(digest.as_ref()))
}

/// Whether the certificate answers to one of the pins, for the server at `authority` (`host:port`).
fn pinned(pins: &[String], authority: &str, der: &[u8]) -> bool {
    let seen = fingerprint(der);
    pins.iter()
        .any(|pin| match pin.strip_prefix(PAIRING_PREFIX) {
            None => same(pin, &seen),
            Some(code) => {
                let (named, wanted) = match code.rsplit_once(':') {
                    Some((named, wanted)) => (Some(named), wanted),
                    None => (None, code),
                };
                let for_this_server = named.is_none_or(|named| {
                    named.eq_ignore_ascii_case(authority)
                        || named
                            .trim_start_matches('[')
                            .trim_end_matches(']')
                            .eq_ignore_ascii_case(host_of(authority))
                });
                for_this_server && key_pin(der).is_some_and(|key| same(&key, wanted))
            }
        })
}

/// The fingerprint of the certificate the server showed, and whether it was taken.
type Shown = Arc<Mutex<Option<(String, bool)>>>;

struct PinVerifier {
    pins: Vec<String>,
    pinning: bool,
    authority: String,
    shown: Shown,
    algorithms: WebPkiSupportedAlgorithms,
}

impl std::fmt::Debug for PinVerifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PinVerifier")
    }
}

impl ServerCertVerifier for PinVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        let taken = !self.pinning || pinned(&self.pins, &self.authority, end_entity.as_ref());
        if let Ok(mut g) = self.shown.lock() {
            *g = Some((fingerprint(end_entity.as_ref()), taken));
        }
        if taken {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(TlsError::General(
                "the certificate of the server is not a pinned one".into(),
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

/// HTTPS/1.1 to an `https://` address, one request per connection, with the certificate of the server pinned by its fingerprint.
pub struct TlsTransport {
    address: String,
    pins: Vec<String>,
    pinning: bool,
}

impl TlsTransport {
    /// HTTPS to `address` (`https://host[:port]`, port 443 when none is given), taking only a certificate that answers to one of `pins` (fingerprints
    /// or pairing codes, see [`crate::settings::normalize_tls_pin`]).
    pub fn new(address: impl Into<String>, pins: Vec<String>) -> TlsTransport {
        TlsTransport {
            address: address.into(),
            pins,
            pinning: true,
        }
    }

    /// With `pinning` off (the setting `server_tls_pinning`, on by default) any certificate is taken: a bench only.
    pub fn with_pinning(mut self, pinning: bool) -> TlsTransport {
        self.pinning = pinning;
        self
    }

    /// `host:port` of the address, with 443 when it gives no port.
    fn authority(&self) -> String {
        let rest = self
            .address
            .trim()
            .strip_prefix("https://")
            .unwrap_or(self.address.trim())
            .trim_end_matches('/');
        let has_port = if let Some(v6) = rest.strip_prefix('[') {
            v6.contains("]:")
        } else {
            rest.contains(':')
        };
        if has_port {
            rest.to_string()
        } else {
            format!("{rest}:443")
        }
    }
}

fn host_of(authority: &str) -> &str {
    if let Some(v6) = authority.strip_prefix('[') {
        v6.split(']').next().unwrap_or("")
    } else {
        authority.rsplit_once(':').map_or(authority, |(h, _)| h)
    }
}

fn server_name(host: &str) -> Result<ServerName<'static>, TransportError> {
    match host.parse::<IpAddr>() {
        Ok(ip) => Ok(ServerName::IpAddress(ip.into())),
        Err(_) => ServerName::try_from(host.to_string())
            .map_err(|_| TransportError::Connect(format!("{host} is not a name or an address"))),
    }
}

/// The handshake of TLS over a socket already connected to `authority` (`host:port`), taking only a certificate that answers to one of `pins` (any with `pinning`
/// off). Nothing of a request is written here: with another certificate, or no pin, the refusal says the fingerprint that was shown and the caller has sent nothing.
pub fn secure<S: Read + Write>(
    mut socket: S,
    authority: &str,
    pins: &[String],
    pinning: bool,
) -> Result<StreamOwned<ClientConnection, S>, TransportError> {
    let bad = |m: String| TransportError::Connect(m);
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let shown = Arc::new(Mutex::new(None));
    let verifier = Arc::new(PinVerifier {
        pins: pins.to_vec(),
        pinning,
        authority: authority.to_string(),
        shown: shown.clone(),
        algorithms: provider.signature_verification_algorithms,
    });
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| bad(format!("TLS cannot be set up: {e}")))?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    let mut conn = ClientConnection::new(Arc::new(config), server_name(host_of(authority))?)
        .map_err(|e| bad(format!("TLS cannot be set up: {e}")))?;
    while conn.is_handshaking() {
        if let Err(e) = conn.complete_io(&mut socket) {
            let seen = shown.lock().ok().and_then(|g| g.clone());
            return Err(match seen {
                Some((seen, false)) => {
                    bad(format!(
                        "{authority}: the certificate of the server is not a pinned one (it shows the fingerprint {seen}); nothing was sent"
                    ))
                }
                _ => bad(format!("{authority}: the TLS handshake failed: {e}")),
            });
        }
    }
    Ok(StreamOwned::new(conn, socket))
}

impl Transport for TlsTransport {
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
        let authority = self.authority();
        if self.pinning && self.pins.is_empty() {
            return Err(bad(format!(
                "{authority}: no fingerprint of the certificate of the server is pinned (server_tls_pin); nothing was sent"
            )));
        }
        let started = Instant::now();
        let targets = resolve(&authority, request.timeout)?;
        let left = request.timeout.saturating_sub(started.elapsed());
        let tcp = connect_any(&authority, &targets, left.min(Duration::from_secs(5)))?;
        let io = |e: std::io::Error| match e.kind() {
            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => {
                TransportError::Timeout
            }
            _ => TransportError::Io(e.to_string()),
        };
        let socket = Deadline::new(&tcp, request.timeout.saturating_sub(started.elapsed()));
        // the handshake ends before the request is written: a certificate that is not pinned stops here and nothing of the request has left
        let mut stream = secure(socket, &authority, &self.pins, self.pinning)?;
        let payload = request.payload();
        let head = request_head(request, &authority, payload.len());
        let mut wire = head.into_bytes();
        wire.extend_from_slice(&payload);
        stream.write_all(&wire).map_err(io)?;
        stream.flush().map_err(io)?;
        let limit = request.max_answer_bytes;
        let mut raw = Vec::new();
        let mut buffer = [0u8; 16 * 1024];
        loop {
            match stream.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    raw.extend_from_slice(&buffer[..n]);
                    if raw.len() as u64 > limit {
                        return Err(TransportError::TooLarge);
                    }
                }
                // a server that closes the socket after `Connection: close` without the closing message of TLS: what was read is the answer
                // only when the answer says its own size: then a cut one is told below, else the end cannot be trusted
                Err(e)
                    if e.kind() == std::io::ErrorKind::UnexpectedEof && answer_is_framed(&raw) =>
                {
                    break
                }
                Err(e) => return Err(io(e)),
            }
        }
        parse_answer(&request.method, &raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
    use rustls::{ServerConfig, ServerConnection};
    use std::net::TcpListener;
    use std::net::TcpStream;
    use std::thread;

    /// A server with a certificate made for the test that answers every request with `{"ok":true}`; it says how many requests reached it.
    fn server(connections: usize) -> (u16, String, Arc<Mutex<usize>>) {
        let made = rcgen::generate_simple_self_signed(vec!["localhost".to_string()]).unwrap();
        let der = made.cert.der().clone();
        let key = PrivateKeyDer::from(PrivatePkcs8KeyDer::from(made.key_pair.serialize_der()));
        let print = fingerprint(der.as_ref());
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = Arc::new(
            ServerConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(vec![der], key)
                .unwrap(),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let served = Arc::new(Mutex::new(0usize));
        let count = served.clone();
        thread::spawn(move || {
            for _ in 0..connections {
                let Ok((mut socket, _)) = listener.accept() else {
                    return;
                };
                let mut conn = ServerConnection::new(config.clone()).unwrap();
                if conn.complete_io(&mut socket).is_err() {
                    continue;
                }
                let mut tls = StreamOwned::new(conn, socket);
                let mut got = Vec::new();
                let mut buf = [0u8; 4096];
                while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                    match tls.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => got.extend_from_slice(&buf[..n]),
                    }
                }
                if !got.is_empty() {
                    *count.lock().unwrap() += 1;
                }
                let body = "{\"ok\":true}";
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = tls.write_all(reply.as_bytes());
                let _ = tls.flush();
                tls.conn.send_close_notify();
                let _ = tls.conn.complete_io(&mut tls.sock);
            }
        });
        (port, print, served)
    }

    fn request() -> Request {
        Request {
            method: "GET".into(),
            path: "/api/v1/health".into(),
            bearer: Some("a-token".into()),
            body: None,
            body_bytes: None,
            headers: Vec::new(),
            single_try: false,
            timeout: Duration::from_secs(5),
            max_answer_bytes: 1024 * 1024,
        }
    }

    #[test]
    fn the_pinned_certificate_is_taken_and_the_answer_comes_over_tls() {
        let (port, print, served) = server(1);
        let t = TlsTransport::new(format!("https://127.0.0.1:{port}"), vec![print]);
        let reply = t.send_full(&request()).unwrap();
        assert_eq!(reply.status, 200);
        assert!(reply.text().contains("\"ok\":true"));
        assert_eq!(*served.lock().unwrap(), 1);
    }

    #[test]
    fn another_certificate_is_refused_before_the_request_and_its_fingerprint_is_told() {
        let (port, print, served) = server(1);
        let other = "a".repeat(64);
        let t = TlsTransport::new(format!("https://127.0.0.1:{port}"), vec![other]);
        let e = t.send_full(&request()).unwrap_err();
        let text = e.to_string();
        assert!(matches!(e, TransportError::Connect(_)), "{text}");
        assert!(text.contains(&print), "{text}");
        assert_eq!(*served.lock().unwrap(), 0);
    }

    /// The pairing code of the key of the certificate that the server of the test shows.
    fn code_of(port: u16) -> String {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let shown = Arc::new(Mutex::new(None));
        let verifier = Arc::new(PinVerifier {
            pins: Vec::new(),
            pinning: false,
            authority: String::new(),
            shown,
            algorithms: provider.signature_verification_algorithms,
        });
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(verifier)
            .with_no_client_auth();
        let name = server_name("127.0.0.1").unwrap();
        let mut conn = ClientConnection::new(Arc::new(config), name).unwrap();
        let mut socket = TcpStream::connect(("127.0.0.1", port)).unwrap();
        while conn.is_handshaking() {
            conn.complete_io(&mut socket).unwrap();
        }
        let leaf = conn.peer_certificates().unwrap()[0].clone();
        format!("{PAIRING_PREFIX}{}", key_pin(leaf.as_ref()).unwrap())
    }

    #[test]
    fn the_key_pin_is_the_sha_256_of_the_public_key_of_the_certificate() {
        let made = rcgen::generate_simple_self_signed(vec!["localhost".to_string()]).unwrap();
        let spki = made.key_pair.public_key_der();
        let wanted = base64(ring::digest::digest(&ring::digest::SHA256, &spki).as_ref());
        assert_eq!(key_pin(made.cert.der().as_ref()), Some(wanted));
        assert_eq!(key_pin(b"not a certificate"), None);
        for (input, output) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(input.as_bytes()), output);
        }
    }

    #[test]
    fn a_pairing_code_in_the_settings_takes_the_certificate_with_that_key_and_no_other() {
        let (port, _print, served) = server(5);
        let code = code_of(port);
        let key = &code[PAIRING_PREFIX.len()..];
        let mut s = crate::Settings::default();
        s.set("server_address", &format!("https://127.0.0.1:{port}"))
            .unwrap();
        for good in [code.clone(), format!("EH3D-PIN:127.0.0.1:{key}")] {
            s.set("server_tls_pin", &good).unwrap();
            let reply = crate::transport_for(&s).send(&request()).unwrap();
            assert_eq!(reply.status, 200, "{good}");
        }
        assert_eq!(*served.lock().unwrap(), 2);
        let other_key = format!("{PAIRING_PREFIX}{}=", "A".repeat(43));
        for bad in [other_key, format!("{PAIRING_PREFIX}other.lan:{key}")] {
            s.set("server_tls_pin", &bad).unwrap();
            let e = crate::transport_for(&s).send(&request()).unwrap_err();
            assert!(e.to_string().contains("not a pinned one"), "{e}");
        }
        assert_eq!(*served.lock().unwrap(), 2);
        for wrong in ["eh3d-pin:", "eh3d-pin:abc", "eh3d-pin::AAAA"] {
            assert!(s.set("server_tls_pin", wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn with_no_pin_and_the_pinning_on_nothing_is_sent() {
        let t = TlsTransport::new("https://127.0.0.1:9", Vec::new());
        let e = t.send_full(&request()).unwrap_err();
        assert!(e.to_string().contains("server_tls_pin"), "{e}");
    }

    #[test]
    fn with_the_pinning_off_any_certificate_is_taken() {
        let (port, _print, served) = server(1);
        let t =
            TlsTransport::new(format!("https://127.0.0.1:{port}"), Vec::new()).with_pinning(false);
        assert_eq!(t.send_full(&request()).unwrap().status, 200);
        assert_eq!(*served.lock().unwrap(), 1);
    }

    #[test]
    fn the_settings_choose_tls_for_an_https_address_with_their_pins() {
        let (port, print, served) = server(1);
        let mut s = crate::Settings::default();
        s.set("server_address", &format!("HTTPS://127.0.0.1:{port}"))
            .unwrap();
        let refused = crate::transport_for(&s).send(&request()).unwrap_err();
        assert!(refused.to_string().contains("server_tls_pin"), "{refused}");
        s.set("server_tls_pin", &print).unwrap();
        assert_eq!(
            crate::transport_for(&s).send(&request()).unwrap().status,
            200
        );
        assert_eq!(*served.lock().unwrap(), 1);
    }

    #[test]
    fn the_port_is_443_when_the_address_gives_none() {
        assert_eq!(
            TlsTransport::new("https://server.lan", vec![]).authority(),
            "server.lan:443"
        );
        assert_eq!(
            TlsTransport::new("https://server.lan:8443/", vec![]).authority(),
            "server.lan:8443"
        );
        assert_eq!(
            TlsTransport::new("https://[fd00::1]", vec![]).authority(),
            "[fd00::1]:443"
        );
        assert_eq!(host_of("[fd00::1]:443"), "fd00::1");
        assert_eq!(host_of("server.lan:443"), "server.lan");
    }
}
