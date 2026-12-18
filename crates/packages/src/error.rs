// =============================================================================
// EH3D-COMMON - crates/packages/src/error.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The typed errors, with the stable codes `EH3D-PKGS-001` to `EH3D-PKGS-008`. A code never changes
//! its meaning and is never reused; its title in the eight languages is [`PkgCode::title_in`].

use std::fmt;

use thiserror::Error;

/// The stable code of a kind of error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PkgCode {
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

impl PkgCode {
    /// Every code, in order.
    pub const ALL: [PkgCode; 8] = [
        PkgCode::Parse,
        PkgCode::SchemaVersion,
        PkgCode::DuplicateId,
        PkgCode::OutOfRange,
        PkgCode::Text,
        PkgCode::TooLarge,
        PkgCode::Import,
        PkgCode::Inconsistent,
    ];

    /// The code as text, for example `EH3D-PKGS-004`.
    pub fn code(self) -> &'static str {
        match self {
            PkgCode::Parse => "EH3D-PKGS-001",
            PkgCode::SchemaVersion => "EH3D-PKGS-002",
            PkgCode::DuplicateId => "EH3D-PKGS-003",
            PkgCode::OutOfRange => "EH3D-PKGS-004",
            PkgCode::Text => "EH3D-PKGS-005",
            PkgCode::TooLarge => "EH3D-PKGS-006",
            PkgCode::Import => "EH3D-PKGS-007",
            PkgCode::Inconsistent => "EH3D-PKGS-008",
        }
    }
}

impl fmt::Display for PkgCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Everything the loading, the checks and the importers can report.
#[derive(Debug, Clone, PartialEq, Error)]
#[error("{code}: {at}: {reason}")]
pub struct PkgError {
    /// The kind.
    pub code: PkgCode,
    /// The file, the line or the identifier of the record.
    pub at: String,
    /// What is wrong.
    pub reason: String,
}

impl PkgError {
    /// A new error.
    pub fn new(code: PkgCode, at: impl Into<String>, reason: impl Into<String>) -> PkgError {
        PkgError {
            code,
            at: at.into(),
            reason: reason.into(),
        }
    }
}
