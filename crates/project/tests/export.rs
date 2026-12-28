// =============================================================================
// EH3D-COMMON - crates/project/tests/export.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! From a project to a package of each profile and back with the results of a lot, by the command line. The records
//! are those of the vectors of the specification; everything else is made up for the test.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use eh3d_project::export::PROFILES;
use eh3d_project::manufacture;
use eh3d_project::{
    BranchUpdate, Checks, NewProject, OpenOptions, Project, SaveOptions, SignatureStatus, Writer,
};
use serde_json::{json, Value};
use tempfile::tempdir;

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_eh3d-project"))
        .args(args)
        .output()
        .unwrap()
}

fn said(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn ok(args: &[&str]) -> String {
    let o = run(args);
    assert_eq!(o.status.code(), Some(0), "{args:?}: {}", said(&o));
    said(&o)
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn open(path: &Path) -> Project {
    Project::open(path, &OpenOptions::default()).unwrap()
}

fn errors(project: &mut Project) -> Vec<String> {
    project
        .diagnose(&Checks::default())
        .into_iter()
        .filter(eh3d_project::Finding::is_error)
        .map(|f| format!("{} {}", f.code, f.detail))
        .collect()
}

fn vector(name: &str, branch: &str) -> (String, BTreeMap<String, Vec<u8>>) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/spec-1.1")
        .join(format!("{name}.eh3d"));
    let mut project = open(&path);
    let files = manufacture::read_files(&mut project, branch)
        .unwrap()
        .unwrap();
    (project.record().id.clone(), files)
}

/// A 32 bit executable that holds only a symbol table and the names of its sections.
fn elf() -> Vec<u8> {
    let names = b"\0.symtab\0.shstrtab\0";
    let mut out = vec![0u8; 52];
    out[..7].copy_from_slice(&[0x7f, b'E', b'L', b'F', 1, 1, 1]);
    out.extend_from_slice(names);
    out.extend_from_slice(b"a_secret_symbol.");
    out.resize(out.len().next_multiple_of(4), 0);
    let table = out.len();
    out.resize(table + 3 * 40, 0);
    let mut put = |at: usize, value: u32, width: usize| {
        out[at..at + width].copy_from_slice(&value.to_le_bytes()[..width]);
    };
    put(16, 2, 2);
    put(32, table as u32, 4);
    put(46, 40, 2);
    put(48, 3, 2);
    put(50, 2, 2);
    for (index, name, kind, offset, size) in
        [(1, 1, 2, 52 + names.len(), 16), (2, 9, 3, 52, names.len())]
    {
        let at = table + index * 40;
        put(at, name, 4);
        put(at + 4, kind, 4);
        put(at + 16, offset as u32, 4);
        put(at + 20, size as u32, 4);
    }
    out
}

/// The project of the owner: code, firmware with an ELF image, a design with its imported original.
fn owner(dir: &Path) -> PathBuf {
    let (id, _) = vector("return-package", "production");
    let path = dir.join("owner.eh3d");
    let mut project = Project::create(
        &path,
        NewProject {
            id,
            name: "Synthetic test project".into(),
            units: "millimetres".into(),
            created: None,
        },
        &OpenOptions::default(),
        &eh3d_container::AtomicOptions::default(),
    )
    .unwrap();
    let save = SaveOptions::default();
    for (name, branch) in [
        ("code-and-firmware", "code"),
        ("assembly", "assembly"),
        ("test-plan", "test"),
        ("product", "product"),
    ] {
        let (_, files) = vector(name, branch);
        project = manufacture::write_files(project, branch, files, "0.0.1", &save).unwrap();
    }
    let (_, mut firmware) = vector("code-and-firmware", "firmware");
    let image = elf();
    let mut record: Value = serde_json::from_slice(&firmware["firmware.json"]).unwrap();
    record["targets"][0]["images"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "id": "debug", "file": "images/mcu/app.elf", "kind": "elf", "version": "1",
            "size": image.len(), "sha256": eh3d_container::sha256_hex(&image),
        }));
    firmware.insert(
        "firmware.json".into(),
        manufacture::record_bytes(&record).unwrap(),
    );
    firmware.insert("images/mcu/app.elf".into(), image);
    project = manufacture::write_files(project, "firmware", firmware, "0.0.1", &save).unwrap();
    for branch in ["pcb", "cad"] {
        let update = BranchUpdate::new(branch, "1.0", "0.0.1")
            .with_entry("design.txt", b"a made up design")
            .with_entry("origin/board.txt", b"a made up original");
        project = project
            .save_branch(&Writer::for_app(branch), update, &save)
            .unwrap();
    }
    assert_eq!(errors(&mut project), Vec::<String>::new());
    path
}

fn key(dir: &Path) -> (String, String) {
    let file = dir.join("owner.key");
    ok(&["keygen", &text(&file), "--no-password"]);
    let public = dir.join("owner.pub");
    assert!(public.exists() || file.with_extension("key.pub").exists());
    let public = if public.exists() {
        public
    } else {
        file.with_extension("key.pub")
    };
    (text(&file), text(&public))
}

#[test]
fn every_profile_gives_a_signed_package_and_the_source_keeps_its_bytes() {
    let dir = tempdir().unwrap();
    let source = owner(dir.path());
    let before = std::fs::read(&source).unwrap();
    let (key, public) = key(dir.path());
    for profile in PROFILES {
        if profile == "return" {
            continue;
        }
        let out = dir.path().join(format!("{profile}.eh3d"));
        let mut args = vec!["export", "", "", "--profile", profile];
        let (from, to) = (text(&source), text(&out));
        args[1] = &from;
        args[2] = &to;
        // the list is shown first and nothing is written
        let asked = run(&args);
        assert_eq!(asked.status.code(), Some(3), "{}", said(&asked));
        assert!(!out.exists());
        args.push("--yes");
        let unsigned = run(&args);
        assert_eq!(unsigned.status.code(), Some(1), "{}", said(&unsigned));
        args.extend(["--key", key.as_str()]);
        ok(&args);
        ok(&[
            "verify",
            &to,
            "--require-project-signature",
            "--pubkey",
            &public,
        ]);
        ok(&["fabrication", "validate", &to]);
        let mut package = open(&out);
        assert_eq!(errors(&mut package), Vec::<String>::new(), "{profile}");
        let developer = profile == "developer";
        assert_eq!(package.branch("code").is_some(), developer, "{profile}");
        assert_eq!(package.branch("cad").is_some(), developer, "{profile}");
        if let Some(pcb) = package.branch("pcb") {
            assert_eq!(pcb.files.contains_key("origin/board.txt"), developer);
        }
        let release: Value =
            serde_json::from_slice(&package.read_entry("common", "release.json").unwrap()).unwrap();
        assert_eq!(release["profile"], profile);
        // every branch of the source is stated, also those that stay
        assert_eq!(release["source"]["branches"].as_array().unwrap().len(), 7);
        if package.branch("firmware").is_some() {
            let image = package
                .read_entry("firmware", "images/mcu/app.elf")
                .unwrap();
            assert!(!image.windows(8).any(|w| w == b"a_secret"));
        }
        // a package is never written over a file
        assert_eq!(run(&args).status.code(), Some(1));
    }
    assert_eq!(std::fs::read(&source).unwrap(), before);

    // a source leaves only when it is marked for this export
    let marked = dir.path().join("marked.eh3d");
    ok(&[
        "export",
        &text(&source),
        &text(&marked),
        "--profile",
        "ems",
        "--mark",
        "code",
        "--mark",
        "origin",
        "--key",
        &key,
        "--yes",
    ]);
    let mut package = open(&marked);
    assert_eq!(errors(&mut package), Vec::<String>::new());
    assert!(package.branch("code").is_some() && package.branch("cad").is_none());
    assert!(package
        .branch("pcb")
        .unwrap()
        .files
        .contains_key("origin/board.txt"));
}

#[test]
fn the_results_of_a_lot_come_back_into_the_project_of_the_owner() {
    let dir = tempdir().unwrap();
    let source = owner(dir.path());
    let (key, public) = key(dir.path());
    let package = dir.path().join("ems.eh3d");
    ok(&[
        "export",
        &text(&source),
        &text(&package),
        "--profile",
        "ems",
        "--key",
        &key,
        "--yes",
    ]);
    // the factory writes the lot into what it received and sends back a return
    let (_, lots) = vector("return-package", "production");
    let factory = dir.path().join("factory.eh3d");
    std::fs::copy(&package, &factory).unwrap();
    manufacture::write_files(
        open(&factory),
        "production",
        lots.clone(),
        "0.0.1",
        &SaveOptions::default(),
    )
    .unwrap();
    let returned = dir.path().join("return.eh3d");
    ok(&[
        "export",
        &text(&factory),
        &text(&returned),
        "--profile",
        "return",
        "--key",
        &key,
        "--yes",
    ]);

    let owned = text(&source);
    let from = text(&returned);
    let asked = run(&["import-results", &owned, &from, "--pubkey", &public]);
    assert_eq!(asked.status.code(), Some(3), "{}", said(&asked));
    assert!(open(&source).branch("production").is_none());
    let done = ok(&[
        "import-results",
        &owned,
        &from,
        "--pubkey",
        &public,
        "--yes",
    ]);
    assert!(done.contains("imported 1 lot(s)"), "{done}");
    assert!(!done.contains("--accept-unsigned"), "{done}");
    let mut project = open(&source);
    assert_eq!(errors(&mut project), Vec::<String>::new());
    assert_eq!(
        manufacture::read_files(&mut project, "production")
            .unwrap()
            .unwrap(),
        lots
    );
    assert!(project
        .lot_signatures(None)
        .values()
        .all(|s| *s != SignatureStatus::Invalid));
    let again = ok(&["import-results", &owned, &from, "--pubkey", &public]);
    assert!(again.contains("nothing new"), "{again}");
    // what is not a return is not imported
    assert_eq!(
        run(&["import-results", &owned, &text(&package)])
            .status
            .code(),
        Some(1)
    );
}

#[test]
fn results_that_no_given_key_stands_behind_are_refused() {
    let dir = tempdir().unwrap();
    let source = owner(dir.path());
    let owned = text(&source);
    let before = std::fs::read(&source).unwrap();
    // a key that signed nothing of the return
    let (_, other) = key(dir.path());
    // the vector of the specification: the file is not signed
    let returned =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/spec-1.1/return-package.eh3d");
    let from = text(&returned);
    for extra in [&[][..], &["--pubkey", other.as_str()][..]] {
        let mut args = vec!["import-results", &owned, &from, "--yes"];
        args.extend_from_slice(extra);
        let refused = run(&args);
        assert_eq!(refused.status.code(), Some(3), "{}", said(&refused));
        assert!(
            said(&refused).contains("no signature of the results verifies"),
            "{}",
            said(&refused)
        );
        assert_eq!(std::fs::read(&source).unwrap(), before);
    }
    let done = ok(&[
        "import-results",
        &owned,
        &from,
        "--accept-unsigned",
        "--yes",
    ]);
    assert!(done.contains("warning: --accept-unsigned"), "{done}");
    assert!(done.contains("imported 1 lot(s)"), "{done}");
}

#[test]
fn a_secret_never_leaves_in_a_package() {
    let dir = tempdir().unwrap();
    let source = owner(dir.path());
    let (key, _) = key(dir.path());
    // made up here: none of them is a real secret
    let word = "made-up".repeat(2);
    let armoured = format!(
        "-----BEGIN PGP {} BLOCK-----\n",
        ["PRIVATE", "KEY"].join(" ")
    );
    // the shape of an Ed25519 private key in DER, with zeros for the key
    let mut der = vec![
        0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04,
        0x20,
    ];
    der.extend([0u8; 32]);
    let secrets = [
        ("release.asc", armoured.into_bytes()),
        ("signing.der", der),
        (
            "sdkconfig",
            format!("CONFIG_ESP_WIFI_PASSWORD=\"{word}\"\n").into_bytes(),
        ),
        (
            ".env",
            format!("TOKEN=eh3dst_{}\n", "0a".repeat(24)).into_bytes(),
        ),
    ];
    for (number, (name, bytes)) in secrets.iter().enumerate() {
        // no branch of manufacture takes it
        let folder = dir.path().join(format!("code{number}"));
        std::fs::create_dir_all(folder.join("src/a")).unwrap();
        std::fs::write(folder.join("src/a").join(name), bytes).unwrap();
        let written = run(&[
            "fabrication",
            "create",
            &text(&source),
            "code",
            &text(&folder),
            "--replace",
        ]);
        assert_ne!(written.status.code(), Some(0), "{name}: {}", said(&written));
        assert!(said(&written).contains(name), "{}", said(&written));

        // and a branch of a program that holds it cannot be exported
        let copy = dir.path().join(format!("copy{number}.eh3d"));
        std::fs::copy(&source, &copy).unwrap();
        let update = BranchUpdate::new("pcb", "1.0", "0.0.1").with_entry(name, bytes);
        open(&copy)
            .save_branch(&Writer::for_app("pcb"), update, &SaveOptions::default())
            .unwrap();
        let out = dir.path().join(format!("out{number}.eh3d"));
        let refused = run(&[
            "export",
            &text(&copy),
            &text(&out),
            "--profile",
            "developer",
            "--key",
            &key,
            "--yes",
        ]);
        assert_eq!(refused.status.code(), Some(1), "{name}: {}", said(&refused));
        assert!(
            said(&refused).contains(&format!("pcb/{name}")),
            "{}",
            said(&refused)
        );
        assert!(!out.exists());
    }
}
