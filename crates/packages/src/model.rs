// =============================================================================
// EH3D-COMMON - crates/packages/src/model.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The record of a package and the checks of its values.

use serde::{Deserialize, Serialize};

use crate::error::{PkgCode, PkgError};

/// The version of the schema this crate reads and writes.
pub const SCHEMA_VERSION: u32 = 1;
/// The longest name or source, in characters.
pub const MAX_TEXT: usize = 200;
/// The largest size of a body, a pitch or a span, in millimetres.
pub const MAX_SIZE_MM: f64 = 200.0;
/// The most pins a package has.
pub const MAX_PINS: u32 = 5000;

/// A package. A size that is not given is absent; nothing is guessed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Package {
    /// The stable identifier (lower case letters, digits, `.`, `_` and `-`), unique in the catalog.
    pub id: String,
    /// The name as the owner or the file writes it (`0402`, `SOIC-8`, `RESC1608X55N`).
    pub name: String,
    /// The long side of the body, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_long_mm: Option<f64>,
    /// The short side of the body, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_short_mm: Option<f64>,
    /// The height, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height_mm: Option<f64>,
    /// The pitch of the leads, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_mm: Option<f64>,
    /// The span over the leads, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span_mm: Option<f64>,
    /// The number of pins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pins: Option<u32>,
    /// The width of the tape that holds the part, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tape_mm: Option<f64>,
    /// Where the figures come from (a file that was imported, a data sheet, a measure).
    pub source: String,
    /// True only when the figures were checked against the part itself; an import never sets it.
    #[serde(default)]
    pub verified: bool,
}

fn text_ok(what: &str, text: &str, at: &str) -> Result<(), PkgError> {
    if text.trim().is_empty()
        || text.chars().count() > MAX_TEXT
        || text.chars().any(|c| c.is_control())
    {
        return Err(PkgError::new(
            PkgCode::Text,
            at,
            format!("{what} must have 1 to {MAX_TEXT} characters and no control character"),
        ));
    }
    Ok(())
}

fn size_ok(what: &str, v: Option<f64>, at: &str) -> Result<(), PkgError> {
    match v {
        Some(v) if !(v.is_finite() && v > 0.0 && v <= MAX_SIZE_MM) => Err(PkgError::new(
            PkgCode::OutOfRange,
            at,
            format!("{what} is {v}: it must be more than 0 and at most {MAX_SIZE_MM}"),
        )),
        _ => Ok(()),
    }
}

/// True for an identifier of lower case letters, digits, `.`, `_` and `-`, at most 64 characters.
pub fn id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
        })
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
        "package".into()
    } else {
        id
    }
}

impl Package {
    /// A package with only its name and source; the sizes are absent.
    pub fn new(id: &str, name: &str, source: &str) -> Package {
        Package {
            id: id.to_string(),
            name: name.trim().to_string(),
            body_long_mm: None,
            body_short_mm: None,
            height_mm: None,
            pitch_mm: None,
            span_mm: None,
            pins: None,
            tape_mm: None,
            source: source.trim().to_string(),
            verified: false,
        }
    }

    /// True when at least one size is given.
    pub fn has_size(&self) -> bool {
        self.body_long_mm.is_some()
            || self.body_short_mm.is_some()
            || self.height_mm.is_some()
            || self.pitch_mm.is_some()
            || self.span_mm.is_some()
            || self.pins.is_some()
    }

    /// Every value must make sense; the error names the package and the field.
    pub fn validate(&self) -> Result<(), PkgError> {
        let at = self.id.as_str();
        if !id_ok(&self.id) {
            return Err(PkgError::new(
                PkgCode::Text,
                at,
                "the identifier must have 1 to 64 characters: lower case letters, digits, '.', '_' or '-'",
            ));
        }
        text_ok("the name", &self.name, at)?;
        text_ok("the source", &self.source, at)?;
        size_ok("body_long_mm", self.body_long_mm, at)?;
        size_ok("body_short_mm", self.body_short_mm, at)?;
        size_ok("height_mm", self.height_mm, at)?;
        size_ok("pitch_mm", self.pitch_mm, at)?;
        size_ok("span_mm", self.span_mm, at)?;
        size_ok("tape_mm", self.tape_mm, at)?;
        if let Some(pins) = self.pins {
            if pins == 0 || pins > MAX_PINS {
                return Err(PkgError::new(
                    PkgCode::OutOfRange,
                    at,
                    format!("pins is {pins}: it must be from 1 to {MAX_PINS}"),
                ));
            }
        }
        if !self.has_size() {
            return Err(PkgError::new(
                PkgCode::Inconsistent,
                at,
                "a package gives at least one size (a body side, the height, the pitch, the span or the pins)",
            ));
        }
        if let (Some(long), Some(short)) = (self.body_long_mm, self.body_short_mm) {
            if short > long {
                return Err(PkgError::new(
                    PkgCode::Inconsistent,
                    at,
                    "the short side of the body is longer than the long side",
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chip() -> Package {
        let mut p = Package::new("0402", "0402", "test");
        p.body_long_mm = Some(1.0);
        p.body_short_mm = Some(0.5);
        p
    }

    #[test]
    fn a_package_with_a_size_is_valid() {
        chip().validate().unwrap();
    }

    #[test]
    fn a_package_without_any_size_is_refused() {
        let p = Package::new("a", "A", "test");
        assert_eq!(p.validate().unwrap_err().code, PkgCode::Inconsistent);
    }

    #[test]
    fn sizes_and_pins_are_checked() {
        let mut p = chip();
        p.body_short_mm = Some(2.0);
        assert_eq!(p.validate().unwrap_err().code, PkgCode::Inconsistent);
        let mut p = chip();
        p.height_mm = Some(f64::INFINITY);
        assert_eq!(p.validate().unwrap_err().code, PkgCode::OutOfRange);
        let mut p = chip();
        p.pins = Some(0);
        assert_eq!(p.validate().unwrap_err().code, PkgCode::OutOfRange);
        let mut p = chip();
        p.tape_mm = Some(-8.0);
        assert_eq!(p.validate().unwrap_err().code, PkgCode::OutOfRange);
    }

    #[test]
    fn identifiers_come_from_names() {
        assert_eq!(id_of(" SOIC-N 8/W "), "soic-n-8-w");
        assert_eq!(id_of(""), "package");
        assert_eq!(id_of(&"A".repeat(100)).len(), 64);
        assert!(id_ok(&id_of("QFN-32-5x5")));
    }

    #[test]
    fn an_unknown_field_is_refused() {
        let text = r#"{"id":"a","name":"A","source":"s","height_mm":1.0,"cost":1}"#;
        assert!(serde_json::from_str::<Package>(text).is_err());
    }
}
