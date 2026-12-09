// =============================================================================
// EH3D-COMMON - crates/safepath/src/path.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The rule for a path that is safe on every system.
//!
//! A safe path is **relative** and its parts are told apart by `/` only. Nothing in it can mean something else on Windows, on
//! macOS or on Linux, so one answer holds on all of them: the same path is safe or not safe wherever the program runs.

use crate::code::{SafeCode, SafeError};

/// The longest path accepted by default, in bytes.
pub const DEFAULT_MAX_PATH_BYTES: usize = 1024;

/// The longest part (a file or a folder name) accepted by default, in bytes: what the common file systems allow.
pub const DEFAULT_MAX_PART_BYTES: usize = 255;

/// The characters that no file name may hold on Windows and that are refused everywhere.
pub const ILLEGAL_CHARACTERS: [char; 6] = ['<', '>', '"', '|', '?', '*'];

/// The names of the devices of Windows that need no number: with or without an extension, in any case, they are the device and
/// not a file.
pub const RESERVED_NAMES: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];

/// The size limits of a path. Zero is not a limit, it is a mistake, and gives [`SafeCode::InvalidLimit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathLimits {
    /// The most bytes the whole path may have.
    pub max_path_bytes: usize,
    /// The most bytes a part may have.
    pub max_part_bytes: usize,
}

impl Default for PathLimits {
    fn default() -> PathLimits {
        PathLimits {
            max_path_bytes: DEFAULT_MAX_PATH_BYTES,
            max_part_bytes: DEFAULT_MAX_PART_BYTES,
        }
    }
}

/// Whether Windows takes the part for a device: the text before the first dot, without the spaces that end it, is `NUL`, `CON`,
/// `PRN`, `AUX`, `CONIN$`, `CONOUT$`, `COM1` to `COM9` or `LPT1` to `LPT9` (the digits `¹ ² ³` too) in any case.
/// `NUL`, `nul.txt`, `Com1.tar.gz` and `LPT¹ .x` are devices; `NULL`, `COM10` and `COM` are not.
pub fn is_reserved_name(part: &str) -> bool {
    let stem = part
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    if RESERVED_NAMES.contains(&stem.as_str()) {
        return true;
    }
    ["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(prefix).is_some_and(|digit| {
            let mut chars = digit.chars();
            matches!(
                (chars.next(), chars.next()),
                (Some('1'..='9' | '\u{b9}' | '\u{b2}' | '\u{b3}'), None)
            )
        })
    })
}

/// Whether the path is safe, with the default limits. See [`check_path`] for the reason when it is not.
pub fn is_safe_path(path: &str) -> bool {
    check_path(path).is_ok()
}

/// Checks a path with the default limits ([`DEFAULT_MAX_PATH_BYTES`] and [`DEFAULT_MAX_PART_BYTES`]).
pub fn check_path(path: &str) -> Result<(), SafeError> {
    check_path_with(path, &PathLimits::default())
}

/// Checks a path. The first reason found, in this order, is the one given: a limit that is zero, an empty path, a path that is
/// too long, a control character, a backslash, a colon, a leading `/`, and then each part in turn (empty, `.` or `..`, too long,
/// one of `< > " | ? *`, ending in a dot or a space, the name of a device).
pub fn check_path_with(path: &str, limits: &PathLimits) -> Result<(), SafeError> {
    if limits.max_path_bytes == 0 || limits.max_part_bytes == 0 {
        return Err(SafeError::new(
            SafeCode::InvalidLimit,
            "the limit of a path or of a part is zero",
        ));
    }
    if path.is_empty() {
        return Err(SafeError::new(SafeCode::EmptyPath, ""));
    }
    if path.len() > limits.max_path_bytes {
        return Err(SafeError::new(
            SafeCode::PathTooLong,
            format!(
                "{} bytes, the limit is {}",
                path.len(),
                limits.max_path_bytes
            ),
        ));
    }
    if let Some((at, c)) = path.char_indices().find(|(_, c)| c.is_control()) {
        return Err(SafeError::new(
            SafeCode::ControlCharacter,
            format!("U+{:04X} at byte {at}", u32::from(c)),
        ));
    }
    if let Some(at) = path.find('\\') {
        return Err(SafeError::new(SafeCode::Backslash, format!("at byte {at}")));
    }
    if let Some(at) = path.find(':') {
        return Err(SafeError::new(SafeCode::Colon, format!("at byte {at}")));
    }
    if path.starts_with('/') {
        return Err(SafeError::new(SafeCode::AbsolutePath, ""));
    }
    for part in path.split('/') {
        check_part(part, limits)?;
    }
    Ok(())
}

/// Checks a file name: a path of one part, so without any `/`. It has the same limits and the same reasons as a path.
pub fn check_file_name(name: &str) -> Result<(), SafeError> {
    check_file_name_with(name, &PathLimits::default())
}

/// [`check_file_name`] with the limits of the caller.
pub fn check_file_name_with(name: &str, limits: &PathLimits) -> Result<(), SafeError> {
    if limits.max_path_bytes != 0 && limits.max_part_bytes != 0 && name.contains('/') {
        return Err(SafeError::new(SafeCode::SeparatorInName, ""));
    }
    check_path_with(name, limits)
}

fn check_part(part: &str, limits: &PathLimits) -> Result<(), SafeError> {
    if part.is_empty() {
        return Err(SafeError::new(SafeCode::EmptyPart, ""));
    }
    if part == "." || part == ".." {
        return Err(SafeError::new(SafeCode::DotPart, part));
    }
    if part.len() > limits.max_part_bytes {
        return Err(SafeError::new(
            SafeCode::PathTooLong,
            format!(
                "a part of {} bytes, the limit is {}",
                part.len(),
                limits.max_part_bytes
            ),
        ));
    }
    if let Some(c) = part.chars().find(|c| ILLEGAL_CHARACTERS.contains(c)) {
        return Err(SafeError::new(SafeCode::IllegalCharacter, format!("{c:?}")));
    }
    if part.ends_with('.') || part.ends_with(' ') {
        return Err(SafeError::new(SafeCode::TrailingDotOrSpace, ""));
    }
    if is_reserved_name(part) {
        return Err(SafeError::new(SafeCode::ReservedName, ""));
    }
    Ok(())
}
