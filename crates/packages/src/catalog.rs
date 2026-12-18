// =============================================================================
// EH3D-COMMON - crates/packages/src/catalog.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The [`Catalog`]: the packages the owner keeps, read from and written to one JSON file. The catalog
//! that comes with the crate is empty: the sizes are the owner's, and they come in by an importer.

use serde::{Deserialize, Serialize};

use crate::error::{PkgCode, PkgError};
use crate::model::{id_of, Package, SCHEMA_VERSION};

/// The largest file read, in bytes.
pub const MAX_BYTES: usize = 4 * 1024 * 1024;
/// The most packages a catalog holds.
pub const MAX_PACKAGES: usize = 20_000;

const SEED: &str = include_str!("../data/packages.json");

/// What a merge did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MergeReport {
    /// Packages that were new and went in.
    pub added: usize,
    /// Packages whose name was already there and were left out.
    pub duplicates: usize,
}

/// The packages of the owner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    /// The version of the schema.
    pub schema_version: u32,
    /// The packages, in the order they came in.
    pub packages: Vec<Package>,
}

impl Catalog {
    /// A catalog with no package.
    pub fn empty() -> Catalog {
        Catalog {
            schema_version: SCHEMA_VERSION,
            packages: Vec::new(),
        }
    }

    /// The catalog that comes with the crate: no package at all (the data is the owner's).
    pub fn seed() -> Catalog {
        Catalog::parse(SEED).unwrap_or_else(|_| Catalog::empty())
    }

    /// Reads and checks a catalog.
    pub fn parse(text: &str) -> Result<Catalog, PkgError> {
        if text.len() > MAX_BYTES {
            return Err(PkgError::new(
                PkgCode::TooLarge,
                "catalog",
                format!("the file has {} bytes, the most is {MAX_BYTES}", text.len()),
            ));
        }
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let catalog: Catalog = serde_json::from_str(text)
            .map_err(|e| PkgError::new(PkgCode::Parse, "catalog", e.to_string()))?;
        catalog.validate()?;
        Ok(catalog)
    }

    /// The catalog as JSON, ready to keep.
    pub fn to_json(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).unwrap_or_default();
        text.push('\n');
        text
    }

    /// The rules of the data: the version, the number of packages, unique identifiers and names, every package valid.
    pub fn validate(&self) -> Result<(), PkgError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(PkgError::new(
                PkgCode::SchemaVersion,
                "catalog",
                format!(
                    "schema version {} is not the {SCHEMA_VERSION} this crate reads",
                    self.schema_version
                ),
            ));
        }
        if self.packages.len() > MAX_PACKAGES {
            return Err(PkgError::new(
                PkgCode::TooLarge,
                "catalog",
                format!(
                    "{} packages, the most is {MAX_PACKAGES}",
                    self.packages.len()
                ),
            ));
        }
        let mut ids = std::collections::HashSet::new();
        let mut names = std::collections::HashSet::new();
        for p in &self.packages {
            p.validate()?;
            if !ids.insert(p.id.as_str()) || !names.insert(p.name.to_ascii_lowercase()) {
                return Err(PkgError::new(
                    PkgCode::DuplicateId,
                    p.id.as_str(),
                    "two packages have this identifier or this name",
                ));
            }
        }
        Ok(())
    }

    /// The package with an identifier.
    pub fn get(&self, id: &str) -> Option<&Package> {
        self.packages.iter().find(|p| p.id == id)
    }

    /// The package with a name, in any case.
    pub fn by_name(&self, name: &str) -> Option<&Package> {
        self.packages
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name.trim()))
    }

    /// Puts the packages of an import in the catalog: the ones whose name is already there are left out, the others get a free identifier.
    pub fn merge(&mut self, packages: Vec<Package>) -> Result<MergeReport, PkgError> {
        let mut report = MergeReport {
            added: 0,
            duplicates: 0,
        };
        for mut package in packages {
            if self.by_name(&package.name).is_some() {
                report.duplicates += 1;
                continue;
            }
            if self.packages.len() >= MAX_PACKAGES {
                return Err(PkgError::new(
                    PkgCode::TooLarge,
                    "catalog",
                    format!("the catalog is full: the most is {MAX_PACKAGES} packages"),
                ));
            }
            let base = id_of(&package.name);
            let mut id = base.clone();
            let mut n = 2;
            while self.get(&id).is_some() {
                id = format!("{base}-{n}");
                n += 1;
            }
            package.id = id;
            package.validate()?;
            self.packages.push(package);
            report.added += 1;
        }
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(name: &str) -> Package {
        let mut p = Package::new("import", name, "test");
        p.height_mm = Some(1.0);
        p
    }

    #[test]
    fn the_seed_is_empty() {
        let seed = Catalog::seed();
        assert!(seed.packages.is_empty());
        assert_eq!(Catalog::parse(SEED).unwrap(), seed);
    }

    #[test]
    fn a_merge_gives_identifiers_and_leaves_out_names_already_there() {
        let mut c = Catalog::empty();
        let r = c
            .merge(vec![
                package("SOIC-8"),
                package("soic-8"),
                package("SOIC 8"),
            ])
            .unwrap();
        assert_eq!((r.added, r.duplicates), (2, 1));
        assert_eq!(c.packages[0].id, "soic-8");
        assert_eq!(c.packages[1].id, "soic-8-2");
        assert!(c.by_name(" Soic-8 ").is_some());
        c.validate().unwrap();
    }

    #[test]
    fn the_catalog_round_trips_through_json() {
        let mut c = Catalog::empty();
        c.merge(vec![package("A")]).unwrap();
        assert_eq!(Catalog::parse(&c.to_json()).unwrap(), c);
    }

    #[test]
    fn refusals() {
        assert_eq!(Catalog::parse("[").unwrap_err().code, PkgCode::Parse);
        assert_eq!(
            Catalog::parse(r#"{"schema_version":9,"packages":[]}"#)
                .unwrap_err()
                .code,
            PkgCode::SchemaVersion
        );
        let dup = r#"{"schema_version":1,"packages":[
            {"id":"a","name":"x","height_mm":1.0,"source":"s"},
            {"id":"b","name":"X","height_mm":1.0,"source":"s"}]}"#;
        assert_eq!(Catalog::parse(dup).unwrap_err().code, PkgCode::DuplicateId);
        let big = " ".repeat(MAX_BYTES + 1);
        assert_eq!(Catalog::parse(&big).unwrap_err().code, PkgCode::TooLarge);
    }
}
