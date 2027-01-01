// =============================================================================
// EH3D-COMMON - crates/serverclient/tests/other_server.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! A token belongs to one server: it is never sent to another one.

use eh3d_serverclient::keychain::{account_of, service_of, ACCOUNT};
use eh3d_serverclient::sim::SimServer;
use eh3d_serverclient::transport::server_origin;
use eh3d_serverclient::{
    load_token, store_token, Client, FileStore, MemoryStore, MemoryVault, Place, Secret, Settings,
    TokenStore, Vault,
};
use std::sync::Arc;

const A: &str = "192.0.2.1:18200";
const B: &str = "192.0.2.2:18200";

/// One store for two runs of a program.
#[derive(Clone, Default)]
struct Shared(Arc<MemoryStore>);

impl TokenStore for Shared {
    fn load(&self, server: &str) -> Option<Secret> {
        self.0.load(server)
    }
    fn save(&self, server: &str, token: &Secret) -> Result<(), String> {
        self.0.save(server, token)
    }
    fn clear(&self, server: &str) {
        self.0.clear(server);
    }
}

fn client(sim: &SimServer, address: &str, store: &Shared) -> Client {
    let mut s = Settings::default();
    s.set("server_address", address).unwrap();
    Client::new(s, Box::new(sim.clone())).with_store(Box::new(store.clone()))
}

#[test]
fn a_login_made_at_one_server_is_not_sent_to_another() {
    let sim = SimServer::new();
    let store = Shared::default();
    client(&sim, A, &store)
        .login("admin", "secret-password", "studio")
        .unwrap();
    let mut other = client(&sim, B, &store);
    assert!(!other.has_token());
    let before = sim.request_count();
    assert!(other.get("/api/v1/echo").is_err());
    assert_eq!(sim.request_count(), before, "nothing was sent");
    // the same server written another way is the same server
    assert!(client(&sim, &format!("http://{A}/"), &store).has_token());
    assert!(!client(&sim, &format!("https://{A}"), &store).has_token());
}

#[test]
fn the_keychain_gives_the_token_of_the_server_asked_for_only() {
    let v = MemoryVault::default();
    let moved = load_token(Some(&v), "app", A, "tok-a", true);
    assert_eq!((moved.place, moved.migrated), (Place::Keychain, true));
    let other = load_token(Some(&v), "app", B, "", true);
    assert_eq!(
        (other.place, other.token.is_empty()),
        (Place::Nowhere, true)
    );
    assert_eq!(
        load_token(Some(&v), "app", A, "", true).token.expose(),
        "tok-a"
    );
    assert_eq!(
        store_token(Some(&v), "app", B, "tok-b", true),
        Ok(Place::Keychain)
    );
    assert_eq!(
        store_token(Some(&v), "app", B, "", true),
        Ok(Place::Nowhere)
    );
    assert_eq!(
        load_token(Some(&v), "app", A, "", true).token.expose(),
        "tok-a"
    );
    // with no server there is nothing to keep it under
    assert_eq!(store_token(Some(&v), "app", "", "t", true), Ok(Place::File));
}

#[test]
fn a_token_kept_without_its_server_is_discarded_and_said() {
    let v = MemoryVault::default();
    v.set(&service_of("app"), ACCOUNT, "old-token").unwrap();
    let loaded = load_token(Some(&v), "app", A, "", true);
    assert!(loaded.token.is_empty());
    assert!(loaded.warning.is_some_and(|w| w.contains("log in again")));
    assert_eq!(v.get(&service_of("app"), ACCOUNT), Ok(None));
    let origin = server_origin(A).unwrap();
    assert_eq!(v.get(&service_of("app"), &account_of(&origin)), Ok(None));
}

#[test]
fn a_token_file_gives_the_token_to_its_server_only() {
    let dir = std::env::temp_dir().join(format!("eh3d-token-of-server-{}", std::process::id()));
    let path = dir.join("token");
    let store = FileStore::new(&path);
    store.save("http://a:1", &Secret::new("tok")).unwrap();
    assert!(store.load("http://b:1").is_none());
    assert_eq!(store.load("http://a:1").unwrap().expose(), "tok");
    // the file of one line written before the server was kept
    std::fs::write(&path, "tok-old\n").unwrap();
    assert!(store.load("http://a:1").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn one_server_has_one_spelling() {
    for (address, origin) in [
        ("Host.local:18200", "http://host.local:18200"),
        ("http://host.local.:18200/", "http://host.local:18200"),
        ("https://host", "https://host:443"),
        ("HTTPS://[0:0::1]:8443", "https://[::1]:8443"),
    ] {
        assert_eq!(server_origin(address).as_deref(), Some(origin), "{address}");
    }
    for bad in [
        "",
        "host",
        "host:0",
        "host:99999",
        "a b:1",
        "ftp://h:1",
        "::1:1",
        ":1",
    ] {
        assert_eq!(server_origin(bad), None, "{bad:?}");
    }
}
