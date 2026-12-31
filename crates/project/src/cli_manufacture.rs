// =============================================================================
// EH3D-COMMON - crates/project/src/cli_manufacture.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The commands `new`, `fabrication create|list|validate` and `inventory`.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use eh3d_container::AtomicOptions;
use eh3d_project::inventory::{self, Component};
use eh3d_project::manufacture::{self, BRANCHES, INVENTORY_FILE};
use eh3d_project::{appbranch, Checks, NewProject, OpenOptions, Project, SaveOptions};

use crate::{open, Failure};

/// The folders of a source tree that are never stored: version control, build outputs and dependencies.
const SKIPPED: [&str; 10] = [
    ".git",
    ".svn",
    ".hg",
    "target",
    "build",
    "node_modules",
    "managed_components",
    "__pycache__",
    ".pio",
    ".venv",
];
const MAX_DEPTH: usize = 32;
const MAX_FILES: usize = 50_000;

fn text_of<E: std::fmt::Display>(e: E) -> Failure {
    Failure::Error(e.to_string())
}

pub fn new_project(args: &[String]) -> Result<u8, Failure> {
    let [file, rest @ ..] = args else {
        return Err(Failure::Usage);
    };
    let (mut name, mut units) = (None, "millimetres".to_owned());
    let mut words = rest.iter();
    while let Some(flag) = words.next() {
        let value = words.next().ok_or(Failure::Usage)?.clone();
        match flag.as_str() {
            "--name" => name = Some(value),
            "--units" => units = value,
            _ => return Err(Failure::Usage),
        }
    }
    let new = NewProject {
        id: appbranch::new_project_id().map_err(text_of)?,
        name: name.ok_or(Failure::Usage)?,
        units,
        created: None,
    };
    let project = Project::create(
        Path::new(file),
        new,
        &OpenOptions::default(),
        &AtomicOptions::default(),
    )?;
    println!("created {} ({})", file, project.record().id);
    Ok(0)
}

/// Reads the files under `dir` with their names inside the branch. Links are refused: they are not stored as files.
fn walk(
    dir: &Path,
    prefix: &str,
    source_tree: bool,
    depth: usize,
    out: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), Failure> {
    let fail = |p: &Path, why: &str| Failure::Error(format!("{}: {why}", p.display()));
    if depth > MAX_DEPTH {
        return Err(fail(dir, "the folders are nested too deep"));
    }
    for entry in std::fs::read_dir(dir).map_err(|e| fail(dir, &e.to_string()))? {
        let entry = entry.map_err(|e| fail(dir, &e.to_string()))?;
        let path: PathBuf = entry.path();
        let meta = std::fs::symlink_metadata(&path).map_err(|e| fail(&path, &e.to_string()))?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| fail(&path, "the name is not text"))?;
        if meta.file_type().is_symlink() {
            return Err(fail(&path, "a link cannot be stored"));
        }
        let rel = format!("{prefix}{name}");
        if meta.is_dir() {
            if source_tree && rel.starts_with("src/") && SKIPPED.contains(&name.as_str()) {
                println!("left out {rel}/");
                continue;
            }
            walk(&path, &format!("{rel}/"), source_tree, depth + 1, out)?;
            continue;
        }
        if !meta.is_file() {
            return Err(fail(&path, "not a file"));
        }
        if meta.len() > manufacture::MAX_FILE {
            return Err(fail(&path, "above 256 MiB"));
        }
        if out.len() >= MAX_FILES {
            return Err(fail(&path, "too many files"));
        }
        let bytes = std::fs::read(&path).map_err(|e| fail(&path, &e.to_string()))?;
        out.insert(rel, bytes);
    }
    Ok(())
}

fn create(args: &[String]) -> Result<u8, Failure> {
    let (file, branch, dir, replace) = match args {
        [file, branch, dir] => (file, branch.as_str(), dir, false),
        [file, branch, dir, flag] if flag == "--replace" => (file, branch.as_str(), dir, true),
        _ => return Err(Failure::Usage),
    };
    if !BRANCHES.contains(&branch) {
        return Err(Failure::Usage);
    }
    let mut files = BTreeMap::new();
    walk(Path::new(dir), "", branch == "code", 0, &mut files)?;
    let project = open(file)?;
    let options = SaveOptions::default();
    let version = env!("CARGO_PKG_VERSION");
    let count = files.len();
    // said before the write, which takes the signatures out
    let project_signed = project.record().signature.is_some();
    let branch_signed = project
        .branch(branch)
        .and_then(|b| b.record.as_ref())
        .is_some_and(|r| r.signature.is_some());
    if branch == "production" {
        let mut lots: BTreeMap<String, BTreeMap<String, Vec<u8>>> = BTreeMap::new();
        for (name, bytes) in files {
            let Some((lot, inside)) = name.strip_prefix("lots/").and_then(|r| r.split_once('/'))
            else {
                return Err(Failure::Error(format!("{name} is not in lots/<lot>/")));
            };
            lots.entry(lot.to_owned())
                .or_default()
                .insert(inside.to_owned(), bytes);
        }
        manufacture::write_lots(project, lots, replace, None, version, &options)?;
    } else {
        if project.branch(branch).is_some() && !replace {
            return Err(Failure::Error(format!(
                "the project has the branch {branch}; add --replace to write it anew"
            )));
        }
        manufacture::write_files(project, branch, files, version, &options)?;
    }
    println!("wrote {branch}: {count} files");
    if project_signed {
        println!("note: the signature of the project was removed; sign it again");
    }
    if branch_signed && branch != "production" {
        println!("note: the signature of the branch {branch} was removed; sign it again");
    }
    Ok(0)
}

fn list(args: &[String]) -> Result<u8, Failure> {
    let (file, json) = match args {
        [file] => (file, false),
        [file, flag] if flag == "--json" => (file, true),
        _ => return Err(Failure::Usage),
    };
    let project = open(file)?;
    let found: Vec<serde_json::Value> = BRANCHES
        .iter()
        .filter_map(|id| project.branch(id))
        .map(|b| {
            let lots: std::collections::BTreeSet<&str> = b
                .files
                .keys()
                .filter_map(|n| n.strip_prefix("lots/")?.split_once('/').map(|(lot, _)| lot))
                .collect();
            serde_json::json!({
                "id": b.id,
                "files": b.files.keys().filter(|n| n.as_str() != "branch.json").count(),
                "encrypted": b.is_encrypted(),
                "record": b.files.contains_key(&format!("{}.json", b.id)),
                "inventory": b.files.contains_key(INVENTORY_FILE),
                "lots": lots,
            })
        })
        .collect();
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&found).unwrap_or_default()
        );
        return Ok(0);
    }
    for b in &found {
        let lots: Vec<&str> = b["lots"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| l.as_str())
            .collect();
        println!(
            "{:<10} {} files{}{}{}",
            b["id"].as_str().unwrap_or(""),
            b["files"],
            if b["encrypted"] == true {
                ", encrypted"
            } else {
                ""
            },
            if b["inventory"] == true {
                ", with inventory"
            } else {
                ""
            },
            if lots.is_empty() {
                String::new()
            } else {
                format!(", lots {}", lots.join(" "))
            },
        );
    }
    if found.is_empty() {
        println!("no branch of manufacture");
    }
    Ok(0)
}

fn validate(args: &[String]) -> Result<u8, Failure> {
    let [file] = args else {
        return Err(Failure::Usage);
    };
    let mut project = open(file)?;
    let mut failed = false;
    for f in project.diagnose(&Checks::default()) {
        let level = if f.is_error() { "error" } else { "warning" };
        println!(
            "{level} {}: {} [{}]",
            f.code,
            f.detail,
            f.branch.as_deref().unwrap_or("project")
        );
        failed |= f.is_error();
    }
    let project_id = project.record().id.clone();
    for id in BRANCHES {
        match project.branch(id) {
            None => continue,
            Some(b) if b.is_encrypted() => {
                println!("note: {id} is encrypted and was not looked into");
                continue;
            }
            Some(_) => {}
        }
        let Some(files) = manufacture::read_files(&mut project, id)? else {
            continue;
        };
        // a branch without its record is not an error: a program finds nothing in it
        let without_record = id != "production" && !files.contains_key(&format!("{id}.json"));
        for (name, bytes) in &files {
            if let Some(why) = eh3d_project::secrets::private_key_reason(name, bytes) {
                println!("error: {id}/{name}: {why}");
                failed = true;
            }
        }
        if !without_record {
            if let Err(e) = manufacture::check_files(id, &files, &project_id) {
                println!("error: {e}");
                failed = true;
            }
        }
        if let Some(bytes) = files.get(INVENTORY_FILE) {
            for w in inventory::document_warnings(bytes).map_err(Failure::Error)? {
                println!("warning: {id}: {w}");
            }
        } else if id == "firmware" {
            println!("warning: firmware: no {INVENTORY_FILE}; it cannot leave for manufacture without it");
        }
    }
    println!("VALIDATE={}", if failed { "FAIL" } else { "PASS" });
    Ok(if failed { 2 } else { 0 })
}

pub fn fabrication(args: &[String]) -> Result<u8, Failure> {
    match args.first().map(String::as_str) {
        Some("create") => create(&args[1..]),
        Some("list") => list(&args[1..]),
        Some("validate") => validate(&args[1..]),
        _ => Err(Failure::Usage),
    }
}

fn read_text(path: &str) -> Result<String, Failure> {
    let bytes = appbranch::read_bounded(Path::new(path), 64 * 1024 * 1024).map_err(text_of)?;
    String::from_utf8(bytes).map_err(|_| Failure::Error(format!("{path} is not text")))
}

fn cargo_home() -> Option<PathBuf> {
    std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                .map(|h| PathBuf::from(h).join(".cargo"))
        })
}

pub fn write_inventory(args: &[String]) -> Result<u8, Failure> {
    let mut components: Vec<Component> = Vec::new();
    let mut out = None;
    let mut home = cargo_home();
    let mut cargo = Vec::new();
    let mut read = 0;
    let mut words = args.iter();
    while let Some(flag) = words.next() {
        let value = words.next().ok_or(Failure::Usage)?;
        match flag.as_str() {
            "--out" => out = Some(value.clone()),
            "--cargo-home" => home = Some(PathBuf::from(value)),
            "--cargo" => cargo.push(value.clone()),
            "--idf" => {
                let folder = Path::new(value).parent().unwrap_or(Path::new(""));
                components.extend(inventory::from_idf_lock(&read_text(value)?, &|name, _| {
                    inventory::idf_component_licence(folder, name)
                }));
                read += 1;
            }
            "--npm" => {
                components.extend(
                    inventory::from_package_lock(&read_text(value)?).map_err(Failure::Error)?,
                );
                read += 1;
            }
            _ => return Err(Failure::Usage),
        }
    }
    for lock in &cargo {
        let (found, local) = inventory::from_cargo_lock(&read_text(lock)?, &|name, version| {
            home.as_deref()
                .and_then(|h| inventory::cargo_registry_licence(h, name, version))
        });
        components.extend(found);
        if !local.is_empty() {
            println!(
                "note: without a source, so not listed: {}",
                local.join(", ")
            );
        }
        read += 1;
    }
    let out = out.ok_or(Failure::Usage)?;
    if read == 0 {
        return Err(Failure::Usage);
    }
    components.sort();
    components.dedup();
    for w in inventory::warnings(&components) {
        println!("warning: {w}");
    }
    // never over a file that is there: a wrong name must not destroy the project or any other file
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&out)
        .and_then(|mut f| f.write_all(inventory::cyclonedx(&components).as_bytes()))
        .map_err(|e| Failure::Error(format!("{out}: {e}")))?;
    println!("wrote {out}: {} components", components.len());
    Ok(0)
}
