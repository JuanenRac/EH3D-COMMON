// =============================================================================
// EH3D-COMMON - crates/project/src/results.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The return of a factory: one `.eh3d` for each lot, with `production` and `common/release.json` of profile
//! `return` and nothing of the design, imported into the project of the owner.
//!
//! [`inspect`] verifies the file and changes nothing; [`import`] copies the folders of the lots byte for byte.
//! [`Incoming::verified`] says whether a given key stands behind the results: a program asks before importing others.
//! `production` holds no personal data: an operator and a station are codes, and a member that names a person, an
//! e-mail address or a telephone number in a note is refused. No check can prove that a free text names nobody, so
//! the notes are handed to the caller to be shown to the person.

use std::collections::BTreeMap;

use eh3d_container::{strictjson, ContainerError, PkgCode};
use serde_json::Value;

use crate::manufacture::{self, NOTE_WARNING};
use crate::project::{refuse_at, Checks, Finding, Project, Result, SaveOptions};
use crate::security::{SignatureStatus, Verifier};
use crate::spec::BRANCH_FILE;

const PRODUCTION: &str = "production";
const LOT_FILES: [&str; 4] = ["lot.json", "units.jsonl", "issues.jsonl", "signature.json"];
/// The words of a member name that say it names a person.
const PERSONAL: [&str; 13] = [
    "name",
    "surname",
    "person",
    "email",
    "mail",
    "phone",
    "telephone",
    "mobile",
    "address",
    "customer",
    "user",
    "author",
    "contact",
];

fn invalid(detail: impl Into<String>, entry: &str) -> ContainerError {
    refuse_at(PkgCode::BranchRecord, detail, entry)
}

fn holds_email(text: &str) -> bool {
    text.split(|c: char| c.is_whitespace() || "<>()[],;\"'".contains(c))
        .any(|word| {
            word.split_once('@').is_some_and(|(who, domain)| {
                !who.is_empty() && domain.trim_end_matches('.').contains('.')
            })
        })
}

/// An international telephone number: `+` and at least nine digits, spaced or not.
fn holds_telephone(text: &str) -> bool {
    text.split('+').skip(1).any(|rest| {
        rest.chars()
            .take_while(|c| c.is_ascii_digit() || " -.()".contains(*c))
            .filter(char::is_ascii_digit)
            .count()
            >= 9
    })
}

fn look(value: &Value, key: &str, entry: &str) -> Result<()> {
    match value {
        Value::Object(map) => {
            for (name, inside) in map {
                let lower = name.to_ascii_lowercase();
                if lower.split(['_', '-', ' ']).any(|w| PERSONAL.contains(&w)) {
                    return Err(invalid(
                        format!(
                            "the member \"{name}\" names a person: production holds codes only"
                        ),
                        entry,
                    ));
                }
                look(inside, &lower, entry)?;
            }
        }
        Value::Array(items) => {
            for item in items {
                look(item, key, entry)?;
            }
        }
        Value::String(text) if holds_email(text) || (key == "note" && holds_telephone(text)) => {
            return Err(invalid(
                format!("\"{key}\" holds an e-mail address or a telephone number. {NOTE_WARNING}"),
                entry,
            ));
        }
        _ => {}
    }
    Ok(())
}

/// Refuses personal data in the files of `production`, by their name inside the branch.
pub(crate) fn refuse_personal_data(files: &BTreeMap<String, Vec<u8>>) -> Result<()> {
    for (name, bytes) in files {
        let entry = format!("{PRODUCTION}/{name}");
        let file = name.rsplit('/').next().unwrap_or(name);
        let in_lot = name.split('/').count() == 3 && name.starts_with("lots/");
        if !in_lot || !LOT_FILES.contains(&file) {
            return Err(invalid(
                "a lot holds lot.json, units.jsonl, issues.jsonl and signature.json only",
                &entry,
            ));
        }
        if file == "signature.json" {
            continue;
        }
        for line in if file == "lot.json" {
            vec![bytes.as_slice()]
        } else {
            bytes
                .split(|&b| b == b'\n')
                .filter(|l| !l.is_empty())
                .collect()
        } {
            let value: Value =
                strictjson::from_slice(line).map_err(|e| invalid(e.to_string(), &entry))?;
            look(&value, "", &entry)?;
        }
    }
    Ok(())
}

/// What the file of a factory holds, checked and not yet imported.
#[derive(Debug, Clone, Default)]
pub struct Incoming {
    /// The files of each lot, as they are copied.
    pub lots: BTreeMap<String, BTreeMap<String, Vec<u8>>>,
    /// The number of units of each lot that did not pass, and of all of them.
    pub units: BTreeMap<String, (usize, usize)>,
    /// The notes of the issues, for the person to read: lot and note.
    pub notes: Vec<(String, String)>,
    /// The state of the signature of each lot that has one.
    pub signatures: BTreeMap<String, SignatureStatus>,
    /// The signature of the file, or else the signature of every lot, verifies against a given key. A program imports
    /// results without it only when a person asks for that.
    pub verified: bool,
    /// The lots that the project holds with other bytes.
    pub conflicts: Vec<String>,
    /// The lots that the project holds already, byte for byte.
    pub present: Vec<String>,
}

/// Verifies the file of a factory against the project of the owner. Nothing is written.
pub fn inspect(
    owner: &mut Project,
    results: &mut Project,
    verifier: Option<&dyn Verifier>,
) -> Result<Incoming> {
    if !results.integrity_verified() {
        return Err(invalid(
            "the entries were not checked, so nothing is imported",
            "integrity.json",
        ));
    }
    let checks = Checks {
        verifier,
        ..Checks::default()
    };
    if let Some(found) = results
        .diagnose(&checks)
        .into_iter()
        .find(Finding::is_error)
    {
        return Err(invalid(
            format!("the file does not verify: {} {}", found.code, found.detail),
            found.branch.as_deref().unwrap_or("project.json"),
        ));
    }
    if results.record().id != owner.record().id {
        return Err(invalid(
            "the results are of another project",
            "project.json",
        ));
    }
    if let Some(other) = results
        .branches()
        .find(|b| b.id != PRODUCTION && b.id != "common")
    {
        return Err(invalid(
            "a return holds production and common only",
            &other.id,
        ));
    }
    let release = results
        .branch("common")
        .is_some_and(|b| b.files.contains_key("release.json"));
    let profile = if release {
        let bytes = results.read_entry("common", "release.json")?;
        let value: Value = strictjson::from_slice(&bytes)
            .map_err(|e| invalid(e.to_string(), "common/release.json"))?;
        value
            .get("profile")
            .and_then(Value::as_str)
            .map(str::to_owned)
    } else {
        None
    };
    if profile.as_deref() != Some("return") {
        return Err(invalid(
            "a return says so in common/release.json",
            "common/release.json",
        ));
    }
    let files = manufacture::read_files(results, PRODUCTION)?
        .ok_or_else(|| invalid("the file holds no results", PRODUCTION))?;
    manufacture::check_files(PRODUCTION, &files, &owner.record().id)?;
    refuse_personal_data(&files)?;

    let mut incoming = Incoming::default();
    for (name, bytes) in &files {
        let Some((lot, file)) = name.strip_prefix("lots/").and_then(|r| r.split_once('/')) else {
            continue;
        };
        incoming
            .lots
            .entry(lot.to_owned())
            .or_default()
            .insert(file.to_owned(), bytes.clone());
    }
    for (lot, parsed) in manufacture::read_lots(results)? {
        let failed = parsed.units.iter().filter(|u| u.result != "pass").count();
        incoming
            .units
            .insert(lot.clone(), (failed, parsed.units.len()));
        incoming.notes.extend(
            parsed
                .issues
                .iter()
                .filter_map(|i| Some((lot.clone(), i.note.clone()?))),
        );
    }
    incoming.signatures = results.lot_signatures(verifier);
    let valid = |s: &SignatureStatus| matches!(s, SignatureStatus::Valid(_));
    incoming.verified = valid(&results.project_signature(verifier))
        || (!incoming.lots.is_empty()
            && incoming
                .lots
                .keys()
                .all(|lot| incoming.signatures.get(lot).is_some_and(valid)));

    let old = manufacture::read_files(owner, PRODUCTION)?.unwrap_or_default();
    for (lot, files) in &incoming.lots {
        let folder = format!("lots/{lot}/");
        let there: BTreeMap<&str, &Vec<u8>> = old
            .iter()
            .filter(|(n, _)| n.as_str() != BRANCH_FILE)
            .filter_map(|(n, b)| Some((n.strip_prefix(&folder)?, b)))
            .collect();
        if there.is_empty() {
            continue;
        }
        let same = there.len() == files.len()
            && files.iter().all(|(n, b)| there.get(n.as_str()) == Some(&b));
        if same {
            incoming.present.push(lot.clone());
        } else {
            incoming.conflicts.push(lot.clone());
        }
    }
    Ok(incoming)
}

/// Copies the lots into `production` of the project of the owner, byte for byte; the other lots keep theirs. A lot
/// that is there with other bytes is replaced only with `replace`. The signature of the project is dropped.
pub fn import(
    owner: Project,
    incoming: &Incoming,
    replace: bool,
    app_version: &str,
    options: &SaveOptions<'_>,
) -> Result<Project> {
    manufacture::write_lots(
        owner,
        incoming.lots.clone(),
        replace,
        None,
        app_version,
        options,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lot(file: &str, text: &str) -> Result<()> {
        let files = BTreeMap::from([(format!("lots/l1/{file}"), text.as_bytes().to_vec())]);
        refuse_personal_data(&files)
    }

    #[test]
    fn a_person_is_not_named_in_production() {
        assert!(lot("lot.json", r#"{"lot":"l1","quantity":2}"#).is_ok());
        assert!(lot("units.jsonl", "{\"serial\":\"A+1\",\"operator\":\"OP7\"}\n").is_ok());
        assert!(lot(
            "issues.jsonl",
            "{\"code\":\"X\",\"note\":\"R5 bridged, +5 V low\"}\n"
        )
        .is_ok());
        for text in [
            "{\"serial\":\"1\",\"operator_name\":\"x\"}\n",
            "{\"serial\":\"1\",\"test\":{\"email\":\"x\"}}\n",
            "{\"code\":\"X\",\"note\":\"ask someone@example.org\"}\n",
            "{\"code\":\"X\",\"note\":\"call +34 600 000 000\"}\n",
        ] {
            assert!(lot("issues.jsonl", text).is_err(), "{text}");
        }
        assert!(lot("people.txt", "x").is_err());
    }
}
