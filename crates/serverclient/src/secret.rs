// =============================================================================
// EH3D-COMMON - crates/serverclient/src/secret.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The token of a login: a value that cannot be printed by mistake, and the places it may be kept.

use std::fmt;
use std::path::PathBuf;
use std::sync::Mutex;

/// A secret text (a token). `Debug` and `Display` write `***`, never the text; the bytes are overwritten when the value is dropped. The text is
/// read only with [`Secret::expose`], which is the one place a program has to name on purpose.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(text: impl Into<String>) -> Secret {
        Secret(text.into())
    }

    /// The text, for the one line that sends it (`Authorization: Bearer`). Never log what this returns.
    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(***)")
    }
}

impl fmt::Display for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("***")
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        // best effort: overwrite the bytes in place before the memory goes back
        let mut bytes = std::mem::take(&mut self.0).into_bytes();
        bytes.fill(0);
        std::hint::black_box(&bytes);
    }
}

/// Where a program keeps the token between runs. A program with a safer place of its own (the keychain, the Keystore, an encrypted file) writes
/// its own implementation; the client only asks for these things. `server` says which server the token belongs to
/// ([`crate::server_origin`] of the address): a token is given back only for the server it was saved for, or it would be sent to another one.
pub trait TokenStore: Send {
    fn load(&self, server: &str) -> Option<Secret>;
    fn save(&self, server: &str, token: &Secret) -> Result<(), String>;
    fn clear(&self, server: &str);
    /// Like [`TokenStore::clear`], saying when the token could not be removed. A store that can fail writes this one.
    fn try_clear(&self, server: &str) -> Result<(), String> {
        self.clear(server);
        Ok(())
    }
}

/// Keeps the token in memory only: nothing is written anywhere (the default).
#[derive(Default)]
pub struct MemoryStore(Mutex<Option<(String, Secret)>>);

impl TokenStore for MemoryStore {
    fn load(&self, server: &str) -> Option<Secret> {
        let kept = self.0.lock().ok()?;
        kept.as_ref()
            .filter(|(of, _)| of == server)
            .map(|(_, token)| token.clone())
    }

    fn save(&self, server: &str, token: &Secret) -> Result<(), String> {
        if let Ok(mut g) = self.0.lock() {
            *g = Some((server.to_string(), token.clone()));
        }
        Ok(())
    }

    fn clear(&self, _server: &str) {
        if let Ok(mut g) = self.0.lock() {
            *g = None;
        }
    }
}

/// Keeps the token in a file that only its owner may read: on Unix it is created with mode 0600 and a file that is open to the group or to others is
/// refused when read; on Windows the file lives in the user's own settings folder and its inheritance is the one of that folder (the program that needs
/// more uses the system keychain through its own [`TokenStore`]). The first line of the file is the server, the second the token; a file of one line
/// (written before the server was kept) is not used, so the person logs in again.
pub struct FileStore {
    path: PathBuf,
}

impl FileStore {
    pub fn new(path: impl Into<PathBuf>) -> FileStore {
        FileStore { path: path.into() }
    }
}

impl TokenStore for FileStore {
    fn load(&self, server: &str) -> Option<Secret> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&self.path).ok()?.permissions().mode();
            if mode & 0o077 != 0 {
                return None;
            }
        }
        let text = std::fs::read_to_string(&self.path).ok()?;
        let (of, token) = text.trim().split_once('\n')?;
        let token = token.trim();
        if of.trim() != server || token.is_empty() {
            None
        } else {
            Some(Secret::new(token))
        }
    }

    fn save(&self, server: &str, token: &Secret) -> Result<(), String> {
        if let Some(dir) = self.path.parent() {
            if !dir.as_os_str().is_empty() {
                std::fs::create_dir_all(dir).map_err(|e| format!("token file: {e}"))?;
            }
        }
        let text = format!("{server}\n{}\n", token.expose());
        crate::keychain::write_private(&self.path, &text).map_err(|e| format!("token file: {e}"))
    }

    fn clear(&self, server: &str) {
        let _ = self.try_clear(server);
    }

    fn try_clear(&self, _server: &str) -> Result<(), String> {
        match std::fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("token file: the token could not be removed: {e}")),
        }
    }
}
