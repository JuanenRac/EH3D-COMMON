// =============================================================================
// EH3D-COMMON - crates/updatenotice/src/sshsig.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The check of an OpenSSH signature made with `ssh-keygen -Y sign -n eh3d-release`: the signature of the record of a release, with the public key of the releases
//! that is built into the program. It only checks; nothing here signs or writes.

use ring::signature::{UnparsedPublicKey, ED25519};
use sha2::{Digest, Sha256, Sha512};

/// The public key of the releases, in the base64 of an OpenSSH public key (`ssh-ed25519 <this> ...`). Only the public half is here.
pub const RELEASE_KEY: &str =
    "AAAAC3NzaC1lZDI1NTE5AAAAILidTpyj1I0Eegn/A2tt+ATI9kbY74PhtPxKbQfszYHl";
/// The namespace the signatures are made in; a signature made for another purpose does not count.
pub const NAMESPACE: &str = "eh3d-release";
/// The most a signature may weigh: it is a few hundred bytes.
pub const MAX_SIGNATURE_BYTES: u64 = 4 * 1024;

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    let mut padding = 0;
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => {
                padding += 1;
                continue;
            }
            b' ' | b'\t' | b'\r' | b'\n' => continue,
            _ => return None,
        };
        if padding > 0 {
            return None; // a digit after the padding
        }
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        let part = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(part)
    }

    fn u32(&mut self) -> Option<u32> {
        let b = self.take(4)?;
        Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// An SSH string: a length of four bytes and then that many bytes.
    fn string(&mut self) -> Option<&'a [u8]> {
        let n = self.u32()? as usize;
        self.take(n)
    }

    fn done(&self) -> bool {
        self.pos == self.data.len()
    }
}

fn push_string(out: &mut Vec<u8>, s: &[u8]) {
    out.extend_from_slice(&(s.len() as u32).to_be_bytes());
    out.extend_from_slice(s);
}

/// The binary of an armored signature.
fn unarmor(text: &str) -> Result<Vec<u8>, String> {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    if lines.next() != Some("-----BEGIN SSH SIGNATURE-----") {
        return Err("not an OpenSSH signature".into());
    }
    let mut body = String::new();
    let mut closed = false;
    for line in lines {
        if line == "-----END SSH SIGNATURE-----" {
            closed = true;
            break;
        }
        body.push_str(line);
    }
    if !closed {
        return Err("the signature is cut short".into());
    }
    base64_decode(&body).ok_or_else(|| "the signature is not base64".to_string())
}

/// Checks that `signature` (the text of the `.sig` file) is a valid signature of `message`, made in the namespace of the releases by the key `key_b64`.
pub fn verify_with(signature: &str, key_b64: &str, message: &[u8]) -> Result<(), String> {
    let trusted = base64_decode(key_b64).ok_or("the key of the releases is not base64")?;
    let mut key = Reader {
        data: &trusted,
        pos: 0,
    };
    if key.string() != Some(b"ssh-ed25519".as_slice()) {
        return Err("the key of the releases is not an Ed25519 key".into());
    }
    let public = key
        .string()
        .filter(|k| k.len() == 32)
        .ok_or("the key of the releases is wrong")?;

    let raw = unarmor(signature)?;
    let mut r = Reader { data: &raw, pos: 0 };
    if r.take(6) != Some(b"SSHSIG".as_slice()) || r.u32() != Some(1) {
        return Err("not an OpenSSH signature of version 1".into());
    }
    let signed_by = r.string().ok_or("the signature is cut short")?;
    if signed_by != trusted.as_slice() {
        return Err("the signature was not made with the key of the releases".into());
    }
    let namespace = r.string().ok_or("the signature is cut short")?;
    if namespace != NAMESPACE.as_bytes() {
        return Err("the signature was made for something else".into());
    }
    let reserved = r.string().ok_or("the signature is cut short")?;
    let algorithm = r.string().ok_or("the signature is cut short")?;
    let blob = r.string().ok_or("the signature is cut short")?;
    if !r.done() {
        return Err("the signature has more bytes than it should".into());
    }
    let mut inner = Reader { data: blob, pos: 0 };
    if inner.string() != Some(b"ssh-ed25519".as_slice()) {
        return Err("the signature is not an Ed25519 signature".into());
    }
    let sig = inner
        .string()
        .filter(|s| s.len() == 64)
        .ok_or("the signature is wrong")?;
    if !inner.done() {
        return Err("the signature has more bytes than it should".into());
    }

    let hashed = match algorithm {
        b"sha256" => Sha256::digest(message).to_vec(),
        b"sha512" => Sha512::digest(message).to_vec(),
        _ => return Err("the signature uses a hash that is not accepted".into()),
    };
    let mut signed = b"SSHSIG".to_vec();
    push_string(&mut signed, namespace);
    push_string(&mut signed, reserved);
    push_string(&mut signed, algorithm);
    push_string(&mut signed, &hashed);
    UnparsedPublicKey::new(&ED25519, public)
        .verify(&signed, sig)
        .map_err(|_| "the signature does not match".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Made by `ssh-keygen -Y sign -n eh3d-release` with a key that exists only for these tests, over the bytes of `PACKAGE`.
    const TEST_KEY: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIKzHmEBAxZI/Ka1H9oEwqpgrEg7hnn8cYZ5lex16g/i9";
    const PACKAGE: &[u8] = b"EH3D test package\n";
    const SIG_SHA512: &str = "-----BEGIN SSH SIGNATURE-----
U1NIU0lHAAAAAQAAADMAAAALc3NoLWVkMjU1MTkAAAAgrMeYQEDFkj8prUf2gTCqmCsSDu
GefxxhnmV7HXqD+L0AAAAMZWgzZC1yZWxlYXNlAAAAAAAAAAZzaGE1MTIAAABTAAAAC3Nz
aC1lZDI1NTE5AAAAQG5dEl9fVQM27oM/I+yNF5MJJCsAx6irR57Sd3Qow+H/e9KB/Wkury
3gqbMj8P/tLA5ONgHEIIg+skkvnXBvrgA=
-----END SSH SIGNATURE-----
";

    #[test]
    fn only_the_signed_bytes_by_the_named_key_verify() {
        assert_eq!(verify_with(SIG_SHA512, TEST_KEY, PACKAGE), Ok(()));
        assert!(verify_with(SIG_SHA512, TEST_KEY, b"EH3D test package!\n").is_err());
        assert!(verify_with(SIG_SHA512, RELEASE_KEY, PACKAGE)
            .unwrap_err()
            .contains("key of the releases"));
        assert!(verify_with("", TEST_KEY, PACKAGE).is_err());
        let cut = SIG_SHA512.replace("-----END SSH SIGNATURE-----", "");
        assert!(verify_with(&cut, TEST_KEY, PACKAGE).is_err());
    }

    #[test]
    fn the_key_of_the_releases_is_a_well_formed_ed25519_key() {
        let key = base64_decode(RELEASE_KEY).unwrap();
        let mut r = Reader { data: &key, pos: 0 };
        assert_eq!(r.string(), Some(b"ssh-ed25519".as_slice()));
        assert_eq!(r.string().map(<[u8]>::len), Some(32));
        assert!(r.done());
    }
}
