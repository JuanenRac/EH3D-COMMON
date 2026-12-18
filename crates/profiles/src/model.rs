// =============================================================================
// EH3D-COMMON - crates/profiles/src/model.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The record of a manufacturer profile and the checks of its values.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{ProfCode, ProfError};

/// The version of the schema this crate reads and writes.
pub const SCHEMA_VERSION: u32 = 1;
/// The longest name, source, note or key, in characters.
pub const MAX_TEXT: usize = 200;
/// The most limits, flags and tools a profile holds.
pub const MAX_ENTRIES: usize = 500;

/// Whose capabilities a profile describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    /// A house that makes bare boards.
    #[serde(rename = "board-house")]
    BoardHouse,
    /// A house that assembles boards.
    #[serde(rename = "assembler")]
    Assembler,
    /// A machine of a workshop or a factory.
    #[serde(rename = "machine")]
    Machine,
    /// The restrictions of any other supplier.
    #[serde(rename = "supplier")]
    Supplier,
}

impl Kind {
    /// Every kind, in order.
    pub const ALL: [Kind; 4] = [
        Kind::BoardHouse,
        Kind::Assembler,
        Kind::Machine,
        Kind::Supplier,
    ];

    /// The word the files use.
    pub fn key(self) -> &'static str {
        match self {
            Kind::BoardHouse => "board-house",
            Kind::Assembler => "assembler",
            Kind::Machine => "machine",
            Kind::Supplier => "supplier",
        }
    }

    /// The kind a word names (any case).
    pub fn parse(text: &str) -> Option<Kind> {
        let text = text.trim().to_ascii_lowercase();
        Kind::ALL.into_iter().find(|k| k.key() == text)
    }
}

/// One limit: the bound, where it comes from and what to do about a violation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limit {
    /// The bound, in the unit the name of the limit ends in (`_mm`, `_nm`, `_rpm`...).
    pub value: f64,
    /// Where the bound comes from, when it has a source of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// What to change in a design that does not meet the bound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remedy: Option<String>,
}

/// A tool of the tool table of a machine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileTool {
    /// The number of the tool in the table.
    pub number: u32,
    /// Its diameter, in millimetres.
    pub diameter_mm: f64,
    /// A free note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A manufacturer profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    /// The stable identifier (lower case letters, digits, `.`, `_` and `-`), unique in the catalog.
    pub id: String,
    /// The name of the house or the machine.
    pub name: String,
    /// What it is.
    pub kind: Kind,
    /// Where the figures come from (a page of the maker, a manual, a file that was imported).
    pub source: String,
    /// True only when the figures were compared with the maker by a person; an import never sets it.
    #[serde(default)]
    pub verified: bool,
    /// The limits, named by what they bound and the unit they end in (`min_track_width_nm`).
    #[serde(default)]
    pub limits: BTreeMap<String, Limit>,
    /// The yes and no rules (`silkscreen_over_pads`).
    #[serde(default)]
    pub flags: BTreeMap<String, bool>,
    /// The tool table of a machine.
    #[serde(default)]
    pub tools: Vec<ProfileTool>,
}

fn text_ok(what: &str, text: &str, at: &str) -> Result<(), ProfError> {
    if text.trim().is_empty()
        || text.chars().count() > MAX_TEXT
        || text.chars().any(|c| c.is_control())
    {
        return Err(ProfError::new(
            ProfCode::Text,
            at,
            format!("{what} must have 1 to {MAX_TEXT} characters and no control character"),
        ));
    }
    Ok(())
}

/// True for an identifier of lower case letters, digits, `.`, `_` and `-`, at most 64 characters.
pub fn id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
        })
        && id.len() <= 64
}

/// True for the name of a limit or a flag: lower case letters, digits and `_`, starting with a letter, at most 64 characters.
pub fn key_ok(key: &str) -> bool {
    key.len() <= 64
        && key.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// The identifier a name gives: lower case, anything that is not a letter, a digit, `.` or `_` becomes `-`, at most 64 characters.
pub fn id_of(name: &str) -> String {
    let id: String = name
        .trim()
        .chars()
        .map(|c| {
            let c = c.to_ascii_lowercase();
            if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .take(64)
        .collect();
    if id.is_empty() {
        "profile".into()
    } else {
        id
    }
}

impl Profile {
    /// A profile with only what every profile has; the limits are absent.
    pub fn new(id: &str, name: &str, kind: Kind, source: &str) -> Profile {
        Profile {
            id: id.to_string(),
            name: name.trim().to_string(),
            kind,
            source: source.trim().to_string(),
            verified: false,
            limits: BTreeMap::new(),
            flags: BTreeMap::new(),
            tools: Vec::new(),
        }
    }

    /// Every value must make sense; the error names the profile and the field.
    pub fn validate(&self) -> Result<(), ProfError> {
        let at = self.id.as_str();
        if !id_ok(&self.id) {
            return Err(ProfError::new(
                ProfCode::Text,
                at,
                "the identifier must have 1 to 64 characters: lower case letters, digits, '.', '_' or '-'",
            ));
        }
        text_ok("the name", &self.name, at)?;
        text_ok("the source", &self.source, at)?;
        if self.limits.len() + self.flags.len() + self.tools.len() > MAX_ENTRIES {
            return Err(ProfError::new(
                ProfCode::TooLarge,
                at,
                format!("a profile holds at most {MAX_ENTRIES} limits, flags and tools together"),
            ));
        }
        for (key, limit) in &self.limits {
            if !key_ok(key) {
                return Err(ProfError::new(
                    ProfCode::Text,
                    at,
                    format!(
                        "'{key}' is not a name of a limit (lower case letters, digits and '_')"
                    ),
                ));
            }
            if !limit.value.is_finite() {
                return Err(ProfError::new(
                    ProfCode::OutOfRange,
                    at,
                    format!("the limit {key} is not a finite number"),
                ));
            }
            for note in [&limit.source, &limit.remedy].into_iter().flatten() {
                text_ok("the source or the remedy of a limit", note, at)?;
            }
        }
        for key in self.flags.keys() {
            if !key_ok(key) {
                return Err(ProfError::new(
                    ProfCode::Text,
                    at,
                    format!("'{key}' is not a name of a flag (lower case letters, digits and '_')"),
                ));
            }
            if self.limits.contains_key(key) {
                return Err(ProfError::new(
                    ProfCode::DuplicateId,
                    at,
                    format!("'{key}' is both a limit and a flag"),
                ));
            }
        }
        let mut numbers = std::collections::HashSet::new();
        for tool in &self.tools {
            if !(tool.diameter_mm.is_finite()
                && tool.diameter_mm > 0.0
                && tool.diameter_mm <= 100.0)
            {
                return Err(ProfError::new(
                    ProfCode::OutOfRange,
                    at,
                    format!(
                        "the tool {} has a diameter that is not between 0 and 100 mm",
                        tool.number
                    ),
                ));
            }
            if !numbers.insert(tool.number) {
                return Err(ProfError::new(
                    ProfCode::DuplicateId,
                    at,
                    format!("the tool number {} is in the table twice", tool.number),
                ));
            }
            if let Some(note) = &tool.note {
                text_ok("the note of a tool", note, at)?;
            }
        }
        // a minimum above its maximum can never be met
        for (key, min) in &self.limits {
            if let Some(rest) = key.strip_prefix("min_") {
                if let Some(max) = self.limits.get(&format!("max_{rest}")) {
                    if min.value > max.value {
                        return Err(ProfError::new(
                            ProfCode::Inconsistent,
                            at,
                            format!("min_{rest} is above max_{rest}"),
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// The bound of a limit.
    pub fn limit(&self, key: &str) -> Option<f64> {
        self.limits.get(key).map(|l| l.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limit(v: f64) -> Limit {
        Limit {
            value: v,
            source: None,
            remedy: None,
        }
    }

    fn base() -> Profile {
        let mut p = Profile::new("jlc", "A house", Kind::BoardHouse, "test");
        p.limits
            .insert("min_track_width_nm".into(), limit(100_000.0));
        p.limits
            .insert("max_track_width_nm".into(), limit(500_000.0));
        p.flags.insert("silkscreen_over_pads".into(), true);
        p
    }

    #[test]
    fn a_profile_is_valid() {
        let p = base();
        p.validate().unwrap();
        assert_eq!(p.limit("min_track_width_nm"), Some(100_000.0));
        assert_eq!(p.limit("nothing"), None);
    }

    #[test]
    fn a_minimum_above_its_maximum_is_refused() {
        let mut p = base();
        p.limits
            .insert("min_track_width_nm".into(), limit(900_000.0));
        assert_eq!(p.validate().unwrap_err().code, ProfCode::Inconsistent);
    }

    #[test]
    fn names_numbers_and_texts_are_checked() {
        let mut p = base();
        p.limits.insert("Bad Name".into(), limit(1.0));
        assert_eq!(p.validate().unwrap_err().code, ProfCode::Text);
        let mut p = base();
        p.limits.insert("max_x_mm".into(), limit(f64::NAN));
        assert_eq!(p.validate().unwrap_err().code, ProfCode::OutOfRange);
        let mut p = base();
        p.flags.insert("min_track_width_nm".into(), false);
        assert_eq!(p.validate().unwrap_err().code, ProfCode::DuplicateId);
        let mut p = base();
        p.source = "".into();
        assert_eq!(p.validate().unwrap_err().code, ProfCode::Text);
    }

    #[test]
    fn the_tool_table_is_checked() {
        let mut p = base();
        p.tools.push(ProfileTool {
            number: 1,
            diameter_mm: 0.8,
            note: None,
        });
        p.validate().unwrap();
        p.tools.push(ProfileTool {
            number: 1,
            diameter_mm: 1.0,
            note: None,
        });
        assert_eq!(p.validate().unwrap_err().code, ProfCode::DuplicateId);
        p.tools[1].number = 2;
        p.tools[1].diameter_mm = 0.0;
        assert_eq!(p.validate().unwrap_err().code, ProfCode::OutOfRange);
    }

    #[test]
    fn the_words_of_the_kinds_round_trip() {
        for k in Kind::ALL {
            assert_eq!(Kind::parse(k.key()), Some(k));
            assert_eq!(
                serde_json::to_string(&k).unwrap(),
                format!("\"{}\"", k.key())
            );
        }
        assert_eq!(Kind::parse("Machine "), Some(Kind::Machine));
        assert_eq!(Kind::parse("shop"), None);
    }

    #[test]
    fn identifiers_come_from_names() {
        assert_eq!(
            id_of("JLCPCB standard rigid FR-4"),
            "jlcpcb-standard-rigid-fr-4"
        );
        assert_eq!(id_of(""), "profile");
        assert!(id_ok(&id_of("PCBWay / 2 layers")));
    }
}
