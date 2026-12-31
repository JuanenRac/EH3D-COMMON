// =============================================================================
// EH3D-COMMON - crates/project/tests/strict_reading.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The stricter reading of a project: local headers that say something else, records that two
//! libraries would read differently, what the signatures cover, the list of a folder that does not
//! read every byte, and the checks of the branches of manufacture.

mod support;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use eh3d_container::{sha256_hex, PkgCode};
use eh3d_project::projectlist::list_folder;
use eh3d_project::records::{signing_message, to_hex};
use eh3d_project::{Checks, OpenOptions, Project, SaveOptions, SignatureStatus, Signer};
use serde_json::{json, Value};
use support::*;
use tempfile::tempdir;

/// A branch to write: its name and its files.
type Branch<'a> = (&'a str, Vec<(&'a str, Vec<u8>)>);

fn open(path: &Path) -> Project {
    Project::open(path, &OpenOptions::default()).unwrap()
}

/// The (code, branch) of what is wrong with a file.
fn findings(path: &Path) -> Vec<(PkgCode, Option<String>)> {
    let ring = ToyVerifier(vec!["owner"]);
    let checks = Checks {
        verifier: Some(&ring),
        ..Checks::default()
    };
    open(path)
        .diagnose(&checks)
        .into_iter()
        .map(|f| (f.code, f.branch))
        .collect()
}

/// A file with these branches, each with its record; `extra` adds members to the records.
fn made(path: &Path, branches: &[Branch<'_>], extra: Value) {
    let mut index = Vec::new();
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    for (id, files) in branches {
        let borrowed: Vec<(&str, &[u8])> = files.iter().map(|(n, b)| (*n, b.as_slice())).collect();
        let (record, hash) = branch_json(id, &borrowed, extra.clone());
        index.push(json!({"id": id, "app": id, "format": "1.0", "app_version": "0.1.0", "content_hash": hash}));
        entries.push((format!("{id}/branch.json"), record));
        for (name, bytes) in files {
            entries.push((format!("{id}/{name}"), bytes.clone()));
        }
    }
    let borrowed: Vec<(&str, Vec<u8>)> = entries
        .iter()
        .map(|(n, b)| (n.as_str(), b.clone()))
        .collect();
    raw_project(path, &project_json(Value::from(index)), &borrowed);
}

fn found(code: PkgCode, branch: &str) -> (PkgCode, Option<String>) {
    (code, Some(branch.to_owned()))
}

#[test]
fn a_local_header_that_says_something_else_is_refused() {
    let dir = tempdir().unwrap();
    let path = synthetic(dir.path()).path().to_owned();
    let good = fs::read(&path).unwrap();
    // the flags, the method, the CRC and the two sizes of the first local header
    for at in [6, 8, 14, 18, 22] {
        let mut changed = good.clone();
        changed[at] ^= 0x04;
        fs::write(&path, &changed).unwrap();
        let error = Project::open(&path, &OpenOptions::default()).err().unwrap();
        assert_eq!(error.code(), Some(PkgCode::DamagedArchive), "byte {at}");
    }
    fs::write(&path, good).unwrap();
    open(&path);
}

#[test]
fn a_record_with_a_member_twice_is_not_read() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("twice.eh3d");
    let file = b"{}".to_vec();
    let (record, hash) = branch_json("cnc", &[("a.json", &file)], json!({}));
    let text = String::from_utf8(record).unwrap();
    let twice = text.replacen('{', "{\"app\":\"other\",", 1).into_bytes();
    let index = json!([{"id": "cnc", "app": "cnc", "format": "1.0", "app_version": "0.1.0", "content_hash": hash}]);
    raw_project(
        &path,
        &project_json(index),
        &[("cnc/a.json", file), ("cnc/branch.json", twice)],
    );
    assert_eq!(findings(&path), [found(PkgCode::BranchRecord, "cnc")]);
}

#[test]
fn a_signature_of_the_project_covers_the_records_of_the_branches() {
    let dir = tempdir().unwrap();
    let options = SaveOptions::default();
    let key = ToySigner("owner");
    let ring = ToyVerifier(vec!["owner"]);
    let p = synthetic(dir.path());
    let p = p.sign_branch("pcb", &key, &options).unwrap();
    assert_eq!(
        p.branch("pcb").unwrap().record.as_ref().unwrap().extra["project_id"],
        p.record().id.as_str()
    );
    let p = p.sign_project(&key, &options).unwrap();
    for line in &p.record().branches {
        let held = &p.branch(&line.id).unwrap().files["branch.json"];
        assert_eq!(
            line.extra["record_hash"],
            held.sha256.as_str(),
            "{}",
            line.id
        );
    }
    assert_eq!(
        p.project_signature(Some(&ring)),
        SignatureStatus::Valid("owner".into())
    );
    // signing the same branch again writes the same record: nothing else changes
    let p = p.sign_branch("pcb", &key, &options).unwrap();
    assert!(p.record().signature.is_some());
    // another record changes: the hash and the signature that covered it go
    let p = p.sign_branch("laser", &key, &options).unwrap();
    assert!(p.record().signature.is_none());
    let line = p
        .record()
        .branches
        .iter()
        .find(|b| b.id == "laser")
        .unwrap();
    assert!(!line.extra.contains_key("record_hash"));
    // a record that is changed by hand, with the integrity record rewritten
    let p = p.sign_project(&key, &options).unwrap();
    let path = p.path().to_owned();
    drop(p);
    let mut archive = zip::ZipArchive::new(fs::File::open(&path).unwrap()).unwrap();
    let mut entries = BTreeMap::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).unwrap();
        let name = entry.name().unwrap().into_owned();
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut bytes).unwrap();
        entries.insert(name, bytes);
    }
    drop(archive);
    entries.remove("integrity.json");
    let project: Value = serde_json::from_slice(&entries.remove("project.json").unwrap()).unwrap();
    let mut record: Value = serde_json::from_slice(&entries["cnc/branch.json"]).unwrap();
    record["note"] = json!("changed");
    entries.insert("cnc/branch.json".into(), canon(&record));
    let borrowed: Vec<(&str, Vec<u8>)> = entries
        .iter()
        .map(|(n, b)| (n.as_str(), b.clone()))
        .collect();
    raw_project(&path, &project, &borrowed);
    assert_eq!(
        open(&path).project_signature(Some(&ring)),
        SignatureStatus::Invalid
    );
}

#[test]
fn a_signed_branch_that_names_another_project_is_not_valid_here() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("moved.eh3d");
    let key = ToySigner("owner");
    let file = b"{}".to_vec();
    for (named, expected) in [("raw", None), ("another", Some(PkgCode::SignatureInvalid))] {
        let (record, _) = branch_json("cnc", &[("a.json", &file)], json!({"project_id": named}));
        let mut record: Value = serde_json::from_slice(&record).unwrap();
        let message = signing_message("eh3d-branch-signature-v1", &record);
        record["signature"] = json!({
            "algorithm": key.algorithm(), "key_id": key.key_id(), "value": to_hex(&key.sign(&message)),
        });
        let index = json!([{"id": "cnc", "app": "cnc", "format": "1.0", "app_version": "0.1.0",
                            "content_hash": record["content_hash"]}]);
        raw_project(
            &path,
            &project_json(index),
            &[
                ("cnc/a.json", file.clone()),
                ("cnc/branch.json", canon(&record)),
            ],
        );
        let wanted: Vec<_> = expected.into_iter().map(|c| found(c, "cnc")).collect();
        assert_eq!(findings(&path), wanted, "{named}");
    }
}

#[test]
fn a_list_of_a_folder_does_not_read_every_byte_and_opening_does() {
    let dir = tempdir().unwrap();
    let path = synthetic(dir.path()).path().to_owned();
    // other content in one entry, with the headers of the archive right and the integrity record old
    let same_length = canon(&json!({"power": 31}));
    repack(&path, 6, Some(("laser/logo.json", &same_length)));
    let listed = list_folder(dir.path()).unwrap();
    let view = listed.projects[0].listing.as_ref().unwrap();
    assert!(view.branches.iter().any(|b| b.id == "laser"));
    let error = Project::open(&path, &OpenOptions::default()).err().unwrap();
    assert_eq!(error.code(), Some(PkgCode::Integrity));
}

fn lot(signature: Option<Value>, operator: &str) -> Vec<(&'static str, Vec<u8>)> {
    let record = json!({"schema": 1, "lot": "lot-1", "project_id": "raw", "quantity": 1});
    let unit = json!({"serial": "A1", "result": "pass", "operator": operator});
    let mut units = canon(&unit);
    if units.last() != Some(&b'\n') {
        units.push(b'\n');
    }
    let mut files = vec![
        ("lots/lot-1/lot.json", canon(&record)),
        ("lots/lot-1/units.jsonl", units),
    ];
    if let Some(signature) = signature {
        files.push(("lots/lot-1/signature.json", canon(&signature)));
    }
    files
}

#[test]
fn a_lot_holds_codes_and_its_signature_covers_its_files() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("lot.eh3d");
    made(&path, &[("production", lot(None, "OP-07"))], json!({}));
    assert_eq!(findings(&path), []);
    // a person is named by a code, never by a name
    made(
        &path,
        &[("production", lot(None, "Somebody Here"))],
        json!({}),
    );
    assert_eq!(
        findings(&path),
        [found(PkgCode::BranchRecord, "production")]
    );

    let key = ToySigner("owner");
    let rows: Vec<Value> = lot(None, "OP-07")
        .iter()
        .map(|(n, b)| json!([n.trim_start_matches("lots/lot-1/"), b.len(), sha256_hex(b)]))
        .collect();
    let covered = json!({"files": rows, "lot": "lot-1", "project_id": "raw"});
    let message = signing_message("eh3d-lot-signature-v1", &covered);
    let signature = json!({"algorithm": key.algorithm(), "key_id": key.key_id(),
                           "value": to_hex(&key.sign(&message))});
    made(
        &path,
        &[("production", lot(Some(signature.clone()), "OP-07"))],
        json!({}),
    );
    assert_eq!(findings(&path), []);
    made(
        &path,
        &[("production", lot(Some(signature), "OP-08"))],
        json!({}),
    );
    assert_eq!(
        findings(&path),
        [found(PkgCode::SignatureInvalid, "production")]
    );
}

fn release(profile: &str, marked: &[&str]) -> Vec<(&'static str, Vec<u8>)> {
    let record = json!({
        "schema": 1, "id": "0190a1b2-c3d4-7e5f-8a6b-001122334455", "profile": profile,
        "project_id": "raw", "marked": marked,
        "source": {"content_hash": "00".repeat(32), "branches": []},
    });
    vec![("release.json", canon(&record))]
}

#[test]
fn editable_sources_leave_in_a_package_only_when_marked() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("package.eh3d");
    for (profile, marked, ok) in [
        ("ems", &[][..], false),
        ("ems", &["code"][..], true),
        ("developer", &[][..], true),
    ] {
        let code = vec![("src/main.c", b"int main(void){return 0;}".to_vec())];
        made(
            &path,
            &[("code", code), ("common", release(profile, marked))],
            json!({}),
        );
        let wanted = if ok {
            vec![]
        } else {
            vec![found(PkgCode::BranchRecord, "common")]
        };
        assert_eq!(findings(&path), wanted, "{profile} {marked:?}");
    }
}

#[test]
fn an_elf_image_of_a_package_has_no_symbols() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("elf.eh3d");
    // an ELF64 header with no table of sections, and one that only starts as ELF does
    let mut clean = vec![0u8; 64];
    clean[..6].copy_from_slice(&[0x7f, b'E', b'L', b'F', 2, 1]);
    for (image, ok) in [(clean, true), (b"\x7fELF cut short".to_vec(), false)] {
        let record = json!({"schema": 1, "targets": [{
            "id": "main", "component": {"chip": "example"}, "interface": "uart", "steps": [],
            "images": [{"id": "app", "file": "images/app.img", "kind": "other", "version": "1",
                        "size": image.len(), "sha256": sha256_hex(&image)}],
        }]});
        let firmware = vec![("firmware.json", canon(&record)), ("images/app.img", image)];
        // outside a package the image is not looked at
        made(&path, &[("firmware", firmware.clone())], json!({}));
        assert_eq!(findings(&path), []);
        made(
            &path,
            &[("common", release("ems", &[])), ("firmware", firmware)],
            json!({}),
        );
        let wanted = if ok {
            vec![]
        } else {
            vec![found(PkgCode::BranchRecord, "firmware")]
        };
        assert_eq!(findings(&path), wanted);
    }
}

#[test]
fn a_copy_taken_from_a_source_branch_is_a_source_of_the_package() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("taken.eh3d");
    for (file, word) in [
        ("taken/cad/case.step", "cad"),
        ("taken/code/src/main.c", "code"),
        ("taken/mesh3d/origin/part.f3d", "origin"),
    ] {
        for (marked, ok) in [(&[][..], false), (&[word][..], true)] {
            let pcb = vec![(file, b"source".to_vec())];
            made(
                &path,
                &[("common", release("ems", marked)), ("pcb", pcb)],
                json!({}),
            );
            let wanted = if ok {
                vec![]
            } else {
                vec![found(PkgCode::BranchRecord, "common")]
            };
            assert_eq!(findings(&path), wanted, "{file} {marked:?}");
        }
    }
}
