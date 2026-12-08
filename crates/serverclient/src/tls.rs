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
//! `server_tls_pinning = off` (a bench only) takes any certificate: the traffic is still encrypted, but whoever answers at the address is believed. With
//! the pinning on and no fingerprint written, no connection is made. A refusal says the fingerprint that was shown, so the person can compare it with
//! what the server says and pin it; the client never pins it by itself.
//!
//! TLS is `rustls` with the `ring` backend (no system library), behind the feature `tls` of this crate (on by default).

use std::io::{Read, Write};
use std::net::{IpAddr, TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{verify_tls12_signature, verify_tls13_signature, WebPkiSupportedAlgorithms};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, Error as TlsError, SignatureScheme,
};

use crate::errors::TransportError;
use crate::transport::{
    check_headers, check_request_part, parse_response_full, request_head, FullReply, Reply,
    Request, Transport,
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

struct PinVerifier {
    pins: Vec<String>,
    pinning: bool,
    shown: Arc<Mutex<Option<String>>>,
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
        let seen = fingerprint(end_entity.as_ref());
        if let Ok(mut g) = self.shown.lock() {
            *g = Some(seen.clone());
        }
        if !self.pinning || self.pins.iter().any(|p| same(p, &seen)) {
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
    /// HTTPS to `address` (`https://host[:port]`, port 443 when none is given), taking only a certificate whose fingerprint is in `pins` (64 lowercase
    /// hexadecimal digits each, see [`crate::settings::normalize_pin`]).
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
        let target = authority
            .to_socket_addrs()
            .map_err(|e| bad(format!("{authority}: {e}")))?
            .next()
            .ok_or_else(|| bad(format!("{authority}: no address")))?;
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let shown = Arc::new(Mutex::new(None));
        let verifier = Arc::new(PinVerifier {
            pins: self.pins.clone(),
            pinning: self.pinning,
            shown: shown.clone(),
            algorithms: provider.signature_verification_algorithms,
        });
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| bad(format!("TLS cannot be set up: {e}")))?
            .dangerous()
            .with_custom_certificate_verifier(verifier)
            .with_no_client_auth();
        let mut conn = ClientConnection::new(Arc::new(config), server_name(host_of(&authority))?)
            .map_err(|e| bad(format!("TLS cannot be set up: {e}")))?;
        let connect_limit = request.timeout.min(Duration::from_secs(5));
        let mut socket = TcpStream::connect_timeout(&target, connect_limit)
            .map_err(|e| bad(format!("{authority}: {e}")))?;
        let io = |e: std::io::Error| match e.kind() {
            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => {
                TransportError::Timeout
            }
            _ => TransportError::Io(e.to_string()),
        };
        socket.set_read_timeout(Some(request.timeout)).map_err(io)?;
        socket
            .set_write_timeout(Some(request.timeout))
            .map_err(io)?;
        // the handshake ends before the request is written: a certificate that is not pinned stops here and nothing of the request has left
        while conn.is_handshaking() {
            if let Err(e) = conn.complete_io(&mut socket) {
                let seen = shown.lock().ok().and_then(|g| g.clone());
                return Err(match seen {
                    Some(seen) if self.pinning && !self.pins.iter().any(|p| same(p, &seen)) => {
                        bad(format!(
                            "{authority}: the certificate of the server is not a pinned one (it shows the fingerprint {seen}); nothing was sent"
                        ))
                    }
                    _ => bad(format!("{authority}: the TLS handshake failed: {e}")),
                });
            }
        }
        let mut stream = rustls::Stream::new(&mut conn, &mut socket);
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
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof && !raw.is_empty() => break,
                Err(e) => return Err(io(e)),
            }
        }
        parse_response_full(&raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
    use rustls::{ServerConfig, ServerConnection, StreamOwned};
    use std::net::TcpListener;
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
                *count.lock().unwrap() += 1;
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
