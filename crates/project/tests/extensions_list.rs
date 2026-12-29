// =============================================================================
// EH3D-COMMON - crates/project/tests/extensions_list.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The member `extensions` of `project.json`, which lists the `x-` folders and their hashes: what is signed or
//! exported never keeps an old list, and a file signed with one is still read as before.

mod support;

use std::path::{Path, PathBuf};

use eh3d_container::{sha256_hex, AtomicOptions};
use eh3d_project::export::{plan, ExportOptions, Profile};
use eh3d_project::records::from_hex;
use eh3d_project::{
    branch_content_hash, Checks, Ed25519Keyring, OpenOptions, Project, SaveOptions, SignatureStatus,
};
use serde_json::{json, Value};
use support::*;
use tempfile::tempdir;

fn open(path: &Path) -> Project {
    Project::open(path, &OpenOptions::default()).unwrap()
}

fn hash(name: &str, bytes: &[u8]) -> String {
    branch_content_hash([(name, bytes.len() as u64, sha256_hex(bytes).as_str())])
}

/// A project with `cnc` and the folder `x-new`, whose record states `extensions` as given.
fn raw(dir: &Path, extensions: Option<Value>) -> PathBuf {
    let part: &[u8] = b"a part";
    let (record, content) = branch_json("cnc", &[("part.txt", part)], json!({}));
    let mut head = project_json(json!([{
        "id": "cnc", "app": "cnc", "format": "1.0", "app_version": "0.1.0", "content_hash": content,
    }]));
    if let Some(value) = extensions {
        head["extensions"] = value;
    }
    let path = dir.join("raw.eh3d");
    raw_project(
        &path,
        &head,
        &[
            ("cnc/branch.json", record),
            ("cnc/part.txt", part.to_vec()),
            ("x-new/data.bin", vec![1]),
        ],
    );
    path
}

fn signed(path: &Path) -> Project {
    open(path)
        .sign_project(&ToySigner("owner"), &SaveOptions::default())
        .unwrap()
}

fn assert_valid(project: &Project) {
    assert_eq!(
        project.project_signature(Some(&ToyVerifier(vec!["owner"]))),
        SignatureStatus::Valid("owner".into())
    );
}

/// What a program that did not know the member left behind: a folder that is gone and no line for the new one.
fn stale() -> Value {
    json!([{"id": "x-gone", "content_hash": "1".repeat(64)}])
}

#[test]
fn signing_brings_the_list_up_to_date() {
    let dir = tempdir().unwrap();
    let project = signed(&raw(dir.path(), Some(stale())));
    assert_eq!(
        project.record().extra["extensions"],
        json!([{"id": "x-new", "content_hash": hash("data.bin", &[1])}])
    );
    assert_valid(&project);
}

#[test]
fn a_line_that_stays_keeps_what_this_version_does_not_know() {
    let dir = tempdir().unwrap();
    let old = json!([{"id": "x-new", "content_hash": "0".repeat(64), "note": "kept"}]);
    let project = signed(&raw(dir.path(), Some(old)));
    assert_eq!(
        project.record().extra["extensions"],
        json!([{"id": "x-new", "content_hash": hash("data.bin", &[1]), "note": "kept"}])
    );
    assert_valid(&project);
}

#[test]
fn a_record_without_the_member_gets_it_and_another_shape_is_kept() {
    let dir = tempdir().unwrap();
    let project = signed(&raw(dir.path(), None));
    assert_eq!(
        project.record().extra["extensions"],
        json!([{"id": "x-new", "content_hash": hash("data.bin", &[1])}])
    );
    assert_valid(&project);
    for other in [
        Some(json!({})),
        Some(json!("text")),
        Some(json!([1, 2])),
        Some(json!([{"name": "not ours"}])),
    ] {
        let dir = tempdir().unwrap();
        let project = signed(&raw(dir.path(), other.clone()));
        assert_eq!(project.record().extra.get("extensions"), other.as_ref());
        assert_valid(&project);
    }
}

#[test]
fn an_export_lists_only_the_folders_that_leave() {
    for included in [false, true] {
        let dir = tempdir().unwrap();
        let source = raw(dir.path(), Some(stale()));
        let mut project = open(&source);
        let mut options = ExportOptions::new(Profile::of_suite("developer").unwrap());
        if included {
            options.include.insert("x-new".into());
        }
        let package = plan(&mut project, &options).unwrap();
        let out = dir.path().join("out.eh3d");
        let mut written = package
            .write(
                project,
                &out,
                &ToySigner("owner"),
                false,
                &AtomicOptions::default(),
            )
            .unwrap();
        let expected = if included {
            json!([{"id": "x-new", "content_hash": hash("data.bin", &[1])}])
        } else {
            json!([])
        };
        assert_eq!(written.branch("x-new").is_some(), included);
        assert_eq!(written.record().extra["extensions"], expected);
        assert_valid(&written);
        // the package verifies, and release.json never states a folder as a branch that is included
        let errors: Vec<String> = written
            .diagnose(&Checks::default())
            .into_iter()
            .filter(eh3d_project::Finding::is_error)
            .map(|f| format!("{} {}", f.code, f.detail))
            .collect();
        assert_eq!(errors, Vec::<String>::new(), "included: {included}");
        let release: Value =
            serde_json::from_slice(&written.read_entry("common", "release.json").unwrap()).unwrap();
        let stated: Vec<(&str, bool)> = release["source"]["branches"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|b| b["id"] == "x-new")
            .map(|b| ("x-new", b["included"].as_bool().unwrap()))
            .collect();
        let expected = if included {
            vec![]
        } else {
            vec![("x-new", false)]
        };
        assert_eq!(stated, expected);
    }
}

/// A file written and signed by version 0.5.5, whose export left `x-other` out and kept it in the list.
#[test]
fn a_file_signed_with_an_old_list_is_read_as_before() {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/extensions");
    let public = std::fs::read_to_string(data.join("stale-list-0.5.5.pub")).unwrap();
    let public = from_hex(public.split_whitespace().nth(1).unwrap()).unwrap();
    let mut ring = Ed25519Keyring::new();
    ring.add(&public.try_into().unwrap()).unwrap();
    let dir = tempdir().unwrap();
    let copy = dir.path().join("old.eh3d");
    std::fs::copy(data.join("stale-list-0.5.5.eh3d"), &copy).unwrap();
    let before = std::fs::read(&copy).unwrap();

    let mut project = open(&copy);
    assert!(matches!(
        project.project_signature(Some(&ring)),
        SignatureStatus::Valid(_)
    ));
    assert!(!project
        .diagnose(&Checks::default())
        .iter()
        .any(eh3d_project::Finding::is_error));
    assert_eq!(project.record().extra["extensions"][0]["id"], "x-other");
    assert!(project.branch("x-other").is_none());
    assert_eq!(std::fs::read(&copy).unwrap(), before);
}
