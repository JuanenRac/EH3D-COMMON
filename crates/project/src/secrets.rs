// =============================================================================
// EH3D-COMMON - crates/project/src/secrets.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! Files that look like a private key are never put into a branch of manufacture: a project is passed on.
//!
//! This is a check of names and text. It cannot find every secret, and the person who exports stays responsible for
//! what leaves.

/// The texts that no file of a branch of manufacture may hold.
const MARKERS: [&[u8]; 3] = [
    b"PRIVATE KEY-----",
    b"eh3d-ed25519-secret-v1",
    b"eh3d-ed25519-locked-v1",
];

/// The extensions of key stores: what is inside cannot be shown to hold no private key, so they are refused.
const STORES: [&str; 5] = ["p12", "pfx", "jks", "keystore", "ppk"];

fn holds(bytes: &[u8], what: &[u8]) -> bool {
    bytes.windows(what.len()).any(|w| w == what)
}

/// Why the file called `name` (its name inside a branch) with these bytes may not be put into a project, or `None`.
pub fn private_key_reason(name: &str, bytes: &[u8]) -> Option<&'static str> {
    if MARKERS.iter().any(|m| holds(bytes, m)) {
        return Some("the file holds the text of a private key");
    }
    let file = name.rsplit('/').next().unwrap_or(name).to_ascii_lowercase();
    let extension = file.rsplit_once('.').map_or("", |(_, e)| e);
    if STORES.contains(&extension) {
        return Some("a key store is never put into a project");
    }
    // a .pem or .key file is taken only when it shows that it is public: PEM with a certificate or a public key
    if (extension == "pem" || extension == "key")
        && !(holds(bytes, b"-----BEGIN CERTIFICATE") || holds(bytes, b"PUBLIC KEY-----"))
    {
        return Some("a .pem or .key file is taken only when it is a certificate or a public key");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_keys_are_told_by_their_text_and_by_their_name() {
        // the texts are put together so that this source can itself be stored in a project
        let pem = |kind: &str| format!("-----BEGIN {kind}-----\nAAAA\n").into_bytes();
        let private = pem(&["PRIVATE", "KEY"].join(" "));
        let ssh = pem(&["OPENSSH", "PRIVATE", "KEY"].join(" "));
        let public = pem("PUBLIC KEY");
        for (name, bytes) in [
            ("src/a/key.txt", private.as_slice()),
            ("src/a/id_ed25519", ssh.as_slice()),
            ("src/a/device.pem", private.as_slice()),
            ("src/a/device.KEY", b"\x30\x82\x01\x00".as_slice()),
            ("src/a/store.p12", b"".as_slice()),
            ("src/a/release.keystore", b"\xfe\xed".as_slice()),
        ] {
            assert!(private_key_reason(name, bytes).is_some(), "{name}");
        }
        for (name, bytes) in [
            ("src/a/device.pem", public.as_slice()),
            ("src/a/ca.pem", pem("CERTIFICATE").as_slice()),
            ("src/a/main.c", b"int main(void){}".as_slice()),
        ] {
            assert_eq!(private_key_reason(name, bytes), None, "{name}");
        }
    }
}
