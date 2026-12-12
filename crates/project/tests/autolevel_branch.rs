// =============================================================================
// EH3D-COMMON - crates/project/tests/autolevel_branch.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The branch `autolevel/` is known by name, its folder of maps of heights is in the preset, and a map written by a program comes
//! back from the file the same.

use eh3d_project::appbranch::{BranchKit, Identity};
use eh3d_project::spec::{eh3d, AUTOLEVEL_BRANCH, HEIGHTMAPS_DIR, KNOWN_BRANCHES, MAX_HEIGHTMAPS};
use tempfile::tempdir;

const MAP: &str = "levelling 1\n0 0 0.000\n10 0 0.012\n";

#[test]
fn the_branch_is_known_by_name_and_its_root_is_in_the_preset() {
    assert!(KNOWN_BRANCHES.contains(&"autolevel"));
    assert_eq!(KNOWN_BRANCHES.len(), 16);
    assert_eq!(AUTOLEVEL_BRANCH, "autolevel");
    assert_eq!(HEIGHTMAPS_DIR, "heightmaps");
    assert_eq!(MAX_HEIGHTMAPS, 64);
    assert!(eh3d().allowed_roots.iter().any(|r| r == "autolevel/"));
}

#[test]
fn a_map_of_heights_is_saved_in_the_branch_and_read_again() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("work.eh3d");
    let kit = BranchKit::new(AUTOLEVEL_BRANCH, "1.0", "autolevel.json", "0.1.0");
    let name = format!("{HEIGHTMAPS_DIR}/bed.txt");
    kit.update(&path, &Identity::default(), |_, copy| {
        copy.put(&name, MAP.as_bytes().to_vec())
    })
    .unwrap();
    let (mut project, copy, warnings) = kit.open(&path).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(copy.file(&name), Some(MAP.as_bytes()));
    let branch = project.branch(AUTOLEVEL_BRANCH).unwrap();
    assert!(branch.is_known());
    let bytes = project.read_entry(AUTOLEVEL_BRANCH, &name).unwrap();
    assert!(bytes.starts_with(b"levelling 1"));
}
