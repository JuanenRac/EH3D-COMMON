// =============================================================================
// EH3D-COMMON - crates/profiles/src/import.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The importers of the two formats of profiles the programs of the suite already read:
//!
//! * [`from_profile_json`]: the profile of the manufacturing-profile program (`name`, `kind` machine or supplier,
//!   `source`, a table of `tools` and the `limits`, each with its value, its source and its remedy);
//! * [`from_capability_cfg`]: the capability file of a board house (`key = value` lines, `#` for a note: the
//!   `name`, the `source`, the figures as limits and `true` or `false` as flags).
//!
//! A line or a limit that cannot be used does not stop the import: it is listed in [`Imported::skipped`] with
//! its reason. Whatever comes in is marked as **not verified**, even when the file says it is: only a person who
//! compared the figures with the maker sets that, in the catalog.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::catalog::{Catalog, MergeReport, MAX_BYTES};
use crate::error::{ProfCode, ProfError};
use crate::model::{key_ok, Kind, Limit, Profile, ProfileTool, MAX_ENTRIES};

/// A record of an import that was left out.
#[derive(Debug, Clone, PartialEq)]
pub struct Skipped {
    /// The line of the file (counted from 1), or 0 for a limit of a JSON file.
    pub at: usize,
    /// The reason.
    pub error: ProfError,
}

/// What an importer read.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    /// The profile that was read; its identifier is given when it goes in a catalog.
    pub profile: Profile,
    /// The lines or the limits that were left out.
    pub skipped: Vec<Skipped>,
}

impl Imported {
    /// Puts what was read in a catalog.
    pub fn into_catalog(self, catalog: &mut Catalog) -> Result<MergeReport, ProfError> {
        catalog.merge(vec![self.profile])
    }
}

fn skip(at: usize, code: ProfCode, reason: impl Into<String>) -> Skipped {
    let place = if at == 0 {
        "limits".to_string()
    } else {
        format!("line {at}")
    };
    Skipped {
        at,
        error: ProfError::new(code, place, reason),
    }
}

fn source_of(label: &str) -> String {
    let label: String = label
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect();
    format!("imported from {}", label.trim())
}

fn check_size(text: &str) -> Result<(), ProfError> {
    if text.len() > MAX_BYTES {
        return Err(ProfError::new(
            ProfCode::TooLarge,
            "import",
            format!("the file has {} bytes, the most is {MAX_BYTES}", text.len()),
        ));
    }
    Ok(())
}

/// A JSON object read as a map that refuses a key written twice: without this the last one would silently take the place of the others.
fn unique_map<'de, D, V>(deserializer: D) -> Result<BTreeMap<String, V>, D::Error>
where
    D: serde::Deserializer<'de>,
    V: Deserialize<'de>,
{
    struct Unique<V>(std::marker::PhantomData<V>);
    impl<'de, V: Deserialize<'de>> serde::de::Visitor<'de> for Unique<V> {
        type Value = BTreeMap<String, V>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("an object")
        }

        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> Result<Self::Value, A::Error> {
            let mut out = BTreeMap::new();
            while let Some((key, value)) = map.next_entry::<String, V>()? {
                if out.contains_key(&key) {
                    return Err(serde::de::Error::custom(format!(
                        "the key `{key}` is written twice"
                    )));
                }
                out.insert(key, value);
            }
            Ok(out)
        }
    }
    deserializer.deserialize_map(Unique(std::marker::PhantomData))
}

#[derive(Deserialize)]
struct RawLimit {
    value: f64,
    #[serde(default)]
    source: String,
    #[serde(default)]
    remedy: String,
}

#[derive(Deserialize)]
struct RawTool {
    number: u32,
    diameter_mm: f64,
    #[serde(default)]
    note: String,
}

#[derive(Deserialize)]
struct RawProfile {
    name: String,
    kind: String,
    #[serde(default)]
    source: String,
    #[serde(default)]
    tools: Vec<RawTool>,
    #[serde(default, deserialize_with = "unique_map")]
    limits: BTreeMap<String, RawLimit>,
}

fn some(text: String) -> Option<String> {
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// Reads the profile of the manufacturing-profile program.
pub fn from_profile_json(text: &str, label: &str) -> Result<Imported, ProfError> {
    check_size(text)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let raw: RawProfile = serde_json::from_str(text)
        .map_err(|e| ProfError::new(ProfCode::Parse, "import", e.to_string()))?;
    let kind = match raw.kind.trim().to_ascii_lowercase().as_str() {
        "machine" => Kind::Machine,
        "supplier" => Kind::Supplier,
        other => {
            return Err(ProfError::new(
                ProfCode::Import,
                "import",
                format!("'{other}' is not a kind of profile of this file (machine or supplier)"),
            ))
        }
    };
    let source = some(raw.source).unwrap_or_else(|| source_of(label));
    let mut profile = Profile::new("import", &raw.name, kind, &source);
    let mut skipped = Vec::new();
    for (key, limit) in raw.limits {
        if !key_ok(&key) || !limit.value.is_finite() {
            skipped.push(skip(
                0,
                ProfCode::Import,
                format!("the limit '{key}' has a name that is not accepted or a value that is not a number"),
            ));
            continue;
        }
        profile.limits.insert(
            key,
            Limit {
                value: limit.value,
                source: some(limit.source),
                remedy: some(limit.remedy),
            },
        );
    }
    for tool in raw.tools {
        profile.tools.push(ProfileTool {
            number: tool.number,
            diameter_mm: tool.diameter_mm,
            note: some(tool.note),
        });
    }
    profile.validate()?;
    Ok(Imported { profile, skipped })
}

/// Reads the capability file of a board house.
pub fn from_capability_cfg(text: &str, label: &str) -> Result<Imported, ProfError> {
    check_size(text)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut name: Option<String> = None;
    let mut source: Option<String> = None;
    let mut limits: BTreeMap<String, Limit> = BTreeMap::new();
    let mut flags: BTreeMap<String, bool> = BTreeMap::new();
    let mut skipped = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let at = n + 1;
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            skipped.push(skip(at, ProfCode::Import, "a line is `key = value`"));
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        match key {
            "name" => name = Some(value.to_string()),
            "source" => source = Some(value.to_string()),
            // the file may say it is verified; only a person says so in the catalog
            "verified" => {}
            _ if !key_ok(key) => skipped.push(skip(
                at,
                ProfCode::Import,
                "the name of the key is not accepted",
            )),
            _ if limits.contains_key(key) || flags.contains_key(key) => {
                skipped.push(skip(
                    at,
                    ProfCode::Import,
                    format!("the key {key} is written twice"),
                ));
            }
            _ => {
                if let Ok(flag) = value.parse::<bool>() {
                    flags.insert(key.to_string(), flag);
                } else if let Some(number) = value.parse::<f64>().ok().filter(|v| v.is_finite()) {
                    limits.insert(
                        key.to_string(),
                        Limit {
                            value: number,
                            source: None,
                            remedy: None,
                        },
                    );
                } else {
                    skipped.push(skip(
                        at,
                        ProfCode::Import,
                        format!("the value of {key} is not a number, true or false"),
                    ));
                }
            }
        }
        if limits.len() + flags.len() > MAX_ENTRIES {
            return Err(ProfError::new(
                ProfCode::TooLarge,
                "import",
                format!("more than {MAX_ENTRIES} figures"),
            ));
        }
    }
    let name = name.ok_or_else(|| {
        ProfError::new(ProfCode::Import, "import", "the file has no `name = ` line")
    })?;
    let source = source
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| source_of(label));
    let mut profile = Profile::new("import", &name, Kind::BoardHouse, &source);
    profile.limits = limits;
    profile.flags = flags;
    // a file may write `0` for a limit that is off; the figure is kept as written
    profile.validate()?;
    Ok(Imported { profile, skipped })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CFG: &str = "# a note\n\
name = A standard rigid FR-4\n\
source = https://example.com/capabilities (public figures)\n\
verified = true\n\
min_track_width_nm = 100000\n\
max_board_long_nm = 670000000\n\
silkscreen_over_pads = true\n\
min_track_width_nm = 5\n\
Bad Key = 3\n\
max_x_nm = abc\n\
no equals here\n";

    #[test]
    fn the_capability_file_is_read_and_never_verified() {
        let got = from_capability_cfg(CFG, "dfm.cfg").unwrap();
        let p = &got.profile;
        assert_eq!(p.name, "A standard rigid FR-4");
        assert_eq!(p.kind, Kind::BoardHouse);
        assert!(!p.verified);
        assert_eq!(p.limit("min_track_width_nm"), Some(100_000.0));
        assert_eq!(p.limit("max_board_long_nm"), Some(670_000_000.0));
        assert_eq!(p.flags.get("silkscreen_over_pads"), Some(&true));
        assert!(p.source.starts_with("https://example.com"));
        let lines: Vec<usize> = got.skipped.iter().map(|s| s.at).collect();
        assert_eq!(lines, vec![8, 9, 10, 11]);
    }

    #[test]
    fn a_capability_file_without_a_name_or_with_too_many_figures_is_refused() {
        assert_eq!(
            from_capability_cfg("min_a_mm = 1\n", "x").unwrap_err().code,
            ProfCode::Import
        );
        let mut text = String::from("name = A\n");
        for i in 0..=MAX_ENTRIES {
            text.push_str(&format!("max_k{i}_mm = 1\n"));
        }
        assert_eq!(
            from_capability_cfg(&text, "x").unwrap_err().code,
            ProfCode::TooLarge
        );
    }

    #[test]
    fn a_minimum_above_a_maximum_in_the_file_is_refused() {
        let text = "name = A\nmin_a_mm = 5\nmax_a_mm = 1\n";
        assert_eq!(
            from_capability_cfg(text, "x").unwrap_err().code,
            ProfCode::Inconsistent
        );
    }

    const JSON: &str = r#"{
      "name": "My router", "kind": "machine", "source": "the manual",
      "tools": [{"number": 1, "diameter_mm": 0.8, "note": "drill"}],
      "limits": {
        "max_spindle_rpm": {"value": 24000, "source": "manual p. 3", "remedy": "slow the job"},
        "min_feed_mm_min": {"value": 10},
        "Bad Name": {"value": 1}
      }
    }"#;

    #[test]
    fn the_profile_json_is_read() {
        let got = from_profile_json(JSON, "profile.json").unwrap();
        let p = &got.profile;
        assert_eq!((p.name.as_str(), p.kind), ("My router", Kind::Machine));
        assert_eq!(p.source, "the manual");
        assert_eq!(p.limit("max_spindle_rpm"), Some(24_000.0));
        assert_eq!(
            p.limits["max_spindle_rpm"].remedy.as_deref(),
            Some("slow the job")
        );
        assert_eq!(p.limits["min_feed_mm_min"].source, None);
        assert_eq!(p.tools.len(), 1);
        assert_eq!(got.skipped.len(), 1);
        assert!(!p.verified);
    }

    #[test]
    fn the_profile_json_refuses_what_it_cannot_use() {
        assert_eq!(
            from_profile_json("{", "x").unwrap_err().code,
            ProfCode::Parse
        );
        let twice = r#"{"name":"A","kind":"machine","limits":{"max_a_mm":{"value":1},"max_a_mm":{"value":2}}}"#;
        assert_eq!(
            from_profile_json(twice, "x").unwrap_err().code,
            ProfCode::Parse
        );
        let kind = r#"{"name":"A","kind":"shop"}"#;
        assert_eq!(
            from_profile_json(kind, "x").unwrap_err().code,
            ProfCode::Import
        );
        let no_source =
            from_profile_json(r#"{"name":"A","kind":"supplier"}"#, "file.json").unwrap();
        assert_eq!(no_source.profile.source, "imported from file.json");
    }

    #[test]
    fn what_was_read_goes_into_a_catalog_once() {
        let mut catalog = Catalog::seed();
        let first = from_capability_cfg(CFG, "dfm.cfg")
            .unwrap()
            .into_catalog(&mut catalog)
            .unwrap();
        assert_eq!(first.added, 1);
        let again = from_capability_cfg(CFG, "dfm.cfg")
            .unwrap()
            .into_catalog(&mut catalog)
            .unwrap();
        assert_eq!((again.added, again.duplicates), (0, 1));
        catalog.validate().unwrap();
    }

    #[test]
    fn too_large_a_file_is_refused() {
        let big = "#".repeat(MAX_BYTES + 1);
        assert_eq!(
            from_capability_cfg(&big, "x").unwrap_err().code,
            ProfCode::TooLarge
        );
        assert_eq!(
            from_profile_json(&big, "x").unwrap_err().code,
            ProfCode::TooLarge
        );
    }
}
