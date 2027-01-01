// =============================================================================
// EH3D-COMMON - crates/serverclient/tests/transport_limits.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! What a try of a request may not do: take a cut answer for a whole one, hold the program for ever, miss a server behind `localhost`, leave a
//! settings file half written, or send a stop after the renewal of the login.

use eh3d_serverclient::sim::SimServer;
use eh3d_serverclient::transport::parse_response_full;
use eh3d_serverclient::{write_private, Client, ClientError, Settings, TransportError};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::{Duration, Instant};

fn settings(address: &str) -> Settings {
    let mut s = Settings::default();
    s.set("server_address", address).unwrap();
    s.set("server_retries", "0").unwrap();
    s
}

#[test]
fn an_answer_shorter_than_its_content_length_is_an_error() {
    let cut = parse_response_full(b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\nabc");
    assert!(matches!(cut, Err(TransportError::Io(_))), "{cut:?}");
    let whole = parse_response_full(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabc").unwrap();
    assert_eq!(whole.body, b"abc");
    let two = parse_response_full(
        b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nContent-Length: 4\r\n\r\nabcd",
    );
    assert!(two.is_err(), "{two:?}");
    // an answer with no body keeps the size of the thing it speaks of
    let same = parse_response_full(b"HTTP/1.1 304 Not Modified\r\nContent-Length: 9\r\n\r\n");
    assert!(same.is_ok(), "{same:?}");
}

/// Answers one connection on 127.0.0.1 with `answer`, one piece every `every`.
fn server(answer: Vec<Vec<u8>>, every: Duration) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let mut buffer = [0u8; 2048];
        let _ = stream.read(&mut buffer);
        for piece in answer {
            thread::sleep(every);
            if stream.write_all(&piece).is_err() {
                return;
            }
        }
    });
    port
}

const HEALTH: &str = "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{\"status\":\"ok\"}";

#[test]
fn localhost_finds_a_server_that_listens_on_127_0_0_1_only() {
    let port = server(vec![HEALTH.as_bytes().to_vec()], Duration::ZERO);
    let mut client = Client::connect(settings(&format!("localhost:{port}")));
    assert_eq!(client.health().unwrap().status, "ok");
}

#[test]
fn a_server_that_drips_its_answer_times_out_at_the_limit_of_the_try() {
    let drip: Vec<Vec<u8>> = HEALTH.bytes().map(|b| vec![b]).collect();
    let port = server(drip, Duration::from_millis(200));
    let mut s = settings(&format!("127.0.0.1:{port}"));
    s.set("server_timeout_s", "1").unwrap();
    let started = Instant::now();
    let answer = Client::connect(s).health();
    assert!(
        matches!(
            answer,
            Err(ClientError::Unreachable {
                error: TransportError::Timeout,
                ..
            })
        ),
        "{answer:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(6));
}

#[test]
fn a_settings_file_is_replaced_and_never_emptied_first() {
    let dir = std::env::temp_dir().join(format!("eh3d-write-private-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("s.cfg");
    let other = dir.join("kept.cfg");
    let _ = std::fs::remove_file(&other);
    std::fs::write(&file, "old = 1\n").unwrap();
    // a second name of the same file sees whether its bytes were written over or a new file took the name
    std::fs::hard_link(&file, &other).unwrap();
    write_private(&file, "new = 2\n").unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "new = 2\n");
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "old = 1\n");
    assert_eq!(
        std::fs::read_dir(&dir).unwrap().count(),
        2,
        "no temporary is left"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_stop_leaves_before_the_login_is_renewed() {
    for path in [
        "/api/v1/machines/m/stop",
        "/api/v1/stop-all",
        "/api/v1/work/machines/m/emergency-stop",
        "/api/v1/jobs/7/cancel",
        "/api/v1/jobs/7/pause",
    ] {
        let sim = SimServer::new();
        let mut client = Client::new(settings("127.0.0.1:18200"), Box::new(sim.clone()))
            .with_sleeper(Box::new(sim.sleeper()))
            .with_clock(Box::new(sim.clock()));
        client.login("admin", "secret-password", "studio").unwrap();
        sim.advance(3000); // the last quarter of the login: an ordinary request renews it first
        let _ = client.post(path, None);
        assert_eq!(sim.seen()[1].path, path);
    }
}
