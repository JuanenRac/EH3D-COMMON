// =============================================================================
// EH3D-COMMON - src/container.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The `.eh3dproj` container: a standard ZIP archive that carries one project.
//!
//! ```text
//! project.json      the metadata (see [`crate::project`])
//! integrity.json    the SHA-256 and the size of every other entry
//! layers/...        the original Gerber / Excellon / outline files
//! toolpaths/...     precalculated G-code or HP-GL
//! vision/...        fiducials and inspection templates
//! ```
//!
//! A package refuses to open when an entry does not match its recorded checksum, when an entry is
//! not recorded at all, when an entry name could leave the package folder, or when it is larger
//! than the limits below (they stop a decompression bomb).

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Cursor, Read, Seek, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

use eh3d_container::integrity::ALGORITHM;
use eh3d_container::{sha256_hex, IntegrityError, NameError};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::error::{Error, Result};
use crate::project::{read_metadata, ProjectMetadata, DATA_FOLDERS, FORMAT_VERSION};

// The integrity record and the name rule are shared with the other container formats; they live
// in `eh3d-container` and keep their shape and behaviour here.
pub use eh3d_container::{Integrity, IntegrityEntry};

/// The file extension of a project package, without the dot.
pub const EXTENSION: &str = "eh3dproj";
/// The name of the metadata entry.
pub const PROJECT_ENTRY: &str = "project.json";
/// The name of the integrity entry.
pub const INTEGRITY_ENTRY: &str = "integrity.json";
/// The largest an entry may be once decompressed.
pub const MAX_ENTRY_BYTES: u64 = 256 * 1024 * 1024;
/// The largest a whole package may be once decompressed.
pub const MAX_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;
/// The most entries a package may have.
pub const MAX_ENTRIES: usize = 10_000;
/// The largest `integrity.json` may be (the record of ten thousand entries is a few megabytes).
const MAX_INTEGRITY_BYTES: u64 = 16 * 1024 * 1024;

/// Checks that `name` is a portable path inside the package: relative, forward slashes only, no
/// `.`/`..` parts, no empty parts, no drive letters, no control characters, a reasonable length.
pub fn check_entry_name(name: &str) -> Result<()> {
    eh3d_container::check_entry_name(name)
        .map_err(|NameError::Unsafe(name)| Error::UnsafePath(name))
}

/// The error a failed integrity check becomes in this crate.
fn integrity_error(error: IntegrityError) -> Error {
    let integrity = |path: String, reason: &str| Error::Integrity {
        path,
        reason: reason.into(),
    };
    match error {
        IntegrityError::UnknownAlgorithm(algorithm) => Error::Integrity {
            path: INTEGRITY_ENTRY.into(),
            reason: format!("unknown algorithm '{algorithm}'"),
        },
        IntegrityError::MissingEntry(name) => Error::MissingEntry(name),
        IntegrityError::SizeDiffers(name) => integrity(name, "the size differs from the record"),
        IntegrityError::HashDiffers(name) => integrity(name, "the SHA-256 differs from the record"),
        IntegrityError::NotListed(name) => {
            integrity(name, "the entry is not listed in integrity.json")
        }
    }
}

fn entry_too_large(name: &str) -> Error {
    Error::TooLarge(format!("'{name}' is larger than its limit"))
}

/// A project in memory: its metadata and the bytes of every data entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Package {
    /// The metadata (`project.json`).
    pub metadata: ProjectMetadata,
    entries: BTreeMap<String, Vec<u8>>,
}

impl Package {
    /// An empty package for `metadata`.
    pub fn new(metadata: ProjectMetadata) -> Self {
        Self {
            metadata,
            entries: BTreeMap::new(),
        }
    }

    /// Adds a data entry. The name must be safe and under `layers/`, `toolpaths/` or `vision/`.
    /// Adding the same name twice replaces the earlier bytes.
    pub fn add_entry(&mut self, name: &str, bytes: Vec<u8>) -> Result<()> {
        check_entry_name(name)?;
        if !DATA_FOLDERS.iter().any(|folder| name.starts_with(folder)) {
            return Err(Error::UnsafePath(name.to_owned()));
        }
        if bytes.len() as u64 > MAX_ENTRY_BYTES {
            return Err(Error::TooLarge(format!(
                "'{name}' is larger than {MAX_ENTRY_BYTES} bytes"
            )));
        }
        if !self.entries.contains_key(name) && self.entries.len() + 2 >= MAX_ENTRIES {
            return Err(Error::TooLarge(format!("more than {MAX_ENTRIES} entries")));
        }
        self.entries.insert(name.to_owned(), bytes);
        Ok(())
    }

    /// Every layer and toolpath that the metadata names must be in the package.
    fn check_references(&self) -> Result<()> {
        let named = self
            .metadata
            .layers
            .iter()
            .map(|l| &l.path)
            .chain(self.metadata.toolpaths.iter().map(|p| &p.path));
        for path in named {
            if !self.entries.contains_key(path.as_str()) {
                return Err(Error::MissingEntry(path.clone()));
            }
        }
        Ok(())
    }

    /// The bytes of a data entry.
    pub fn entry(&self, name: &str) -> Option<&[u8]> {
        self.entries.get(name).map(Vec::as_slice)
    }

    /// The names of the data entries, in alphabetical order.
    pub fn entry_names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    /// The text of `project.json` as it is written. A clock set back must not stop a save: the change is then dated as the creation.
    fn project_json(&self) -> Result<String> {
        if self.metadata.modified < self.metadata.created {
            let mut dated = self.metadata.clone();
            dated.modified = dated.created;
            dated.to_json()
        } else {
            self.metadata.to_json()
        }
    }

    /// The integrity record that [`Package::write`] stores for the current content.
    pub fn integrity(&self) -> Result<Integrity> {
        let project = self.project_json()?;
        let entries = std::iter::once((PROJECT_ENTRY, project.as_bytes())).chain(
            self.entries
                .iter()
                .map(|(name, bytes)| (name.as_str(), bytes.as_slice())),
        );
        Ok(Integrity::for_entries(entries))
    }

    /// Writes the package. The result does not depend on the clock: the same content gives the
    /// same bytes, so two copies of a project can be compared by hash.
    pub fn write<W: Write + Seek>(&self, writer: W) -> Result<()> {
        let (project, integrity) = self.checked(MAX_TOTAL_BYTES)?;
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .system(zip::System::Unix)
            .last_modified_time(zip::DateTime::default());
        let mut zip = ZipWriter::new(writer);
        zip.start_file(PROJECT_ENTRY, options)?;
        zip.write_all(project.as_bytes())?;
        zip.start_file(INTEGRITY_ENTRY, options)?;
        zip.write_all(integrity.as_bytes())?;
        for (name, bytes) in &self.entries {
            zip.start_file(name.as_str(), options)?;
            zip.write_all(bytes)?;
        }
        zip.finish()?;
        Ok(())
    }

    /// The two records of the package, once it is known that what would be written can be read again: nothing is written that [`Package::read`]
    /// would refuse, and a project of a newer version of the format is not written again, which would drop what this version does not know.
    fn checked(&self, max_total: u64) -> Result<(String, String)> {
        let version = &self.metadata.format_version;
        if version.major == FORMAT_VERSION.major && version.minor > FORMAT_VERSION.minor {
            return Err(Error::UnsupportedFormat {
                found: version.to_string(),
                supported: format!(
                    "{}.{} to write it again",
                    FORMAT_VERSION.major, FORMAT_VERSION.minor
                ),
            });
        }
        self.check_references()?;
        let project = self.project_json()?;
        let integrity = serde_json::to_string_pretty(&self.integrity()?)?;
        if integrity.len() as u64 > MAX_INTEGRITY_BYTES {
            return Err(entry_too_large(INTEGRITY_ENTRY));
        }
        let total = self.entries.values().map(|b| b.len() as u64).fold(
            (project.len() + integrity.len()) as u64,
            u64::saturating_add,
        );
        if total > max_total {
            return Err(Error::TooLarge(format!(
                "the package is larger than {max_total} bytes"
            )));
        }
        Ok((project, integrity))
    }

    /// The whole package as bytes.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut cursor = Cursor::new(Vec::new());
        self.write(&mut cursor)?;
        Ok(cursor.into_inner())
    }

    /// Writes the package to `path` through a temporary file, so a crash never leaves half a project.
    pub fn write_to_path(&self, path: &Path) -> Result<()> {
        static CALLS: AtomicU32 = AtomicU32::new(0);
        // refused before a file is made
        self.checked(MAX_TOTAL_BYTES)?;
        // a name of its own: two programs saving at once never write into the same file
        let call = CALLS.fetch_add(1, Ordering::Relaxed);
        let temporary =
            path.with_extension(format!("{EXTENSION}.{}-{call}.tmp", std::process::id()));
        let written = File::create(&temporary)
            .map_err(Error::from)
            .and_then(|file| {
                self.write(&file)?;
                file.sync_all()?;
                Ok(())
            })
            .and_then(|()| Ok(fs::rename(&temporary, path)?));
        if written.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        written
    }

    /// Reads and checks a package.
    ///
    /// The names, the sizes and the record of integrity are checked before any entry is decompressed, so a package that is going to be refused for
    /// one of them does not fill the memory first.
    pub fn read<R: Read + Seek>(reader: R) -> Result<Self> {
        let mut archive = ZipArchive::new(reader)?;
        if archive.len() > MAX_ENTRIES {
            return Err(Error::TooLarge(format!("more than {MAX_ENTRIES} entries")));
        }
        // what the directory of the archive says, with nothing decompressed
        let mut listed: BTreeMap<String, (usize, u64)> = BTreeMap::new();
        let mut total: u64 = 0;
        for index in 0..archive.len() {
            let file = archive.by_index_raw(index)?;
            if file.is_dir() {
                continue;
            }
            let name = file.name()?.into_owned();
            check_entry_name(&name)?;
            if listed.contains_key(&name) {
                return Err(Error::DuplicateEntry(name));
            }
            let size = file.size();
            if size > MAX_ENTRY_BYTES {
                return Err(entry_too_large(&name));
            }
            total = total.saturating_add(size);
            if total > MAX_TOTAL_BYTES {
                return Err(Error::TooLarge(format!(
                    "the package is larger than {MAX_TOTAL_BYTES} bytes"
                )));
            }
            listed.insert(name, (index, size));
        }
        let (index, size) = listed
            .remove(INTEGRITY_ENTRY)
            .ok_or_else(|| Error::MissingEntry(INTEGRITY_ENTRY.into()))?;
        if size > MAX_INTEGRITY_BYTES {
            return Err(entry_too_large(INTEGRITY_ENTRY));
        }
        let mut integrity_bytes = Vec::new();
        archive
            .by_index(index)?
            .take(MAX_INTEGRITY_BYTES + 1)
            .read_to_end(&mut integrity_bytes)?;
        if integrity_bytes.len() as u64 > MAX_INTEGRITY_BYTES {
            return Err(entry_too_large(INTEGRITY_ENTRY));
        }
        let integrity: Integrity = serde_json::from_slice(&integrity_bytes)?;
        if integrity.algorithm != ALGORITHM {
            return Err(integrity_error(IntegrityError::UnknownAlgorithm(
                integrity.algorithm,
            )));
        }
        // one record at a time: an entry is decompressed only when it is in the archive with the size the record gives
        let mut raw: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for (name, record) in &integrity.files {
            let (index, size) = *listed
                .get(name)
                .ok_or_else(|| Error::MissingEntry(name.clone()))?;
            let differs = || integrity_error(IntegrityError::SizeDiffers(name.clone()));
            if size != record.size {
                return Err(differs());
            }
            let mut bytes = Vec::new();
            // one byte more than declared shows an archive that lies about the size
            archive
                .by_index(index)?
                .take(size + 1)
                .read_to_end(&mut bytes)?;
            if bytes.len() as u64 != size {
                return Err(differs());
            }
            if sha256_hex(&bytes) != record.sha256 {
                return Err(integrity_error(IntegrityError::HashDiffers(name.clone())));
            }
            raw.insert(name.clone(), bytes);
        }
        // what the record does not list is refused without being read
        if let Some(extra) = listed.keys().find(|n| !integrity.files.contains_key(*n)) {
            return Err(integrity_error(IntegrityError::NotListed(extra.clone())));
        }
        let project = raw
            .remove(PROJECT_ENTRY)
            .ok_or_else(|| Error::MissingEntry(PROJECT_ENTRY.into()))?;
        let metadata = read_metadata(
            std::str::from_utf8(&project)
                .map_err(|_| Error::InvalidMetadata("project.json is not UTF-8".into()))?,
        )?;
        let mut package = Self::new(metadata);
        for (name, bytes) in raw {
            package.add_entry(&name, bytes)?;
        }
        package.check_references()?;
        Ok(package)
    }

    /// Reads and checks the package at `path`.
    pub fn read_from_path(path: &Path) -> Result<Self> {
        Self::read(File::open(path)?)
    }
}

#[cfg(test)]
mod written_tests {
    use super::*;

    #[test]
    fn what_could_not_be_read_again_is_not_written() {
        let mut package = Package::new(ProjectMetadata::new("board"));
        package.add_entry("layers/top.gbr", vec![0; 4096]).unwrap();
        assert!(package.checked(MAX_TOTAL_BYTES).is_ok());
        assert!(matches!(package.checked(4096), Err(Error::TooLarge(_))));
    }

    #[test]
    fn a_project_of_a_newer_minor_version_is_read_only() {
        let mut package = Package::new(ProjectMetadata::new("board"));
        package.metadata.format_version.minor += 1;
        let refused = package.to_bytes().unwrap_err();
        assert!(
            matches!(refused, Error::UnsupportedFormat { .. }),
            "{refused}"
        );
    }
}
