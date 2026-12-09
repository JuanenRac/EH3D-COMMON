// =============================================================================
// EH3D-COMMON - crates/safepath/src/text.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! Reading a text file with a size limit, taking only regular files and only UTF-8.

use std::fs;
use std::io::Read;
use std::path::Path;

use crate::code::{SafeCode, SafeError};

/// The UTF-8 byte order mark, which some editors of Windows write at the start of a file.
pub const UTF8_BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// The bytes as text: one UTF-8 byte order mark at the very start is taken away, and any other byte that is not UTF-8 refuses the
/// whole text with [`SafeCode::NotUtf8`] (the detail says where, never what). A file in UTF-16 starts with other bytes, so it
/// is refused too. A second byte order mark is part of the text and stays.
pub fn decode_text(bytes: &[u8]) -> Result<String, SafeError> {
    let body = bytes.strip_prefix(&UTF8_BOM).unwrap_or(bytes);
    match std::str::from_utf8(body) {
        Ok(text) => Ok(text.to_owned()),
        Err(error) => {
            let offset = bytes.len() - body.len() + error.valid_up_to();
            Err(SafeError::new(
                SafeCode::NotUtf8,
                format!("not UTF-8 at byte {offset}"),
            ))
        }
    }
}

/// Reads at most `max_bytes` from `reader` and gives them as text ([`decode_text`]). The limit counts the bytes as they are in
/// the file, the byte order mark included. It stops reading one byte after the limit, so a source that has no end (or that grows
/// while it is read) cannot fill the memory: more than `max_bytes` is [`SafeCode::TooLarge`]. A limit of zero is
/// [`SafeCode::InvalidLimit`].
pub fn read_text_from(reader: impl Read, max_bytes: u64) -> Result<String, SafeError> {
    if max_bytes == 0 {
        return Err(SafeError::new(
            SafeCode::InvalidLimit,
            "the size limit is zero",
        ));
    }
    let mut bytes = Vec::new();
    reader
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| SafeError::new(SafeCode::Unreadable, error.to_string()))?;
    if bytes.len() as u64 > max_bytes {
        return Err(SafeError::new(
            SafeCode::TooLarge,
            format!("more than {max_bytes} bytes"),
        ));
    }
    decode_text(&bytes)
}

/// On Windows, whether the last part of the path is the name of a device. On the other systems a file may have such a name.
#[cfg(windows)]
fn names_a_device(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(crate::path::is_reserved_name)
}

#[cfg(not(windows))]
fn names_a_device(_path: &Path) -> bool {
    false
}

/// Reads a text file of at most `max_bytes` bytes.
///
/// Only a regular file is read (a link that leads to one is followed). A folder, a device (`/dev/zero`, a serial port, `NUL`) and
/// a pipe are refused with [`SafeCode::NotRegularFile`] before anything is opened, so reading a pipe cannot wait for ever. The size
/// is checked first, and again while reading, so a file that grows after it was measured is cut at the limit and refused
/// with [`SafeCode::TooLarge`]. For the rest see [`read_text_from`] and [`decode_text`].
pub fn read_text_file(path: &Path, max_bytes: u64) -> Result<String, SafeError> {
    if max_bytes == 0 {
        return Err(SafeError::new(
            SafeCode::InvalidLimit,
            "the size limit is zero",
        ));
    }
    if names_a_device(path) {
        // a device of Windows is not looked at: asking about it can reach the device
        return Err(SafeError::new(SafeCode::NotRegularFile, "a device name"));
    }
    let metadata = fs::metadata(path)
        .map_err(|error| SafeError::new(SafeCode::Unreadable, error.to_string()))?;
    if !metadata.is_file() {
        return Err(SafeError::new(SafeCode::NotRegularFile, ""));
    }
    if metadata.len() > max_bytes {
        return Err(SafeError::new(
            SafeCode::TooLarge,
            format!("{} bytes, the limit is {max_bytes}", metadata.len()),
        ));
    }
    let file = fs::File::open(path)
        .map_err(|error| SafeError::new(SafeCode::Unreadable, error.to_string()))?;
    // what was opened is looked at again: the name may have been given to something else since it was measured
    let opened = file
        .metadata()
        .map_err(|error| SafeError::new(SafeCode::Unreadable, error.to_string()))?;
    if !opened.is_file() {
        return Err(SafeError::new(SafeCode::NotRegularFile, ""));
    }
    read_text_from(file, max_bytes)
}
