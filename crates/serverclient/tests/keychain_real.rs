// =============================================================================
// EH3D-COMMON - crates/serverclient/tests/keychain_real.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The keychain of the system itself (Windows Credential Manager, macOS keychain, Secret Service), not the one in memory.
//!
//! These tests touch the real keychain of the user who runs them, so they do nothing unless `EH3D_REAL_KEYCHAIN=1` is set (the workflows do not
//! set it). They use one entry of their own whose service name is unmistakable and unique for each run, with a made-up token, and they delete it
//! when they end, even when an assertion fails. The token of a real program is never read or written. Only the Windows Credential Manager has
//! been run this way; on macOS and Linux the tests are written the same way and have not been run.

use eh3d_serverclient::{load_token, store_token, system_vault, Place, Vault, KEYCHAIN_ENV};

const SWITCH: &str = "EH3D_REAL_KEYCHAIN";
/// The made-up server of the test.
const SERVER: &str = "192.0.2.1:18200";

/// The made-up program name of this run: `eh3d-keychain-test-<process>-<time>`, so a leftover of a killed run is recognised and never matches a real program.
fn test_app(tag: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("eh3d-keychain-test-{tag}-{}-{nanos}", std::process::id())
}

/// Deletes the entry of the test when the test ends, whatever happened.
struct Cleanup {
    vault: Box<dyn Vault>,
    service: String,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        let kept = eh3d_serverclient::keychain::account_of("http://192.0.2.1:18200");
        for account in [eh3d_serverclient::keychain::ACCOUNT, kept.as_str()] {
            let _ = self.vault.remove(&self.service, account);
        }
    }
}

/// The keychain of the system and the guard that removes the test entry, or `None` (and a line saying why) when the test must not run.
fn real_vault(app: &str) -> Option<Cleanup> {
    if std::env::var(SWITCH).map(|v| v != "1").unwrap_or(true) {
        println!("SKIPPED: {SWITCH} is not 1 (this test uses the keychain of the system)");
        return None;
    }
    if std::env::var(KEYCHAIN_ENV).is_ok_and(|v| v.trim().eq_ignore_ascii_case("off")) {
        println!("SKIPPED: {KEYCHAIN_ENV} is off");
        return None;
    }
    let Some(vault) = system_vault() else {
        println!("SKIPPED: this computer has no keychain");
        return None;
    };
    Some(Cleanup {
        vault,
        service: eh3d_serverclient::keychain::service_of(app),
    })
}

#[test]
fn a_secret_is_kept_replaced_read_and_forgotten_in_the_system_keychain() {
    let app = test_app("cycle");
    let Some(guard) = real_vault(&app) else {
        return;
    };
    let (v, service) = (&guard.vault, guard.service.as_str());
    let account = eh3d_serverclient::keychain::ACCOUNT;
    assert_eq!(
        v.get(service, account),
        Ok(None),
        "the entry must not exist yet"
    );
    v.set(service, account, "test-token-one").expect("set");
    assert_eq!(v.get(service, account), Ok(Some("test-token-one".into())));
    v.set(service, account, "test-token-two-ü€")
        .expect("replace");
    assert_eq!(
        v.get(service, account),
        Ok(Some("test-token-two-ü€".into())),
        "a replaced secret is the new one, with non-ASCII text intact"
    );
    v.remove(service, account).expect("remove");
    assert_eq!(v.get(service, account), Ok(None));
    v.remove(service, account)
        .expect("forgetting what is not there is not an error");
}

#[test]
fn the_token_moves_from_the_file_to_the_system_keychain_and_is_read_back_without_the_file() {
    let app = test_app("migrate");
    let Some(guard) = real_vault(&app) else {
        return;
    };
    let vault: &dyn Vault = guard.vault.as_ref();
    // the first start with a token in the settings file: it moves to the keychain
    let first = load_token(Some(vault), &app, SERVER, "  test-file-token  ", true);
    assert_eq!(first.place, Place::Keychain);
    assert!(
        first.migrated,
        "the program must write its file again without the token"
    );
    assert_eq!(first.warning, None);
    assert_eq!(first.token.expose(), "test-file-token");
    // the next start: the file has no token any more, the keychain gives it back
    let second = load_token(Some(vault), &app, SERVER, "", true);
    assert_eq!(second.place, Place::Keychain);
    assert!(!second.migrated);
    assert_eq!(second.token.expose(), "test-file-token");
    // with the switch off the keychain is not asked and the file wins
    let off = load_token(Some(vault), &app, SERVER, "", false);
    assert_eq!(off.place, Place::Nowhere);
    // the person types a new token, then an empty one to forget it
    assert_eq!(
        store_token(Some(vault), &app, SERVER, "test-typed-token", true),
        Ok(Place::Keychain)
    );
    assert_eq!(
        load_token(Some(vault), &app, SERVER, "", true)
            .token
            .expose(),
        "test-typed-token"
    );
    assert_eq!(
        store_token(Some(vault), &app, SERVER, "", true),
        Ok(Place::Nowhere)
    );
    let gone = load_token(Some(vault), &app, SERVER, "", true);
    assert_eq!(gone.place, Place::Nowhere);
    assert!(gone.token.is_empty());
}

#[test]
fn a_keychain_that_refuses_leaves_the_token_in_the_file() {
    // a secret larger than the system keychain takes (the Credential Manager of Windows takes at most 2560 bytes): the token must stay in the file
    let app = test_app("refuse");
    let Some(guard) = real_vault(&app) else {
        return;
    };
    let vault: &dyn Vault = guard.vault.as_ref();
    let long = "x".repeat(8192);
    let loaded = load_token(Some(vault), &app, SERVER, &long, true);
    // either the system took it (a large secret is allowed) or it refused it and the token stayed in the file with a warning: never lost
    match loaded.place {
        Place::Keychain => assert_eq!(loaded.token.expose(), long),
        Place::File => assert!(loaded.warning.is_some()),
        Place::Nowhere => panic!("a token the person had must never be lost"),
    }
}
