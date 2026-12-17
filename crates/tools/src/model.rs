// =============================================================================
// EH3D-COMMON - crates/tools/src/model.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The record of a tool, as written in the JSON files and the checks of its values.

use serde::{Deserialize, Serialize};

use crate::error::{ToolsCode, ToolsError};

/// The version of the schema this crate reads and writes.
pub const SCHEMA_VERSION: u32 = 1;
/// The largest diameter of a tool, in millimetres.
pub const MAX_DIAMETER_MM: f64 = 50.0;
/// The largest shank, in millimetres.
pub const MAX_SHANK_MM: f64 = 25.0;
/// The longest name, source or material, in characters.
pub const MAX_TEXT: usize = 200;

/// What a tool does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    /// A drill bit.
    #[serde(rename = "drill")]
    Drill,
    /// An end mill (a router bit).
    #[serde(rename = "end-mill")]
    EndMill,
    /// A V-bit.
    #[serde(rename = "v-bit")]
    VBit,
    /// An engraver.
    #[serde(rename = "engraver")]
    Engraver,
    /// A laser (the width of the beam).
    #[serde(rename = "laser")]
    Laser,
    /// A nozzle.
    #[serde(rename = "nozzle")]
    Nozzle,
}

impl Kind {
    /// Every kind, in order.
    pub const ALL: [Kind; 6] = [
        Kind::Drill,
        Kind::EndMill,
        Kind::VBit,
        Kind::Engraver,
        Kind::Laser,
        Kind::Nozzle,
    ];

    /// The word the files use.
    pub fn key(self) -> &'static str {
        match self {
            Kind::Drill => "drill",
            Kind::EndMill => "end-mill",
            Kind::VBit => "v-bit",
            Kind::Engraver => "engraver",
            Kind::Laser => "laser",
            Kind::Nozzle => "nozzle",
        }
    }

    /// The kind a word names (any case).
    pub fn parse(text: &str) -> Option<Kind> {
        let text = text.trim().to_ascii_lowercase();
        Kind::ALL.into_iter().find(|k| k.key() == text)
    }

    /// True when the tool needs the included angle of its tip.
    pub fn needs_angle(self) -> bool {
        matches!(self, Kind::VBit | Kind::Engraver)
    }
}

/// A tool. A figure that the owner or the source does not give is absent; nothing is guessed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    /// The stable identifier (lower case letters, digits, `.`, `_` and `-`), unique in the catalog.
    pub id: String,
    /// The name the person reads.
    pub name: String,
    /// What the tool does.
    pub kind: Kind,
    /// The cutting diameter (the width of the beam for a laser), in millimetres.
    pub diameter_mm: f64,
    /// How many flutes it has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flutes: Option<u32>,
    /// The length that can cut, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_mm: Option<f64>,
    /// The included angle of a V-bit or an engraver, in degrees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tip_angle_deg: Option<f64>,
    /// The shank, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shank_mm: Option<f64>,
    /// What the tool is made of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    /// Where the figures come from (a file that was imported, a data sheet, a measure).
    pub source: String,
    /// True only when the figures were checked against the tool itself; an import never sets it.
    #[serde(default)]
    pub verified: bool,
}

fn text_ok(what: &str, text: &str, at: &str) -> Result<(), ToolsError> {
    if text.trim().is_empty()
        || text.chars().count() > MAX_TEXT
        || text.chars().any(|c| c.is_control())
    {
        return Err(ToolsError::new(
            ToolsCode::Text,
            at,
            format!("{what} must have 1 to {MAX_TEXT} characters and no control character"),
        ));
    }
    Ok(())
}

fn range(what: &str, v: f64, min_open: bool, max: f64, at: &str) -> Result<(), ToolsError> {
    let low_ok = if min_open { v > 0.0 } else { v >= 0.0 };
    if v.is_finite() && low_ok && v <= max {
        Ok(())
    } else {
        Err(ToolsError::new(
            ToolsCode::OutOfRange,
            at,
            format!("{what} is {v}: it must be more than 0 and at most {max}"),
        ))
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

impl Tool {
    /// A tool with only what every tool has; the other figures are absent.
    pub fn new(id: &str, name: &str, kind: Kind, diameter_mm: f64, source: &str) -> Tool {
        Tool {
            id: id.to_string(),
            name: name.trim().to_string(),
            kind,
            diameter_mm,
            flutes: None,
            length_mm: None,
            tip_angle_deg: None,
            shank_mm: None,
            material: None,
            source: source.trim().to_string(),
            verified: false,
        }
    }

    /// Every value must make sense; the error names the tool and the field.
    pub fn validate(&self) -> Result<(), ToolsError> {
        let at = self.id.as_str();
        if !id_ok(&self.id) {
            return Err(ToolsError::new(
                ToolsCode::Text,
                at,
                "the identifier must have 1 to 64 characters: lower case letters, digits, '.', '_' or '-'",
            ));
        }
        text_ok("the name", &self.name, at)?;
        text_ok("the source", &self.source, at)?;
        if let Some(material) = &self.material {
            text_ok("the material", material, at)?;
        }
        range("diameter_mm", self.diameter_mm, true, MAX_DIAMETER_MM, at)?;
        if let Some(flutes) = self.flutes {
            if !(1..=8).contains(&flutes) {
                return Err(ToolsError::new(
                    ToolsCode::OutOfRange,
                    at,
                    format!("flutes is {flutes}: it must be from 1 to 8"),
                ));
            }
        }
        if let Some(v) = self.length_mm {
            range("length_mm", v, true, 500.0, at)?;
        }
        if let Some(v) = self.shank_mm {
            range("shank_mm", v, true, MAX_SHANK_MM, at)?;
        }
        if let Some(v) = self.tip_angle_deg {
            range("tip_angle_deg", v, true, 180.0, at)?;
        }
        if self.kind.needs_angle() && self.tip_angle_deg.is_none() {
            return Err(ToolsError::new(
                ToolsCode::Inconsistent,
                at,
                "a V-bit or an engraver needs its tip_angle_deg",
            ));
        }
        // a drill with a reduced shank exists; only a shank thinner than half the bit is refused
        if self.shank_mm.is_some_and(|s| s * 2.0 < self.diameter_mm) {
            return Err(ToolsError::new(
                ToolsCode::Inconsistent,
                at,
                "the shank is less than half the diameter",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drill() -> Tool {
        Tool::new("drill-800", "Drill 0.8 mm", Kind::Drill, 0.8, "test")
    }

    #[test]
    fn a_plain_tool_is_valid() {
        drill().validate().unwrap();
    }

    #[test]
    fn a_v_bit_needs_its_angle() {
        let mut t = Tool::new("v-bit-100", "V 20", Kind::VBit, 0.1, "test");
        assert_eq!(t.validate().unwrap_err().code, ToolsCode::Inconsistent);
        t.tip_angle_deg = Some(20.0);
        t.validate().unwrap();
    }

    #[test]
    fn values_out_of_range_are_refused() {
        let mut t = drill();
        t.diameter_mm = 0.0;
        assert_eq!(t.validate().unwrap_err().code, ToolsCode::OutOfRange);
        t.diameter_mm = f64::NAN;
        assert_eq!(t.validate().unwrap_err().code, ToolsCode::OutOfRange);
        t.diameter_mm = 51.0;
        assert_eq!(t.validate().unwrap_err().code, ToolsCode::OutOfRange);
        let mut t = drill();
        t.flutes = Some(9);
        assert_eq!(t.validate().unwrap_err().code, ToolsCode::OutOfRange);
        let mut t = drill();
        t.shank_mm = Some(0.1);
        assert_eq!(t.validate().unwrap_err().code, ToolsCode::Inconsistent);
    }

    #[test]
    fn texts_and_identifiers_are_checked() {
        let mut t = drill();
        t.name = "a\nb".into();
        assert_eq!(t.validate().unwrap_err().code, ToolsCode::Text);
        let mut t = drill();
        t.id = "Drill 800".into();
        assert_eq!(t.validate().unwrap_err().code, ToolsCode::Text);
        let mut t = drill();
        t.source = "  ".into();
        assert_eq!(t.validate().unwrap_err().code, ToolsCode::Text);
    }

    #[test]
    fn the_words_of_the_kinds_round_trip() {
        for k in Kind::ALL {
            assert_eq!(Kind::parse(k.key()), Some(k));
            let json = serde_json::to_string(&k).unwrap();
            assert_eq!(json, format!("\"{}\"", k.key()));
        }
        assert_eq!(Kind::parse(" END-MILL "), Some(Kind::EndMill));
        assert_eq!(Kind::parse("sheet"), None);
    }

    #[test]
    fn an_unknown_field_is_refused() {
        let text =
            r#"{"id":"a","name":"b","kind":"drill","diameter_mm":1.0,"source":"s","price":3}"#;
        assert!(serde_json::from_str::<Tool>(text).is_err());
    }
}
