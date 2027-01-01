// =============================================================================
// EH3D-COMMON - crates/serverclient/src/settings.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The settings of the link to the server, read from the keys of the machine file every program already has.
//!
//! ```text
//! server_address = 192.0.2.10:18200      # host:port of EH3D-SERVER; empty = no server
//! server_token = ...                      # the token of a program (write-only: never shown, never logged)
//! server_machine = bungard                # the machine the jobs are for
//! server_timeout_s = 15                   # 1 to 120: how long a request may take before it is given up
//! server_retries = 2                      # 0 to 5: how many more times a request that failed on the network is tried
//! server_mdns = off                       # on | off: look for the server on the local network (off by default)
//! server_max_answer_mib = 8               # 1 to 256: the most MiB read from one answer
//! server_token_fixed = off                # on | off: a 401 does not make the client forget the token (the token of a node, written in the settings)
//! server_error_body_bytes = 0             # 0 to 4096: how many bytes of the body of a refusal are kept, with the secrets masked; 0 = none
//! server_station_key =                    # the key of the station this program runs at (eh3dst_..., write-only): a login made with it counts as made at the workshop
//! server_plain_any_host = off             # on | off: plain HTTP also to an address outside the local network (off: only this computer and private addresses)
//! server_tls_pin =                        # with an https:// address: the SHA-256 fingerprint of the certificate of the server (64 hex digits, colons allowed) or the pairing code (eh3d-pin:...); up to 4, comma-separated
//! server_tls_pinning = on                 # on | off: with an https:// address only a certificate with a pinned fingerprint is taken (off: any certificate, encrypted but not proved)
//! server_token_keychain = on              # on | off: the token is kept in the keychain of the system, not in this file (off, or with no keychain: in this file)
//! ```

use crate::secret::Secret;
use std::fmt;

pub const DEFAULT_TIMEOUT_S: u64 = 15;
pub const DEFAULT_RETRIES: u32 = 2;
pub const DEFAULT_MAX_ANSWER_MIB: u64 = 8;
/// The most bytes of the body of a refusal that can be asked for.
pub const MAX_ERROR_BODY_BYTES: u64 = 4096;

/// One key: its name, its range or values and its default, as the docs and the screens of settings list them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeySpec {
    pub key: &'static str,
    /// `text`, `secret`, `1..120`, `on|off`...
    pub range: &'static str,
    pub default: &'static str,
}

/// Every key of the link, in the order the docs list them.
pub const KEYS: [KeySpec; 14] = [
    KeySpec {
        key: "server_address",
        range: "host:port, or empty",
        default: "",
    },
    KeySpec {
        key: "server_token",
        range: "secret text",
        default: "",
    },
    KeySpec {
        key: "server_machine",
        range: "text",
        default: "",
    },
    KeySpec {
        key: "server_timeout_s",
        range: "1..120",
        default: "15",
    },
    KeySpec {
        key: "server_retries",
        range: "0..5",
        default: "2",
    },
    KeySpec {
        key: "server_mdns",
        range: "on|off",
        default: "off",
    },
    KeySpec {
        key: "server_max_answer_mib",
        range: "1..256",
        default: "8",
    },
    KeySpec {
        key: "server_token_fixed",
        range: "on|off",
        default: "off",
    },
    KeySpec {
        key: "server_error_body_bytes",
        range: "0..4096",
        default: "0",
    },
    KeySpec {
        key: "server_station_key",
        range: "secret text (eh3dst_...), or empty",
        default: "",
    },
    KeySpec {
        key: "server_plain_any_host",
        range: "on|off",
        default: "off",
    },
    KeySpec {
        key: "server_tls_pin",
        range: "SHA-256 fingerprints (64 hex digits, colons allowed) or pairing codes (eh3d-pin:...), up to 4, comma-separated, or empty",
        default: "",
    },
    KeySpec {
        key: "server_tls_pinning",
        range: "on|off",
        default: "on",
    },
    KeySpec {
        key: "server_token_keychain",
        range: "on|off",
        default: "on",
    },
];

/// The most pins `server_tls_pin` holds (the certificate in use and the ones that replace it).
pub const MAX_TLS_PINS: usize = 4;

/// A fingerprint as 64 lowercase hexadecimal digits (colons and the case of the letters do not matter), or `None` when it is not one.
pub fn normalize_pin(text: &str) -> Option<String> {
    let hex: String = text
        .trim()
        .chars()
        .filter(|c| *c != ':')
        .map(|c| c.to_ascii_lowercase())
        .collect();
    (hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit())).then_some(hex)
}

/// The start of the text of the pairing code that Studio shows and `deploy/eh3d-cert.sh` of the server prints.
pub const PAIRING_PREFIX: &str = "eh3d-pin:";

/// A SHA-256 in base64: 43 characters of the alphabet and one `=`.
fn is_key_pin(text: &str) -> bool {
    text.len() == 44
        && text.ends_with('=')
        && text
            .bytes()
            .take(43)
            .all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/')
}

/// One entry of `server_tls_pin`: a fingerprint of the certificate (see [`normalize_pin`]) or the pairing code, `eh3d-pin:<base64>` or
/// `eh3d-pin:<host>:<base64>`, where the base64 text is the SHA-256 of the public key of the certificate. `None` when it is neither.
pub fn normalize_tls_pin(text: &str) -> Option<String> {
    let text = text.trim();
    let is_code = text
        .get(..PAIRING_PREFIX.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(PAIRING_PREFIX));
    if !is_code {
        return normalize_pin(text);
    }
    let rest = &text[PAIRING_PREFIX.len()..];
    match rest.rsplit_once(':') {
        None => is_key_pin(rest).then(|| format!("{PAIRING_PREFIX}{rest}")),
        Some((host, key)) => (!host.is_empty() && is_key_pin(key))
            .then(|| format!("{PAIRING_PREFIX}{}:{key}", host.to_ascii_lowercase())),
    }
}

/// Why a value was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingError {
    pub key: String,
    pub message: String,
}

impl fmt::Display for SettingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.key, self.message)
    }
}

impl std::error::Error for SettingError {}

/// The settings of the link. `Debug` never shows the token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub server_address: String,
    pub server_token: Secret,
    pub server_machine: String,
    pub server_timeout_s: u64,
    pub server_retries: u32,
    /// Look for the server with mDNS. Off by default: the program asks nothing of the network unless the owner turns it on.
    pub server_mdns: bool,
    pub server_max_answer_mib: u64,
    /// The token is fixed: it is written in the settings and does not run out, so a `401` does not make the client forget it (a node that has just
    /// started or a token being rotated may refuse it once). Off by default: a `401` ends the login, as it does for a person.
    pub server_token_fixed: bool,
    /// How many bytes of the body of an answer of 400 or more are kept in [`crate::Refusal::body_excerpt`], with the secrets masked. 0 (the default)
    /// keeps none.
    pub server_error_body_bytes: u64,
    /// The key of the station this program runs at, which an administrator registered on the server (`POST /api/v1/auth/stations`): the login sends it as
    /// `station_key`, and the server then counts the login as made at the workshop, not on a phone. Empty (the default): the login is made without it.
    pub server_station_key: Secret,
    /// Plain HTTP also to an address outside the local network, where anybody on the way can read the token. Off by default: the client talks only to
    /// this computer and to private addresses.
    pub server_plain_any_host: bool,
    /// With an `https://` address: the pins of the certificate of the server that are taken, each a SHA-256 fingerprint (64 lowercase hex digits) or a
    /// pairing code (`eh3d-pin:...`, the public key). Empty (the default) with the pinning on: no `https://` connection is made.
    pub server_tls_pin: Vec<String>,
    /// With an `https://` address only a certificate that answers to a pin of `server_tls_pin` is taken. On by default; off takes any certificate (the
    /// traffic is still encrypted, but whoever answers at the address is believed): for a bench only.
    pub server_tls_pinning: bool,
    /// The token of the program is kept in the keychain of the system and not in the settings file ([`crate::keychain`]): one still written in the
    /// file is moved there. On by default, the one switch of every program of the suite; off, or with no keychain, the token stays in the file,
    /// which only its owner can read.
    pub server_token_keychain: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            server_address: String::new(),
            server_token: Secret::new(""),
            server_machine: String::new(),
            server_timeout_s: DEFAULT_TIMEOUT_S,
            server_retries: DEFAULT_RETRIES,
            server_mdns: false,
            server_max_answer_mib: DEFAULT_MAX_ANSWER_MIB,
            server_token_fixed: false,
            server_error_body_bytes: 0,
            server_station_key: Secret::new(""),
            server_plain_any_host: false,
            server_tls_pin: Vec::new(),
            server_tls_pinning: true,
            server_token_keychain: true,
        }
    }
}

fn err(key: &str, message: &str) -> SettingError {
    SettingError {
        key: key.to_string(),
        message: message.to_string(),
    }
}

fn number(key: &str, value: &str, lo: u64, hi: u64) -> Result<u64, SettingError> {
    match value.trim().parse::<u64>() {
        Ok(v) if (lo..=hi).contains(&v) => Ok(v),
        _ => Err(err(
            key,
            &format!("must be a whole number from {lo} to {hi}"),
        )),
    }
}

fn switch(key: &str, value: &str) -> Result<bool, SettingError> {
    match value.trim().to_ascii_lowercase().as_str() {
        "on" | "true" | "yes" | "1" => Ok(true),
        "off" | "false" | "no" | "0" => Ok(false),
        _ => Err(err(key, "must be on or off")),
    }
}

/// True when the key is one of the link.
pub fn is_server_key(key: &str) -> bool {
    KEYS.iter().any(|k| k.key == key)
}

impl Settings {
    /// Sets one key. An unknown key is `Ok(false)` so that a program can offer the rest of its own keys to its own reader; a value out of its range is an
    /// error and changes nothing.
    pub fn set(&mut self, key: &str, value: &str) -> Result<bool, SettingError> {
        let key_l = key.trim().to_ascii_lowercase();
        let value = value.trim();
        match key_l.as_str() {
            "server_address" => {
                if value.chars().any(|c| c.is_whitespace() || c.is_control()) {
                    return Err(err(
                        "server_address",
                        "must not hold a space or a control character",
                    ));
                }
                self.server_address = value.to_string();
            }
            "server_token" => {
                if value.chars().any(|c| c.is_whitespace() || c.is_control()) {
                    return Err(err(
                        "server_token",
                        "must not hold a space or a control character",
                    ));
                }
                self.server_token = Secret::new(value);
            }
            "server_machine" => {
                // a file reads what follows ` #` as a comment: a name with it would come back cut and the orders would go elsewhere
                if value.starts_with('#')
                    || value.contains(" #")
                    || value.chars().any(char::is_control)
                {
                    return Err(err(
                        "server_machine",
                        "must not hold a control character, start with # or hold a blank followed by #",
                    ));
                }
                self.server_machine = value.to_string();
            }
            "server_timeout_s" => self.server_timeout_s = number(&key_l, value, 1, 120)?,
            "server_retries" => self.server_retries = number(&key_l, value, 0, 5)? as u32,
            "server_mdns" => self.server_mdns = switch(&key_l, value)?,
            "server_max_answer_mib" => self.server_max_answer_mib = number(&key_l, value, 1, 256)?,
            "server_token_fixed" => self.server_token_fixed = switch(&key_l, value)?,
            "server_error_body_bytes" => {
                self.server_error_body_bytes = number(&key_l, value, 0, MAX_ERROR_BODY_BYTES)?
            }
            "server_station_key" => {
                if !value.is_empty()
                    && (!value.starts_with("eh3dst_")
                        || value.len() > 200
                        || value.chars().any(|c| c.is_whitespace() || c.is_control()))
                {
                    return Err(err(
                        "server_station_key",
                        "must be the key of a station (eh3dst_...) with no space",
                    ));
                }
                self.server_station_key = Secret::new(value);
            }
            "server_plain_any_host" => self.server_plain_any_host = switch(&key_l, value)?,
            "server_tls_pin" => {
                let mut pins = Vec::new();
                for part in value.split(',').map(str::trim).filter(|p| !p.is_empty()) {
                    let pin = normalize_tls_pin(part).ok_or_else(|| {
                        err(
                            "server_tls_pin",
                            "must be SHA-256 fingerprints of 64 hexadecimal digits or pairing codes (eh3d-pin:...), comma-separated",
                        )
                    })?;
                    if !pins.contains(&pin) {
                        pins.push(pin);
                    }
                }
                if pins.len() > MAX_TLS_PINS {
                    return Err(err(
                        "server_tls_pin",
                        &format!("holds at most {MAX_TLS_PINS} pins"),
                    ));
                }
                self.server_tls_pin = pins;
            }
            "server_tls_pinning" => self.server_tls_pinning = switch(&key_l, value)?,
            "server_token_keychain" => self.server_token_keychain = switch(&key_l, value)?,
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Reads the text of a machine file: `key = value` lines, blank lines and lines that start with `#` or `;` ignored, a `#` after a value starts a
    /// comment. Keys that are not of the link are skipped (the program reads them); a bad value of a key of the link is an error with its line.
    pub fn from_text(text: &str) -> Result<Settings, String> {
        let mut s = Settings::default();
        // the mark Notepad puts in front of the file is not a part of the first key
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        for (n, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.split(" #").next().unwrap_or("");
            s.set(key, value)
                .map_err(|e| format!("line {}: {}", n + 1, e))?;
        }
        Ok(s)
    }

    /// Is there a server to talk to?
    pub fn is_configured(&self) -> bool {
        !self.server_address.is_empty()
    }

    /// The lines of the file for the screen of settings and for saving, with the token as `***` unless `with_secret` is true (only the program that
    /// writes its own file asks for it).
    pub fn to_text(&self, with_secret: bool) -> String {
        let token = if with_secret {
            self.server_token.expose().to_string()
        } else if self.server_token.is_empty() {
            String::new()
        } else {
            "***".to_string()
        };
        let station = if with_secret {
            self.server_station_key.expose().to_string()
        } else if self.server_station_key.is_empty() {
            String::new()
        } else {
            "***".to_string()
        };
        format!(
            "server_address = {}\nserver_token = {}\nserver_machine = {}\nserver_timeout_s = {}\nserver_retries = {}\nserver_mdns = {}\nserver_max_answer_mib = {}\nserver_token_fixed = {}\nserver_error_body_bytes = {}\nserver_station_key = {}\nserver_plain_any_host = {}\nserver_tls_pin = {}\nserver_tls_pinning = {}\nserver_token_keychain = {}\n",
            self.server_address,
            token,
            self.server_machine,
            self.server_timeout_s,
            self.server_retries,
            if self.server_mdns { "on" } else { "off" },
            self.server_max_answer_mib,
            if self.server_token_fixed { "on" } else { "off" },
            self.server_error_body_bytes,
            station,
            if self.server_plain_any_host { "on" } else { "off" },
            self.server_tls_pin.join(","),
            if self.server_tls_pinning { "on" } else { "off" },
            if self.server_token_keychain { "on" } else { "off" }
        )
    }
}
