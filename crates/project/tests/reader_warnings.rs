// =============================================================================
// EH3D-COMMON - crates/project/tests/reader_warnings.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The warnings `EH3D-PKG-027` to `030`, what a writer does with names and the preview picture, and that the files
//! written before them still open without a new finding.

mod support;

use std::path::{Path, PathBuf};

use eh3d_container::{AtomicOptions, PkgCode};
use eh3d_project::export::{plan, ExportOptions, Profile};
use eh3d_project::{
    BranchUpdate, Checks, Ed25519Keyring, Finding, OpenOptions, Project, SaveOptions, Writer,
};
use serde_json::{json, Value};
use support::*;
use tempfile::tempdir;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n made up";

fn open(path: &Path) -> Project {
    Project::open(path, &OpenOptions::default()).unwrap()
}

fn found(project: &mut Project) -> Vec<(PkgCode, Option<String>)> {
    project
        .diagnose(&Checks::default())
        .into_iter()
        .map(|f| (f.code, f.branch))
        .collect()
}

fn of(code: PkgCode, branch: &str) -> (PkgCode, Option<String>) {
    (code, Some(branch.to_owned()))
}

/// A project with `cnc` and the entries `extra` besides it; `head` adds members to `project.json`.
fn raw(dir: &Path, head: Value, extra: &[(&str, Vec<u8>)]) -> PathBuf {
    let part: &[u8] = b"a part";
    let (record, content) = branch_json("cnc", &[("part.txt", part)], json!({}));
    let mut project = project_json(json!([{
        "id": "cnc", "app": "cnc", "format": "1.0", "app_version": "0.1.0", "content_hash": content,
    }]));
    if let (Value::Object(p), Value::Object(h)) = (&mut project, head) {
        p.extend(h);
    }
    let mut entries = vec![("cnc/branch.json", record), ("cnc/part.txt", part.to_vec())];
    entries.extend(extra.iter().cloned());
    let path = dir.join("raw.eh3d");
    raw_project(&path, &project, &entries);
    path
}

#[test]
fn a_name_that_not_every_system_holds_is_told_and_not_added_nor_taken_out() {
    let dir = tempdir().unwrap();
    let path = raw(
        dir.path(),
        json!({}),
        &[("x-a/what?.txt", vec![1]), ("x-a/plain.txt", vec![2])],
    );
    let mut project = open(&path);
    assert_eq!(found(&mut project), [of(PkgCode::AwkwardName, "x-a")]);

    let out = dir.path().join("taken");
    assert_eq!(project.extract_branch("x-a", &out).unwrap(), 1);
    assert_eq!(project.left_out_of_extraction("x-a"), ["what?.txt"]);

    let update = BranchUpdate::new("cnc", "1.0", "0.1.0").with_entry("photo\u{202e}gnp.txt", b"a");
    let refused = project
        .save_branch(&Writer::for_app("cnc"), update, &SaveOptions::default())
        .err()
        .unwrap();
    assert!(refused.to_string().contains("\\u{202e}"), "{refused}");

    // the name that is there stays when another branch is written
    let update = BranchUpdate::new("cnc", "1.0", "0.1.0").with_entry("part.txt", b"another");
    let mut saved = open(&path)
        .save_branch(&Writer::for_app("cnc"), update, &SaveOptions::default())
        .unwrap();
    assert_eq!(found(&mut saved), [of(PkgCode::AwkwardName, "x-a")]);
}

#[test]
fn the_list_of_x_folders_is_compared_only_under_a_signature() {
    let dir = tempdir().unwrap();
    let old = json!({"extensions": [{"id": "x-gone", "content_hash": "1".repeat(64)}]});
    let path = raw(dir.path(), old, &[("x-new/data.bin", vec![1])]);
    let mut project = open(&path);
    assert_eq!(found(&mut project), []);

    // signed here the list is brought up to date and nothing is left to tell
    let mut signed = project
        .sign_project(&ToySigner("owner"), &SaveOptions::default())
        .unwrap();
    assert_eq!(found(&mut signed), []);
}

#[test]
fn a_signature_adds_an_empty_list_when_there_is_no_x_folder() {
    let dir = tempdir().unwrap();
    let mut signed = open(&raw(dir.path(), json!({"extensions": null}), &[]))
        .sign_project(&ToySigner("owner"), &SaveOptions::default())
        .unwrap();
    assert_eq!(signed.record().extra["extensions"], json!([]));
    assert_eq!(found(&mut signed), []);
}

#[test]
fn an_old_list_that_was_signed_is_a_warning_and_the_signature_holds() {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/extensions");
    let mut project = open(&data.join("stale-list-0.5.5.eh3d"));
    assert_eq!(found(&mut project), [(PkgCode::ExtensionsDiffer, None)]);
    let ring = Ed25519Keyring::new();
    let checks = Checks {
        verifier: Some(&ring),
        ..Checks::default()
    };
    assert!(!project.diagnose(&checks).iter().any(Finding::is_error));
}

#[test]
fn a_project_without_the_list_of_branches_is_refused() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("raw.eh3d");
    let mut project = project_json(json!([]));
    project.as_object_mut().unwrap().remove("branches");
    raw_project(&path, &project, &[]);
    let error = Project::open(&path, &OpenOptions::default()).err().unwrap();
    assert!(error.to_string().contains("list of branches"), "{error}");
}

#[test]
fn an_unsafe_attachment_name_is_a_warning() {
    let dir = tempdir().unwrap();
    let bytes: &[u8] = b"a note";
    let sha = eh3d_container::sha256_hex(bytes);
    let index = canon(&json!({"schema": 1, "attachments": [{
        "sha256": sha, "name": "a, b.txt", "size": 6, "kind": "text", "storage": "inside",
    }]}));
    let blob = format!("blobs/{sha}/00000");
    let (record, content) = branch_json(
        "attachments",
        &[("index.json", &index), (&blob, bytes)],
        json!({}),
    );
    let project = project_json(json!([{
        "id": "attachments", "app": "attachments", "format": "1.0", "app_version": "0.1.0",
        "content_hash": content,
    }]));
    let path = dir.path().join("raw.eh3d");
    let entry = format!("attachments/{blob}");
    raw_project(
        &path,
        &project,
        &[
            ("attachments/branch.json", record),
            ("attachments/index.json", index),
            (&entry, bytes.to_vec()),
        ],
    );
    assert_eq!(
        found(&mut open(&path)),
        [of(PkgCode::AwkwardName, "attachments")]
    );
}

fn with_preview(dir: &Path, picture: &[u8]) -> Project {
    let meta = canon(&json!({"schema": 1, "preview": "preview/board.png"}));
    let update = BranchUpdate::new("common", "1.0", "0.1.0")
        .with_entry("meta/meta.json", &meta)
        .with_entry("preview/board.png", picture);
    let project = save(new_project(dir), "any", update, "2000-01-01T00:00:01Z");
    let update =
        BranchUpdate::new("manufacturing", "1.0", "0.1.0").with_entry("project.json", b"{}");
    let project = save(project, "manufacturing", update, "2000-01-01T00:00:02Z");
    let update = BranchUpdate::new("pcb", "1.0", "0.1.0").with_entry("board.txt", b"board");
    save(project, "pcb", update, "2000-01-01T00:00:03Z")
}

#[test]
fn a_preview_that_is_not_a_picture_is_a_warning() {
    let dir = tempdir().unwrap();
    let mut good = with_preview(dir.path(), PNG);
    assert_eq!(good.preview().as_deref(), Some("preview/board.png"));
    assert_eq!(found(&mut good), []);
    let dir = tempdir().unwrap();
    let mut bad = with_preview(dir.path(), b"<svg/>");
    assert_eq!(found(&mut bad), [of(PkgCode::PreviewUnusable, "common")]);
}

#[test]
fn the_preview_is_removed_when_asked() {
    let dir = tempdir().unwrap();
    let mut project = with_preview(dir.path(), PNG)
        .remove_preview(&SaveOptions::default())
        .unwrap();
    assert_eq!(project.preview(), None);
    assert!(!project
        .branch("common")
        .unwrap()
        .files
        .contains_key("preview/board.png"));
    assert_eq!(found(&mut project), []);
}

#[test]
fn an_export_that_leaves_a_branch_behind_leaves_the_preview() {
    for keep in [false, true] {
        let dir = tempdir().unwrap();
        let mut project = with_preview(dir.path(), PNG);
        let mut options = ExportOptions::new(Profile::of_suite("pcb-fab").unwrap());
        options.keep_preview = keep;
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
        assert!(written.branch("pcb").is_none());
        assert_eq!(written.preview().is_some(), keep);
        assert_eq!(found(&mut written), []);
    }
}

#[test]
fn the_files_of_earlier_versions_open_without_a_new_warning() {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let mut files = vec![
        data.join("synthetic.eh3d"),
        data.join("encrypted-vector.eh3d"),
    ];
    for entry in std::fs::read_dir(data.join("spec-1.1")).unwrap() {
        files.push(entry.unwrap().path());
    }
    for file in files {
        let codes: Vec<PkgCode> = open(&file)
            .diagnose(&Checks::default())
            .iter()
            .map(|f| f.code)
            .filter(|c| c.number() >= 27)
            .collect();
        assert_eq!(codes, [], "{}", file.display());
    }
}

#[test]
fn units_that_do_not_fit_their_plan_are_a_warning() {
    let plan = canon(
        &json!({"schema": 1, "plan": {"id": "board", "version": 1}, "steps": [
            {"id": "volts", "title": {"en": "Volts"}, "kind": "measure", "min": 3.0, "max": 3.6},
        ]}),
    );
    for (value, expected) in [(json!(3.3), false), (json!(9), true), (json!("3.3"), true)] {
        let dir = tempdir().unwrap();
        let lot = canon(&json!({"schema": 1, "lot": "l1", "project_id": "raw", "quantity": 1}));
        let mut unit = canon(&json!({"serial": "1", "result": "pass", "test": {
            "plan": "board", "version": 1, "steps": [{"id": "volts", "pass": true, "value": value}],
        }}));
        unit.retain(|&b| b != b'\n');
        unit.push(b'\n');
        let (test_record, test_hash) = branch_json("test", &[("test.json", &plan)], json!({}));
        let (lot_record, lot_hash) = branch_json(
            "production",
            &[("lots/l1/lot.json", &lot), ("lots/l1/units.jsonl", &unit)],
            json!({}),
        );
        let line = |id: &str, hash: &str| json!({"id": id, "app": id, "format": "1.0", "app_version": "0.1.0", "content_hash": hash});
        let path = dir.path().join("raw.eh3d");
        raw_project(
            &path,
            &project_json(json!([
                line("production", &lot_hash),
                line("test", &test_hash)
            ])),
            &[
                ("production/branch.json", lot_record),
                ("production/lots/l1/lot.json", lot),
                ("production/lots/l1/units.jsonl", unit),
                ("test/branch.json", test_record),
                ("test/test.json", plan.clone()),
            ],
        );
        let findings = found(&mut open(&path));
        // a record that is not sound on its own stops the comparison, so there must be none
        assert!(
            findings.iter().all(|f| f.0 != PkgCode::BranchRecord),
            "{findings:?}"
        );
        assert_eq!(
            findings.contains(&of(PkgCode::ManufactureDisagrees, "production")),
            expected,
            "{value}"
        );
    }
}
