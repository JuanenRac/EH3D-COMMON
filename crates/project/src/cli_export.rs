// =============================================================================
// EH3D-COMMON - crates/project/src/cli_export.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The commands `profiles`, `export`, `sign-request` and `import-results`.

use std::io::Write as _;
use std::path::Path;

use eh3d_container::AtomicOptions;
use eh3d_project::ed25519::key_protection;
use eh3d_project::export::{self, ExportOptions, Profile, PROFILES};
use eh3d_project::manufacture::NOTE_WARNING;
use eh3d_project::signrequest::{SignRequest, MAX_REQUEST};
use eh3d_project::{
    appbranch, results, Ed25519Keyring, KeyProtection, SaveOptions, SignatureStatus, Signer,
    Verifier,
};

use crate::{open, signer_of, Failure};

pub fn profiles(args: &[String]) -> Result<u8, Failure> {
    let names: Vec<&str> = match args {
        [] => PROFILES.to_vec(),
        [name] => vec![name.as_str()],
        _ => return Err(Failure::Usage),
    };
    for name in names {
        let profile = Profile::of_suite(name).ok_or(Failure::Usage)?;
        println!(
            "{}",
            serde_json::to_string(&profile).map_err(|e| Failure::Error(e.to_string()))?
        );
    }
    Ok(0)
}

fn profile_file(path: &str) -> Result<Profile, Failure> {
    let bytes = appbranch::read_bounded(Path::new(path), 64 * 1024)
        .map_err(|e| Failure::Error(e.to_string()))?;
    serde_json::from_slice(&bytes)
        .map_err(|e| Failure::Error(format!("{path} is not a profile: {e}")))
}

pub fn export(args: &[String]) -> Result<u8, Failure> {
    let [file, out, rest @ ..] = args else {
        return Err(Failure::Usage);
    };
    let mut options = ExportOptions::new(Profile {
        profile: String::new(),
        branches: Vec::new(),
    });
    let (mut chosen, mut key) = (false, None);
    let (mut yes, mut from_stdin, mut sign_branches) = (false, false, false);
    let mut words = rest.iter();
    while let Some(flag) = words.next() {
        match flag.as_str() {
            "--yes" => yes = true,
            "--password-stdin" => from_stdin = true,
            "--sign-branches" => sign_branches = true,
            "--keep-preview" => options.keep_preview = true,
            name => {
                let value = words.next().ok_or(Failure::Usage)?.clone();
                match name {
                    "--profile" if !chosen => {
                        options.profile = Profile::of_suite(&value).ok_or(Failure::Usage)?;
                        chosen = true;
                    }
                    "--profile-file" if !chosen => {
                        options.profile = profile_file(&value)?;
                        chosen = true;
                    }
                    "--include" => {
                        options.include.insert(value);
                    }
                    "--exclude" => {
                        options.exclude.insert(value);
                    }
                    "--mark" => {
                        options.marked.insert(value);
                    }
                    "--revision" => options.revision = Some(value),
                    "--created" => options.created = Some(value),
                    "--key" if key.is_none() => key = Some(value),
                    _ => return Err(Failure::Usage),
                }
            }
        }
    }
    if !chosen {
        return Err(Failure::Usage);
    }
    if Path::new(out).exists() {
        return Err(Failure::Error(format!(
            "{out} exists already and is not replaced"
        )));
    }
    let mut project = open(file)?;
    let package = export::plan(&mut project, &options)?;
    let report = package.report();
    println!("files that leave ({}):", report.files.len());
    for (name, _) in &report.files {
        println!("  {name}");
    }
    if !report.left_out.is_empty() {
        println!("branches that stay: {}", report.left_out.join(" "));
    }
    for warning in &report.warnings {
        println!("warning: {warning}");
    }
    if !yes {
        return Err(Failure::NeedsAgreement(
            "nothing was written: look at the list and add --yes and --key".into(),
        ));
    }
    let Some(key) = key else {
        return Err(Failure::Error(
            "a package for manufacture has to be signed: give --key".into(),
        ));
    };
    let signer = signer_of(Path::new(&key), from_stdin)?;
    package.write(
        project,
        Path::new(out),
        &signer,
        sign_branches,
        &AtomicOptions::default(),
    )?;
    println!("wrote {out}, signed with {}", signer.key_id());
    Ok(0)
}

/// `sign-request REQUEST`: signs here the package that a server prepared. The summary goes to the standard error,
/// so that the standard output holds only what is sent back to the server.
pub fn sign_request(args: &[String]) -> Result<u8, Failure> {
    let [request, rest @ ..] = args else {
        return Err(Failure::Usage);
    };
    let (mut key, mut source, mut out) = (None, None, None);
    let (mut yes, mut from_stdin) = (false, false);
    let mut words = rest.iter();
    while let Some(flag) = words.next() {
        match flag.as_str() {
            "--yes" => yes = true,
            "--password-stdin" => from_stdin = true,
            "--key" if key.is_none() => key = Some(words.next().ok_or(Failure::Usage)?),
            "--source" if source.is_none() => source = Some(words.next().ok_or(Failure::Usage)?),
            "--out" if out.is_none() => out = Some(words.next().ok_or(Failure::Usage)?),
            _ => return Err(Failure::Usage),
        }
    }
    let key = Path::new(key.ok_or(Failure::Usage)?);
    let bytes = appbranch::read_bounded(Path::new(request), MAX_REQUEST)
        .map_err(|e| Failure::Error(e.to_string()))?;
    let asked = SignRequest::read(&bytes).map_err(|e| Failure::Error(e.to_string()))?;
    // the key is checked before its password is asked
    let key_id = match key_protection(key)? {
        KeyProtection::Password { key_id } | KeyProtection::Unprotected { key_id } => key_id,
        _ => return Err(Failure::Error("the key file is of a kind not known".into())),
    };
    asked
        .check_key(&key_id)
        .map_err(|e| Failure::Error(e.to_string()))?;
    if let Some(source) = source {
        let project = open(source)?;
        if project.record().id != asked.record.id {
            return Err(Failure::Error(format!(
                "the request is for another project than {source}: it is not signed"
            )));
        }
    }
    // every text of the server is quoted: it cannot write on the terminal as it likes
    eprintln!("project {:?} ({:?})", asked.record.name, asked.record.id);
    let branches: Vec<&str> = asked
        .record
        .branches
        .iter()
        .map(|b| b.id.as_str())
        .collect();
    eprintln!("branches in the package: {branches:?}");
    eprintln!(
        "files that leave, as the server says ({}):",
        asked.files.len()
    );
    for file in &asked.files {
        eprintln!("  {:?} ({} bytes)", file.name, file.size);
    }
    if !asked.left_out.is_empty() {
        eprintln!("branches that stay: {:?}", asked.left_out);
    }
    for warning in &asked.warnings {
        eprintln!("warning: {warning:?}");
    }
    if let Some(out) = out {
        if Path::new(out).symlink_metadata().is_ok() {
            return Err(Failure::Error(format!(
                "{out} exists already and is not replaced"
            )));
        }
    }
    if !yes {
        return Err(Failure::NeedsAgreement(
            "nothing was signed: look at the list and add --yes".into(),
        ));
    }
    let signer = signer_of(key, from_stdin)?;
    let signed = asked
        .sign(&signer)
        .map_err(|e| Failure::Error(e.to_string()))?;
    let answer = serde_json::to_string(&signed).map_err(|e| Failure::Error(e.to_string()))?;
    let Some(out) = out else {
        println!("{answer}");
        return Ok(0);
    };
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(out)
        .map_err(|e| Failure::Error(format!("{out}: {e}")))?;
    writeln!(file, "{answer}").map_err(|e| Failure::Error(format!("{out}: {e}")))?;
    eprintln!("wrote {out}, signed with {}", signer.key_id());
    Ok(0)
}

pub fn import_results(args: &[String]) -> Result<u8, Failure> {
    let [file, from, rest @ ..] = args else {
        return Err(Failure::Usage);
    };
    let mut keyring = Ed25519Keyring::new();
    let (mut replace, mut yes, mut accept_unsigned) = (false, false, false);
    let mut words = rest.iter();
    while let Some(flag) = words.next() {
        match flag.as_str() {
            "--replace" => replace = true,
            "--yes" => yes = true,
            "--accept-unsigned" => accept_unsigned = true,
            "--pubkey" => {
                keyring.read_file(Path::new(words.next().ok_or(Failure::Usage)?))?;
            }
            _ => return Err(Failure::Usage),
        }
    }
    let verifier: Option<&dyn Verifier> = if keyring.is_empty() {
        None
    } else {
        Some(&keyring)
    };
    let mut owner = open(file)?;
    let mut returned = open(from)?;
    println!(
        "signature of the file: {}",
        returned.project_signature(verifier)
    );
    let incoming = results::inspect(&mut owner, &mut returned, verifier)?;
    for (lot, (failed, all)) in &incoming.units {
        println!("lot {lot}: {all} units, {failed} did not pass");
    }
    for (lot, status) in &incoming.signatures {
        println!("signature of the lot {lot}: {status}");
        if *status == SignatureStatus::Invalid {
            return Err(Failure::Error(format!(
                "the signature of the lot {lot} does not verify"
            )));
        }
    }
    if !incoming.verified {
        if !accept_unsigned {
            return Err(Failure::NeedsAgreement(
                "error: no signature of the results verifies against a given key: give the key of the factory with \
                 --pubkey, or add --accept-unsigned"
                    .into(),
            ));
        }
        println!(
            "warning: --accept-unsigned: the results have no signature that verifies against a given key"
        );
    }
    for (lot, note) in &incoming.notes {
        println!("note of lot {lot}: {note:?}");
    }
    if !incoming.notes.is_empty() {
        println!("warning: {NOTE_WARNING}");
    }
    for lot in &incoming.present {
        println!("lot {lot} is in the project already");
    }
    if !incoming.conflicts.is_empty() && !replace {
        return Err(Failure::NeedsAgreement(format!(
            "error: the project holds other content for the lot(s) {}; add --replace to replace it",
            incoming.conflicts.join(" ")
        )));
    }
    if incoming.present.len() == incoming.lots.len() {
        println!("nothing new to import");
        return Ok(0);
    }
    if !yes {
        return Err(Failure::NeedsAgreement(
            "nothing was written: look at the results and add --yes".into(),
        ));
    }
    let signed = owner.record().signature.is_some();
    let count = incoming.lots.len();
    results::import(
        owner,
        &incoming,
        replace,
        env!("CARGO_PKG_VERSION"),
        &SaveOptions::default(),
    )?;
    println!("imported {count} lot(s)");
    if signed {
        println!("the signature of the project was removed: sign the project again");
    }
    Ok(0)
}
