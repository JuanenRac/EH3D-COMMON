// =============================================================================
// EH3D-COMMON - crates/project/tests/manufacture.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The six branches of manufacture: each is read from the vectors of the specification, written again into a new
//! project and read back the same, with the members this version does not know; a private key is never written.

mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use eh3d_project::manufacture::{
    self, Assembly, Code, Content, Firmware, Lot, LotRecord, Product, Record, TestPlan, Unit,
    BRANCHES,
};
use eh3d_project::{
    BranchUpdate, Checks, Ed25519Signer, OpenOptions, Project, SaveOptions, Writer,
};
use serde_json::{json, Value};
use support::new_project;
use tempfile::tempdir;

const VECTORS: [&str; 7] = [
    "code-and-firmware",
    "assembly",
    "test-plan",
    "product",
    "production-lot",
    "return-package",
    "factory-package",
];

fn vector(name: &str) -> Project {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/spec-1.1")
        .join(format!("{name}.eh3d"));
    Project::open(&path, &OpenOptions::default()).unwrap()
}

fn errors(project: &mut Project) -> Vec<String> {
    project
        .diagnose(&Checks::default())
        .into_iter()
        .filter(eh3d_project::Finding::is_error)
        .map(|f| format!("{} {}", f.code, f.detail))
        .collect()
}

/// Reads the record of a branch of a vector, writes it into a new project and compares what comes back.
fn round_trip<R: Record + Clone + PartialEq + std::fmt::Debug>(source: &mut Project) -> bool {
    let name = format!("{}.json", R::BRANCH);
    let Some(content) = manufacture::read::<R>(source).unwrap() else {
        return false;
    };
    let original: Value =
        serde_json::from_slice(&source.read_entry(R::BRANCH, &name).unwrap()).unwrap();
    assert_eq!(serde_json::to_value(&content.record).unwrap(), original);
    let dir = tempdir().unwrap();
    let mut written = manufacture::write(
        new_project(dir.path()),
        &content,
        "0.0.1",
        &SaveOptions::default(),
    )
    .unwrap();
    assert_eq!(errors(&mut written), Vec::<String>::new());
    let again: Content<R> = manufacture::read(&mut written).unwrap().unwrap();
    assert_eq!(again, content);
    true
}

#[test]
fn every_branch_of_the_vectors_is_read_written_and_read_the_same() {
    let mut done = BTreeMap::new();
    for name in VECTORS {
        let mut source = vector(name);
        for (branch, found) in [
            ("code", round_trip::<Code>(&mut source)),
            ("firmware", round_trip::<Firmware>(&mut source)),
            ("assembly", round_trip::<Assembly>(&mut source)),
            ("test", round_trip::<TestPlan>(&mut source)),
            ("product", round_trip::<Product>(&mut source)),
        ] {
            if found {
                *done.entry(branch).or_insert(0) += 1;
            }
        }
        let lots = manufacture::read_lots(&mut source).unwrap();
        if lots.is_empty() {
            continue;
        }
        // the lots keep their bytes, their signature included
        let files = manufacture::read_files(&mut source, "production")
            .unwrap()
            .unwrap();
        let dir = tempdir().unwrap();
        let mut target = new_project(dir.path());
        // the record of a lot names its project
        if target.record().id != source.record().id {
            let id = source.record().id.clone();
            target = project_with_id(dir.path(), &id);
        }
        let mut written = manufacture::write_files(
            target,
            "production",
            files.clone(),
            "0.0.1",
            &SaveOptions::default(),
        )
        .unwrap();
        assert_eq!(errors(&mut written), Vec::<String>::new());
        assert_eq!(manufacture::read_lots(&mut written).unwrap(), lots);
        assert_eq!(
            manufacture::read_files(&mut written, "production")
                .unwrap()
                .unwrap(),
            files
        );
        *done.entry("production").or_insert(0) += 1;
    }
    for branch in BRANCHES {
        assert!(done.contains_key(branch), "no vector holds {branch}");
    }
}

fn project_with_id(dir: &Path, id: &str) -> Project {
    Project::create(
        &dir.join("owner.eh3d"),
        eh3d_project::NewProject {
            id: id.to_owned(),
            name: "Owner".into(),
            units: "millimetres".into(),
            created: None,
        },
        &OpenOptions::default(),
        &eh3d_container::AtomicOptions::default(),
    )
    .unwrap()
}

fn code_content(extra_file: Option<(&str, &[u8])>) -> Content<Code> {
    let record: Code = serde_json::from_value(json!({"schema": 1, "later": [1], "projects": [{
        "id": "app", "name": "App", "x-note": {"a": 1},
        "build": {"toolchain": [{"name": "gcc", "version": "1", "flags": "-O2"}], "command": "make", "env": null},
    }]}))
    .unwrap();
    let mut files = BTreeMap::new();
    files.insert("src/app/main.c".to_owned(), b"int main(void){}".to_vec());
    if let Some((name, bytes)) = extra_file {
        files.insert(name.to_owned(), bytes.to_vec());
    }
    Content { record, files }
}

#[test]
fn members_this_version_does_not_know_are_kept() {
    let dir = tempdir().unwrap();
    let content = code_content(None);
    let mut project = manufacture::write(
        new_project(dir.path()),
        &content,
        "0.0.1",
        &SaveOptions::default(),
    )
    .unwrap();
    let mut read: Content<Code> = manufacture::read(&mut project).unwrap().unwrap();
    read.record.projects[0].name = "Renamed".into();
    let mut project = manufacture::write(project, &read, "0.0.2", &SaveOptions::default()).unwrap();
    let text = project.read_entry("code", "code.json").unwrap();
    let value: Value = serde_json::from_slice(&text).unwrap();
    assert!(text.ends_with(b"\n"));
    assert_eq!(value["later"], json!([1]));
    assert_eq!(value["projects"][0]["x-note"], json!({"a": 1}));
    assert_eq!(value["projects"][0]["build"]["env"], Value::Null);
    assert_eq!(
        value["projects"][0]["build"]["toolchain"][0]["flags"],
        "-O2"
    );
    assert_eq!(value["projects"][0]["name"], "Renamed");
}

#[test]
fn a_private_key_is_never_written() {
    // put together so that this source can itself be stored in a project
    let pem = format!("-----BEGIN {}-----\n", ["PRIVATE", "KEY"].join(" "));
    let ours = ["eh3d", "ed25519", "secret", "v1"].join("-");
    for (name, bytes) in [
        ("src/app/device.pem", pem.as_bytes()),
        ("src/app/notes.txt", pem.as_bytes()),
        ("src/app/old.txt", ours.as_bytes()),
        ("src/app/release.jks", b"\xfe\xed\xfe\xed".as_slice()),
    ] {
        let dir = tempdir().unwrap();
        let content = code_content(Some((name, bytes)));
        let typed = manufacture::write(
            new_project(dir.path()),
            &content,
            "0.0.1",
            &SaveOptions::default(),
        );
        assert!(typed.is_err(), "{name}");
        // nor through the plain save of a branch
        let dir = tempdir().unwrap();
        let update = BranchUpdate::new("code", "1.0", "0.0.1").with_entry(name, bytes);
        let plain = new_project(dir.path()).save_branch(
            &Writer::for_app("code"),
            update,
            &SaveOptions::default(),
        );
        assert!(plain.is_err(), "{name}");
        let kept = Project::open(&dir.path().join("synthetic.eh3d"), &OpenOptions::default());
        assert!(kept.unwrap().branch("code").is_none());
    }
}

#[test]
fn a_record_that_would_be_reported_is_not_written_and_firmware_never_depends_on_code() {
    let dir = tempdir().unwrap();
    let mut content = code_content(None);
    content.record.schema = 2;
    assert!(manufacture::write(
        new_project(dir.path()),
        &content,
        "0.0.1",
        &SaveOptions::default()
    )
    .is_err());
    let mut source = vector("code-and-firmware");
    let firmware = manufacture::read::<Firmware>(&mut source).unwrap().unwrap();
    let dir = tempdir().unwrap();
    let written = manufacture::write(
        new_project(dir.path()),
        &firmware,
        "0.0.1",
        &SaveOptions::default(),
    )
    .unwrap();
    let record = written.branch("firmware").unwrap().record.clone().unwrap();
    assert!(record.depends.iter().all(|d| d.branch != "code"));
}

#[test]
fn a_lot_keeps_the_others_is_replaced_only_on_purpose_and_can_be_signed() {
    let dir = tempdir().unwrap();
    let project = new_project(dir.path());
    let lot = |name: &str, serial: &str| {
        let lot = Lot {
            record: LotRecord {
                schema: 1,
                lot: name.into(),
                project_id: project.record().id.clone(),
                quantity: 1,
                ..LotRecord::default()
            },
            units: vec![Unit {
                serial: serial.into(),
                result: "pass".into(),
                operator: Some("OP-07".into()),
                ..Unit::default()
            }],
            issues: Vec::new(),
        };
        BTreeMap::from([(name.to_owned(), lot.to_files().unwrap())])
    };
    let (first, second, changed) = (lot("lot-1", "A"), lot("lot-2", "B"), lot("lot-1", "C"));
    let signer = Ed25519Signer::from_seed(&[7; 32]);
    let options = SaveOptions::default();
    let project =
        manufacture::write_lots(project, first.clone(), false, Some(&signer), "1", &options)
            .unwrap();
    let mut project = manufacture::write_lots(project, second, false, None, "1", &options).unwrap();
    assert_eq!(errors(&mut project), Vec::<String>::new());
    assert_eq!(manufacture::read_lots(&mut project).unwrap().len(), 2);
    assert!(project
        .read_entry("production", "lots/lot-1/signature.json")
        .is_ok());
    let refused = manufacture::write_lots(project, changed.clone(), false, None, "1", &options);
    assert!(refused.is_err());
    let project = Project::open(&dir.path().join("synthetic.eh3d"), &OpenOptions::default());
    let mut project =
        manufacture::write_lots(project.unwrap(), changed, true, None, "1", &options).unwrap();
    let lots = manufacture::read_lots(&mut project).unwrap();
    assert_eq!(lots["lot-1"].units[0].serial, "C");
    assert_eq!(lots["lot-2"].units[0].serial, "B");
}

fn run(args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_eh3d-project"))
        .args(args)
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.code(), text)
}

#[test]
fn the_command_creates_lists_and_validates() {
    let dir = tempdir().unwrap();
    let at = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
    let file = at("p.eh3d");
    assert_eq!(run(&["new", &file, "--name", "Test"]).0, Some(0));

    let tree = dir.path().join("tree");
    std::fs::create_dir_all(tree.join("src/app/target")).unwrap();
    std::fs::write(tree.join("src/app/main.c"), "int main(void){}").unwrap();
    std::fs::write(tree.join("src/app/target/out.o"), "built").unwrap();
    let content = code_content(None);
    std::fs::write(
        tree.join("code.json"),
        manufacture::record_bytes(&content.record).unwrap(),
    )
    .unwrap();

    let lock = at("Cargo.lock");
    std::fs::write(
        &lock,
        "[[package]]\nname = \"made-up-crate\"\nversion = \"9.9.9\"\nsource = \"registry+x\"\n",
    )
    .unwrap();
    let inventory = tree
        .join("inventory.cdx.json")
        .to_string_lossy()
        .into_owned();
    let (code, text) = run(&[
        "inventory",
        "--out",
        &inventory,
        "--cargo",
        &lock,
        "--cargo-home",
        &at("no-home"),
    ]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("unknown licence: made-up-crate"), "{text}");
    // the same name again is refused and the file is left as it is, the project file too
    for taken in [&inventory, &file] {
        let before = std::fs::read(taken).unwrap();
        let (code, text) = run(&["inventory", "--out", taken, "--cargo", &lock]);
        assert_eq!(code, Some(1), "{text}");
        assert_eq!(std::fs::read(taken).unwrap(), before);
    }

    let tree = at("tree");
    let (code, text) = run(&["fabrication", "create", &file, "code", &tree]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("left out src/app/target/"), "{text}");
    assert_eq!(
        run(&["fabrication", "create", &file, "code", &tree]).0,
        Some(1)
    );
    let (code, text) = run(&["fabrication", "list", &file, "--json"]);
    assert_eq!(code, Some(0));
    let listed: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(listed[0]["id"], "code");
    assert_eq!(listed[0]["files"], 3);
    let (code, text) = run(&["fabrication", "validate", &file]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("VALIDATE=PASS"));
    assert!(text.contains("unknown licence"), "{text}");

    // writing a branch into a signed project says that the signature goes
    let key = at("studio.key");
    assert_eq!(run(&["keygen", &key, "--no-password"]).0, Some(0));
    assert_eq!(run(&["sign", &file, "--key", &key, "--project"]).0, Some(0));
    let (code, text) = run(&["fabrication", "create", &file, "code", &tree, "--replace"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(
        text.contains("the signature of the project was removed"),
        "{text}"
    );
}
