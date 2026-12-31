// =============================================================================
// EH3D-COMMON - crates/profiles/src/catalog.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The [`Catalog`]: the profiles the owner keeps, read from and written to one JSON file. The catalog
//! that comes with the crate is empty: the figures of a manufacturer are the owner's to bring in.

use serde::{Deserialize, Serialize};

use crate::error::{ProfCode, ProfError};
use crate::model::{id_of, Kind, Profile, SCHEMA_VERSION};

/// The largest file read, in bytes.
pub const MAX_BYTES: usize = 4 * 1024 * 1024;
/// The most profiles a catalog holds.
pub const MAX_PROFILES: usize = 1_000;

const SEED: &str = include_str!("../data/profiles.json");

/// What a merge did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MergeReport {
    /// Profiles that were new and went in.
    pub added: usize,
    /// Profiles whose name and kind were already there and were left out.
    pub duplicates: usize,
}

/// The profiles of the owner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    /// The version of the schema.
    pub schema_version: u32,
    /// The profiles, in the order they came in.
    pub profiles: Vec<Profile>,
}

impl Catalog {
    /// A catalog with no profile.
    pub fn empty() -> Catalog {
        Catalog {
            schema_version: SCHEMA_VERSION,
            profiles: Vec::new(),
        }
    }

    /// The catalog that comes with the crate: no profile at all.
    pub fn seed() -> Catalog {
        Catalog::parse(SEED).unwrap_or_else(|_| Catalog::empty())
    }

    /// Reads and checks a catalog.
    pub fn parse(text: &str) -> Result<Catalog, ProfError> {
        if text.len() > MAX_BYTES {
            return Err(ProfError::new(
                ProfCode::TooLarge,
                "catalog",
                format!("the file has {} bytes, the most is {MAX_BYTES}", text.len()),
            ));
        }
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let catalog: Catalog = serde_json::from_str(text)
            .map_err(|e| ProfError::new(ProfCode::Parse, "catalog", e.to_string()))?;
        catalog.validate()?;
        Ok(catalog)
    }

    /// The catalog as JSON, ready to keep.
    pub fn to_json(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).unwrap_or_default();
        text.push('\n');
        text
    }

    /// The rules of the data: the version, the number of profiles, unique identifiers and every profile valid.
    pub fn validate(&self) -> Result<(), ProfError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(ProfError::new(
                ProfCode::SchemaVersion,
                "catalog",
                format!(
                    "schema version {} is not the {SCHEMA_VERSION} this crate reads",
                    self.schema_version
                ),
            ));
        }
        if self.profiles.len() > MAX_PROFILES {
            return Err(ProfError::new(
                ProfCode::TooLarge,
                "catalog",
                format!(
                    "{} profiles, the most is {MAX_PROFILES}",
                    self.profiles.len()
                ),
            ));
        }
        let mut ids = std::collections::HashSet::new();
        for p in &self.profiles {
            p.validate()?;
            if !ids.insert(p.id.as_str()) {
                return Err(ProfError::new(
                    ProfCode::DuplicateId,
                    p.id.as_str(),
                    "two profiles have this identifier",
                ));
            }
        }
        Ok(())
    }

    /// The profile with an identifier.
    pub fn get(&self, id: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == id)
    }

    /// The profiles of a kind, in the order of the catalog.
    pub fn of_kind(&self, kind: Kind) -> Vec<&Profile> {
        self.profiles.iter().filter(|p| p.kind == kind).collect()
    }

    /// Puts the profiles of an import in the catalog: one whose name and kind are already there is left out, the others get a free identifier.
    pub fn merge(&mut self, profiles: Vec<Profile>) -> Result<MergeReport, ProfError> {
        // all or nothing: a profile that is refused half way does not leave the ones before it in the catalog
        let before = self.profiles.len();
        let done = self.merge_each(profiles);
        if done.is_err() {
            self.profiles.truncate(before);
        }
        done
    }

    fn merge_each(&mut self, profiles: Vec<Profile>) -> Result<MergeReport, ProfError> {
        let mut report = MergeReport {
            added: 0,
            duplicates: 0,
        };
        for mut profile in profiles {
            if self
                .profiles
                .iter()
                .any(|p| p.kind == profile.kind && p.name.eq_ignore_ascii_case(&profile.name))
            {
                report.duplicates += 1;
                continue;
            }
            if self.profiles.len() >= MAX_PROFILES {
                return Err(ProfError::new(
                    ProfCode::TooLarge,
                    "catalog",
                    format!("the catalog is full: the most is {MAX_PROFILES} profiles"),
                ));
            }
            let base = id_of(&profile.name);
            let mut id = base.clone();
            let mut n = 2;
            while self.get(&id).is_some() {
                // an identifier has 64 characters at most, the number included
                let number = format!("-{n}");
                let kept = base.len().min(64 - number.len());
                id = format!("{}{number}", &base[..kept]);
                n += 1;
            }
            profile.id = id;
            profile.validate()?;
            self.profiles.push(profile);
            report.added += 1;
        }
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(name: &str, kind: Kind) -> Profile {
        Profile::new("import", name, kind, "test")
    }

    #[test]
    fn two_long_names_with_one_identifier_are_both_taken() {
        let mut c = Catalog::empty();
        let long = "a".repeat(63);
        let report = c
            .merge(vec![
                profile(&format!("{long}!"), Kind::Machine),
                profile(&format!("{long}?"), Kind::Machine),
            ])
            .unwrap();
        assert_eq!(report.added, 2);
        assert!(c.profiles.iter().all(|p| p.id.len() <= 64));
    }

    #[test]
    fn the_seed_is_empty() {
        let seed = Catalog::seed();
        assert!(seed.profiles.is_empty());
        assert_eq!(Catalog::parse(SEED).unwrap(), seed);
    }

    #[test]
    fn a_merge_gives_identifiers_and_leaves_out_what_is_there() {
        let mut c = Catalog::empty();
        let r = c
            .merge(vec![
                profile("A house", Kind::BoardHouse),
                profile("a house", Kind::BoardHouse),
                profile("A house", Kind::Assembler),
            ])
            .unwrap();
        assert_eq!((r.added, r.duplicates), (2, 1));
        assert_eq!(c.profiles[0].id, "a-house");
        assert_eq!(c.profiles[1].id, "a-house-2");
        assert_eq!(c.of_kind(Kind::Assembler).len(), 1);
        c.validate().unwrap();
    }

    #[test]
    fn the_catalog_round_trips_through_json() {
        let mut c = Catalog::empty();
        let mut p = profile("A", Kind::Machine);
        p.limits.insert(
            "max_feed_mm_min".into(),
            crate::model::Limit {
                value: 3000.0,
                source: Some("manual".into()),
                remedy: None,
            },
        );
        c.merge(vec![p]).unwrap();
        assert_eq!(Catalog::parse(&c.to_json()).unwrap(), c);
    }

    #[test]
    fn refusals() {
        assert_eq!(Catalog::parse("nope").unwrap_err().code, ProfCode::Parse);
        assert_eq!(
            Catalog::parse(r#"{"schema_version":3,"profiles":[]}"#)
                .unwrap_err()
                .code,
            ProfCode::SchemaVersion
        );
        let dup = r#"{"schema_version":1,"profiles":[
            {"id":"a","name":"x","kind":"machine","source":"s"},
            {"id":"a","name":"y","kind":"machine","source":"s"}]}"#;
        assert_eq!(Catalog::parse(dup).unwrap_err().code, ProfCode::DuplicateId);
        let big = " ".repeat(MAX_BYTES + 1);
        assert_eq!(Catalog::parse(&big).unwrap_err().code, ProfCode::TooLarge);
    }
}
