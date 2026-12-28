// =============================================================================
// EH3D-COMMON - crates/project/src/manufacture.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The records of the six branches of manufacture (`code`, `firmware`, `assembly`, `test`, `production`, `product`):
//! their types, how they are read and how they are written.
//!
//! * Every type keeps the members it does not know in `extra`, so reading and writing again loses nothing.
//! * A write checks the record against the files of the branch first, so nothing is written that a reading would
//!   report, and refuses a file that looks like a private key ([`crate::secrets`]).
//! * A branch is written whole: what is not in [`Content::files`] is dropped. [`read`] gives every file back.
//! * Nothing here runs a build, programs a chip or acts on a step of a record.

use std::collections::BTreeMap;

use eh3d_container::{strictjson, ContainerError};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Number, Value};

use crate::fabrication;
use crate::project::{refuse_at, BranchUpdate, FileInfo, Project, Result, SaveOptions, Writer};
use crate::security::{sign_with, Signer};
use crate::spec::BRANCH_FILE;
use eh3d_container::PkgCode;

/// The format of these branches, `major.minor`.
pub const FORMAT: &str = "1.0";
/// The six branches of manufacture.
pub const BRANCHES: [&str; 6] = [
    "code",
    "firmware",
    "assembly",
    "test",
    "production",
    "product",
];
/// The inventory of third party components of `code` and `firmware`.
pub const INVENTORY_FILE: &str = "inventory.cdx.json";
/// The most bytes of one file of these branches.
pub const MAX_FILE: u64 = 256 * 1024 * 1024;

/// Members of an object that this version does not know.
pub type Extra = Map<String, Value>;

macro_rules! shape {
    ($(#[$doc:meta])* $name:ident { $($(#[$m:meta])* $field:ident : $kind:ty),* $(,)? }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
        #[allow(missing_docs)] // the members are those of the schemas of the specification
        pub struct $name {
            $($(#[$m])* pub $field: $kind,)*
            /// The members this version does not know, kept as they are.
            #[serde(flatten)]
            pub extra: Extra,
        }
    };
}

/// A member that may be left out. One that is there as `null` stays there.
fn present<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Option<Value>, D::Error> {
    Value::deserialize(d).map(Some)
}

macro_rules! optional {
    ($(#[$doc:meta])* $name:ident { required { $($r:ident : $rk:ty),* $(,)? } optional { $($o:ident : $ok:ty),* $(,)? } }) => {
        shape!($(#[$doc])* $name {
            $($r: $rk,)*
            $(#[serde(default, skip_serializing_if = "Option::is_none")] $o: Option<$ok>,)*
        });
    };
}

optional!(
    /// A tool of a build and its version.
    Tool { required { name: String, version: String } optional {} }
);

// ----- code ------------------------------------------------------------------------------------

shape!(
    /// `code/code.json`.
    Code { schema: u64, projects: Vec<CodeProject> }
);
optional!(
    /// One software or firmware project; its tree is `src/<id>/`.
    CodeProject {
        required { id: String, name: String, build: Build }
        optional { components: Vec<String>, revision: Revision }
    }
);
optional!(
    /// The revision of the sources.
    Revision { required { vcs: String, commit: String } optional { dirty: bool } }
);
optional!(
    /// How a project is built. Information only: nothing runs it.
    Build {
        required { toolchain: Vec<Tool>, command: String }
        optional { options: String, dependencies: Vec<BuildDependency> }
    }
);
optional!(
    /// One dependency of a build.
    BuildDependency { required { name: String, version: String } optional { sha256: String, url: String } }
);

// ----- firmware --------------------------------------------------------------------------------

shape!(
    /// `firmware/firmware.json`.
    Firmware { schema: u64, targets: Vec<Target> }
);
shape!(
    /// One chip of the product and what goes into it.
    Target {
        id: String,
        component: Component,
        interface: String,
        images: Vec<Image>,
        steps: Vec<Step>,
    }
);
optional!(
    /// The chip that is expected.
    Component { required { chip: String } optional { reference: String, part_number: String } }
);
optional!(
    /// A binary of a target.
    Image {
        required { id: String, file: String, kind: String, version: String, size: u64, sha256: String }
        optional { address: u64, reproducible: bool, source: ImageSource, signed_with: String }
    }
);
optional!(
    /// What an image was built from; data, never a reference of `depends`.
    ImageSource { required {} optional { branch_hash: String, revision: String, toolchain: Vec<Tool> } }
);
optional!(
    /// One step of programming. A program MUST ask a person before every irreversible operation on every unit.
    Step {
        required { kind: String }
        optional { image: String, region: Region, name: String, value: String, irreversible: bool }
    }
);
optional!(
    /// A region of memory.
    Region { required { address: u64, size: u64 } optional {} }
);

impl Step {
    /// True when a person has to confirm this step on each unit: a `fuse` step that does not say it can be undone.
    pub fn needs_confirmation(&self) -> bool {
        self.irreversible == Some(true) || (self.kind == "fuse" && self.irreversible != Some(false))
    }
}

// ----- assembly --------------------------------------------------------------------------------

/// A text by language.
pub type Localized = BTreeMap<String, String>;

shape!(
    /// `assembly/assembly.json`.
    Assembly { schema: u64, parts: Vec<Part>, steps: Vec<AssemblyStep> }
);
optional!(
    /// A part of the assembly.
    Part {
        required { id: String, name: String, quantity: u64 }
        optional { manufacturer: String, part_number: String, file: String }
    }
);
optional!(
    /// One step of the assembly.
    AssemblyStep {
        required { id: String, title: Localized }
        optional { text: Localized, parts: Vec<UsedPart>, media: Vec<String>, torque_nm: Number, adhesive: String }
    }
);
optional!(
    /// How many of a part a step uses.
    UsedPart { required { id: String, quantity: u64 } optional {} }
);

// ----- test ------------------------------------------------------------------------------------

optional!(
    /// `test/test.json`.
    TestPlan { required { schema: u64, plan: PlanId, steps: Vec<TestStep> } optional { instruments: Vec<Instrument> } }
);
optional!(
    /// The identifier and version of a plan.
    PlanId { required { id: String, version: u64 } optional {} }
);
optional!(
    /// An instrument of the plan.
    Instrument { required { id: String, name: String } optional {} }
);
optional!(
    /// One step of the test of a unit.
    TestStep {
        required { id: String, title: Localized, kind: String }
        optional {
            instrument: String, unit: String, min: Number, max: Number, expected: String, required: bool,
            firmware: TestFirmware,
        }
    }
);
optional!(
    /// The image of `firmware` a step tests with.
    TestFirmware { required { target: String, image: String } optional {} }
);

// ----- product ---------------------------------------------------------------------------------

optional!(
    /// `product/product.json`.
    Product {
        required { schema: u64, variants: Vec<Variant> }
        optional {
            labels: Vec<Printed>, packaging: Vec<Printed>, manuals: Vec<Manual>,
            declarations: Vec<Declaration>, spares: Vec<Spare>, support: Support,
        }
    }
);
optional!(
    /// A variant of the product.
    Variant { required { id: String, name: Localized } optional { sku: String } }
);
optional!(
    /// A label or a piece of packaging.
    Printed { required { id: String, file: String } optional { variant: String } }
);
optional!(
    /// A manual: a document of `docs/` or an address.
    Manual { required {} optional { lang: String, path: String, url: String } }
);
optional!(
    /// A declaration signed outside.
    Declaration { required { kind: String, file: String } optional { standard: String } }
);
optional!(
    /// A spare part.
    Spare { required { part_number: String, name: String } optional {} }
);
optional!(
    /// Where support is found.
    Support { required { url: String } optional {} }
);

// ----- production ------------------------------------------------------------------------------

optional!(
    /// `production/lots/<lot>/lot.json`.
    LotRecord {
        required { schema: u64, lot: String, project_id: String, quantity: u64 }
        optional {
            release: String, prototype: bool, started: String, finished: String,
            built_from: BTreeMap<String, String>,
        }
    }
);
optional!(
    /// A line of `units.jsonl`. Operator and station are codes: never a name.
    Unit {
        required { serial: String, result: String }
        optional {
            operator: String, station: String, at: String, device_id: String,
            programmed: Vec<Programmed>, test: UnitTest,
        }
    }
);
optional!(
    /// What was written into a unit.
    Programmed { required { target: String, image: String, sha256: String, verified: bool } optional {} }
);
optional!(
    /// The test of a unit.
    UnitTest { required { plan: String, version: u64, steps: Vec<Measured> } optional {} }
);
shape!(
    /// One measured step.
    Measured {
        id: String,
        pass: bool,
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        value: Option<Value>,
    }
);
optional!(
    /// A line of `issues.jsonl`. The note is about the defect, never about a person.
    Issue { required { code: String } optional { serial: String, step: String, action: String, note: String } }
);

/// The warning a program MUST show where a person types the note of an [`Issue`].
pub const NOTE_WARNING: &str =
    "Do not put personal data here: no names, addresses, telephone numbers or e-mail addresses.";

/// One lot of production.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lot {
    /// `lot.json`.
    pub record: LotRecord,
    /// The units, in the order of `units.jsonl`.
    pub units: Vec<Unit>,
    /// The issues, in the order of `issues.jsonl`.
    pub issues: Vec<Issue>,
}

// ----- records ---------------------------------------------------------------------------------

/// The record of a branch that has one record named after it.
pub trait Record: Serialize + DeserializeOwned {
    /// The branch.
    const BRANCH: &'static str;
}

macro_rules! record_of {
    ($($kind:ty => $branch:literal),*) => { $(impl Record for $kind { const BRANCH: &'static str = $branch; })* };
}
record_of!(Code => "code", Firmware => "firmware", Assembly => "assembly", TestPlan => "test", Product => "product");

/// A branch with its record and its other files, by their name inside the branch.
#[derive(Debug, Clone, PartialEq)]
pub struct Content<R> {
    /// `<branch>/<branch>.json`.
    pub record: R,
    /// Every other file; neither the record nor `branch.json`.
    pub files: BTreeMap<String, Vec<u8>>,
}

fn invalid(why: impl Into<String>, entry: &str) -> ContainerError {
    refuse_at(PkgCode::BranchRecord, why.into(), entry)
}

fn info(bytes: &[u8]) -> FileInfo {
    FileInfo {
        size: bytes.len() as u64,
        sha256: eh3d_container::sha256_hex(bytes),
    }
}

/// A record written indented and ending with a line feed.
pub fn record_bytes(record: &impl Serialize) -> Result<Vec<u8>> {
    let mut out = serde_json::to_vec_pretty(record)
        .map_err(|e| invalid(format!("the record cannot be written: {e}"), "record"))?;
    out.push(b'\n');
    Ok(out)
}

/// Every file of a branch but `branch.json`; `None` when the project has no such branch.
pub fn read_files(
    project: &mut Project,
    branch: &str,
) -> Result<Option<BTreeMap<String, Vec<u8>>>> {
    let Some(names) = project.branch(branch).map(|b| {
        b.files
            .keys()
            .filter(|n| n.as_str() != BRANCH_FILE)
            .cloned()
            .collect::<Vec<_>>()
    }) else {
        return Ok(None);
    };
    let mut out = BTreeMap::new();
    for name in names {
        let bytes = project.read_entry(branch, &name)?;
        out.insert(name, bytes);
    }
    Ok(Some(out))
}

/// Checks the files of a branch (its record included) as a reading of the project would, and for private keys.
pub fn check_files(
    branch: &str,
    files: &BTreeMap<String, Vec<u8>>,
    project_id: &str,
) -> Result<()> {
    if !BRANCHES.contains(&branch) {
        return Err(invalid("not a branch of manufacture", branch));
    }
    for (name, bytes) in files {
        let entry = format!("{branch}/{name}");
        if let Some(why) = crate::secrets::private_key_reason(name, bytes) {
            return Err(invalid(format!("{entry}: {why}"), &entry));
        }
        if bytes.len() as u64 > MAX_FILE {
            return Err(refuse_at(
                PkgCode::Limit,
                "a file of this branch is at most 256 MiB",
                &entry,
            ));
        }
    }
    let held: BTreeMap<String, FileInfo> =
        files.iter().map(|(n, b)| (n.clone(), info(b))).collect();
    let mut read = |name: &str| {
        files
            .get(name)
            .cloned()
            .ok_or_else(|| format!("{name} is not in the branch"))
    };
    if branch == "production" {
        let lots = fabrication::lots(&held);
        let in_lots: usize = lots.values().map(BTreeMap::len).sum();
        if in_lots != held.len() {
            return Err(invalid("a file of production is not in a lot", branch));
        }
        for (lot, lot_files) in lots {
            fabrication::check_lot(lot, &lot_files, &mut read, project_id)
                .map_err(|why| invalid(why, &format!("production/lots/{lot}")))?;
        }
        return Ok(());
    }
    let record = format!("{branch}.json");
    let entry = format!("{branch}/{record}");
    if !files.contains_key(&record) {
        return Err(invalid("the branch has no record", &entry));
    }
    fabrication::check_record(branch, &held, &mut read).map_err(|why| invalid(why, &entry))?;
    if (branch == "code" || branch == "firmware") && files.contains_key(INVENTORY_FILE) {
        fabrication::check_inventory(INVENTORY_FILE, &mut read)
            .map_err(|why| invalid(why, &format!("{branch}/{INVENTORY_FILE}")))?;
    }
    Ok(())
}

/// Reads a branch that has a record; `None` when the project has no such branch or no record in it.
pub fn read<R: Record>(project: &mut Project) -> Result<Option<Content<R>>> {
    let Some(mut files) = read_files(project, R::BRANCH)? else {
        return Ok(None);
    };
    let name = format!("{}.json", R::BRANCH);
    let Some(bytes) = files.get(&name).cloned() else {
        return Ok(None);
    };
    let held: BTreeMap<String, FileInfo> =
        files.iter().map(|(n, b)| (n.clone(), info(b))).collect();
    let entry = format!("{}/{name}", R::BRANCH);
    fabrication::check_record(R::BRANCH, &held, &mut |_| Ok(bytes.clone()))
        .map_err(|why| invalid(why, &entry))?;
    let value: Value =
        strictjson::from_slice(&bytes).map_err(|e| invalid(e.to_string(), &entry))?;
    let record = serde_json::from_value(value).map_err(|e| invalid(e.to_string(), &entry))?;
    files.remove(&name);
    Ok(Some(Content { record, files }))
}

/// Writes a branch whole from its files (its record included), after [`check_files`]. The writer is the program of the
/// branch. What `branch.json` had that this version does not know is kept, and so are its references; `firmware`
/// never depends on `code`, so that it can be passed on without the sources.
pub fn write_files(
    project: Project,
    branch: &str,
    files: BTreeMap<String, Vec<u8>>,
    app_version: &str,
    options: &SaveOptions<'_>,
) -> Result<Project> {
    check_files(branch, &files, &project.record().id)?;
    let mut update = BranchUpdate::new(branch, FORMAT, app_version);
    if let Some(old) = project.branch(branch).and_then(|b| b.record.as_ref()) {
        update.extra = old.extra.clone();
        update.depends = old
            .depends
            .iter()
            .filter(|d| !(branch == "firmware" && d.branch == "code"))
            .cloned()
            .collect();
    }
    update.entries = files;
    project.save_branch(&Writer::for_app(branch), update, options)
}

/// Writes a branch that has a record.
pub fn write<R: Record>(
    project: Project,
    content: &Content<R>,
    app_version: &str,
    options: &SaveOptions<'_>,
) -> Result<Project> {
    let mut files = content.files.clone();
    files.insert(
        format!("{}.json", R::BRANCH),
        record_bytes(&content.record)?,
    );
    write_files(project, R::BRANCH, files, app_version, options)
}

// ----- lots ------------------------------------------------------------------------------------

fn json_lines<T: Serialize>(items: &[T]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    for item in items {
        serde_json::to_writer(&mut out, item)
            .map_err(|e| invalid(format!("a line cannot be written: {e}"), "production"))?;
        out.push(b'\n');
    }
    Ok(out)
}

fn parse_lines<T: DeserializeOwned>(bytes: &[u8], entry: &str) -> Result<Vec<T>> {
    bytes
        .split(|&b| b == b'\n')
        .filter(|l| !l.is_empty())
        .map(|line| {
            let value: Value =
                strictjson::from_slice(line).map_err(|e| invalid(e.to_string(), entry))?;
            serde_json::from_value(value).map_err(|e| invalid(e.to_string(), entry))
        })
        .collect()
}

impl Lot {
    /// The files of the folder of the lot (without a signature).
    pub fn to_files(&self) -> Result<BTreeMap<String, Vec<u8>>> {
        let mut files = BTreeMap::new();
        files.insert("lot.json".to_owned(), record_bytes(&self.record)?);
        files.insert("units.jsonl".to_owned(), json_lines(&self.units)?);
        if !self.issues.is_empty() {
            files.insert("issues.jsonl".to_owned(), json_lines(&self.issues)?);
        }
        Ok(files)
    }
}

/// The lots of the project, by name, checked.
pub fn read_lots(project: &mut Project) -> Result<BTreeMap<String, Lot>> {
    let Some(files) = read_files(project, "production")? else {
        return Ok(BTreeMap::new());
    };
    check_files("production", &files, &project.record().id)?;
    let mut lots: BTreeMap<String, Lot> = BTreeMap::new();
    for (name, bytes) in &files {
        let entry = format!("production/{name}");
        let Some((lot, file)) = name.strip_prefix("lots/").and_then(|r| r.split_once('/')) else {
            continue;
        };
        let found = lots.entry(lot.to_owned()).or_default();
        match file {
            "lot.json" => {
                found.record =
                    serde_json::from_slice(bytes).map_err(|e| invalid(e.to_string(), &entry))?;
            }
            "units.jsonl" => found.units = parse_lines(bytes, &entry)?,
            "issues.jsonl" => found.issues = parse_lines(bytes, &entry)?,
            _ => {}
        }
    }
    Ok(lots)
}

/// Puts lots into `production`, each as the files of its folder. Every other lot keeps its bytes. A lot that is there
/// with other bytes is replaced only with `replace`. With a signer, each lot given here gets its `signature.json`.
pub fn write_lots(
    mut project: Project,
    lots: BTreeMap<String, BTreeMap<String, Vec<u8>>>,
    replace: bool,
    signer: Option<&dyn Signer>,
    app_version: &str,
    options: &SaveOptions<'_>,
) -> Result<Project> {
    let mut all = read_files(&mut project, "production")?.unwrap_or_default();
    let project_id = project.record().id.clone();
    for (lot, mut files) in lots {
        let folder = format!("lots/{lot}/");
        if let Some(signer) = signer {
            files.remove(fabrication::LOT_SIGNATURE_FILE);
            let held: BTreeMap<String, FileInfo> =
                files.iter().map(|(n, b)| (n.clone(), info(b))).collect();
            let held: BTreeMap<&str, &FileInfo> =
                held.iter().map(|(n, i)| (n.as_str(), i)).collect();
            let message = fabrication::lot_message(&lot, &held, &project_id)
                .ok_or_else(|| invalid("the lot cannot be signed", &folder))?;
            files.insert(
                fabrication::LOT_SIGNATURE_FILE.to_owned(),
                record_bytes(&sign_with(signer, &message))?,
            );
        }
        let old: BTreeMap<&str, &[u8]> = all
            .iter()
            .filter_map(|(n, b)| Some((n.strip_prefix(&folder)?, b.as_slice())))
            .collect();
        let same = old.len() == files.len()
            && files
                .iter()
                .all(|(n, b)| old.get(n.as_str()) == Some(&b.as_slice()));
        if !old.is_empty() && !same && !replace {
            return Err(invalid(
                "the lot is there with other content and replacing it was not agreed to",
                &format!("production/{folder}"),
            ));
        }
        all.retain(|n, _| !n.starts_with(&folder));
        all.extend(files.into_iter().map(|(n, b)| (format!("{folder}{n}"), b)));
    }
    write_files(project, "production", all, app_version, options)
}
