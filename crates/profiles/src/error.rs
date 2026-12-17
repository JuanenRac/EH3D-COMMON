// =============================================================================
// EH3D-COMMON - crates/profiles/src/error.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The typed errors, with the stable codes `EH3D-MFR-001` to `EH3D-MFR-008`. A code never changes
//! its meaning and is never reused; its title in the eight languages is [`ProfCode::title_in`].

use std::fmt;

use thiserror::Error;

/// The stable code of a kind of error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProfCode {
    /// 001: a file is not valid JSON of the schema.
    Parse = 1,
    /// 002: a file has a schema version this crate does not read.
    SchemaVersion = 2,
    /// 003: two records have the same identifier.
    DuplicateId = 3,
    /// 004: a value is outside the range it can have.
    OutOfRange = 4,
    /// 005: a text is empty, too long or has a character that is refused.
    Text = 5,
    /// 006: a file is too large or has too many records.
    TooLarge = 6,
    /// 007: a line or a record of an imported file is refused.
    Import = 7,
    /// 008: the values of a record contradict each other.
    Inconsistent = 8,
}

impl ProfCode {
    /// Every code, in order.
    pub const ALL: [ProfCode; 8] = [
        ProfCode::Parse,
        ProfCode::SchemaVersion,
        ProfCode::DuplicateId,
        ProfCode::OutOfRange,
        ProfCode::Text,
        ProfCode::TooLarge,
        ProfCode::Import,
        ProfCode::Inconsistent,
    ];

    /// The code as text, for example `EH3D-MFR-004`.
    pub fn code(self) -> &'static str {
        match self {
            ProfCode::Parse => "EH3D-MFR-001",
            ProfCode::SchemaVersion => "EH3D-MFR-002",
            ProfCode::DuplicateId => "EH3D-MFR-003",
            ProfCode::OutOfRange => "EH3D-MFR-004",
            ProfCode::Text => "EH3D-MFR-005",
            ProfCode::TooLarge => "EH3D-MFR-006",
            ProfCode::Import => "EH3D-MFR-007",
            ProfCode::Inconsistent => "EH3D-MFR-008",
        }
    }
}

impl fmt::Display for ProfCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Everything the loading, the checks and the importers can report.
#[derive(Debug, Clone, PartialEq, Error)]
#[error("{code}: {at}: {reason}")]
pub struct ProfError {
    /// The kind.
    pub code: ProfCode,
    /// The file, the line or the identifier of the record.
    pub at: String,
    /// What is wrong.
    pub reason: String,
}

impl ProfError {
    /// A new error.
    pub fn new(code: ProfCode, at: impl Into<String>, reason: impl Into<String>) -> ProfError {
        ProfError {
            code,
            at: at.into(),
            reason: reason.into(),
        }
    }
}
