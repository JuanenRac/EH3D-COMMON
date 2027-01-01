// =============================================================================
// EH3D-COMMON - crates/project/tests/encryption.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The encryption of one branch of a project: only that branch changes, it cannot be read without
//! its key, and what the program does with it keeps it sealed. Passwords here are made up.

mod support;

use std::fs;

use eh3d_project::appbranch::list;
use eh3d_project::{KdfParams, OpenOptions, Password, Project, SignatureStatus, Writer};
use support::*;
use tempfile::tempdir;

fn words(n: usize) -> Password {
    Password::new(format!("a made up password {n}"))
}

fn cheap() -> KdfParams {
    KdfParams {
        memory_kib: 64,
        passes: 1,
        lanes: 1,
    }
}

fn reopen(p: Project) -> Project {
    let path = p.path().to_owned();
    drop(p);
    Project::open(&path, &OpenOptions::default()).unwrap()
}

/// The `pcb` branch of the synthetic project, sealed with the password 1.
fn sealed(dir: &std::path::Path) -> Project {
    let p = synthetic(dir);
    p.encrypt_branch(
        "pcb",
        &words(1),
        "owner",
        &options_at("2000-01-01T00:00:09Z"),
    )
    .unwrap()
}

#[test]
fn only_the_branch_that_is_encrypted_changes_and_it_cannot_be_read_without_its_key() {
    let dir = tempdir().unwrap();
    let made = synthetic(dir.path());
    let before = raw_entries(made.path());
    let mut p = made
        .encrypt_branch(
            "pcb",
            &words(1),
            "owner",
            &options_at("2000-01-01T00:00:09Z"),
        )
        .unwrap();
    let after = raw_entries(p.path());
    for (name, entry) in &before {
        if name.starts_with("pcb/") && name != "pcb/branch.json" {
            assert_ne!(after[name].1, entry.1, "{name} is still in the clear");
            assert!(
                !after[name].1.windows(12).any(|w| w == b"rect 40x30\"}"),
                "{name} shows its text"
            );
        } else if !name.starts_with("pcb/") && !name.starts_with("audit") {
            // the other branches keep their bytes (the project record and the log are written again)
            if name.starts_with("cad/")
                || name.starts_with("3dp/")
                || name.starts_with("laser/")
                || name.starts_with("cnc/")
            {
                assert_eq!(after[name], *entry, "{name} changed");
            }
        }
    }
    // without the key a file is refused with 023, and so is the whole branch for the programs
    let message = p.read_entry("pcb", "outline.json").unwrap_err().to_string();
    assert!(message.contains("EH3D-PKG-023"), "{message}");
    // the record is readable and says how
    let branch = p.branch("pcb").unwrap();
    assert!(branch.is_encrypted());
    let record = branch.record.clone().unwrap().encryption.unwrap();
    assert_eq!(record.algorithm, "xchacha20-poly1305");
    assert_eq!(record.key_id, "owner");
    assert_eq!(record.parameters["kdf"], "argon2id-v19");
    // a wrong password gives no key
    let message = p.branch_key("pcb", &words(2)).unwrap_err().to_string();
    assert!(message.contains("EH3D-PKG-023"), "{message}");
    // the right one opens each file with what was put in
    let key = p.branch_key("pcb", &words(1)).unwrap();
    let outline = p.read_entry_decrypted(&key, "outline.json").unwrap();
    assert_eq!(
        outline,
        canon(&serde_json::json!({"outline": "rect 40x30"}))
    );
    let all = p.read_branch_decrypted(&key).unwrap();
    assert!(all.contains_key("board.json") && all.contains_key("origin/board.example"));
    assert_eq!(all["origin/board.example"], b"original board file");
    // the list says it
    let listing = list(p.path()).unwrap();
    let row = listing.rows.iter().find(|r| r.id == "pcb").unwrap();
    assert!(row.notes.contains(&"encrypted"), "{:?}", row.notes);
    // and the rest of the project still checks
    assert!(listing
        .rows
        .iter()
        .all(|r| r.id == "pcb" || !r.notes.contains(&"encrypted")));
}

#[test]
fn a_clear_save_over_an_encrypted_branch_is_refused_and_an_encrypted_one_is_not() {
    let dir = tempdir().unwrap();
    let p = sealed(dir.path());
    let at = options_at("2000-01-01T00:00:10Z");
    // a program that does not know the key would write over it in the clear: refused
    let clear = p.save_branch(&Writer::for_app("pcb"), pcb_update("rect 50x30"), &at);
    let (p, message) = match clear {
        Ok(_) => panic!("a clear save over an encrypted branch was accepted"),
        Err(e) => (reopen_path(dir.path()), e.to_string()),
    };
    assert!(message.contains("EH3D-PKG-023"), "{message}");
    // with the key, it is saved sealed again and reads back
    let again = pcb_update("rect 50x30")
        .encrypted_with(&words(1), "owner", cheap(), &mut |b: &mut [u8]| {
            getrandom_fill(b);
            Ok(())
        })
        .unwrap();
    let mut p = p.save_branch(&Writer::for_app("pcb"), again, &at).unwrap();
    let key = p.branch_key("pcb", &words(1)).unwrap();
    assert_eq!(
        p.read_entry_decrypted(&key, "outline.json").unwrap(),
        canon(&serde_json::json!({"outline": "rect 50x30"}))
    );
}

#[test]
fn an_encrypted_branch_with_no_files_refuses_a_wrong_password() {
    let dir = tempdir().unwrap();
    let p = synthetic(dir.path())
        .save_branch(
            &Writer::for_app("pcb"),
            eh3d_project::BranchUpdate::new("pcb", "1.0", "0.1.0"),
            &options_at("2000-01-01T00:00:08Z"),
        )
        .unwrap();
    let p = reopen(
        p.encrypt_branch(
            "pcb",
            &words(1),
            "owner",
            &options_at("2000-01-01T00:00:09Z"),
        )
        .unwrap(),
    );
    let message = p.branch_key("pcb", &words(2)).unwrap_err().to_string();
    assert!(message.contains("EH3D-PKG-023"), "{message}");
    assert!(p.branch_key("pcb", &words(1)).is_ok());
    // nor is it taken out of its encryption with another password
    assert!(p
        .decrypt_branch("pcb", &words(2), &options_at("2000-01-01T00:00:10Z"))
        .is_err());
    let p = reopen_path(dir.path());
    assert!(p.branch("pcb").unwrap().is_encrypted());
    let p = p
        .decrypt_branch("pcb", &words(1), &options_at("2000-01-01T00:00:11Z"))
        .unwrap();
    assert!(!p.branch("pcb").unwrap().is_encrypted());
}

fn reopen_path(dir: &std::path::Path) -> Project {
    Project::open(&dir.join("synthetic.eh3d"), &OpenOptions::default()).unwrap()
}

fn getrandom_fill(bytes: &mut [u8]) {
    let mut seed = Seed(0x5eed_0000_1234_5678);
    for b in bytes.iter_mut() {
        *b = (seed.next() >> 24) as u8;
    }
}

#[test]
fn decrypting_on_purpose_writes_the_branch_in_the_clear_and_extracting_has_both_ways() {
    let dir = tempdir().unwrap();
    let mut p = sealed(dir.path());
    // extracting without a key gives the ciphertext, with it the files as they were
    let out = dir.path().join("cipher");
    let count = p.extract_branch("pcb", &out).unwrap();
    assert!(count >= 3);
    assert_ne!(
        fs::read(out.join("outline.json")).unwrap(),
        canon(&serde_json::json!({"outline": "rect 40x30"}))
    );
    let key = p.branch_key("pcb", &words(1)).unwrap();
    let plain = dir.path().join("plain");
    p.extract_branch_decrypted(&key, &plain).unwrap();
    assert_eq!(
        fs::read(plain.join("outline.json")).unwrap(),
        canon(&serde_json::json!({"outline": "rect 40x30"}))
    );
    // a wrong password does not decrypt, a right one does
    let p = reopen(p);
    assert!(p
        .decrypt_branch("pcb", &words(2), &options_at("2000-01-01T00:00:11Z"))
        .is_err());
    let p = reopen_path(dir.path());
    let mut p = p
        .decrypt_branch("pcb", &words(1), &options_at("2000-01-01T00:00:11Z"))
        .unwrap();
    assert!(!p.branch("pcb").unwrap().is_encrypted());
    assert_eq!(
        p.read_entry("pcb", "outline.json").unwrap(),
        canon(&serde_json::json!({"outline": "rect 40x30"}))
    );
}

#[test]
fn a_short_password_an_odd_key_name_a_second_encryption_and_a_sealed_branch_are_refused() {
    let dir = tempdir().unwrap();
    let p = synthetic(dir.path());
    let at = options_at("2000-01-01T00:00:09Z");
    let short = Password::new("short".into());
    assert!(reopen(p)
        .encrypt_branch("pcb", &short, "owner", &at)
        .is_err());
    let p = reopen_path(dir.path());
    assert!(p
        .encrypt_branch("pcb", &words(1), "has space", &at)
        .is_err());
    let p = reopen_path(dir.path());
    assert!(p.encrypt_branch("none", &words(1), "owner", &at).is_err());
    let p = reopen_path(dir.path())
        .encrypt_branch("pcb", &words(1), "owner", &at)
        .unwrap();
    // already encrypted
    let p = reopen(p);
    let message = p
        .encrypt_branch("pcb", &words(1), "owner", &at)
        .err()
        .unwrap()
        .to_string();
    assert!(message.contains("encrypted already"), "{message}");
}

#[test]
fn a_signature_made_after_the_encryption_holds_and_one_made_before_is_gone() {
    let dir = tempdir().unwrap();
    let p = synthetic(dir.path());
    let signer = ToySigner("k");
    let verifier = ToyVerifier(vec!["k"]);
    let at = options_at("2000-01-01T00:00:09Z");
    let p = p.sign_branch("pcb", &signer, &at).unwrap();
    assert!(matches!(
        p.signatures(Some(&verifier)).branches["pcb"],
        SignatureStatus::Valid(_)
    ));
    // the bytes of the branch change with the encryption, so the old signature is not carried over
    let p = p
        .encrypt_branch(
            "pcb",
            &words(1),
            "owner",
            &options_at("2000-01-01T00:00:10Z"),
        )
        .unwrap();
    let report = p.signatures(Some(&verifier));
    assert!(
        !matches!(report.branches["pcb"], SignatureStatus::Valid(_)),
        "a signature of the clear bytes still holds"
    );
    // signed again, it holds over the ciphertext and the branch stays sealed
    let p = reopen(p)
        .sign_branch_replacing("pcb", &signer, &at)
        .unwrap();
    assert!(matches!(
        p.signatures(Some(&verifier)).branches["pcb"],
        SignatureStatus::Valid(_)
    ));
    assert!(p.branch("pcb").unwrap().is_encrypted());
}

/// The file was encrypted by the program that writes the vectors of the specification, not by this
/// library: the same password opens it here.
#[test]
fn the_vector_of_the_specification_opens_with_its_password() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/encrypted-vector.eh3d");
    let mut p = Project::open(&path, &OpenOptions::default()).unwrap();
    let password = Password::new("public test password \u{f1}".into());
    let key = p.branch_key("cad", &password).unwrap();
    assert_eq!(
        p.read_entry_decrypted(&key, "project.phoenixproj").unwrap(),
        b"synthetic design\n"
    );
    assert_eq!(
        p.read_entry_decrypted(&key, "board/notes.txt").unwrap(),
        b""
    );
    let key = p.branch_key("docs/cad", &password).unwrap();
    assert_eq!(
        p.read_entry_decrypted(&key, "guide.en.md").unwrap(),
        b"# A synthetic guide longer than one block of the cipher, ".repeat(3)
    );
    let wrong = p
        .branch_key("cad", &Password::new("public test password n".into()))
        .unwrap();
    assert!(p
        .read_entry_decrypted(&wrong, "project.phoenixproj")
        .is_err());
}
