// =============================================================================
// EH3D-COMMON - crates/safepath/src/lib.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The one rule of the suite for **a path that is safe on every system** and for **reading a text file with a limit**.
//!
//! Several programs of the suite had each their own copy of these checks, and each copy missed something the others had. They
//! are here once:
//!
//! * [`check_path`], [`check_file_name`] and [`is_safe_path`] say whether a relative path with `/` between its parts means the
//!   same on Windows, macOS and Linux. The names of the devices of Windows (`NUL`, `CON`, `PRN`, `AUX`, `COM1` to `COM9`, `LPT1`
//!   to `LPT9`, `COM¹ ² ³`, `LPT¹ ² ³`), with or without an extension, a part that ends in a dot or a space, the characters
//!   `< > : " | ? *`, a backslash, a control character, a leading `/` and the parts `.` and `..` make a path not safe **on every
//!   system**, not only on Windows: a project written on Linux has to open on Windows.
//! * [`read_text_file`] reads a text file of a size the caller limits, only if it is a regular file, cut at the limit even if the
//!   file grows while it is read, taking one UTF-8 byte order mark at the start and refusing any byte that is not UTF-8.
//! * Every refusal has a stable code (`EH3D-SAFE-001` to `EH3D-SAFE-017`, [`SafeCode`]) and its words in eight languages
//!   ([`SafeCode::message`]).
//!
//! The crate has no dependency and touches the disk only to read a file. It never opens, runs or creates anything.

mod code;
mod path;
mod text;

pub use code::{SafeCode, SafeError};
pub use path::{
    check_file_name, check_file_name_with, check_path, check_path_with, is_reserved_name,
    is_safe_path, PathLimits, DEFAULT_MAX_PART_BYTES, DEFAULT_MAX_PATH_BYTES, ILLEGAL_CHARACTERS,
    RESERVED_NAMES,
};
pub use text::{decode_text, read_text_file, read_text_from, UTF8_BOM};
