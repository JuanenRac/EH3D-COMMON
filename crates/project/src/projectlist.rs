// =============================================================================
// EH3D-COMMON - crates/project/src/projectlist.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The list of the projects of a folder and of their branches, as the server and the clients show it.
//!
//! This is the contract that the server answers and the clients draw; the reading is that of
//! [`appbranch::list`] without the check of every entry against `integrity.json` (a list does not read
//! every byte of every project: the hashes are those each file states, and opening one checks them), and no
//! link is followed. Nothing here opens a branch that is encrypted and no content of any file leaves a
//! project. The notes of a branch travel as **codes** (`sealed`, `encrypted`, `signed`, `out_of_date`,
//! `unknown`), so each client says them in its own eight languages and a new note needs no new text in the
//! server. A project that cannot be read is a row with its error code, never a failure of the whole list.
//! Names come from files: they are text for a person to read, never markup and never a path.

use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use crate::appbranch::{self, BranchError, Listing, Row, EXTENSION};

/// The name and the version of the shape of the answer; a client refuses a version it does not know.
pub const SCHEMA: &str = "eh3d.project-list/1";

/// The most projects one list holds; a folder with more says so (`truncated`) and lists the first ones by name.
pub const MAX_PROJECTS: usize = 500;

/// The longest a name that comes from a file may be in the list (in characters); a longer one is cut.
pub const MAX_NAME_CHARS: usize = 200;

/// The stable code of what is worth saying about a branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum NoteCode {
    /// The program that wrote it is not known by name; the branch is kept as it is.
    Unknown,
    /// The branch or the project is sealed (refused for writing).
    Sealed,
    /// The branch is encrypted: listed without opening it.
    Encrypted,
    /// The branch carries a signature.
    Signed,
    /// The branch was derived from another one whose content changed since.
    OutOfDate,
}

impl NoteCode {
    /// Every code, in the order a list gives them.
    pub const ALL: [NoteCode; 5] = [
        NoteCode::Unknown,
        NoteCode::Sealed,
        NoteCode::Encrypted,
        NoteCode::Signed,
        NoteCode::OutOfDate,
    ];

    /// The text of the code in the answer of the server.
    pub const fn as_str(self) -> &'static str {
        match self {
            NoteCode::Unknown => "unknown",
            NoteCode::Sealed => "sealed",
            NoteCode::Encrypted => "encrypted",
            NoteCode::Signed => "signed",
            NoteCode::OutOfDate => "out_of_date",
        }
    }

    /// The code of a note of [`Row::notes`], or `None` for a note that has no code.
    pub fn from_note(note: &str) -> Option<NoteCode> {
        match note {
            "not known by name, kept as it is" => Some(NoteCode::Unknown),
            "sealed" => Some(NoteCode::Sealed),
            "encrypted" => Some(NoteCode::Encrypted),
            "signed" => Some(NoteCode::Signed),
            "OUT OF DATE" => Some(NoteCode::OutOfDate),
            _ => None,
        }
    }
}

/// What is wrong with a project of the list: the stable code (`EH3D-PKG-0NN`) when the message has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryError {
    /// The code, or `EH3D-PKG-000` when the refusal carries none.
    pub code: String,
    /// The message in English, for a log; a client shows its own text for the code.
    pub message: String,
}

/// One project of the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectEntry {
    /// The name of the file, without any folder.
    pub file: String,
    /// What the project holds, when it could be read.
    pub listing: Option<ListingView>,
    /// Why it could not be read.
    pub error: Option<EntryError>,
}

/// A readable project: its name, identifier, branches and warnings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListingView {
    /// The name of the project (cut to [`MAX_NAME_CHARS`]).
    pub name: String,
    /// Its identifier.
    pub id: String,
    /// The branches.
    pub branches: Vec<BranchEntry>,
    /// The derived branches whose sources changed, and what the checks found wrong.
    pub warnings: Vec<String>,
}

/// One branch with its notes as codes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchEntry {
    /// The name of the branch.
    pub id: String,
    /// The program that wrote it (`-` without a record).
    pub app: String,
    /// The format of the branch.
    pub format: String,
    /// The version of that program.
    pub app_version: String,
    /// The number of files of the branch.
    pub files: usize,
    /// The content hash.
    pub hash: String,
    /// The notes as codes.
    pub codes: Vec<NoteCode>,
}

/// The list of one folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderList {
    /// The projects, by file name.
    pub projects: Vec<ProjectEntry>,
    /// Whether the folder held more than [`MAX_PROJECTS`] projects.
    pub truncated: bool,
}

fn short(text: &str) -> String {
    text.chars()
        .take(MAX_NAME_CHARS)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// The branch entry of a row.
pub fn branch_entry(row: &Row) -> BranchEntry {
    BranchEntry {
        id: short(&row.id),
        app: short(&row.app),
        format: short(&row.format),
        app_version: short(&row.app_version),
        files: row.files,
        hash: row.hash.clone(),
        codes: row
            .notes
            .iter()
            .filter_map(|n| NoteCode::from_note(n))
            .collect(),
    }
}

/// The view of the listing of one project.
pub fn listing_view(listing: &Listing) -> ListingView {
    ListingView {
        name: short(&listing.name),
        id: short(&listing.id),
        branches: listing.rows.iter().map(branch_entry).collect(),
        warnings: listing.warnings.iter().map(|w| short(w)).collect(),
    }
}

/// The code of a refusal: the first `EH3D-PKG-NNN` its message holds, or `EH3D-PKG-000`.
pub fn error_code(message: &str) -> String {
    let mut rest = message;
    while let Some(at) = rest.find("EH3D-PKG-") {
        let digits: String = rest[at + 9..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if digits.len() == 3 {
            return format!("EH3D-PKG-{digits}");
        }
        rest = &rest[at + 9..];
    }
    "EH3D-PKG-000".to_string()
}

fn entry_error(error: &BranchError) -> EntryError {
    let message = error.to_string();
    EntryError {
        code: error_code(&message),
        message: short(&message),
    }
}

/// Reads one project as a row of the list; a project that cannot be read becomes a row with its error.
pub fn project_entry(path: &Path) -> ProjectEntry {
    let file = path
        .file_name()
        .map(|n| short(&n.to_string_lossy()))
        .unwrap_or_default();
    match appbranch::list_unverified(path) {
        Ok(listing) => ProjectEntry {
            file,
            listing: Some(listing_view(&listing)),
            error: None,
        },
        Err(e) => ProjectEntry {
            file,
            listing: None,
            error: Some(entry_error(&e)),
        },
    }
}

/// The list of the `.eh3d` files directly in a folder (no sub-folder, no link), by name, at most
/// [`MAX_PROJECTS`]. A file that is not a project is a row with an error, not a failure.
pub fn list_folder(dir: &Path) -> std::io::Result<FolderList> {
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    for item in fs::read_dir(dir)? {
        let Ok(item) = item else { continue };
        let Ok(meta) = fs::symlink_metadata(item.path()) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let path = item.path();
        let is_project = path
            .extension()
            .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case(EXTENSION));
        if is_project {
            files.push(path);
        }
    }
    files.sort();
    let truncated = files.len() > MAX_PROJECTS;
    files.truncate(MAX_PROJECTS);
    Ok(FolderList {
        projects: files.iter().map(|p| project_entry(p)).collect(),
        truncated,
    })
}

fn branch_json(b: &BranchEntry) -> Value {
    json!({
        "id": b.id,
        "app": b.app,
        "format": b.format,
        "app_version": b.app_version,
        "files": b.files,
        "hash": b.hash,
        "codes": b.codes.iter().map(|c| c.as_str()).collect::<Vec<_>>(),
    })
}

/// The answer of `GET /api/v1/projects`, as the contract says it.
pub fn to_json(list: &FolderList) -> Value {
    let projects: Vec<Value> = list
        .projects
        .iter()
        .map(|p| match (&p.listing, &p.error) {
            (Some(l), _) => json!({
                "file": p.file,
                "name": l.name,
                "id": l.id,
                "branches": l.branches.iter().map(branch_json).collect::<Vec<_>>(),
                "warnings": l.warnings,
            }),
            (None, Some(e)) => json!({
                "file": p.file,
                "error": { "code": e.code, "message": e.message },
            }),
            (None, None) => json!({ "file": p.file }),
        })
        .collect();
    json!({
        "schema": SCHEMA,
        "truncated": list.truncated,
        "projects": projects,
    })
}

/// The answer of `GET /api/v1/projects/{id}/branches` for one project that was read.
pub fn branches_json(view: &ListingView) -> Value {
    json!({
        "schema": SCHEMA,
        "id": view.id,
        "name": view.name,
        "branches": view.branches.iter().map(branch_json).collect::<Vec<_>>(),
        "warnings": view.warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_has_a_distinct_text() {
        let mut seen = std::collections::BTreeSet::new();
        for c in NoteCode::ALL {
            assert!(seen.insert(c.as_str()));
            assert!(c
                .as_str()
                .chars()
                .all(|ch| ch.is_ascii_lowercase() || ch == '_'));
        }
    }

    #[test]
    fn the_notes_of_the_list_have_their_code() {
        assert_eq!(NoteCode::from_note("sealed"), Some(NoteCode::Sealed));
        assert_eq!(
            NoteCode::from_note("OUT OF DATE"),
            Some(NoteCode::OutOfDate)
        );
        assert_eq!(NoteCode::from_note("something new"), None);
    }

    #[test]
    fn the_code_of_a_refusal_is_the_first_complete_one() {
        assert_eq!(error_code("EH3D-PKG-023: wrong key"), "EH3D-PKG-023");
        assert_eq!(
            error_code("x EH3D-PKG-12 then EH3D-PKG-025"),
            "EH3D-PKG-025"
        );
        assert_eq!(error_code("no code"), "EH3D-PKG-000");
        assert_eq!(error_code("EH3D-PKG-"), "EH3D-PKG-000");
    }

    #[test]
    fn a_name_with_control_characters_and_a_long_name_are_cut() {
        let s = short(&format!("a\u{7}b{}", "x".repeat(500)));
        assert_eq!(s.chars().count(), MAX_NAME_CHARS);
        assert!(!s.chars().any(|c| c.is_control()));
    }
}
