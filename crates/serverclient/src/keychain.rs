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

/// The key of the settings file that turns the keychain off (`server_token_keychain = off`); on by default. It is one of the keys of the client
/// ([`crate::KEYS`], [`crate::Settings::server_token_keychain`]): the one switch every program of the suite reads, never a key of its own.
pub const KEYCHAIN_KEY: &str = "server_token_keychain";
/// The variable of the environment that keeps every program of the suite away from the keychain of the system when it is `off`
/// ([`program_vault`]): for a bench, a test that starts a program, or a computer whose keychain must not be touched.
pub const KEYCHAIN_ENV: &str = "EH3D_KEYCHAIN";

/// Whether the program that runs opened the keychain of the system ([`enable_system_keychain`]); a library alone, and its tests, never do.
static SYSTEM_KEYCHAIN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Called once by the `main` of a program: from then on [`program_vault`] gives the keychain of the system. A test that calls the code of a
/// program in its own process never calls it, so it never reaches the keychain of the computer that runs it.
pub fn enable_system_keychain() {
    SYSTEM_KEYCHAIN.store(true, std::sync::atomic::Ordering::SeqCst);
}
/// The key of the token in the settings file. In the keychain there is one service per program (`EH3D eh3d-phoenix-cnc`) and one account per server
/// ([`account_of`]); an account with exactly this name is what was kept before the server was part of it.
pub const ACCOUNT: &str = "server_token";

/// The account of the token of one server (`origin` is [`crate::server_origin`] of its address): a token is never given for another server.
pub fn account_of(origin: &str) -> String {
    format!("{ACCOUNT}@{origin}")
}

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

/// How long a tool of the keychain of the system may take: a password window of the system must not hang the start of a program.
#[cfg(unix)]
const TOOL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// What a lookup of a tool of the keychain came to: `code` is its exit code, `absent` the code that means there is no such entry, `out` what it
/// wrote and `complaint` what it said on its error output. A keychain that is locked or broken is an error, never "there is no token".
#[cfg(any(unix, test))]
fn lookup_result(
    code: Option<i32>,
    absent: Option<i32>,
    out: &str,
    complaint: &str,
) -> Result<Option<String>, String> {
    let complaint = complaint.trim();
    match code {
        Some(0) => Ok((!out.is_empty()).then(|| out.to_string())),
        Some(c) if Some(c) == absent => Ok(None),
        // `secret-tool` has no code of its own for "not found": it ends with 1 and says nothing
        Some(1) if absent.is_none() && complaint.is_empty() => Ok(None),
        Some(c) if complaint.is_empty() => Err(format!("error {c}")),
        _ => Err(complaint
            .lines()
            .next()
            .unwrap_or("it was stopped")
            .to_string()),
    }
}

/// Runs a program with `input` on its standard input and waits at most `limit`; then it is ended. Gives its exit code, its output and its error output.
#[cfg(any(unix, test))]
fn run_limited(
    cmd: &mut std::process::Command,
    input: Option<&str>,
    limit: std::time::Duration,
) -> Result<(Option<i32>, String, String), String> {
    use std::io::Write as _;
    use std::process::Stdio;
    cmd.stdin(if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| e.to_string())?;
    }
    let until = std::time::Instant::now() + limit;
    while child.try_wait().map_err(|e| e.to_string())?.is_none() {
        if std::time::Instant::now() >= until {
            let _ = child.kill();
            let _ = child.wait();
            return Err("it did not answer in time".to_string());
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    Ok((
        out.status.code(),
        String::from_utf8_lossy(&out.stdout)
            .trim_end_matches('\n')
            .to_string(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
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

/// Whether the variable [`KEYCHAIN_ENV`] is `off`: the keychain was turned off on purpose, so the token staying in the file is no news.
pub fn keychain_env_off() -> bool {
    std::env::var(KEYCHAIN_ENV)
        .map(|v| v.trim().eq_ignore_ascii_case("off"))
        .unwrap_or(false)
}

/// The keychain a program uses: the one of the system ([`system_vault`]) once its `main` called [`enable_system_keychain`]; none before that,
/// and none when the variable [`KEYCHAIN_ENV`] is `off`.
pub fn program_vault() -> Option<Box<dyn Vault>> {
    if keychain_env_off() || !SYSTEM_KEYCHAIN.load(std::sync::atomic::Ordering::SeqCst) {
        None
    } else {
        system_vault()
    }
}

const OLD_TOKEN: &str = "a token of the server was kept without the address it belongs to and has been discarded: log in again";

const NO_KEYCHAIN: &str = "there is no keychain on this computer: the token of the server stays in the settings file, which only you can read";

/// Reads the token at the start: `address` is `server_address` and `file_token` the value of `server_token` of the same settings file. The token kept
/// is the one of that server only. See the module for what happens.
pub fn load_token(
    vault: Option<&dyn Vault>,
    app: &str,
    address: &str,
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
        // switched off: what was kept before is forgotten, or it would come back when the keychain is switched on again
        if let (Some(vault), Some(origin)) = (vault, crate::server_origin(address)) {
            let service = service_of(app);
            let _ = vault.remove(&service, &account_of(&origin));
            let _ = vault.remove(&service, ACCOUNT);
        }
        return in_file(None);
    }
    let Some(vault) = vault else {
        return in_file(Some(NO_KEYCHAIN.to_string()));
    };
    let service = service_of(app);
    let Some(origin) = crate::server_origin(address) else {
        // no server is named: there is nothing to keep the token under, it stays where it is
        return in_file(None);
    };
    let account = account_of(&origin);
    if !file_token.is_empty() {
        return match vault.set(&service, &account, file_token) {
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
    match vault.get(&service, &account) {
        Ok(Some(t)) if !t.trim().is_empty() => Loaded {
            token: Secret::new(t.trim()),
            place: Place::Keychain,
            migrated: false,
            warning: None,
        },
        Ok(_) => {
            let mut nothing = in_file(None);
            if matches!(vault.get(&service, ACCOUNT), Ok(Some(_))) {
                let _ = vault.remove(&service, ACCOUNT);
                nothing.warning = Some(OLD_TOKEN.to_string());
            }
            nothing
        }
        Err(e) => Loaded {
            token: Secret::new(""),
            place: Place::Nowhere,
            migrated: false,
            warning: Some(format!("the {} could not be read: {e}", vault.name())),
        },
    }
}

/// Keeps a token the person typed for the server at `address` (empty: forgets the one of that server). Gives where it went: the keychain, or the file when there is none or the switch is off (the
/// program then writes it in its file, which [`restrict_file`] closes).
pub fn store_token(
    vault: Option<&dyn Vault>,
    app: &str,
    address: &str,
    token: &str,
    use_keychain: bool,
) -> Result<Place, String> {
    let token = token.trim();
    let origin = crate::server_origin(address);
    match (use_keychain, vault) {
        (true, Some(v)) => {
            let service = service_of(app);
            match origin {
                _ if token.is_empty() => {
                    v.remove(&service, ACCOUNT)?;
                    if let Some(origin) = origin {
                        v.remove(&service, &account_of(&origin))?;
                    }
                    Ok(Place::Nowhere)
                }
                Some(origin) => {
                    v.set(&service, &account_of(&origin), token)?;
                    Ok(Place::Keychain)
                }
                None => Ok(Place::File),
            }
        }
        _ if token.is_empty() => Ok(Place::Nowhere),
        _ => Ok(Place::File),
    }
}

/// The text of a settings file with the value of every `server_token` line taken out; everything else (comments, sections, the other keys and
/// the ends of the lines) is kept as it was.
pub fn blank_token_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for piece in text.split_inclusive('\n') {
        let (line, end) = match piece.strip_suffix("\r\n") {
            Some(l) => (l, "\r\n"),
            None => match piece.strip_suffix('\n') {
                Some(l) => (l, "\n"),
                None => (piece, ""),
            },
        };
        let is_token = line
            .split_once('=')
            .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(ACCOUNT));
        let comment = line.trim_start().starts_with('#') || line.trim_start().starts_with(';');
        if is_token && !comment {
            let key = line.split_once('=').map_or(line, |(k, _)| k);
            out.push_str(key.trim_end());
            out.push_str(" =");
        } else {
            out.push_str(line);
        }
        out.push_str(end);
    }
    out
}

/// [`load_token`] for a program that read its settings file at `path`: the token is taken by the switch of the client
/// ([`crate::Settings::server_token_keychain`] in `use_keychain`); a token moved into the keychain is taken out of the file (the line
/// `server_token` is left empty, the rest of the file as it was), and a token that stays in the file makes the file readable only by its owner.
/// A file that cannot be written again adds a warning, and the token is still the one read.
pub fn resolve_file_token(
    vault: Option<&dyn Vault>,
    app: &str,
    path: &Path,
    address: &str,
    file_token: &str,
    use_keychain: bool,
) -> Loaded {
    let mut loaded = load_token(vault, app, address, file_token, use_keychain);
    if vault.is_none() && keychain_env_off() {
        // the keychain was turned off on purpose (EH3D_KEYCHAIN=off): no warning that there is none
        loaded.warning = None;
    }
    if loaded.migrated {
        let written = std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|text| write_private(path, &blank_token_line(&text)));
        if let Err(e) = written {
            loaded.warning = Some(format!(
                "the token is in the keychain, but the settings file could not be written without it ({e}): take the line server_token out by hand"
            ));
        }
    }
    if loaded.place == Place::File {
        let _ = restrict_file(path);
    }
    loaded
}

/// [`resolve_file_token`] over the settings of the client: the token of `settings` is replaced by the one in force, by its own switch.
pub fn resolve_settings(
    vault: Option<&dyn Vault>,
    app: &str,
    path: &Path,
    settings: &mut crate::Settings,
) -> Loaded {
    let loaded = resolve_file_token(
        vault,
        app,
        path,
        &settings.server_address,
        settings.server_token.expose(),
        settings.server_token_keychain,
    );
    settings.server_token = loaded.token.clone();
    loaded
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

/// Writes a settings file that may hold the token so that it is never open to others, not even for a moment, and never half written: the text goes to
/// a new file of the same folder, born 0600, which takes the place of the old one only once it is on the disk. Programs that save their settings use
/// this instead of writing and then [`restrict_file`].
pub fn write_private(path: &Path, text: &str) -> Result<(), String> {
    use std::io::Write as _;
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    // a link to the settings stays a link: what it points at is replaced
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let temporary = path.with_file_name(name);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = options
        .open(&temporary)
        .and_then(|mut f| {
            f.write_all(text.as_bytes())?;
            f.sync_all()
        })
        .and_then(|()| std::fs::rename(&temporary, &path));
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written.map_err(|e| e.to_string())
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
#[allow(unsafe_code)] // the calls into the Credential Manager of Windows (windows-sys) are all unsafe; nothing else in this file is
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
    //! The keychain through the tools of the system: `security` on macOS and `secret-tool` (libsecret) on Linux. The secret never goes on a
    //! command line, where the other processes could read it: it goes through the standard input of `secret-tool`, and `security` is started in
    //! its interactive mode (`security -i`) and given the whole order on its standard input ([`super::mac_order`]).
    use super::{lookup_result, run_limited, Vault, TOOL_TIMEOUT};
    use std::process::{Command, Stdio};

    /// `errSecItemNotFound` as `security` ends with it.
    const MAC_NOT_FOUND: i32 = 44;

    fn run(
        cmd: &mut Command,
        input: Option<&str>,
    ) -> Result<(Option<i32>, String, String), String> {
        run_limited(cmd, input, TOOL_TIMEOUT)
    }

    pub struct MacKeychain;

    impl Vault for MacKeychain {
        fn name(&self) -> &'static str {
            "macOS keychain"
        }

        fn get(&self, service: &str, account: &str) -> Result<Option<String>, String> {
            let (code, out, complaint) = run(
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
            lookup_result(code, Some(MAC_NOT_FOUND), &out, &complaint)
        }

        fn set(&self, service: &str, account: &str, secret: &str) -> Result<(), String> {
            // the order goes through the standard input of `security -i`, never on its command line: the secret is not in the list of processes
            let order = super::mac_order::add(service, account, secret)?;
            run(
                Command::new("/usr/bin/security").args(super::mac_order::ARGS),
                Some(&order),
            )?;
            // the interactive mode answers 0 whatever its orders did: the entry is read back to know that it was kept
            match self.get(service, account)? {
                Some(kept) if kept == secret => Ok(()),
                _ => Err("the keychain refused it".to_string()),
            }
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
            let (code, out, complaint) = run(
                Command::new("secret-tool")
                    .args(["lookup", "service", service, "account", account]),
                None,
            )?;
            lookup_result(code, None, &out, &complaint)
        }

        fn set(&self, service: &str, account: &str, secret: &str) -> Result<(), String> {
            let label = format!("{service} ({account})");
            let (code, _, _) = run(
                Command::new("secret-tool").args([
                    "store", "--label", &label, "service", service, "account", account,
                ]),
                Some(secret),
            )?;
            (code == Some(0))
                .then_some(())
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

/// The order that keeps a secret in the keychain of macOS, written for the interactive mode of `security` (`security -i`), which reads its orders
/// from the standard input: the secret is never an argument of a process. Each word goes between double quotes with `\` and `"` escaped; a text
/// with a line end or another control character is refused, because it would end the order or start another one.
#[cfg(any(unix, test))]
#[allow(dead_code)]
pub(crate) mod mac_order {
    /// The command line of `security`: the interactive mode and nothing else.
    pub const ARGS: &[&str] = &["-i"];

    /// A word of the order between double quotes.
    pub fn quoted(word: &str) -> Result<String, String> {
        if word.chars().any(char::is_control) {
            return Err(
                "a text with a line end or a control character cannot go to the keychain"
                    .to_string(),
            );
        }
        let mut out = String::with_capacity(word.len() + 2);
        out.push('"');
        for c in word.chars() {
            if c == '\\' || c == '"' {
                out.push('\\');
            }
            out.push(c);
        }
        out.push('"');
        Ok(out)
    }

    /// `add-generic-password -U -s <service> -a <account> -w <secret>` as one line of the standard input.
    pub fn add(service: &str, account: &str, secret: &str) -> Result<String, String> {
        Ok(format!(
            "add-generic-password -U -s {} -a {} -w {}\n",
            quoted(service)?,
            quoted(account)?,
            quoted(secret)?
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: &str = "http://10.20.30.40:18200";

    #[test]
    fn the_secret_for_the_keychain_of_macos_goes_on_the_standard_input_and_never_on_the_command_line(
    ) {
        let secret = "eh3d_tok \"quoted\" \\ end";
        // the command line of the process is the interactive mode alone
        assert_eq!(mac_order::ARGS, ["-i"]);
        assert!(mac_order::ARGS.iter().all(|a| !a.contains("tok")));
        let order = mac_order::add("EH3D eh3d-phoenix-cnc", ACCOUNT, secret).unwrap();
        assert_eq!(
            order,
            "add-generic-password -U -s \"EH3D eh3d-phoenix-cnc\" -a \"server_token\" -w \"eh3d_tok \\\"quoted\\\" \\\\ end\"\n"
        );
        // one order, one line: a secret, a service or an account with a line end could add another order and is refused
        assert_eq!(order.matches('\n').count(), 1);
        for bad in ["tok\nquit", "tok\r", "tok\u{0}"] {
            assert!(mac_order::add("EH3D x", ACCOUNT, bad).is_err(), "{bad:?}");
            assert!(mac_order::add(bad, ACCOUNT, "tok").is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_token_in_the_file_moves_to_the_keychain_and_is_read_from_there_next_time() {
        let v = MemoryVault::default();
        let first = load_token(Some(&v), "app-x", S, " tok-123 ", true);
        assert_eq!((first.place, first.migrated), (Place::Keychain, true));
        assert_eq!(first.token.expose(), "tok-123");
        assert!(first.warning.is_none());
        // the program wrote its file again without the token
        let next = load_token(Some(&v), "app-x", S, "", true);
        assert_eq!((next.place, next.migrated), (Place::Keychain, false));
        assert_eq!(next.token.expose(), "tok-123");
        // another program has its own entry
        assert_eq!(
            load_token(Some(&v), "app-y", S, "", true).place,
            Place::Nowhere
        );
    }

    #[test]
    fn switching_the_keychain_off_forgets_the_old_entry() {
        let v = MemoryVault::default();
        load_token(Some(&v), "app", S, "old-token", true);
        load_token(Some(&v), "app", S, "", false);
        let back = load_token(Some(&v), "app", S, "", true);
        assert_eq!(back.place, Place::Nowhere);
        assert!(back.token.is_empty());
    }

    #[test]
    fn a_locked_keychain_is_not_taken_for_no_token() {
        assert_eq!(
            lookup_result(Some(0), None, "tok", ""),
            Ok(Some("tok".into()))
        );
        assert_eq!(lookup_result(Some(1), None, "", ""), Ok(None));
        assert_eq!(lookup_result(Some(44), Some(44), "", "not found"), Ok(None));
        assert!(lookup_result(Some(1), None, "", "Cannot unlock the collection").is_err());
        assert!(lookup_result(Some(51), Some(44), "", "").is_err());
        assert!(lookup_result(None, None, "", "").is_err());
    }

    #[test]
    fn a_tool_that_does_not_answer_is_ended() {
        let mut slow = if cfg!(windows) {
            let mut c = std::process::Command::new("ping");
            c.args(["-n", "30", "127.0.0.1"]);
            c
        } else {
            let mut c = std::process::Command::new("sleep");
            c.arg("30");
            c
        };
        let started = std::time::Instant::now();
        let limit = std::time::Duration::from_millis(200);
        assert!(run_limited(&mut slow, None, limit).is_err());
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
    }

    #[test]
    fn without_a_keychain_or_with_the_switch_off_the_token_stays_in_the_file() {
        let none = load_token(None, "app", S, "tok", true);
        assert_eq!((none.place, none.migrated), (Place::File, false));
        assert!(none
            .warning
            .as_deref()
            .is_some_and(|w| w.contains("only you can read")));
        let v = MemoryVault::default();
        let off = load_token(Some(&v), "app", S, "tok", false);
        assert_eq!(off.place, Place::File);
        assert!(off.warning.is_none());
        assert_eq!(v.get(&service_of("app"), ACCOUNT).unwrap(), None);
        // a locked keychain leaves it in the file with a warning
        let locked = MemoryVault {
            refuse: true,
            ..MemoryVault::default()
        };
        let l = load_token(Some(&locked), "app", S, "tok", true);
        assert_eq!((l.place, l.migrated), (Place::File, false));
        assert!(l.warning.is_some());
        // no token anywhere
        assert_eq!(load_token(None, "app", S, "", true).place, Place::Nowhere);
    }

    #[test]
    fn a_new_token_is_kept_in_the_keychain_and_an_empty_one_forgets_it() {
        let v = MemoryVault::default();
        assert_eq!(
            store_token(Some(&v), "app", S, "new", true),
            Ok(Place::Keychain)
        );
        assert_eq!(
            v.get(&service_of("app"), &account_of(S))
                .unwrap()
                .as_deref(),
            Some("new")
        );
        assert_eq!(
            store_token(Some(&v), "app", S, "", true),
            Ok(Place::Nowhere)
        );
        assert_eq!(v.get(&service_of("app"), ACCOUNT).unwrap(), None);
        assert_eq!(store_token(None, "app", S, "t", true), Ok(Place::File));
        assert_eq!(store_token(Some(&v), "app", S, "t", false), Ok(Place::File));
    }

    #[test]
    fn only_the_value_of_the_token_line_is_taken_out_of_a_file() {
        let text = "# server_token = keep-this-comment\r\n[server]\r\nserver_address = 10.20.30.40:18200\r\n  Server_Token = tok = with-equals\r\nserver_token_fixed = off\r\nserver_token_keychain = on\nlast = 1";
        assert_eq!(
            blank_token_line(text),
            "# server_token = keep-this-comment\r\n[server]\r\nserver_address = 10.20.30.40:18200\r\n  Server_Token =\r\nserver_token_fixed = off\r\nserver_token_keychain = on\nlast = 1"
        );
        assert_eq!(blank_token_line(""), "");
        assert_eq!(blank_token_line("server_token=\n"), "server_token =\n");
    }

    #[test]
    fn a_file_read_with_the_keychain_loses_its_token_and_keeps_the_rest() {
        let dir = std::env::temp_dir().join(format!("eh3d-keychain-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("s.cfg");
        std::fs::write(&file, "# link\nserver_address = 10.20.30.40:18200\nserver_token = tok-file\nserver_token_keychain = on\n").unwrap();
        let v = MemoryVault::default();
        let mut s = crate::Settings::from_text(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let first = resolve_settings(Some(&v), "app-f", &file, &mut s);
        assert_eq!((first.place, first.migrated), (Place::Keychain, true));
        assert_eq!(s.server_token.expose(), "tok-file");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(!text.contains("tok-file"), "{text}");
        assert!(
            text.starts_with("# link\nserver_address = 10.20.30.40:18200\n"),
            "{text}"
        );
        // read again: the token comes from the keychain
        let mut again = crate::Settings::from_text(&text).unwrap();
        assert!(again.server_token.is_empty());
        let next = resolve_settings(Some(&v), "app-f", &file, &mut again);
        assert_eq!((next.place, next.migrated), (Place::Keychain, false));
        assert_eq!(again.server_token.expose(), "tok-file");
        // the one switch of the client off: the token stays in the file, which is not written again
        std::fs::write(
            &file,
            "server_token = tok-off\nserver_token_keychain = off\n",
        )
        .unwrap();
        let mut off = crate::Settings::from_text(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let kept = resolve_settings(Some(&v), "app-g", &file, &mut off);
        assert_eq!((kept.place, kept.migrated), (Place::File, false));
        assert!(std::fs::read_to_string(&file).unwrap().contains("tok-off"));
        assert_eq!(v.get(&service_of("app-g"), ACCOUNT).unwrap(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_library_and_its_tests_never_reach_the_keychain_of_the_system() {
        // no main called enable_system_keychain in this process: no keychain at all
        assert!(program_vault().is_none());
        // the variable off wins even after a main opened it (only the case that touches nothing is tried)
        std::env::set_var(KEYCHAIN_ENV, "OFF");
        assert!(keychain_env_off());
        assert!(program_vault().is_none());
        // the keychain turned off on purpose: the token stays in the file with no warning
        let dir = std::env::temp_dir().join(format!("eh3d-keychain-env-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("s.cfg");
        std::fs::write(&file, "server_token = tok\n").unwrap();
        let quiet = resolve_file_token(None, "app-e", &file, S, "tok", true);
        assert_eq!((quiet.place, quiet.warning), (Place::File, None));
        std::env::remove_var(KEYCHAIN_ENV);
        assert!(!keychain_env_off());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_settings_file_is_closed_to_others() {
        let dir = std::env::temp_dir().join(format!("eh3d-keychain-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("s.cfg");
        std::fs::write(&file, "server_token = t\n").unwrap();
        assert!(restrict_file(&file).is_ok());
        let born = dir.join("new.cfg");
        write_private(&born, "server_token = a-longer-one\n").unwrap();
        write_private(&born, "server_token = b\n").unwrap();
        assert_eq!(
            std::fs::read_to_string(&born).unwrap(),
            "server_token = b\n"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&born).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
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
