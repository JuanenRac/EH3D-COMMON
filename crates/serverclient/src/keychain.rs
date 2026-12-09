// =============================================================================
// EH3D-COMMON - crates/serverclient/src/keychain.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The token of the server kept in the keychain of the system instead of the settings file: the Credential Manager of Windows, the keychain of
//! macOS (the `security` tool of the system) or the Secret Service of Linux (the `secret-tool` program of libsecret). No library is added: Windows
//! is called directly, macOS and Linux through the tools the system already has.
//!
//! [`load_token`] is what a program calls when it reads its settings: a token still written in the file is moved into the keychain (the program then
//! writes its file again without it), a token already in the keychain is read from there, and with no keychain (or with the switch
//! [`KEYCHAIN_KEY`] off) the token stays in the file, which [`restrict_file`] makes readable only by its owner, with a warning. [`store_token`] keeps
//! a new token the person typed.

use crate::secret::Secret;
use std::path::Path;

/// The key of the settings file that turns the keychain off (`server_token_keychain = off`); on by default.
pub const KEYCHAIN_KEY: &str = "server_token_keychain";
/// The name of the entry in the keychain: one per program (`EH3D eh3d-phoenix-cnc`), the account is always this.
pub const ACCOUNT: &str = "server_token";

/// A keychain: where a secret text is kept under a service and an account.
pub trait Vault {
    /// Its name, for the messages (`Windows Credential Manager`...).
    fn name(&self) -> &'static str;
    /// The secret kept, if there is one.
    fn get(&self, service: &str, account: &str) -> Result<Option<String>, String>;
    /// Keeps the secret, replacing the one there was.
    fn set(&self, service: &str, account: &str, secret: &str) -> Result<(), String>;
    /// Forgets the secret (nothing to forget is not an error).
    fn remove(&self, service: &str, account: &str) -> Result<(), String>;
}

/// The name of the service of a program in the keychain.
pub fn service_of(app: &str) -> String {
    format!("EH3D {app}")
}

/// Where the token is kept now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// In the keychain of the system.
    Keychain,
    /// In the settings file (no keychain, the switch off, or the keychain refused it).
    File,
    /// Nowhere: there is no token.
    Nowhere,
}

/// What [`load_token`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    pub token: Secret,
    pub place: Place,
    /// The token was in the file and is now in the keychain: the program must write its file again without it.
    pub migrated: bool,
    /// What to tell the person (the token stays in the file), in English; `None` when all is well.
    pub warning: Option<String>,
}

/// The keychain of this system, or `None` where there is none (a Linux without `secret-tool`).
pub fn system_vault() -> Option<Box<dyn Vault>> {
    #[cfg(windows)]
    {
        Some(Box::new(windows::CredentialManager))
    }
    #[cfg(target_os = "macos")]
    {
        Some(Box::new(tools::MacKeychain))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        tools::SecretTool::find().map(|v| Box::new(v) as Box<dyn Vault>)
    }
    #[cfg(not(any(windows, unix)))]
    {
        None
    }
}

const NO_KEYCHAIN: &str = "there is no keychain on this computer: the token of the server stays in the settings file, which only you can read";

/// Reads the token at the start: `file_token` is the value of `server_token` in the settings file. See the module for what happens.
pub fn load_token(
    vault: Option<&dyn Vault>,
    app: &str,
    file_token: &str,
    use_keychain: bool,
) -> Loaded {
    let file_token = file_token.trim();
    let in_file = |warning: Option<String>| Loaded {
        token: Secret::new(file_token),
        place: if file_token.is_empty() {
            Place::Nowhere
        } else {
            Place::File
        },
        migrated: false,
        warning: if file_token.is_empty() { None } else { warning },
    };
    if !use_keychain {
        return in_file(None);
    }
    let Some(vault) = vault else {
        return in_file(Some(NO_KEYCHAIN.to_string()));
    };
    let service = service_of(app);
    if !file_token.is_empty() {
        return match vault.set(&service, ACCOUNT, file_token) {
            Ok(()) => Loaded {
                token: Secret::new(file_token),
                place: Place::Keychain,
                migrated: true,
                warning: None,
            },
            Err(e) => in_file(Some(format!(
                "the {} refused the token ({e}): it stays in the settings file, which only you can read",
                vault.name()
            ))),
        };
    }
    match vault.get(&service, ACCOUNT) {
        Ok(Some(t)) if !t.trim().is_empty() => Loaded {
            token: Secret::new(t.trim()),
            place: Place::Keychain,
            migrated: false,
            warning: None,
        },
        Ok(_) => in_file(None),
        Err(e) => Loaded {
            token: Secret::new(""),
            place: Place::Nowhere,
            migrated: false,
            warning: Some(format!("the {} could not be read: {e}", vault.name())),
        },
    }
}

/// Keeps a token the person typed (empty: forgets it). Gives where it went: the keychain, or the file when there is none or the switch is off (the
/// program then writes it in its file, which [`restrict_file`] closes).
pub fn store_token(
    vault: Option<&dyn Vault>,
    app: &str,
    token: &str,
    use_keychain: bool,
) -> Result<Place, String> {
    let token = token.trim();
    match (use_keychain, vault) {
        (true, Some(v)) => {
            let service = service_of(app);
            if token.is_empty() {
                v.remove(&service, ACCOUNT)?;
                Ok(Place::Nowhere)
            } else {
                v.set(&service, ACCOUNT, token)?;
                Ok(Place::Keychain)
            }
        }
        _ if token.is_empty() => Ok(Place::Nowhere),
        _ => Ok(Place::File),
    }
}

/// Makes the settings file readable and writable only by its owner (0600) where the system has those rights; on Windows the file lives in the
/// profile of the person, which other users cannot read, and nothing is changed.
pub fn restrict_file(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Ok(())
    }
}

/// A keychain in memory, for the tests of the programs.
#[derive(Default)]
pub struct MemoryVault {
    entries: std::sync::Mutex<std::collections::BTreeMap<(String, String), String>>,
    /// Every `set` fails (a keychain that is locked).
    pub refuse: bool,
}

impl Vault for MemoryVault {
    fn name(&self) -> &'static str {
        "keychain in memory"
    }

    fn get(&self, service: &str, account: &str) -> Result<Option<String>, String> {
        let g = self.entries.lock().map_err(|_| "broken".to_string())?;
        Ok(g.get(&(service.to_string(), account.to_string())).cloned())
    }

    fn set(&self, service: &str, account: &str, secret: &str) -> Result<(), String> {
        if self.refuse {
            return Err("locked".into());
        }
        let mut g = self.entries.lock().map_err(|_| "broken".to_string())?;
        g.insert(
            (service.to_string(), account.to_string()),
            secret.to_string(),
        );
        Ok(())
    }

    fn remove(&self, service: &str, account: &str) -> Result<(), String> {
        let mut g = self.entries.lock().map_err(|_| "broken".to_string())?;
        g.remove(&(service.to_string(), account.to_string()));
        Ok(())
    }
}

#[cfg(windows)]
mod windows {
    //! The Credential Manager of Windows, generic credentials of this user (`CredWriteW`, `CredReadW`, `CredDeleteW`).
    use super::Vault;
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_NOT_FOUND};
    use windows_sys::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };

    pub struct CredentialManager;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn target(service: &str, account: &str) -> Vec<u16> {
        wide(&format!("{service}/{account}"))
    }

    impl Vault for CredentialManager {
        fn name(&self) -> &'static str {
            "Windows Credential Manager"
        }

        fn get(&self, service: &str, account: &str) -> Result<Option<String>, String> {
            let name = target(service, account);
            let mut found: *mut CREDENTIALW = std::ptr::null_mut();
            // SAFETY: the name ends with a zero; on success the system gives a block that is read and then freed with CredFree.
            let ok = unsafe { CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) };
            if ok == 0 {
                // SAFETY: reads the error of this thread.
                let error = unsafe { GetLastError() };
                return if error == ERROR_NOT_FOUND {
                    Ok(None)
                } else {
                    Err(format!("error {error}"))
                };
            }
            // SAFETY: `found` points to a credential the system filled; its blob has `CredentialBlobSize` bytes.
            let text = unsafe {
                let c = &*found;
                let bytes =
                    std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize)
                        .to_vec();
                CredFree(found as *const core::ffi::c_void);
                String::from_utf8(bytes)
            };
            text.map(Some)
                .map_err(|_| "the kept token is not text".to_string())
        }

        fn set(&self, service: &str, account: &str, secret: &str) -> Result<(), String> {
            let mut name = target(service, account);
            let mut user = wide(account);
            let mut blob = secret.as_bytes().to_vec();
            let credential = CREDENTIALW {
                Type: CRED_TYPE_GENERIC,
                TargetName: name.as_mut_ptr(),
                CredentialBlobSize: blob.len() as u32,
                CredentialBlob: blob.as_mut_ptr(),
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                UserName: user.as_mut_ptr(),
                ..Default::default()
            };
            // SAFETY: every pointer of the credential points to a buffer that lives until the call returns.
            let ok = unsafe { CredWriteW(&credential, 0) };
            blob.iter_mut().for_each(|b| *b = 0);
            if ok == 0 {
                // SAFETY: reads the error of this thread.
                Err(format!("error {}", unsafe { GetLastError() }))
            } else {
                Ok(())
            }
        }

        fn remove(&self, service: &str, account: &str) -> Result<(), String> {
            let name = target(service, account);
            // SAFETY: the name ends with a zero.
            let ok = unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) };
            if ok == 0 {
                // SAFETY: reads the error of this thread.
                let error = unsafe { GetLastError() };
                if error != ERROR_NOT_FOUND {
                    return Err(format!("error {error}"));
                }
            }
            Ok(())
        }
    }
}

#[cfg(unix)]
#[allow(dead_code)]
mod tools {
    //! The keychain through the tools of the system: `security` on macOS and `secret-tool` (libsecret) on Linux. The secret goes through the
    //! standard input of `secret-tool`; `security` takes it as an argument (the tool has no other way that is not a prompt), so it is visible for a
    //! moment to the processes of the same user.
    use super::Vault;
    use std::io::Write;
    use std::process::{Command, Stdio};

    fn run(cmd: &mut Command, input: Option<&str>) -> Result<(bool, String), String> {
        cmd.stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
            stdin
                .write_all(text.as_bytes())
                .map_err(|e| e.to_string())?;
        }
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        Ok((
            out.status.success(),
            String::from_utf8_lossy(&out.stdout)
                .trim_end_matches('\n')
                .to_string(),
        ))
    }

    pub struct MacKeychain;

    impl Vault for MacKeychain {
        fn name(&self) -> &'static str {
            "macOS keychain"
        }

        fn get(&self, service: &str, account: &str) -> Result<Option<String>, String> {
            let (ok, out) = run(
                Command::new("/usr/bin/security").args([
                    "find-generic-password",
                    "-s",
                    service,
                    "-a",
                    account,
                    "-w",
                ]),
                None,
            )?;
            Ok(ok.then_some(out))
        }

        fn set(&self, service: &str, account: &str, secret: &str) -> Result<(), String> {
            let (ok, _) = run(
                Command::new("/usr/bin/security").args([
                    "add-generic-password",
                    "-U",
                    "-s",
                    service,
                    "-a",
                    account,
                    "-w",
                    secret,
                ]),
                None,
            )?;
            ok.then_some(())
                .ok_or_else(|| "the keychain refused it".to_string())
        }

        fn remove(&self, service: &str, account: &str) -> Result<(), String> {
            run(
                Command::new("/usr/bin/security").args([
                    "delete-generic-password",
                    "-s",
                    service,
                    "-a",
                    account,
                ]),
                None,
            )?;
            Ok(())
        }
    }

    pub struct SecretTool;

    impl SecretTool {
        /// The Secret Service through `secret-tool`, when the program is there.
        pub fn find() -> Option<SecretTool> {
            Command::new("secret-tool")
                .arg("--version")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .ok()
                .map(|_| SecretTool)
        }
    }

    impl Vault for SecretTool {
        fn name(&self) -> &'static str {
            "Secret Service"
        }

        fn get(&self, service: &str, account: &str) -> Result<Option<String>, String> {
            let (ok, out) = run(
                Command::new("secret-tool")
                    .args(["lookup", "service", service, "account", account]),
                None,
            )?;
            Ok((ok && !out.is_empty()).then_some(out))
        }

        fn set(&self, service: &str, account: &str, secret: &str) -> Result<(), String> {
            let label = format!("{service} ({account})");
            let (ok, _) = run(
                Command::new("secret-tool").args([
                    "store", "--label", &label, "service", service, "account", account,
                ]),
                Some(secret),
            )?;
            ok.then_some(())
                .ok_or_else(|| "the Secret Service refused it".to_string())
        }

        fn remove(&self, service: &str, account: &str) -> Result<(), String> {
            run(
                Command::new("secret-tool").args(["clear", "service", service, "account", account]),
                None,
            )?;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_in_the_file_moves_to_the_keychain_and_is_read_from_there_next_time() {
        let v = MemoryVault::default();
        let first = load_token(Some(&v), "app-x", " tok-123 ", true);
        assert_eq!((first.place, first.migrated), (Place::Keychain, true));
        assert_eq!(first.token.expose(), "tok-123");
        assert!(first.warning.is_none());
        // the program wrote its file again without the token
        let next = load_token(Some(&v), "app-x", "", true);
        assert_eq!((next.place, next.migrated), (Place::Keychain, false));
        assert_eq!(next.token.expose(), "tok-123");
        // another program has its own entry
        assert_eq!(
            load_token(Some(&v), "app-y", "", true).place,
            Place::Nowhere
        );
    }

    #[test]
    fn without_a_keychain_or_with_the_switch_off_the_token_stays_in_the_file() {
        let none = load_token(None, "app", "tok", true);
        assert_eq!((none.place, none.migrated), (Place::File, false));
        assert!(none
            .warning
            .as_deref()
            .is_some_and(|w| w.contains("only you can read")));
        let v = MemoryVault::default();
        let off = load_token(Some(&v), "app", "tok", false);
        assert_eq!(off.place, Place::File);
        assert!(off.warning.is_none());
        assert_eq!(v.get(&service_of("app"), ACCOUNT).unwrap(), None);
        // a locked keychain leaves it in the file with a warning
        let locked = MemoryVault {
            refuse: true,
            ..MemoryVault::default()
        };
        let l = load_token(Some(&locked), "app", "tok", true);
        assert_eq!((l.place, l.migrated), (Place::File, false));
        assert!(l.warning.is_some());
        // no token anywhere
        assert_eq!(load_token(None, "app", "", true).place, Place::Nowhere);
    }

    #[test]
    fn a_new_token_is_kept_in_the_keychain_and_an_empty_one_forgets_it() {
        let v = MemoryVault::default();
        assert_eq!(
            store_token(Some(&v), "app", "new", true),
            Ok(Place::Keychain)
        );
        assert_eq!(
            v.get(&service_of("app"), ACCOUNT).unwrap().as_deref(),
            Some("new")
        );
        assert_eq!(store_token(Some(&v), "app", "", true), Ok(Place::Nowhere));
        assert_eq!(v.get(&service_of("app"), ACCOUNT).unwrap(), None);
        assert_eq!(store_token(None, "app", "t", true), Ok(Place::File));
        assert_eq!(store_token(Some(&v), "app", "t", false), Ok(Place::File));
    }

    #[test]
    fn the_settings_file_is_closed_to_others() {
        let dir = std::env::temp_dir().join(format!("eh3d-keychain-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("s.cfg");
        std::fs::write(&file, "server_token = t\n").unwrap();
        assert!(restrict_file(&file).is_ok());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
