// =============================================================================
// EH3D-COMMON - crates/tools/src/error.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The typed errors, with the stable codes `EH3D-TOOLS-001` to `EH3D-TOOLS-008`. A code never changes
//! its meaning and is never reused; its title in the eight languages is [`ToolsCode::title_in`].

use std::fmt;

use thiserror::Error;

/// The stable code of a kind of error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ToolsCode {
    /// 001: a file is not valid JSON of the schema.
    Parse = 1,
    /// 002: a file has a schema version this crate does not read.
    SchemaVersion = 2,
    /// 003: two tools have the same identifier.
    DuplicateId = 3,
    /// 004: a value is outside the range it can have.
    OutOfRange = 4,
    /// 005: a text is empty, too long or has a character that is refused.
    Text = 5,
    /// 006: a file is too large or has too many records.
    TooLarge = 6,
    /// 007: a line or a record of an imported file is refused.
    Import = 7,
    /// 008: the values of a tool contradict each other.
    Inconsistent = 8,
}

impl ToolsCode {
    /// Every code, in order.
    pub const ALL: [ToolsCode; 8] = [
        ToolsCode::Parse,
        ToolsCode::SchemaVersion,
        ToolsCode::DuplicateId,
        ToolsCode::OutOfRange,
        ToolsCode::Text,
        ToolsCode::TooLarge,
        ToolsCode::Import,
        ToolsCode::Inconsistent,
    ];

    /// The code as text, for example `EH3D-TOOLS-004`.
    pub fn code(self) -> &'static str {
        match self {
            ToolsCode::Parse => "EH3D-TOOLS-001",
            ToolsCode::SchemaVersion => "EH3D-TOOLS-002",
            ToolsCode::DuplicateId => "EH3D-TOOLS-003",
            ToolsCode::OutOfRange => "EH3D-TOOLS-004",
            ToolsCode::Text => "EH3D-TOOLS-005",
            ToolsCode::TooLarge => "EH3D-TOOLS-006",
            ToolsCode::Import => "EH3D-TOOLS-007",
            ToolsCode::Inconsistent => "EH3D-TOOLS-008",
        }
    }
}

impl fmt::Display for ToolsCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Everything the loading, the checks and the importers can report.
#[derive(Debug, Clone, PartialEq, Error)]
#[error("{code}: {at}: {reason}")]
pub struct ToolsError {
    /// The kind.
    pub code: ToolsCode,
    /// The file, the line or the identifier of the record.
    pub at: String,
    /// What is wrong.
    pub reason: String,
}

impl ToolsError {
    /// A new error.
    pub fn new(code: ToolsCode, at: impl Into<String>, reason: impl Into<String>) -> ToolsError {
        ToolsError {
            code,
            at: at.into(),
            reason: reason.into(),
        }
    }
}
