// =============================================================================
// EH3D-COMMON - crates/project/src/thumbnail.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The optional thumbnail of a project: one small PNG at `common/thumbnail/thumbnail.png` that a
//! program may write when it saves and that a list of projects may show.
//!
//! The file is data from outside, so it is judged before anything draws it. [`validate_png`]
//! reads the structure of the PNG **without decoding a pixel** and refuses:
//!
//! * a file that is larger than the limit in bytes, or whose sides are larger than the limit in
//!   pixels (both are settings of the program, and both are capped by a fixed ceiling that no
//!   setting can raise);
//! * a file that is not a PNG, is cut short, has trailing bytes after `IEND`, has a chunk with a
//!   wrong CRC, a chunk out of order or a malformed one;
//! * every chunk that is not needed to draw the picture: text (`tEXt`, `zTXt`, `iTXt`), `eXIf`,
//!   `iCCP`, animation chunks and every unknown or private chunk, so that no metadata or hidden
//!   data travels in the picture; only `IHDR`, `PLTE`, `tRNS`, `IDAT`, `IEND`, `sRGB`, `gAMA`,
//!   `cHRM` and `pHYs` are accepted;
//! * interlacing, which makes the amount of memory of a decoder hard to bound;
//! * a stream of data whose header is not a plain zlib header, or that is too short for the size
//!   the header declares (a picture that cannot be what it says).
//!
//! The size of the decoded picture is bounded by the sides alone: [`ThumbnailInfo::raw_len`] is
//! the exact number of bytes a decoder must produce, and a program that decodes the picture
//! passes it as the limit of its decompression, so a stream that inflates further is refused.
//! Nothing in this module runs, opens or decodes the picture.

use std::collections::BTreeMap;

use eh3d_container::{ContainerError, PkgCode, Violation};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::project::{FileInfo, Project};
use crate::spec::COMMON_BRANCH;

/// The folder of the thumbnail inside the `common` branch.
pub const THUMBNAIL_DIR: &str = "thumbnail/";
/// The name of the thumbnail inside the `common` branch.
pub const THUMBNAIL_FILE: &str = "thumbnail/thumbnail.png";

/// The default longest file in bytes.
pub const DEFAULT_MAX_BYTES: u64 = 256 * 1024;
/// The default longest side in pixels.
pub const DEFAULT_MAX_SIDE: u32 = 512;
/// The ceiling of the size in bytes: no setting can go over it.
pub const HARD_MAX_BYTES: u64 = 1024 * 1024;
/// The ceiling of a side in pixels: no setting can go over it.
pub const HARD_MAX_SIDE: u32 = 1024;

/// The limits of a thumbnail. They are settings, meant to be read from the configuration file of
/// the program; whatever is set, [`HARD_MAX_BYTES`] and [`HARD_MAX_SIDE`] are never exceeded and
/// a zero is taken as one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThumbnailLimits {
    /// The most bytes of the file.
    pub max_bytes: u64,
    /// The most pixels of the width and of the height.
    pub max_side: u32,
}

impl Default for ThumbnailLimits {
    fn default() -> Self {
        ThumbnailLimits {
            max_bytes: DEFAULT_MAX_BYTES,
            max_side: DEFAULT_MAX_SIDE,
        }
    }
}

impl ThumbnailLimits {
    /// The limits that apply: each value at least 1 and at most its ceiling.
    pub fn effective(&self) -> ThumbnailLimits {
        ThumbnailLimits {
            max_bytes: self.max_bytes.clamp(1, HARD_MAX_BYTES),
            max_side: self.max_side.clamp(1, HARD_MAX_SIDE),
        }
    }
}

/// Why a thumbnail was refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ThumbnailError {
    /// The file is longer than the limit.
    #[error("the thumbnail has {size} bytes and the limit is {max}")]
    TooLarge {
        /// The size of the file.
        size: u64,
        /// The limit.
        max: u64,
    },
    /// The file does not start with the PNG signature.
    #[error("the thumbnail is not a PNG file")]
    NotPng,
    /// The file ends before the PNG does.
    #[error("the thumbnail is cut short")]
    Truncated,
    /// A chunk fails its CRC.
    #[error("the chunk {0} of the thumbnail has a wrong CRC")]
    BadCrc(String),
    /// A chunk that the thumbnail may not carry (text, metadata, unknown).
    #[error("the thumbnail carries the chunk {0}, which is not allowed")]
    ForbiddenChunk(String),
    /// A side is zero or larger than the limit.
    #[error("the thumbnail is {width}x{height} pixels and the limit is {max} on a side")]
    Dimensions {
        /// The width.
        width: u32,
        /// The height.
        height: u32,
        /// The limit of a side.
        max: u32,
    },
    /// Anything else that is wrong with the structure.
    #[error("the thumbnail is not a well-formed PNG: {0}")]
    Malformed(String),
}

fn malformed(why: impl Into<String>) -> ThumbnailError {
    ThumbnailError::Malformed(why.into())
}

/// What a valid thumbnail says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThumbnailInfo {
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
    /// The PNG colour type (0, 2, 3, 4 or 6).
    pub color_type: u8,
    /// The bits of each sample.
    pub bit_depth: u8,
    /// The size of the file in bytes.
    pub bytes: usize,
    /// The exact size in bytes of the decoded data (the filter byte of each row included): the
    /// limit a decoder must give to its decompression.
    pub raw_len: u64,
}

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

/// The best ratio a deflate stream can reach, with a margin: a stream shorter than the decoded
/// size divided by this cannot hold that size.
const MAX_DEFLATE_RATIO: u64 = 1032;

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

fn name_of(kind: &[u8]) -> String {
    kind.iter()
        .map(|&b| {
            if b.is_ascii_graphic() {
                char::from(b)
            } else {
                '?'
            }
        })
        .collect()
}

fn channels(color_type: u8) -> u64 {
    match color_type {
        2 => 3,
        4 => 2,
        6 => 4,
        _ => 1,
    }
}

fn check_header(
    data: &[u8],
    limits: &ThumbnailLimits,
) -> Result<(u32, u32, u8, u8, u64), ThumbnailError> {
    if data.len() != 13 {
        return Err(malformed("the header is not 13 bytes"));
    }
    let width = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
    let height = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
    let (depth, color_type) = (data[8], data[9]);
    if width == 0 || height == 0 || width > limits.max_side || height > limits.max_side {
        return Err(ThumbnailError::Dimensions {
            width,
            height,
            max: limits.max_side,
        });
    }
    let depth_ok = match color_type {
        0 => matches!(depth, 1 | 2 | 4 | 8 | 16),
        2 | 4 | 6 => matches!(depth, 8 | 16),
        3 => matches!(depth, 1 | 2 | 4 | 8),
        _ => return Err(malformed("the colour type is not one of the PNG ones")),
    };
    if !depth_ok {
        return Err(malformed("the bit depth does not fit the colour type"));
    }
    if data[10] != 0 || data[11] != 0 {
        return Err(malformed("the compression or filter method is not 0"));
    }
    if data[12] != 0 {
        return Err(malformed("an interlaced picture is not accepted"));
    }
    let bits_per_pixel = channels(color_type) * u64::from(depth);
    let row = (u64::from(width) * bits_per_pixel).div_ceil(8);
    let raw_len = u64::from(height) * (row + 1);
    Ok((width, height, depth, color_type, raw_len))
}

/// Judges a thumbnail: see the module description. Returns what the picture says about itself, or
/// the reason it is refused. It never panics, whatever the bytes are.
pub fn validate_png(
    bytes: &[u8],
    limits: &ThumbnailLimits,
) -> Result<ThumbnailInfo, ThumbnailError> {
    let limits = limits.effective();
    if bytes.len() as u64 > limits.max_bytes {
        return Err(ThumbnailError::TooLarge {
            size: bytes.len() as u64,
            max: limits.max_bytes,
        });
    }
    if bytes.len() < SIGNATURE.len() || bytes[..SIGNATURE.len()] != SIGNATURE {
        return Err(ThumbnailError::NotPng);
    }
    let mut pos = SIGNATURE.len();
    let mut header: Option<(u32, u32, u8, u8, u64)> = None;
    let mut palette: Option<usize> = None;
    let mut seen: Vec<[u8; 4]> = Vec::new();
    let mut saw_idat = false;
    let mut idat_ended = false;
    let mut idat_total: u64 = 0;
    let mut zlib_head: Vec<u8> = Vec::with_capacity(2);
    loop {
        let head = bytes.get(pos..pos + 8).ok_or(ThumbnailError::Truncated)?;
        let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
        let kind = [head[4], head[5], head[6], head[7]];
        if length > 0x7fff_ffff {
            return Err(malformed("a chunk is longer than a PNG allows"));
        }
        if !kind.iter().all(u8::is_ascii_alphabetic) {
            return Err(malformed("a chunk has a name that is not letters"));
        }
        let data_at = pos + 8;
        let data_end = data_at
            .checked_add(length as usize)
            .ok_or(ThumbnailError::Truncated)?;
        let crc_end = data_end.checked_add(4).ok_or(ThumbnailError::Truncated)?;
        if crc_end > bytes.len() {
            return Err(ThumbnailError::Truncated);
        }
        let data = &bytes[data_at..data_end];
        let stored = u32::from_be_bytes([
            bytes[data_end],
            bytes[data_end + 1],
            bytes[data_end + 2],
            bytes[data_end + 3],
        ]);
        if crc32(&bytes[pos + 4..data_end]) != stored {
            return Err(ThumbnailError::BadCrc(name_of(&kind)));
        }
        pos = crc_end;

        if header.is_none() {
            if &kind != b"IHDR" {
                return Err(malformed("the first chunk is not IHDR"));
            }
            header = Some(check_header(data, &limits)?);
            continue;
        }
        let Some((_, _, depth, color_type, _)) = header else {
            return Err(malformed("the header is missing"));
        };
        if &kind != b"IDAT" && saw_idat {
            idat_ended = true;
        }
        match &kind {
            b"IHDR" => return Err(malformed("the header is repeated")),
            b"PLTE" => {
                if saw_idat || palette.is_some() {
                    return Err(malformed("the palette is repeated or comes after the data"));
                }
                if color_type == 0 || color_type == 4 {
                    return Err(malformed("a grey picture has no palette"));
                }
                let entries = data.len() / 3;
                if data.len() % 3 != 0
                    || entries == 0
                    || entries > 256
                    || entries > (1usize << depth.min(8))
                {
                    return Err(malformed("the palette has a wrong length"));
                }
                palette = Some(entries);
            }
            b"tRNS" => {
                if saw_idat || seen.contains(&kind) {
                    return Err(malformed("the transparency is repeated or after the data"));
                }
                let fits = match color_type {
                    0 => data.len() == 2,
                    2 => data.len() == 6,
                    3 => palette.is_some_and(|n| !data.is_empty() && data.len() <= n),
                    _ => false,
                };
                if !fits {
                    return Err(malformed("the transparency does not fit the picture"));
                }
                seen.push(kind);
            }
            b"sRGB" | b"gAMA" | b"cHRM" | b"pHYs" => {
                if saw_idat || seen.contains(&kind) {
                    return Err(malformed(
                        "an ancillary chunk is repeated or after the data",
                    ));
                }
                let fits = match &kind {
                    b"sRGB" => data.len() == 1 && data[0] <= 3,
                    b"gAMA" => data.len() == 4,
                    b"cHRM" => data.len() == 32,
                    _ => data.len() == 9 && data[8] <= 1,
                };
                if !fits {
                    return Err(malformed("an ancillary chunk has a wrong length or value"));
                }
                seen.push(kind);
            }
            b"IDAT" => {
                if idat_ended {
                    return Err(malformed("the data chunks are not contiguous"));
                }
                if color_type == 3 && palette.is_none() {
                    return Err(malformed("the palette is missing"));
                }
                saw_idat = true;
                idat_total += u64::from(length);
                zlib_head.extend(data.iter().take(2usize.saturating_sub(zlib_head.len())));
            }
            b"IEND" => {
                if !data.is_empty() {
                    return Err(malformed("the end chunk has data"));
                }
                if !saw_idat {
                    return Err(malformed("there is no picture data"));
                }
                if pos != bytes.len() {
                    return Err(malformed("there are bytes after the end of the PNG"));
                }
                break;
            }
            _ => return Err(ThumbnailError::ForbiddenChunk(name_of(&kind))),
        }
    }
    let Some((width, height, bit_depth, color_type, raw_len)) = header else {
        return Err(malformed("the header is missing"));
    };
    if zlib_head.len() < 2 {
        return Err(malformed("the picture data is too short"));
    }
    let (cmf, flg) = (zlib_head[0], zlib_head[1]);
    let plain = cmf & 0x0f == 8
        && cmf >> 4 <= 7
        && (u16::from(cmf) * 256 + u16::from(flg)) % 31 == 0
        && flg & 0x20 == 0;
    if !plain {
        return Err(malformed("the picture data is not a plain zlib stream"));
    }
    if idat_total.saturating_mul(MAX_DEFLATE_RATIO) + MAX_DEFLATE_RATIO < raw_len {
        return Err(malformed(
            "the picture data is too short for the size declared",
        ));
    }
    Ok(ThumbnailInfo {
        width,
        height,
        color_type,
        bit_depth,
        bytes: bytes.len(),
        raw_len,
    })
}

/// Checks the thumbnail of a `common` branch from what its record lists: nothing else may live in
/// the `thumbnail/` folder, and the file must not be larger than the limit (so a file that is too
/// large is never read). Returns the reason, or `None` when there is nothing to say.
pub(crate) fn check_listed(
    files: &BTreeMap<String, FileInfo>,
    limits: &ThumbnailLimits,
) -> Option<String> {
    if let Some(other) = files
        .keys()
        .find(|name| name.starts_with(THUMBNAIL_DIR) && name.as_str() != THUMBNAIL_FILE)
    {
        return Some(format!(
            "'{other}' is in the thumbnail folder, which holds only {THUMBNAIL_FILE}"
        ));
    }
    let info = files.get(THUMBNAIL_FILE)?;
    let max = limits.effective().max_bytes;
    (info.size > max).then(|| {
        ThumbnailError::TooLarge {
            size: info.size,
            max,
        }
        .to_string()
    })
}

/// Reads and checks the thumbnail of a project. `Ok(None)` when it has none (every project made
/// before the thumbnail existed); a refusal with code 015 when there is one that is not valid.
/// A branch `common` that is encrypted is refused as any read is (023).
pub fn read_thumbnail(
    project: &mut Project,
    limits: &ThumbnailLimits,
) -> Result<Option<(ThumbnailInfo, Vec<u8>)>, ContainerError> {
    let listed = project
        .branch(COMMON_BRANCH)
        .is_some_and(|b| b.files.contains_key(THUMBNAIL_FILE));
    if !listed {
        return Ok(None);
    }
    let refuse = |why: String| {
        ContainerError::Rejected(
            Violation::new(PkgCode::BranchRecord, why)
                .at(format!("{COMMON_BRANCH}/{THUMBNAIL_FILE}")),
        )
    };
    let size = project
        .branch(COMMON_BRANCH)
        .and_then(|b| b.files.get(THUMBNAIL_FILE))
        .map_or(0, |f| f.size);
    let max = limits.effective().max_bytes;
    if size > max {
        return Err(refuse(ThumbnailError::TooLarge { size, max }.to_string()));
    }
    let bytes = project.read_entry(COMMON_BRANCH, THUMBNAIL_FILE)?;
    let info = validate_png(&bytes, limits).map_err(|e| refuse(e.to_string()))?;
    Ok(Some((info, bytes)))
}

/// Checks a thumbnail before a program puts it in the `common` branch (with
/// `BranchUpdate::with_entry(THUMBNAIL_FILE, ..)` or `WorkingCopy::put`): the same judgement the
/// reader makes, so what a program writes is always what a reader accepts.
pub fn check_for_writing(
    png: &[u8],
    limits: &ThumbnailLimits,
) -> Result<ThumbnailInfo, ThumbnailError> {
    validate_png(png, limits)
}
