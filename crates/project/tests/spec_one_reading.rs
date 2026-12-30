// =============================================================================
// EH3D-COMMON - crates/project/tests/spec_one_reading.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! What version 1.2 of the format reads in one way: the warnings `EH3D-PKG-031` to `033`, the ZIP64 field of a local
//! header, a signed integer that no double holds and an address without a host. The files of `data/spec-1.2` are test
//! vectors of the specification (CC0).

mod support;

use std::path::PathBuf;

use eh3d_container::PkgCode;
use eh3d_project::{BranchUpdate, Checks, OpenOptions, Project, SaveOptions, Writer};
use tempfile::tempdir;

fn vector(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/spec-1.2")
        .join(format!("{name}.eh3d"))
}

fn found(project: &mut Project) -> Vec<(PkgCode, Option<String>)> {
    project
        .diagnose(&Checks::default())
        .into_iter()
        .map(|f| (f.code, f.branch))
        .collect()
}

fn findings_of(name: &str) -> Vec<(PkgCode, Option<String>)> {
    found(&mut Project::open(&vector(name), &OpenOptions::default()).unwrap())
}

fn of(code: PkgCode, branch: &str) -> Vec<(PkgCode, Option<String>)> {
    vec![(code, Some(branch.to_owned()))]
}

#[test]
fn a_zip64_field_in_a_local_header_alone_is_refused() {
    let error = Project::open(&vector("zip64-extra-local"), &OpenOptions::default())
        .err()
        .unwrap();
    assert_eq!(error.code(), Some(PkgCode::Zip64), "{error}");
}

#[test]
fn a_signed_integer_that_no_double_holds_makes_the_signature_invalid() {
    assert_eq!(
        findings_of("signed-integer-not-exact-long"),
        of(PkgCode::SignatureInvalid, "cnc")
    );
}

#[test]
fn an_encryption_that_cannot_be_opened_is_a_warning() {
    for name in ["encryption-unknown-algorithm", "encrypted-file-too-short"] {
        assert_eq!(
            findings_of(name),
            of(PkgCode::EncryptionUnopenable, "cad"),
            "{name}"
        );
    }
    assert_eq!(findings_of("encryption-largest-cost"), []);
}

#[test]
fn parts_that_are_not_the_content_of_the_identifier_are_a_warning() {
    assert_eq!(findings_of("attachment-in-parts"), []);
    assert_eq!(
        findings_of("attachment-in-parts-other-content"),
        of(PkgCode::AttachmentDiffers, "attachments")
    );
}

#[test]
fn an_address_without_a_host_is_read() {
    assert_eq!(findings_of("attachment-url-without-host"), []);
}

#[test]
fn bytes_after_the_compressed_data_are_told_and_not_written_again() {
    assert_eq!(
        findings_of("data-after-stream"),
        of(PkgCode::BytesAfterStream, "x-a")
    );
    assert_eq!(
        findings_of("data-after-stream-of-a-record"),
        [(PkgCode::BytesAfterStream, None)]
    );

    // the entry that is copied by a write of another branch keeps its content and loses what followed it
    let dir = tempdir().unwrap();
    let path = dir.path().join("copy.eh3d");
    std::fs::copy(vector("data-after-stream"), &path).unwrap();
    let update = BranchUpdate::new("cnc", "1.0", "0.1.0").with_entry("part.txt", b"a part");
    let mut saved = Project::open(&path, &OpenOptions::default())
        .unwrap()
        .save_branch(&Writer::for_app("cnc"), update, &SaveOptions::default())
        .unwrap();
    assert_eq!(saved.read_entry("x-a", "a.txt").unwrap(), b"a\n");
    assert!(!found(&mut saved)
        .iter()
        .any(|f| f.0 == PkgCode::BytesAfterStream));
}
