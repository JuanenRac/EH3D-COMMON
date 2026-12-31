// =============================================================================
// EH3D-COMMON - crates/project/src/project/export.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! "Export for manufacture": a new file made from a project according to a profile, signed by the owner.
//!
//! [`plan`] works out what leaves and changes nothing; [`Package::write`] writes it. The source file is only read.
//!
//! * the branches of the profile are copied byte for byte, except what is cleaned: the `origin/` folders, the
//!   references to branches that stay, and the symbols and debug sections of every ELF image of `firmware`;
//! * the sources (`code`, `cad`, `origin`) leave only when the person marks them for this export, except in the
//!   `developer` profile;
//! * `common/release.json` says which revision was used, with the hash of every branch, also those left out;
//! * private keys, firmware without its inventory and personal data in `production` are refused.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use eh3d_container::{to_canonical_file_bytes, AtomicOptions, ContainerError, PkgCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{
    assemble, index_line, refuse, refuse_at, signature_of, Checks, OldFile, OpenOptions, Plan,
    Project, Result, PROJECT_ID_MEMBER, RECORD_HASH_MEMBER,
};
use crate::meta::META_FILE;
use crate::records::{
    branch_content_hash, BranchRecord, ProjectRecord, BRANCH_SIGNATURE_LABEL,
    PROJECT_SIGNATURE_LABEL,
};
use crate::security::Signer;
use crate::spec::{entry_name, is_sha256_hex, BRANCH_FILE};
use crate::{appbranch, elf, inventory, manufacture, results, secrets};

const COMMON: &str = "common";
const FIRMWARE: &str = "firmware";
const PRODUCTION: &str = "production";
const RELEASE: &str = "release.json";
/// The profile that holds every branch, sources included.
const DEVELOPER: &str = "developer";
/// In the branches of a profile: every branch of the project.
pub const EVERY_BRANCH: &str = "*";
/// The words a person may mark: the sources that otherwise stay.
pub const SOURCES: [&str; 3] = ["code", "cad", "origin"];

/// What a kind of package holds. The five of the suite are starting points that a person may edit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    /// The name written in `release.json`.
    pub profile: String,
    /// The branches it takes (`*` for every one). `common` is always taken, `docs/<name>` goes with `<name>`.
    pub branches: Vec<String>,
}

/// The names of the profiles of the suite.
pub const PROFILES: [&str; 5] = ["pcb-fab", "assembly", "ems", DEVELOPER, "return"];

impl Profile {
    /// One of the profiles of the suite.
    pub fn of_suite(name: &str) -> Option<Profile> {
        let branches: &[&str] = match name {
            "pcb-fab" => &["manufacturing"],
            "assembly" => &["manufacturing", "pnp", "assembly"],
            "ems" => &[
                "manufacturing",
                "pcb",
                "pnp",
                "assembly",
                "3dp",
                "cnc",
                "laser",
                FIRMWARE,
                "test",
                "product",
            ],
            DEVELOPER => &[EVERY_BRANCH],
            "return" => &[PRODUCTION],
            _ => return None,
        };
        Some(Profile {
            profile: name.to_owned(),
            branches: branches.iter().map(|b| (*b).to_owned()).collect(),
        })
    }
}

/// What the person asks of one export.
#[derive(Debug, Clone)]
pub struct ExportOptions {
    /// The profile, of the suite or edited.
    pub profile: Profile,
    /// Branches taken besides those of the profile. `docs/project`, `attachments`, `audit` and `x-` folders leave
    /// only when they are named here.
    pub include: BTreeSet<String>,
    /// Branches left out, whatever the profile says.
    pub exclude: BTreeSet<String>,
    /// The sources marked by hand for this export: `code`, `cad`, `origin`.
    pub marked: BTreeSet<String>,
    /// Keep the preview picture although a branch stays behind. It can show what was left out, so it is kept only when
    /// the person says yes after seeing it.
    pub keep_preview: bool,
    /// A text for the revision of the product.
    pub revision: Option<String>,
    /// The time, as the caller writes it.
    pub created: Option<String>,
}

impl ExportOptions {
    /// The profile as it is, with nothing added or marked.
    pub fn new(profile: Profile) -> ExportOptions {
        ExportOptions {
            profile,
            include: BTreeSet::new(),
            exclude: BTreeSet::new(),
            marked: BTreeSet::new(),
            keep_preview: false,
            revision: None,
            created: None,
        }
    }
}

/// What leaves and what the person has to be told before it is written.
#[derive(Debug, Clone, Default)]
pub struct Report {
    /// Every entry of the new file, with its size (`project.json` and `integrity.json` are written anew).
    pub files: Vec<(String, u64)>,
    /// The branches of the project that stay; their names and hashes are in `release.json`.
    pub left_out: Vec<String>,
    /// What the person has to know.
    pub warnings: Vec<String>,
}

/// A package that is worked out and not written yet.
pub struct Package {
    record: ProjectRecord,
    skip: BTreeSet<String>,
    extra: BTreeMap<String, Vec<u8>>,
    /// The records of the branches that are written anew.
    changed: BTreeMap<String, BranchRecord>,
    /// The changed records that had a signature.
    unsigned: BTreeSet<String>,
    /// The hash of the `branch.json` of each branch that keeps it.
    record_hashes: BTreeMap<String, String>,
    report: Report,
}

fn wanted(id: &str, options: &ExportOptions) -> bool {
    if options.exclude.contains(id) {
        return false;
    }
    if id == COMMON {
        return true;
    }
    let named = options.include.contains(id);
    if id == "attachments" || id == "docs/project" || id.starts_with("x-") {
        return named;
    }
    let listed = |name: &str| {
        options
            .profile
            .branches
            .iter()
            .any(|b| b == name || b == EVERY_BRANCH)
            || options.include.contains(name)
    };
    match id.strip_prefix("docs/") {
        Some(of) => named || (!options.exclude.contains(of) && (listed(of) || marked(of, options))),
        None => listed(id) || marked(id, options),
    }
}

fn marked(id: &str, options: &ExportOptions) -> bool {
    (id == "code" || id == "cad") && options.marked.contains(id)
}

/// The source word of a branch that is one: `code` and `cad` with their documentation.
fn source_of(id: &str) -> Option<&str> {
    let of = id.strip_prefix("docs/").unwrap_or(id);
    (of == "code" || of == "cad").then_some(of)
}

/// The source word of a file of a branch that is one: an imported original (`origin/`), or a copy taken from `cad`, from `code` or from the
/// originals of another branch (`taken/<branch>/...`).
pub(crate) fn source_word(rel: &str) -> Option<&'static str> {
    if rel.starts_with("origin/") {
        return Some("origin");
    }
    let (from, inside) = rel
        .strip_prefix(crate::appbranch::TAKEN_DIR)?
        .split_once('/')?;
    if inside.starts_with("origin/") {
        return Some("origin");
    }
    SOURCES.into_iter().find(|w| *w == from && *w != "origin")
}

fn invalid(detail: impl Into<String>, entry: &str) -> ContainerError {
    refuse_at(PkgCode::BranchRecord, detail, entry)
}

fn json_bytes(value: &impl Serialize, entry: &str) -> Result<Vec<u8>> {
    to_canonical_file_bytes(value).map_err(|e| invalid(e.to_string(), entry))
}

/// Works out the package: verifies the source, chooses what leaves and cleans it. Nothing is written.
pub fn plan(project: &mut Project, options: &ExportOptions) -> Result<Package> {
    let profile = options.profile.profile.clone();
    if profile.trim().is_empty() {
        return Err(invalid("a profile needs a name", "common/release.json"));
    }
    if let Some(word) = options
        .marked
        .iter()
        .find(|w| !SOURCES.contains(&w.as_str()))
    {
        return Err(invalid(
            format!("only code, cad and origin can be marked, not {word}"),
            "common/release.json",
        ));
    }
    if !project.verified {
        return Err(refuse(
            PkgCode::Integrity,
            "the entries were not checked, so nothing is exported",
        ));
    }
    if let Some(found) = project
        .diagnose(&Checks::default())
        .into_iter()
        .find(super::Finding::is_error)
    {
        return Err(invalid(
            format!(
                "the source does not verify ({} {}), so nothing is exported",
                found.code, found.detail
            ),
            found.branch.as_deref().unwrap_or("project.json"),
        ));
    }
    let developer = profile == DEVELOPER;
    let every_origin = developer || options.marked.contains("origin");
    let mut report = Report::default();

    let mut included = BTreeSet::new();
    for id in project.branches.keys() {
        if !wanted(id, options) {
            report.left_out.push(id.clone());
            continue;
        }
        if let Some(word) = source_of(id) {
            if !developer && !options.marked.contains(word) {
                report.warnings.push(format!(
                    "{id} is a source and was not marked for this export: it stays"
                ));
                report.left_out.push(id.clone());
                continue;
            }
        }
        included.insert(id.clone());
    }
    for name in &options.include {
        if name != "audit" && !project.branches.contains_key(name) {
            report
                .warnings
                .push(format!("the project has no branch {name}"));
        }
    }
    if profile == "return" && !included.contains(PRODUCTION) {
        return Err(invalid(
            "a return needs the results in production",
            PRODUCTION,
        ));
    }
    if !included.iter().any(|b| b != COMMON) {
        report
            .warnings
            .push("no branch of the profile is in the project: only common leaves".to_owned());
    }

    let mut skip = BTreeSet::new();
    let mut extra: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut changed = BTreeMap::new();
    let mut unsigned = BTreeSet::new();
    let mut record_hashes = BTreeMap::new();
    let mut new_hashes: BTreeMap<String, String> = BTreeMap::new();

    for (id, branch) in &project.branches {
        if !included.contains(id) {
            skip.extend(branch.files.keys().map(|rel| entry_name(id, rel)));
        }
    }
    if !options.include.contains("audit") || options.exclude.contains("audit") {
        skip.extend(project.audit.iter().cloned());
    }

    let ids: Vec<String> = included.iter().cloned().collect();
    for id in &ids {
        let branch = project.branches[id].clone();
        // what the branch holds in the new file: size and hash by name
        let mut held: BTreeMap<String, (u64, String)> = branch
            .files
            .iter()
            .filter(|(rel, _)| rel.as_str() != BRANCH_FILE)
            .map(|(rel, f)| (rel.clone(), (f.size, f.sha256.clone())))
            .collect();
        let encrypted = branch.is_encrypted();
        let mut replaced: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut removed: Vec<String> = Vec::new();
        if !developer && !branch.is_extension() {
            // the originals of the branch, and the copies a program took from a source branch, leave only as the source they are
            removed = held
                .keys()
                .filter(|rel| {
                    source_word(rel).is_some_and(|word| !options.marked.contains(word))
                        && !(every_origin && rel.starts_with("origin/"))
                })
                .cloned()
                .collect();
        }
        for rel in &removed {
            held.remove(rel);
            skip.insert(entry_name(id, rel));
        }
        if encrypted {
            if id == FIRMWARE || id == PRODUCTION || id == COMMON {
                return Err(refuse_at(
                    PkgCode::EncryptedBranch,
                    "what leaves of this branch has to be checked: decrypt it in a copy first",
                    id,
                ));
            }
            report.warnings.push(format!(
                "{id} is encrypted: what it holds was not looked into"
            ));
        } else {
            let mut texts: BTreeMap<String, Vec<u8>> = BTreeMap::new();
            for rel in held.keys() {
                let bytes = project.read_entry(id, rel)?;
                if let Some(why) = secrets::private_key_reason(rel, &bytes) {
                    let entry = entry_name(id, rel);
                    return Err(invalid(format!("{entry}: {why}"), &entry));
                }
                if id == FIRMWARE && bytes.starts_with(b"\x7fELF") {
                    let clean =
                        elf::strip(&bytes).map_err(|why| invalid(why, &entry_name(id, rel)))?;
                    if clean != bytes {
                        replaced.insert(rel.clone(), clean);
                    }
                } else if id == FIRMWARE
                    && rel.starts_with("images/")
                    && elf::holds_source_path(&bytes)
                {
                    report.warnings.push(format!(
                        "{id}/{rel} holds what looks like a path of the computer that built it"
                    ));
                }
                if id == PRODUCTION {
                    texts.insert(rel.clone(), bytes);
                }
            }
            if id == PRODUCTION {
                results::refuse_personal_data(&texts)?;
            }
        }
        if id == FIRMWARE {
            firmware_rules(project, &held, &mut replaced, &mut report)?;
        } else if id == "code" && !encrypted && held.contains_key(manufacture::INVENTORY_FILE) {
            let bytes = project.read_entry(id, manufacture::INVENTORY_FILE)?;
            licences(id, &bytes, &mut report)?;
        }
        for (rel, bytes) in &replaced {
            held.insert(
                rel.clone(),
                (bytes.len() as u64, eh3d_container::sha256_hex(bytes)),
            );
        }

        let hash = if removed.is_empty() && replaced.is_empty() {
            branch.hash.clone()
        } else {
            branch_content_hash(
                held.iter()
                    .map(|(n, (size, sha))| (n.as_str(), *size, sha.as_str())),
            )
        };
        new_hashes.insert(id.clone(), hash.clone());
        for (rel, bytes) in replaced {
            let name = entry_name(id, &rel);
            skip.insert(name.clone());
            extra.insert(name, bytes);
        }
        let Some(record) = branch.record.as_ref() else {
            continue;
        };
        let mut new = record.clone();
        new.depends.retain(|d| included.contains(&d.branch));
        let contents = hash != branch.hash;
        // common changes anyway: its record is written after release.json
        if id != COMMON && (contents || new.depends.len() != record.depends.len()) {
            if branch.is_sealed() {
                return Err(refuse_at(
                    PkgCode::Sealed,
                    "the branch is sealed and would have to change to leave",
                    id,
                ));
            }
            if encrypted {
                return Err(refuse_at(
                    PkgCode::EncryptedBranch,
                    "the branch would have to change to leave: decrypt it in a copy first",
                    id,
                ));
            }
            new.content_hash = hash;
            if new.signature.take().is_some() {
                unsigned.insert(id.clone());
                report
                    .warnings
                    .push(format!("{id} changes to leave and loses its signature"));
            }
            changed.insert(id.clone(), new);
        } else if let Some(file) = branch.files.get(BRANCH_FILE) {
            record_hashes.insert(id.clone(), file.sha256.clone());
        }
    }

    // a derived branch whose source changed on the way is told
    for id in &included {
        let Some(record) = project.branches[id].record.as_ref() else {
            continue;
        };
        for d in &record.depends {
            if new_hashes.get(&d.branch).is_some_and(|now| *now != d.hash) {
                report.warnings.push(format!(
                    "{id} is out of date against {} in the package",
                    d.branch
                ));
            }
        }
    }

    let hidden = report.left_out.iter().any(|b| !b.starts_with("x-"));
    let preview = if hidden && !options.keep_preview {
        preview_to_drop(project)?
    } else {
        None
    };
    if preview.is_some() {
        report.warnings.push(
            "the preview picture stays behind, because it can show a branch that does not leave"
                .to_owned(),
        );
    }

    common_branch(
        project,
        options,
        preview,
        &included,
        &mut skip,
        &mut extra,
        &mut changed,
        &mut unsigned,
    )?;
    record_hashes.remove(COMMON);
    included.insert(COMMON.to_owned());

    let mut record = project.record.clone();
    record.signature = None;
    if options.created.is_some() {
        record.modified = options.created.clone();
    }
    let old_lines = std::mem::take(&mut record.branches);
    for id in &included {
        if id.starts_with("x-") {
            continue;
        }
        let old = old_lines.iter().find(|l| &l.id == id);
        let line = match (changed.get(id), old) {
            (Some(new), old) => {
                let mut line = index_line(id, new);
                line.extra = old.map(|o| o.extra.clone()).unwrap_or_default();
                line
            }
            (None, Some(old)) => old.clone(),
            (None, None) => return Err(invalid("the index does not state a branch", id)),
        };
        record.branches.push(line);
    }
    // an x- folder that stays behind is not listed in what is signed
    super::refresh_extensions(&mut record, &project.branches, |id| included.contains(id));

    for (id, branch) in &project.branches {
        if !included.contains(id) {
            continue;
        }
        for (rel, file) in &branch.files {
            let name = entry_name(id, rel);
            if !skip.contains(&name) && !extra.contains_key(&name) {
                report.files.push((name, file.size));
            }
        }
    }
    report
        .files
        .extend(extra.iter().map(|(n, b)| (n.clone(), b.len() as u64)));
    for id in changed.keys() {
        let name = entry_name(id, BRANCH_FILE);
        if !report.files.iter().any(|(n, _)| *n == name) {
            report.files.push((name, 0));
        }
        skip.insert(entry_name(id, BRANCH_FILE));
    }
    if !skip.iter().any(|n| n.starts_with("audit/")) {
        report
            .files
            .extend(project.audit.iter().map(|n| (n.clone(), 0)));
    }
    report.files.sort();
    Ok(Package {
        record,
        skip,
        extra,
        changed,
        unsigned,
        record_hashes,
        report,
    })
}

/// The inventory that firmware images need and the warnings of its licences; `size` and `sha256` of the images that
/// were cleaned.
fn firmware_rules(
    project: &mut Project,
    held: &BTreeMap<String, (u64, String)>,
    replaced: &mut BTreeMap<String, Vec<u8>>,
    report: &mut Report,
) -> Result<()> {
    let binaries = held.keys().any(|rel| rel.starts_with("images/"));
    if held.contains_key(manufacture::INVENTORY_FILE) {
        let bytes = project.read_entry(FIRMWARE, manufacture::INVENTORY_FILE)?;
        licences(FIRMWARE, &bytes, report)?;
    } else if binaries {
        return Err(invalid(
            "firmware images do not leave without the inventory of their components",
            "firmware/inventory.cdx.json",
        ));
    }
    let record = "firmware.json";
    if replaced.is_empty() || !held.contains_key(record) {
        return Ok(());
    }
    let entry = "firmware/firmware.json";
    let mut value: Value = serde_json::from_slice(&project.read_entry(FIRMWARE, record)?)
        .map_err(|e| invalid(e.to_string(), entry))?;
    let targets = value.get_mut("targets").and_then(Value::as_array_mut);
    for target in targets.into_iter().flatten() {
        let images = target.get_mut("images").and_then(Value::as_array_mut);
        for image in images.into_iter().flatten() {
            let clean = image
                .get("file")
                .and_then(Value::as_str)
                .and_then(|f| replaced.get(f));
            let Some((size, sha)) = clean.map(|b| (b.len() as u64, eh3d_container::sha256_hex(b)))
            else {
                continue;
            };
            debug_assert!(is_sha256_hex(&sha));
            image["size"] = size.into();
            image["sha256"] = sha.into();
        }
    }
    replaced.insert(record.to_owned(), manufacture::record_bytes(&value)?);
    Ok(())
}

fn licences(branch: &str, bytes: &[u8], report: &mut Report) -> Result<()> {
    let warnings = inventory::document_warnings(bytes)
        .map_err(|why| invalid(why, &format!("{branch}/{}", manufacture::INVENTORY_FILE)))?;
    report
        .warnings
        .extend(warnings.into_iter().map(|w| format!("{branch}: {w}")));
    Ok(())
}

/// The preview that stays behind: the name of its picture inside `common` and the metadata without the member. A member
/// that does not name a preview is somebody else's and stays.
fn preview_to_drop(project: &mut Project) -> Result<Option<(String, Vec<u8>)>> {
    let Some(member) = project.preview_member() else {
        return Ok(None);
    };
    let Some(picture) = member.as_str().filter(|p| p.starts_with("preview/")) else {
        return Ok(None);
    };
    let entry = entry_name(COMMON, META_FILE);
    let mut meta: Value = serde_json::from_slice(&project.read_entry(COMMON, META_FILE)?)
        .map_err(|e| invalid(e.to_string(), &entry))?;
    if let Some(members) = meta.as_object_mut() {
        members.remove("preview");
    }
    Ok(Some((picture.to_owned(), json_bytes(&meta, &entry)?)))
}

/// Writes `common/release.json` and the record of `common`.
#[allow(clippy::too_many_arguments)]
fn common_branch(
    project: &Project,
    options: &ExportOptions,
    preview: Option<(String, Vec<u8>)>,
    included: &BTreeSet<String>,
    skip: &mut BTreeSet<String>,
    extra: &mut BTreeMap<String, Vec<u8>>,
    changed: &mut BTreeMap<String, BranchRecord>,
    unsigned: &mut BTreeSet<String>,
) -> Result<()> {
    let entry = "common/release.json";
    let old = project.branches.get(COMMON);
    if old.is_some_and(|b| b.is_sealed()) {
        return Err(refuse_at(
            PkgCode::Sealed,
            "the branch common is sealed, so release.json cannot be written",
            COMMON,
        ));
    }
    let branches: Vec<Value> = project
        .branches
        .values()
        // an x- folder is not a branch: one that leaves is not stated as an included branch
        .filter(|b| !(b.is_extension() && included.contains(&b.id)))
        .map(|b| {
            json!({
                "id": b.id,
                "format": b.record.as_ref().map_or("unknown", |r| r.format.as_str()),
                "content_hash": b.hash,
                "included": included.contains(&b.id) || b.id == COMMON,
            })
        })
        .collect();
    let id = appbranch::new_project_id().map_err(|e| invalid(e.to_string(), entry))?;
    let mut release = json!({
        "schema": 1,
        "id": id,
        "profile": options.profile.profile,
        "project_id": project.record.id,
        "source": {"content_hash": project.content_hash()?, "branches": branches},
    });
    if !options.marked.is_empty() {
        release["marked"] = json!(options.marked);
    }
    if let Some(created) = &options.created {
        release["created"] = json!(created);
    }
    if let Some(revision) = &options.revision {
        release["revision"] = json!(revision);
    }
    let bytes = manufacture::record_bytes(&release)?;

    if let Some((picture, _)) = &preview {
        skip.insert(entry_name(COMMON, picture));
    }
    let mut held: BTreeMap<String, (u64, String)> = BTreeMap::new();
    for (rel, file) in old.iter().flat_map(|b| b.files.iter()) {
        let name = entry_name(COMMON, rel);
        if rel != BRANCH_FILE && !skip.contains(&name) {
            held.insert(rel.clone(), (file.size, file.sha256.clone()));
        }
    }
    if let Some((_, meta)) = preview {
        held.insert(
            META_FILE.to_owned(),
            (meta.len() as u64, eh3d_container::sha256_hex(&meta)),
        );
        skip.insert(entry_name(COMMON, META_FILE));
        extra.insert(entry_name(COMMON, META_FILE), meta);
    }
    held.insert(
        RELEASE.to_owned(),
        (bytes.len() as u64, eh3d_container::sha256_hex(&bytes)),
    );
    let mut record = match old.and_then(|b| b.record.clone()) {
        Some(record) => record,
        None => BranchRecord {
            schema: 1,
            branch: COMMON.to_owned(),
            app: COMMON.to_owned(),
            format: manufacture::FORMAT.to_owned(),
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            content_hash: String::new(),
            depends: Vec::new(),
            seal: None,
            signature: None,
            encryption: None,
            extra: BTreeMap::new(),
        },
    };
    record.depends.retain(|d| included.contains(&d.branch));
    record.content_hash = branch_content_hash(
        held.iter()
            .map(|(n, (size, sha))| (n.as_str(), *size, sha.as_str())),
    );
    if record.signature.take().is_some() {
        unsigned.insert(COMMON.to_owned());
    }
    skip.insert(entry_name(COMMON, RELEASE));
    extra.insert(entry_name(COMMON, RELEASE), bytes);
    changed.insert(COMMON.to_owned(), record);
    Ok(())
}

impl Package {
    /// What leaves and what the person has to know: shown before anything is written.
    pub fn report(&self) -> &Report {
        &self.report
    }

    /// Writes the package as a new file, signed as a whole with `signer`; with `sign_branches` the branches that
    /// lost their signature on the way are signed again. `project` is the one that was planned; its file is only
    /// read. An existing file is never replaced.
    pub fn write(
        mut self,
        project: Project,
        out: &Path,
        signer: &dyn Signer,
        sign_branches: bool,
        atomic: &AtomicOptions,
    ) -> Result<Project> {
        let exists = || {
            ContainerError::Io(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "the file already exists and is not replaced",
            ))
        };
        if out.exists() {
            return Err(exists());
        }
        for (id, mut record) in std::mem::take(&mut self.changed) {
            let entry = entry_name(&id, BRANCH_FILE);
            if sign_branches && self.unsigned.contains(&id) {
                record
                    .extra
                    .insert(PROJECT_ID_MEMBER.to_owned(), self.record.id.clone().into());
                record.signature = Some(signature_of(
                    signer,
                    BRANCH_SIGNATURE_LABEL,
                    &record,
                    &entry,
                )?);
            }
            let bytes = json_bytes(&record, &entry)?;
            self.record_hashes
                .insert(id, eh3d_container::sha256_hex(&bytes));
            self.skip.insert(entry.clone());
            self.extra.insert(entry, bytes);
        }
        let mut record = self.record;
        for line in &mut record.branches {
            match self.record_hashes.get(&line.id) {
                Some(hash) => {
                    line.extra
                        .insert(RECORD_HASH_MEMBER.to_owned(), hash.clone().into());
                }
                None => {
                    line.extra.remove(RECORD_HASH_MEMBER);
                }
            }
        }
        record.signature = Some(signature_of(
            signer,
            PROJECT_SIGNATURE_LABEL,
            &record,
            "project.json",
        )?);
        let Project {
            container,
            spec,
            integrity,
            verified,
            ..
        } = project;
        let plan = Plan {
            skip: self.skip,
            extra: self.extra.into_iter().collect(),
            streams: Vec::new(),
        };
        let old = OldFile {
            container,
            integrity,
            verified,
        };
        assemble(Some(old), out, &spec, plan, &record, atomic, || {
            if out.exists() {
                Err(exists())
            } else {
                Ok(())
            }
        })?;
        Project::open(
            out,
            &OpenOptions {
                spec,
                verify_integrity: true,
            },
        )
    }
}
