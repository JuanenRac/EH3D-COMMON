// =============================================================================
// EH3D-COMMON - crates/project/src/branchcrypt.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! Encryption of one branch of a project under a password.
//!
//! Only what is already in the dependency tree is used: **Argon2id** (RFC 9106, `argon2`) turns the password into a 32 byte key and
//! **XChaCha20-Poly1305** (`chacha20poly1305`) seals every file of the branch, the two crates and versions that already protect a
//! secret key file (see [`crate::keylock`]). Nothing here is a cipher of its own, and no key is ever written into a project or a
//! repository: the password is the only secret and it stays outside the file.
//!
//! What the file holds for an encrypted branch:
//!
//! * its `branch.json` stays readable and carries an [`EncryptionRecord`]: the algorithm (`xchacha20-poly1305`), a label for the key
//!   (`key_id`, never a secret) and the parameters of the key derivation (`kdf`, `m`, `t`, `p`, and the random 16 byte `salt`);
//! * every other file of the branch is replaced by `01 | nonce (24 bytes) | ciphertext | tag (16 bytes)`; the names, the sizes
//!   (plus 41 bytes) and the number of the files are **not** hidden, only their contents;
//! * the tag of each file authenticates the name of the branch, the name of the file and the algorithm as well, so a file moved
//!   to another place, another branch or another project record is refused instead of read;
//! * the integrity records and the content hash of the branch are those of the encrypted bytes, so an encrypted branch is checked,
//!   kept byte for byte and extracted as it is by programs that do not have the password;
//! * the parameters also carry `check`, 40 bytes of hexadecimal (`nonce (24 bytes) | tag (16 bytes)`): the seal of nothing
//!   under the key of the branch, bound to the branch and the algorithm with a label of its own. A wrong password is refused as
//!   soon as the key is derived, also when the branch has no file to try it on. It gives nothing to who tries passwords that a
//!   sealed file does not give already, at the same cost. A branch written before has no `check` and is read as it was: there a
//!   wrong password shows when a file is opened.
//!
//! The cost of the key derivation is the one of [`KdfParams::default`] (64 MiB, 3 passes) unless the caller chooses another, and a
//! file may ask for no more than [`KdfParams::is_allowed`] lets it (a made-up record cannot exhaust the computer). A new password is
//! at least 12 characters ([`Password::is_long_enough`]). Each file is sealed in memory, so a file larger than [`MAX_ENTRY_BYTES`]
//! is refused. A wrong password and a damaged file are the same refusal, `EH3D-PKG-023`, and say nothing else; nothing of the
//! password or the key is printed or kept (both are wiped from memory when they are dropped).
//!
//! The file is not reproducible byte for byte when it is encrypted again, because the salt and the nonces are random; a branch
//! that nobody rewrites keeps its bytes.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

use chacha20poly1305::{aead::AeadInOut, KeyInit, Tag, XChaCha20Poly1305, XNonce};
use eh3d_container::{ContainerError, PkgCode, Violation};
use serde_json::{json, Value};
use zeroize::Zeroizing;

use crate::keylock::{derive_key, KdfParams, Password};
use crate::project::BranchUpdate;
use crate::records::{from_hex, to_hex, EncryptionRecord};

/// The algorithm written in the record of an encrypted branch.
pub const ALGORITHM: &str = "xchacha20-poly1305";
/// The key derivation written in the parameters.
pub const KDF: &str = "argon2id-v19";
/// The most bytes of one file of an encrypted branch (it is sealed and opened in memory).
pub const MAX_ENTRY_BYTES: usize = 256 * 1024 * 1024;
/// The longest label of a key.
pub const MAX_KEY_ID: usize = 64;

const VERSION: u8 = 1;
const NONCE: usize = 24;
const TAG: usize = 16;
/// The bytes that a sealed file has more than its contents.
pub const OVERHEAD: usize = 1 + NONCE + TAG;
const LABEL: &[u8] = b"eh3d-branch-encryption-v1";
/// The label of the password check: another one than that of the files, so that neither passes for the other.
const CHECK_LABEL: &[u8] = b"eh3d-branch-password-check-v1";
/// The bytes of the password check: a nonce and the tag of nothing sealed.
const CHECK: usize = NONCE + TAG;
/// The member of the parameters that holds the password check.
const CHECK_MEMBER: &str = "check";

fn refused(code: PkgCode, why: &str, at: &str) -> ContainerError {
    ContainerError::Rejected(Violation::new(code, why.to_owned()).at(at))
}

/// The one refusal of a wrong password and of a damaged file.
fn not_opened(branch: &str) -> ContainerError {
    refused(
        PkgCode::EncryptedBranch,
        "the branch could not be opened: wrong password or damaged file",
        branch,
    )
}

/// The key of one encrypted branch, derived from its password. It is wiped from memory when it is dropped and shows nothing of
/// itself.
pub struct BranchKey {
    key: Zeroizing<[u8; 32]>,
    /// The key of the password in normal form C, when the password was typed in another form.
    composed: Option<Zeroizing<[u8; 32]>>,
    /// Set once the second key is the one that opened a file: what is sealed afterwards is sealed with it.
    opened_composed: AtomicBool,
    branch: String,
    key_id: String,
}

impl fmt::Debug for BranchKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("BranchKey(..)")
    }
}

impl BranchKey {
    /// The branch it opens.
    pub fn branch(&self) -> &str {
        &self.branch
    }

    /// The label of the key, as the record of the branch states it.
    pub fn key_id(&self) -> &str {
        &self.key_id
    }

    /// The cipher that seals: that of the key that opened the files of the branch.
    fn cipher(&self) -> XChaCha20Poly1305 {
        let composed = self
            .composed
            .as_ref()
            .filter(|_| self.opened_composed.load(Ordering::Relaxed));
        XChaCha20Poly1305::new((&**composed.unwrap_or(&self.key)).into())
    }

    fn aad(&self, rel: &str) -> Vec<u8> {
        associated(&self.branch, rel)
    }

    /// Seals the contents of one file, with the nonce given (random for a real file).
    pub fn seal(
        &self,
        rel: &str,
        plain: &[u8],
        nonce: [u8; NONCE],
    ) -> Result<Vec<u8>, ContainerError> {
        if plain.len() > MAX_ENTRY_BYTES {
            return Err(refused(
                PkgCode::BranchRecord,
                "a file of an encrypted branch is larger than the limit",
                &self.branch,
            ));
        }
        let mut sealed = Vec::with_capacity(plain.len() + OVERHEAD);
        sealed.push(VERSION);
        sealed.extend_from_slice(&nonce);
        sealed.extend_from_slice(plain);
        let body: &mut [u8] = &mut sealed[1 + NONCE..];
        let tag = self
            .cipher()
            .encrypt_inout_detached(<&XNonce>::from(&nonce), &self.aad(rel), body.into())
            .map_err(|_| {
                refused(
                    PkgCode::BranchRecord,
                    "the file could not be sealed",
                    &self.branch,
                )
            })?;
        sealed.extend_from_slice(tag.as_slice());
        Ok(sealed)
    }

    /// The password check of this key: the seal of nothing, as `nonce | tag`.
    fn password_check(&self, nonce: [u8; NONCE]) -> Result<[u8; CHECK], ContainerError> {
        let mut nothing = [0u8; 0];
        let tag = self
            .cipher()
            .encrypt_inout_detached(
                <&XNonce>::from(&nonce),
                &check_associated(&self.branch),
                (&mut nothing[..]).into(),
            )
            .map_err(|_| {
                refused(
                    PkgCode::BranchRecord,
                    "the password check could not be made",
                    &self.branch,
                )
            })?;
        let mut check = [0u8; CHECK];
        check[..NONCE].copy_from_slice(&nonce);
        check[NONCE..].copy_from_slice(tag.as_slice());
        Ok(check)
    }

    /// Whether this password, as typed or in normal form C, is the one the check was made with.
    fn passes(&self, check: &[u8; CHECK]) -> bool {
        let (Ok(nonce), Ok(tag)) = (
            <[u8; NONCE]>::try_from(&check[..NONCE]),
            <[u8; TAG]>::try_from(&check[NONCE..]),
        ) else {
            return false;
        };
        let aad = check_associated(&self.branch);
        let keys = std::iter::once(&self.key).chain(self.composed.as_ref());
        for (at, key) in keys.enumerate() {
            let mut nothing = [0u8; 0];
            let opened = XChaCha20Poly1305::new((&**key).into()).decrypt_inout_detached(
                <&XNonce>::from(&nonce),
                &aad,
                (&mut nothing[..]).into(),
                <&Tag>::from(&tag),
            );
            if opened.is_ok() {
                self.opened_composed.store(at == 1, Ordering::Relaxed);
                return true;
            }
        }
        false
    }

    /// Opens the stored bytes of one file. A wrong password, a changed byte and a file that was moved are the same refusal
    /// (`EH3D-PKG-023`).
    pub fn open(&self, rel: &str, stored: &[u8]) -> Result<Vec<u8>, ContainerError> {
        let fail = || not_opened(&self.branch);
        if stored.len() < OVERHEAD || stored[0] != VERSION {
            return Err(fail());
        }
        let nonce: [u8; NONCE] = stored[1..1 + NONCE].try_into().map_err(|_| fail())?;
        let tag_at = stored.len() - TAG;
        let tag: [u8; TAG] = stored[tag_at..].try_into().map_err(|_| fail())?;
        // as typed first, then in normal form C
        let keys = std::iter::once(&self.key).chain(self.composed.as_ref());
        for (at, key) in keys.enumerate() {
            let mut plain = Zeroizing::new(stored[1 + NONCE..tag_at].to_vec());
            let opened = XChaCha20Poly1305::new((&**key).into()).decrypt_inout_detached(
                <&XNonce>::from(&nonce),
                &self.aad(rel),
                plain.as_mut_slice().into(),
                <&Tag>::from(&tag),
            );
            if opened.is_ok() {
                self.opened_composed.store(at == 1, Ordering::Relaxed);
                return Ok(std::mem::take(&mut *plain));
            }
        }
        Err(fail())
    }
}

fn associated(branch: &str, rel: &str) -> Vec<u8> {
    let mut aad = Vec::with_capacity(LABEL.len() + branch.len() + rel.len() + ALGORITHM.len() + 3);
    aad.extend_from_slice(LABEL);
    aad.push(0);
    aad.extend_from_slice(ALGORITHM.as_bytes());
    aad.push(0);
    aad.extend_from_slice(branch.as_bytes());
    aad.push(0);
    aad.extend_from_slice(rel.as_bytes());
    aad
}

fn check_associated(branch: &str) -> Vec<u8> {
    let mut aad = Vec::with_capacity(CHECK_LABEL.len() + ALGORITHM.len() + branch.len() + 2);
    aad.extend_from_slice(CHECK_LABEL);
    aad.push(0);
    aad.extend_from_slice(ALGORITHM.as_bytes());
    aad.push(0);
    aad.extend_from_slice(branch.as_bytes());
    aad
}

/// What the parameters of an encryption record say.
struct Parameters {
    cost: KdfParams,
    salt: [u8; 16],
    /// The password check; a branch written before it existed has none.
    check: Option<[u8; CHECK]>,
}

/// The parameters of an encryption record, checked: the cost of the key derivation, the salt and the password check.
fn read_parameters(record: &EncryptionRecord, branch: &str) -> Result<Parameters, ContainerError> {
    let bad = |why: &str| refused(PkgCode::BranchRecord, why, branch);
    if record.algorithm != ALGORITHM {
        return Err(bad(
            "the branch is encrypted with an algorithm this program does not have",
        ));
    }
    let p = &record.parameters;
    if p.get("kdf").and_then(Value::as_str) != Some(KDF) {
        return Err(bad("the key derivation of the branch is not known"));
    }
    let number = |key: &str| {
        p.get(key)
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(|| bad("a cost of the key derivation is missing or not a number"))
    };
    let params = KdfParams {
        memory_kib: number("m")?,
        passes: number("t")?,
        lanes: number("p")?,
    };
    if !params.is_allowed() {
        return Err(bad("the key derivation asks for more than is allowed"));
    }
    let salt: [u8; 16] = p
        .get("salt")
        .and_then(Value::as_str)
        .filter(|s| !s.bytes().any(|b| b.is_ascii_uppercase()))
        .and_then(from_hex)
        .and_then(|v| v.try_into().ok())
        .ok_or_else(|| bad("the salt of the branch is missing or not 16 bytes of hexadecimal"))?;
    let check = match p.get(CHECK_MEMBER) {
        None => None,
        Some(value) => Some(
            value
                .as_str()
                .filter(|s| !s.bytes().any(|b| b.is_ascii_uppercase()))
                .and_then(from_hex)
                .and_then(|v| <[u8; CHECK]>::try_from(v).ok())
                .ok_or_else(|| {
                    bad("the password check of the branch is not 40 bytes of hexadecimal")
                })?,
        ),
    };
    Ok(Parameters {
        cost: params,
        salt,
        check,
    })
}

/// Whether the record of an encrypted branch is one this version can decrypt with.
pub(crate) fn is_usable(record: &EncryptionRecord, branch: &str) -> bool {
    read_parameters(record, branch).is_ok()
}

/// Whether `first` is the first byte of an encrypted file of this version.
pub(crate) fn is_stored_version(first: u8) -> bool {
    first == VERSION
}

/// Derives the key of the branch `branch` whose record is `record`, from the password. A password that is not in Unicode
/// normal form C gives a second key, of that form, which is tried when the first one does not open a file.
///
/// A record with a password check refuses a wrong password here (`EH3D-PKG-023`); one without it (written before) gives a key
/// that opens nothing.
pub fn key_for(
    branch: &str,
    record: &EncryptionRecord,
    password: &Password,
) -> Result<BranchKey, ContainerError> {
    let Parameters { cost, salt, check } = read_parameters(record, branch)?;
    let derive = |password: &Password| {
        derive_key(password, &salt, cost).map_err(|_| {
            refused(
                PkgCode::EncryptedBranch,
                "the key of the branch could not be derived",
                branch,
            )
        })
    };
    let key = derive(password)?;
    let composed = password.composed().map(|p| derive(&p)).transpose()?;
    let key = BranchKey {
        key,
        composed,
        opened_composed: AtomicBool::new(false),
        branch: branch.to_owned(),
        key_id: record.key_id.clone(),
    };
    if check.is_some_and(|check| !key.passes(&check)) {
        return Err(not_opened(branch));
    }
    Ok(key)
}

fn valid_key_id(key_id: &str) -> bool {
    !key_id.is_empty()
        && key_id.len() <= MAX_KEY_ID
        && key_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b))
}

impl BranchUpdate {
    /// This update with every file sealed under a password: the contents are ciphertext and the record says how they were made.
    /// `key_id` is a label of the key (letters, digits and `-_.:`, never the password or anything derived from it). The
    /// password must be at least 12 characters. The salt and the nonces are random.
    pub fn encrypted(
        self,
        password: &Password,
        key_id: &str,
    ) -> Result<BranchUpdate, ContainerError> {
        let mut random = |bytes: &mut [u8]| {
            getrandom::fill(bytes)
                .map_err(|_| refused(PkgCode::BranchRecord, "the system gave no random bytes", ""))
        };
        self.encrypted_with(password, key_id, KdfParams::default(), &mut random)
    }

    /// As [`BranchUpdate::encrypted`], with the cost of the key derivation chosen and the source of the random bytes given (the
    /// tests give a fixed one, and make the cost small).
    pub fn encrypted_with(
        mut self,
        password: &Password,
        key_id: &str,
        params: KdfParams,
        random: &mut dyn FnMut(&mut [u8]) -> Result<(), ContainerError>,
    ) -> Result<BranchUpdate, ContainerError> {
        let at = self.id.clone();
        if self.encryption.is_some() {
            return Err(refused(
                PkgCode::BranchRecord,
                "the branch is encrypted already",
                &at,
            ));
        }
        if !valid_key_id(key_id) {
            return Err(refused(
                PkgCode::BranchRecord,
                "the label of the key is not valid",
                &at,
            ));
        }
        // the key is derived from the password in normal form C, however it was typed
        let composed = password.composed();
        let password = composed.as_ref().unwrap_or(password);
        if !password.is_long_enough() {
            return Err(refused(
                PkgCode::BranchRecord,
                "the password of a branch has at least 12 characters",
                &at,
            ));
        }
        let mut salt = [0u8; 16];
        random(&mut salt)?;
        let mut record = EncryptionRecord {
            extra: BTreeMap::new(),
            algorithm: ALGORITHM.to_owned(),
            key_id: key_id.to_owned(),
            parameters: json!({
                "kdf": KDF,
                "m": params.memory_kib,
                "t": params.passes,
                "p": params.lanes,
                "salt": to_hex(&salt),
            }),
        };
        let key = key_for(&at, &record, password)?;
        let mut sealed: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for (rel, plain) in &self.entries {
            let mut nonce = [0u8; NONCE];
            random(&mut nonce)?;
            sealed.insert(rel.clone(), key.seal(rel, plain, nonce)?);
        }
        let mut nonce = [0u8; NONCE];
        random(&mut nonce)?;
        record.parameters[CHECK_MEMBER] = json!(to_hex(&key.password_check(nonce)?));
        self.entries = sealed;
        self.encryption = Some(record);
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cheap() -> KdfParams {
        KdfParams {
            memory_kib: 64,
            passes: 1,
            lanes: 1,
        }
    }

    fn words(n: usize) -> Password {
        Password::new(format!("made up words {n}"))
    }

    fn counting() -> impl FnMut(&mut [u8]) -> Result<(), ContainerError> {
        let mut next = 0u8;
        move |bytes: &mut [u8]| {
            for b in bytes.iter_mut() {
                next = next.wrapping_add(1);
                *b = next;
            }
            Ok(())
        }
    }

    fn update() -> BranchUpdate {
        BranchUpdate::new("cad", "1.0", "0.1.0")
            .with_entry("model.txt", b"a box of 40 by 30 by 10")
            .with_entry("deep/notes.txt", b"")
    }

    #[test]
    fn a_sealed_file_opens_with_its_password_and_with_no_other() {
        let sealed = update()
            .encrypted_with(&words(1), "owner", cheap(), &mut counting())
            .unwrap();
        let record = sealed.encryption.clone().unwrap();
        assert_eq!(record.algorithm, ALGORITHM);
        assert_eq!(record.key_id, "owner");
        let stored = &sealed.entries["model.txt"];
        assert_eq!(stored.len(), b"a box of 40 by 30 by 10".len() + OVERHEAD);
        assert!(!stored.windows(5).any(|w| w == b"a box"));
        let key = key_for("cad", &record, &words(1)).unwrap();
        assert_eq!(
            key.open("model.txt", stored).unwrap(),
            b"a box of 40 by 30 by 10"
        );
        assert_eq!(
            key.open("deep/notes.txt", &sealed.entries["deep/notes.txt"])
                .unwrap(),
            b""
        );
        let wrong = key_for("cad", &without_check(&record), &words(2)).unwrap();
        let err = wrong.open("model.txt", stored).unwrap_err();
        assert!(
            matches!(&err, ContainerError::Rejected(v) if v.code == PkgCode::EncryptedBranch),
            "{err}"
        );
        assert_eq!(format!("{key:?}"), "BranchKey(..)");
    }

    /// The record as a program that wrote no password check made it.
    fn without_check(record: &EncryptionRecord) -> EncryptionRecord {
        let mut record = record.clone();
        let removed = record
            .parameters
            .as_object_mut()
            .and_then(|p| p.remove(CHECK_MEMBER));
        assert!(removed.is_some(), "the record had no check to take out");
        record
    }

    fn not_the_password(result: Result<BranchKey, ContainerError>) -> bool {
        matches!(result, Err(ContainerError::Rejected(v)) if v.code == PkgCode::EncryptedBranch)
    }

    #[test]
    fn a_branch_with_no_file_refuses_a_wrong_password_from_the_start() {
        let sealed = BranchUpdate::new("cad", "1.0", "0.1.0")
            .encrypted_with(&words(1), "owner", cheap(), &mut counting())
            .unwrap();
        assert!(sealed.entries.is_empty());
        let record = sealed.encryption.unwrap();
        let check = record.parameters["check"].as_str().unwrap().to_owned();
        assert_eq!(check.len(), 2 * CHECK);
        assert!(key_for("cad", &record, &words(1)).is_ok());
        assert!(not_the_password(key_for("cad", &record, &words(2))));
        // the check belongs to its branch
        assert!(not_the_password(key_for("pcb", &record, &words(1))));
        // a check that was changed lets nothing through
        let mut changed = record.clone();
        let last = if check.ends_with('0') { "1" } else { "0" };
        changed.parameters["check"] = json!(format!("{}{last}", &check[..check.len() - 1]));
        assert!(not_the_password(key_for("cad", &changed, &words(1))));
        // a check that cannot be read makes the record one that cannot be used
        for bad in [
            json!("00"),
            json!("AA".repeat(CHECK)),
            json!(1),
            Value::Null,
        ] {
            let mut broken = record.clone();
            broken.parameters["check"] = bad;
            assert!(!is_usable(&broken, "cad"));
            assert!(key_for("cad", &broken, &words(1)).is_err());
        }
        // a branch written before has no check: it is read as it was
        assert!(key_for("cad", &without_check(&record), &words(2)).is_ok());
    }

    /// The record and one stored file as a program that did not normalise made them.
    fn typed_as_is(text: &str) -> (EncryptionRecord, Vec<u8>) {
        let mut record = update()
            .encrypted_with(&words(1), "owner", cheap(), &mut counting())
            .unwrap()
            .encryption
            .unwrap();
        record = without_check(&record);
        record.parameters["salt"] = json!("11".repeat(16));
        let key = derive_key(&Password::new(text.into()), &[0x11; 16], cheap()).unwrap();
        let raw = BranchKey {
            key,
            composed: None,
            opened_composed: AtomicBool::new(false),
            branch: "cad".into(),
            key_id: "owner".into(),
        };
        (record, raw.seal("a.txt", b"synthetic", [3; NONCE]).unwrap())
    }

    #[test]
    fn a_password_is_tried_as_typed_and_then_composed() {
        let composed = "made up words \u{f1}";
        let decomposed = "made up words n\u{303}";
        let typed = |text: &str| Password::new(text.into());
        // a writer composes: both ways of typing open what it wrote
        for written in [composed, decomposed] {
            let sealed = update()
                .encrypted_with(&typed(written), "owner", cheap(), &mut counting())
                .unwrap();
            let record = sealed.encryption.unwrap();
            for again in [composed, decomposed] {
                let key = key_for("cad", &record, &typed(again)).unwrap();
                assert!(key.open("model.txt", &sealed.entries["model.txt"]).is_ok());
            }
        }
        // a branch written without composing still opens when it is typed the same way
        let (record, stored) = typed_as_is(decomposed);
        let key = key_for("cad", &record, &typed(decomposed)).unwrap();
        assert!(key.open("a.txt", &stored).is_ok());
        assert!(key.open("a.txt", &stored).is_ok());
        assert!(key_for("cad", &record, &typed(composed))
            .unwrap()
            .open("a.txt", &stored)
            .is_err());
        // and the key that is kept is the one that opens
        let (record, stored) = typed_as_is(composed);
        let key = key_for("cad", &record, &typed(decomposed)).unwrap();
        assert!(key.open("a.txt", &stored).is_ok());
        let sealed = key.seal("b.txt", b"more", [4; NONCE]).unwrap();
        let only = key_for("cad", &record, &typed(composed)).unwrap();
        assert!(only.open("b.txt", &sealed).is_ok());
    }

    #[test]
    fn a_file_that_is_changed_or_moved_is_refused() {
        let sealed = update()
            .encrypted_with(&words(1), "owner", cheap(), &mut counting())
            .unwrap();
        let record = sealed.encryption.clone().unwrap();
        let key = key_for("cad", &record, &words(1)).unwrap();
        let stored = sealed.entries["model.txt"].clone();
        // every byte of the stored file is covered
        for at in 0..stored.len() {
            let mut changed = stored.clone();
            changed[at] ^= 1;
            assert!(key.open("model.txt", &changed).is_err(), "byte {at}");
        }
        // under another name or in another branch it does not open
        assert!(key.open("deep/notes.txt", &stored).is_err());
        let other = key_for("pcb", &without_check(&record), &words(1)).unwrap();
        assert!(other.open("model.txt", &stored).is_err());
        // short or of another version
        assert!(key.open("model.txt", &stored[..OVERHEAD - 1]).is_err());
        let mut newer = stored.clone();
        newer[0] = 2;
        assert!(key.open("model.txt", &newer).is_err());
    }

    #[test]
    fn the_record_is_checked_before_a_password_is_used() {
        let sealed = update()
            .encrypted_with(&words(1), "owner", cheap(), &mut counting())
            .unwrap();
        let good = sealed.encryption.unwrap();
        let with = |f: &dyn Fn(&mut EncryptionRecord)| {
            let mut r = good.clone();
            f(&mut r);
            key_for("cad", &r, &words(1))
        };
        assert!(with(&|_| ()).is_ok());
        assert!(with(&|r| r.algorithm = "aes-256-gcm".into()).is_err());
        assert!(with(&|r| r.parameters["kdf"] = json!("argon2i-v19")).is_err());
        assert!(with(&|r| r.parameters["m"] = json!(4_294_967_295u64)).is_err());
        assert!(with(&|r| r.parameters["t"] = json!(999)).is_err());
        assert!(with(&|r| r.parameters["p"] = json!(0)).is_err());
        assert!(with(&|r| r.parameters["salt"] = json!("00")).is_err());
        assert!(with(&|r| r.parameters["salt"] = json!("AA".repeat(16))).is_err());
        assert!(with(&|r| r.parameters = Value::Null).is_err());
        // a salt that is changed gives another key: nothing opens
        let sealed = update()
            .encrypted_with(&words(1), "owner", cheap(), &mut counting())
            .unwrap();
        let mut moved = sealed.encryption.clone().unwrap();
        moved.parameters["salt"] = json!("00".repeat(16));
        assert!(key_for("cad", &moved, &words(1)).is_err());
        let moved = without_check(&moved);
        let key = key_for("cad", &moved, &words(1)).unwrap();
        assert!(key.open("model.txt", &sealed.entries["model.txt"]).is_err());
    }

    #[test]
    fn the_rules_of_a_new_encryption() {
        let short = Password::new("short".into());
        assert!(update()
            .encrypted_with(&short, "owner", cheap(), &mut counting())
            .is_err());
        for bad in ["", "has space", "ñ", &"a".repeat(MAX_KEY_ID + 1)] {
            assert!(
                update()
                    .encrypted_with(&words(1), bad, cheap(), &mut counting())
                    .is_err(),
                "{bad}"
            );
        }
        let once = update()
            .encrypted_with(&words(1), "owner", cheap(), &mut counting())
            .unwrap();
        assert!(once
            .encrypted_with(&words(1), "owner", cheap(), &mut counting())
            .is_err());
        // the same content with the same random bytes gives the same file; with other bytes it does not
        let a = update()
            .encrypted_with(&words(1), "k", cheap(), &mut counting())
            .unwrap();
        let b = update()
            .encrypted_with(&words(1), "k", cheap(), &mut counting())
            .unwrap();
        assert_eq!(a.entries, b.entries);
        let c = update().encrypted(&words(1), "k").unwrap();
        assert_ne!(c.entries, a.entries);
        assert!(!format!("{:?}", c.encryption).contains("made up words"));
    }
}
