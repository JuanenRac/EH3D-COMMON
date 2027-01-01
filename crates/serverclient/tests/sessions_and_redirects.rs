// =============================================================================
// EH3D-COMMON - crates/serverclient/tests/sessions_and_redirects.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! A redirect is not a success, a login kept from another run is renewed, and a token that cannot be removed is told.

use eh3d_serverclient::sim::{Fault, SimServer};
use eh3d_serverclient::{Client, ClientError, Secret, Settings, TokenStore};
use std::sync::{Arc, Mutex};

fn client(sim: &SimServer) -> Client {
    let mut s = Settings::default();
    s.set("server_address", "127.0.0.1:18200").unwrap();
    Client::new(s, Box::new(sim.clone()))
        .with_sleeper(Box::new(sim.sleeper()))
        .with_clock(Box::new(sim.clock()))
}

#[derive(Clone, Default)]
struct Kept(Arc<Mutex<Option<String>>>);

impl TokenStore for Kept {
    fn load(&self, _: &str) -> Option<Secret> {
        self.0.lock().unwrap().clone().map(Secret::new)
    }
    fn save(&self, _: &str, token: &Secret) -> Result<(), String> {
        *self.0.lock().unwrap() = Some(token.expose().to_string());
        Ok(())
    }
    fn clear(&self, _: &str) {
        *self.0.lock().unwrap() = None;
    }
}

#[test]
fn a_redirect_of_an_order_is_an_error() {
    for status in [301, 302, 307, 308] {
        let sim = SimServer::new();
        let mut c = client(&sim);
        c.login("admin", "secret-password", "studio").unwrap();
        sim.script(vec![Fault::Status(status, "moved")]);
        let e = c.post("/api/v1/echo", None).unwrap_err();
        assert!(
            matches!(e, ClientError::Server { status: s, .. } if s == status),
            "{status}: {e:?}"
        );
        assert!(c.has_token());
    }
}

#[test]
fn a_login_of_another_run_is_renewed_before_it_runs_out() {
    let sim = SimServer::new();
    let kept = Kept::default();
    let mut first = client(&sim).with_store(Box::new(kept.clone()));
    first.login("admin", "secret-password", "studio").unwrap();
    // another run of the program, most of an hour later
    sim.advance(3000);
    let mut next = client(&sim).with_store(Box::new(kept.clone()));
    assert_eq!(next.get("/api/v1/echo").unwrap().status, 200);
    // the first login ran out 3600 seconds after it was made: only a renewed one still works here
    sim.advance(3000);
    assert_eq!(next.get("/api/v1/echo").unwrap().status, 200);
}

struct Stuck;

impl TokenStore for Stuck {
    fn load(&self, _: &str) -> Option<Secret> {
        None
    }
    fn save(&self, _: &str, _: &Secret) -> Result<(), String> {
        Ok(())
    }
    fn clear(&self, _: &str) {}
    fn try_clear(&self, _: &str) -> Result<(), String> {
        Err("token file: locked".to_string())
    }
}

#[test]
fn a_token_that_cannot_be_removed_at_logout_is_told() {
    let sim = SimServer::new();
    let mut c = client(&sim).with_store(Box::new(Stuck));
    c.login("admin", "secret-password", "studio").unwrap();
    assert_eq!(c.store_warning(), None);
    c.logout().unwrap();
    assert_eq!(c.store_warning(), Some("token file: locked"));
}
