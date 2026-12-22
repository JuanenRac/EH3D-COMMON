// =============================================================================
// EH3D-COMMON - crates/project/tests/projectlist.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The list of the projects of a folder and of their branches: the contract that the server answers
//! and the clients draw. A project that cannot be read is a row, a branch that is encrypted is listed
//! without a key, and no content of any file is in the answer.

mod support;

use std::fs;

use eh3d_project::projectlist::{
    branches_json, list_folder, to_json, NoteCode, MAX_PROJECTS, SCHEMA,
};
use eh3d_project::{OpenOptions, Password, Project};
use support::*;
use tempfile::tempdir;

#[test]
fn a_folder_is_listed_by_name_with_its_branches_and_notes_as_codes() {
    let dir = tempdir().unwrap();
    let one = tempdir().unwrap();
    let made = synthetic(one.path());
    let src = made.path().to_owned();
    drop(made);
    fs::copy(&src, dir.path().join("b-second.eh3d")).unwrap();
    fs::copy(&src, dir.path().join("A-first.EH3D")).unwrap();
    fs::write(dir.path().join("notes.txt"), b"not a project").unwrap();
    fs::create_dir(dir.path().join("folder.eh3d")).unwrap();

    let list = list_folder(dir.path()).unwrap();
    assert!(!list.truncated);
    let names: Vec<&str> = list.projects.iter().map(|p| p.file.as_str()).collect();
    assert_eq!(
        names,
        ["A-first.EH3D", "b-second.eh3d"],
        "by name, projects only"
    );
    let view = list.projects[0].listing.as_ref().unwrap();
    assert_eq!(view.name, "Synthetic test project");
    let ids: Vec<&str> = view.branches.iter().map(|b| b.id.as_str()).collect();
    assert!(ids.contains(&"pcb") && ids.contains(&"cad"), "{ids:?}");

    let json = to_json(&list);
    assert_eq!(json["schema"], SCHEMA);
    assert_eq!(json["truncated"], false);
    let first = &json["projects"][0];
    assert_eq!(first["file"], "A-first.EH3D");
    assert!(first["branches"][0]["codes"].is_array());
    assert!(first.get("error").is_none());
    // the answer holds no content of any file and no path
    let text = json.to_string();
    assert!(!text.contains("rect 40x30"), "{text}");
    assert!(
        !text.contains(dir.path().to_string_lossy().as_ref()),
        "{text}"
    );
    // the same project in the answer of one project
    let one_project = branches_json(view);
    assert_eq!(one_project["id"], first["id"]);
}

#[test]
fn a_project_that_cannot_be_read_is_a_row_with_its_code_and_the_rest_is_listed() {
    let dir = tempdir().unwrap();
    let one = tempdir().unwrap();
    let made = synthetic(one.path());
    let src = made.path().to_owned();
    drop(made);
    fs::copy(&src, dir.path().join("good.eh3d")).unwrap();
    fs::write(dir.path().join("bad.eh3d"), b"this is not a zip").unwrap();
    fs::write(dir.path().join("empty.eh3d"), b"").unwrap();

    let list = list_folder(dir.path()).unwrap();
    assert_eq!(list.projects.len(), 3);
    let bad = list.projects.iter().find(|p| p.file == "bad.eh3d").unwrap();
    assert!(bad.listing.is_none());
    let error = bad.error.as_ref().unwrap();
    assert!(error.code.starts_with("EH3D-"), "{}", error.code);
    assert!(list
        .projects
        .iter()
        .find(|p| p.file == "good.eh3d")
        .unwrap()
        .listing
        .is_some());
    let json = to_json(&list);
    let row = json["projects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["file"] == "bad.eh3d")
        .unwrap();
    assert_eq!(row["error"]["code"], error.code.as_str());
    assert!(row.get("branches").is_none());
}

#[test]
fn an_encrypted_branch_is_listed_without_its_key_and_says_so_as_a_code() {
    let dir = tempdir().unwrap();
    let made = synthetic(dir.path());
    let sealed = made
        .encrypt_branch(
            "pcb",
            &Password::new("a made up password 1".to_string()),
            "owner",
            &options_at("2000-01-01T00:00:09Z"),
        )
        .unwrap();
    let path = sealed.path().to_owned();
    drop(sealed);
    // it opens with no key
    Project::open(&path, &OpenOptions::default()).unwrap();

    let list = list_folder(dir.path()).unwrap();
    let view = list.projects[0].listing.as_ref().unwrap();
    let pcb = view.branches.iter().find(|b| b.id == "pcb").unwrap();
    assert!(pcb.codes.contains(&NoteCode::Encrypted), "{:?}", pcb.codes);
    let json = to_json(&list);
    let codes = json["projects"][0]["branches"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"] == "pcb")
        .unwrap()["codes"]
        .clone();
    assert!(codes.to_string().contains("\"encrypted\""), "{codes}");
    assert!(!json.to_string().contains("rect 40x30"));
}

#[test]
fn a_branch_whose_source_changed_says_out_of_date_as_a_code() {
    let dir = tempdir().unwrap();
    let made = synthetic(dir.path());
    let path = made.path().to_owned();
    save(
        made,
        "pcb",
        pcb_update("rect 50x30"),
        "2000-05-01T00:00:00Z",
    );
    let list = list_folder(dir.path()).unwrap();
    let view = list.projects[0].listing.as_ref().unwrap();
    assert!(
        view.branches
            .iter()
            .any(|b| b.codes.contains(&NoteCode::OutOfDate)),
        "{path:?}"
    );
    assert!(view.warnings.iter().any(|w| w.starts_with("OUT OF DATE")));
}

#[test]
fn a_folder_with_more_projects_than_the_limit_says_it_is_cut() {
    let dir = tempdir().unwrap();
    for i in 0..MAX_PROJECTS + 3 {
        fs::write(dir.path().join(format!("p{i:04}.eh3d")), b"x").unwrap();
    }
    let list = list_folder(dir.path()).unwrap();
    assert!(list.truncated);
    assert_eq!(list.projects.len(), MAX_PROJECTS);
    assert_eq!(list.projects[0].file, "p0000.eh3d");
    assert_eq!(to_json(&list)["truncated"], true);
}

#[test]
fn a_folder_that_does_not_exist_is_an_error_of_the_caller_not_an_empty_list() {
    let dir = tempdir().unwrap();
    assert!(list_folder(&dir.path().join("none")).is_err());
    assert!(list_folder(dir.path()).unwrap().projects.is_empty());
}
