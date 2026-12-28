// =============================================================================
// EH3D-COMMON - crates/project/tests/sign_request.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! `eh3d-project sign-request`, with a package prepared the way a server prepares it. Every key is made by the
//! test.

mod support;

use std::path::Path;
use std::process::{Command, Output};
use std::sync::Mutex;

use eh3d_container::AtomicOptions;
use eh3d_project::ed25519::{generate_key_files, key_id_of, Ed25519Signer, ALGORITHM};
use eh3d_project::export::{self, ExportOptions, Profile};
use eh3d_project::{
    Ed25519Keyring, OpenOptions, Project, SaveOptions, SignatureStatus, Signer, Verifier,
};
use serde_json::{json, Value};
use support::*;
use tempfile::tempdir;

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_eh3d-project"))
        .args(args)
        .output()
        .unwrap()
}

/// What a server does: it keeps the bytes it is asked to sign, and puts in the signature it is given.
struct Server {
    key_id: String,
    message: Mutex<Vec<u8>>,
    signature: Vec<u8>,
}

impl Signer for Server {
    fn algorithm(&self) -> &str {
        ALGORITHM
    }
    fn key_id(&self) -> &str {
        &self.key_id
    }
    fn sign(&self, message: &[u8]) -> Vec<u8> {
        *self.message.lock().unwrap() = message.to_vec();
        self.signature.clone()
    }
}

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut word = [0u8; 4];
        word[1..=chunk.len()].copy_from_slice(chunk);
        let word = u32::from_be_bytes(word);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(DIGITS[(word >> (18 - 6 * i)) as usize & 63]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn request(message: &[u8], key_id: &str) -> Value {
    json!({
        "export_id": "x-0123",
        "algorithm": ALGORITHM,
        "key_id": key_id,
        "to_sign": base64(message),
        "expires_s": 600,
        "files": [{"name": "pcb/outline.json", "size": 10}],
        "left_out": ["cad"],
        "warnings": ["made up \u{1b}[2J"]
    })
}

fn open(path: &Path) -> Project {
    Project::open(path, &OpenOptions::default()).unwrap()
}

#[test]
fn a_prepared_package_is_signed_here_and_verifies_on_the_server() {
    let dir = tempdir().unwrap();
    let mut source = synthetic(dir.path());
    let source_path = source.path().to_path_buf();
    let key = dir.path().join("owner.key");
    let pair = generate_key_files(&key).unwrap();
    let public = Ed25519Signer::read(&key).unwrap().public_key();
    assert_eq!(pair.key_id, key_id_of(&public));

    // the server prepares
    let server = Server {
        key_id: pair.key_id.clone(),
        message: Mutex::new(Vec::new()),
        signature: vec![0; 64],
    };
    let options = ExportOptions::new(Profile {
        profile: "mine".into(),
        branches: vec!["pcb".into()],
    });
    let package = dir.path().join("package.eh3d");
    export::plan(&mut source, &options)
        .unwrap()
        .write(source, &package, &server, false, &AtomicOptions::default())
        .unwrap();
    let probe = dir.path().join("probe.eh3d");
    std::fs::copy(&package, &probe).unwrap();
    drop(
        open(&probe)
            .sign_project_replacing(&server, &SaveOptions::default())
            .unwrap(),
    );
    let message = server.message.lock().unwrap().clone();
    let asked = dir.path().join("prepare.json");
    std::fs::write(&asked, request(&message, &pair.key_id).to_string()).unwrap();

    let [asked, key_path, source_path] =
        [asked.as_path(), key.as_path(), source_path.as_path()].map(|p| p.to_str().unwrap());
    // without --yes it only shows
    let shown = run(&["sign-request", asked, "--key", key_path]);
    assert_eq!(shown.status.code(), Some(3), "{shown:?}");
    assert!(shown.stdout.is_empty());
    let text = String::from_utf8_lossy(&shown.stderr);
    assert!(text.contains("pcb/outline.json"), "{text}");
    assert!(!text.contains('\u{1b}'), "{text}");

    let out = dir.path().join("sign.json");
    let out_path = out.to_str().unwrap();
    let args = [
        "sign-request",
        asked,
        "--key",
        key_path,
        "--source",
        source_path,
        "--yes",
    ];
    let done = run(&args);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    let answer: Value = serde_json::from_slice(&done.stdout).unwrap();
    assert_eq!(answer["export_id"], "x-0123");
    assert_eq!(answer.as_object().unwrap().len(), 2);
    let written = run(&[&args[..], &["--out", out_path]].concat());
    assert_eq!(written.status.code(), Some(0), "{written:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&std::fs::read(&out).unwrap()).unwrap(),
        answer
    );
    let again = run(&[&args[..], &["--out", out_path]].concat());
    assert_eq!(again.status.code(), Some(1), "{again:?}");

    // the secret key is nowhere in what goes back
    let secret = std::fs::read_to_string(&key).unwrap();
    let seed = secret.lines().nth(1).unwrap();
    for bytes in [&done.stdout, &done.stderr] {
        assert!(!String::from_utf8_lossy(bytes).contains(seed));
    }

    // the server puts the signature in and checks it
    let hex = answer["signature"].as_str().unwrap();
    assert_eq!(hex.len(), 128);
    let signature = (0..64)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    let given = Server {
        signature,
        ..server
    };
    let signed = open(&package)
        .sign_project_replacing(&given, &SaveOptions::default())
        .map(|_| open(&package))
        .unwrap();
    let mut keys = Ed25519Keyring::new();
    keys.add(&public).unwrap();
    let verifier: &dyn Verifier = &keys;
    let status = signed.project_signature(Some(verifier));
    assert!(matches!(status, SignatureStatus::Valid(_)), "{status}");
}

#[test]
fn only_the_record_of_a_package_is_signed_and_only_with_its_key() {
    let dir = tempdir().unwrap();
    let key = dir.path().join("owner.key");
    let pair = generate_key_files(&key).unwrap();
    let other = dir.path().join("other.key");
    generate_key_files(&other).unwrap();
    let record = concat!(
        r#"{"branches":[],"container_version":"1.0","format_version":"1.0.0","#,
        r#""id":"p","name":"n","units":"millimetres"}"#
    );
    let good = format!("eh3d-project-signature-v1\n{record}");
    let asked = dir.path().join("prepare.json");
    let sign = |value: &Value, key: &Path| {
        std::fs::write(&asked, value.to_string()).unwrap();
        run(&[
            "sign-request",
            asked.to_str().unwrap(),
            "--key",
            key.to_str().unwrap(),
            "--yes",
        ])
    };
    let ok = sign(&request(good.as_bytes(), &pair.key_id), &key);
    assert_eq!(ok.status.code(), Some(0), "{ok:?}");

    let not_records = [
        "anything a server likes".to_owned(),
        format!("eh3d-lot-signature-v1\n{record}"),
        format!("eh3d-branch-signature-v1\n{record}"),
        "eh3d-project-signature-v1\n{}".to_owned(),
        // not the canonical form
        format!("eh3d-project-signature-v1\n {record}"),
        format!("eh3d-project-signature-v1\n{record}\n"),
    ];
    for text in not_records {
        let refused = sign(&request(text.as_bytes(), &pair.key_id), &key);
        assert_eq!(refused.status.code(), Some(1), "{text}: {refused:?}");
        assert!(refused.stdout.is_empty());
    }
    let wrong_key = sign(&request(good.as_bytes(), &pair.key_id), &other);
    assert_eq!(wrong_key.status.code(), Some(1), "{wrong_key:?}");
    assert!(wrong_key.stdout.is_empty());
    let mut rsa = request(good.as_bytes(), &pair.key_id);
    rsa["algorithm"] = json!("rsa");
    assert_eq!(sign(&rsa, &key).status.code(), Some(1));
}
