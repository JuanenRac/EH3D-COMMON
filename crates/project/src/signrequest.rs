// =============================================================================
// EH3D-COMMON - crates/project/src/signrequest.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The signature of a package that a server made, on the computer of the owner.
//!
//! A server prepares a package for a factory and gives the bytes to sign (`to_sign`, base64) with an identifier
//! (`export_id`) and the identifier of the public key it was given (`key_id`). The key never leaves the computer of
//! the owner: [`SignRequest::read`] checks what was asked, [`SignRequest::sign`] signs it and gives what the server
//! takes back.
//!
//! It is not a signer of any bytes. Only the record of a whole project is signed: the label
//! `eh3d-project-signature-v1`, a line break and the canonical JSON of the record without its `signature`. A lot, a
//! branch or any other message is refused.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::records::{to_hex, ProjectRecord, PROJECT_SIGNATURE_LABEL};
use crate::security::Signer;

/// A request larger than this is not read (a record is at most 16 MiB, and base64 adds a third).
pub const MAX_REQUEST: u64 = 32 * 1024 * 1024;

/// Why a request is not signed.
#[derive(Debug, Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum SignRequestError {
    /// The text is not the answer of a server that asks for a signature.
    #[error("this is not a request for a signature: {0}")]
    NotARequest(String),
    /// Another algorithm than the one of the suite.
    #[error("the request asks for another algorithm than ed25519")]
    Algorithm,
    /// The bytes are not the record of a project.
    #[error("the bytes to sign are not the record of a package, so they are not signed")]
    NotAPackage,
    /// The key of the person is not the one the request was made for.
    #[error("the request was made for the key {asked}, not for {given}")]
    OtherKey {
        /// The key the request names.
        asked: String,
        /// The key that was given.
        given: String,
    },
}

#[derive(Deserialize)]
struct Asked {
    export_id: String,
    algorithm: String,
    key_id: String,
    to_sign: String,
    #[serde(default)]
    files: Vec<AskedFile>,
    #[serde(default)]
    left_out: Vec<String>,
    #[serde(default)]
    warnings: Vec<String>,
}

/// A file the server says the package carries.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct AskedFile {
    /// Its name in the package.
    pub name: String,
    /// Its size in bytes.
    pub size: u64,
}

/// What the server takes back: the body of its request to sign.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Signed {
    /// The identifier of the package that waits.
    pub export_id: String,
    /// The signature, 128 hexadecimal digits.
    pub signature: String,
}

/// A request that was read and whose bytes are the record of a package.
#[derive(Debug, Clone)]
pub struct SignRequest {
    /// The identifier of the package that waits.
    pub export_id: String,
    /// The identifier of the public key the request was made for.
    pub key_id: String,
    /// The record that the signature covers.
    pub record: ProjectRecord,
    /// The files the server says leave. The signature covers the hash of each branch, not this list: it is what
    /// the server says.
    pub files: Vec<AskedFile>,
    /// The branches the server says stay.
    pub left_out: Vec<String>,
    /// What the server warns about.
    pub warnings: Vec<String>,
    message: Vec<u8>,
}

fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let text = text.as_bytes();
    if text.is_empty() || !text.len().is_multiple_of(4) {
        return None;
    }
    let pad = text.iter().rev().take_while(|b| **b == b'=').count();
    if pad > 2 {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut held) = (0u32, 0u32);
    for &c in &text[..text.len() - pad] {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = ((bits << 6) | u32::from(value)) & 0x3fff;
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push((bits >> held) as u8);
        }
    }
    Some(out)
}

/// The record inside the bytes of a project signature, when they are exactly those.
fn record_of(message: &[u8]) -> Option<ProjectRecord> {
    let text = std::str::from_utf8(message)
        .ok()?
        .strip_prefix(PROJECT_SIGNATURE_LABEL)?
        .strip_prefix('\n')?;
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    // the canonical form and no other: no member twice, nothing hidden from who reads it
    if eh3d_container::canonical_string(&value).ok()? != text || value.get("signature").is_some() {
        return None;
    }
    serde_json::from_value(value).ok()
}

impl SignRequest {
    /// Reads the answer of the server to the preparation of a package and checks what it asks to sign.
    pub fn read(json: &[u8]) -> Result<SignRequest, SignRequestError> {
        let asked: Asked = serde_json::from_slice(json)
            .map_err(|e| SignRequestError::NotARequest(e.to_string()))?;
        if asked.algorithm != crate::ed25519::ALGORITHM {
            return Err(SignRequestError::Algorithm);
        }
        let message = decode_base64(&asked.to_sign)
            .ok_or_else(|| SignRequestError::NotARequest("to_sign is not base64".into()))?;
        let record = record_of(&message).ok_or(SignRequestError::NotAPackage)?;
        Ok(SignRequest {
            export_id: asked.export_id,
            key_id: asked.key_id,
            record,
            files: asked.files,
            left_out: asked.left_out,
            warnings: asked.warnings,
            message,
        })
    }

    /// Fails when the request was made for another key than `key_id`.
    pub fn check_key(&self, key_id: &str) -> Result<(), SignRequestError> {
        if self.key_id == key_id {
            return Ok(());
        }
        Err(SignRequestError::OtherKey {
            asked: self.key_id.clone(),
            given: key_id.to_owned(),
        })
    }

    /// Signs with the key the request was made for.
    pub fn sign(&self, signer: &dyn Signer) -> Result<Signed, SignRequestError> {
        self.check_key(signer.key_id())?;
        Ok(Signed {
            export_id: self.export_id.clone(),
            signature: to_hex(&signer.sign(&self.message)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_is_read_strictly() {
        assert_eq!(decode_base64("TWFu"), Some(b"Man".to_vec()));
        assert_eq!(decode_base64("TWE="), Some(b"Ma".to_vec()));
        assert_eq!(decode_base64("TQ=="), Some(b"M".to_vec()));
        assert_eq!(decode_base64("+/8="), Some(vec![0xfb, 0xff]));
        for bad in ["", "TWF", "T===", "TW=u", "TW Fu", "TWF-"] {
            assert_eq!(decode_base64(bad), None, "{bad}");
        }
    }
}
