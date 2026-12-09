// =============================================================================
// EH3D-COMMON - crates/corpus/src/lib.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! Helper for the tests of the suite that read a private folder of sample files.
//!
//! The folder is named by the environment variable `EH3D_CORPUS`. When the variable is missing
//! the tests that need it print `SKIPPED` and do nothing, so a plain `cargo test` stays green
//! everywhere (the CI included). The private run sets `EH3D_CORPUS_REQUIRED=1`: there a missing
//! folder fails, and [`require_samples`] fails a test that read no sample or could not read one,
//! so an empty folder never passes as checked. Nothing of the folder is ever copied into a
//! repository, and a failure message never names a sample: it shows the variant, a stable code
//! and a short hash.
//!
//! [`mutate`] makes the ten damaged copies of a sample that every program must survive, the same
//! ones for every program.

use std::fs;
use std::path::{Component, Path, PathBuf};

/// The environment variable that names the private folder.
pub const ENV_CORPUS: &str = "EH3D_CORPUS";

/// The environment variable that, set to `1`, makes a missing folder or a test without samples a failure.
pub const ENV_CORPUS_REQUIRED: &str = "EH3D_CORPUS_REQUIRED";

/// True when `EH3D_CORPUS_REQUIRED` is `1` (the private run of the samples).
pub fn corpus_required() -> bool {
    std::env::var_os(ENV_CORPUS_REQUIRED).is_some_and(|value| value == "1")
}

/// Why the samples a test went through prove nothing, or `None` when they prove something: at least one
/// was read and none was unreadable.
pub fn samples_problem(read: usize, unreadable: usize) -> Option<String> {
    if unreadable > 0 {
        Some(format!("{unreadable} samples could not be read"))
    } else if read == 0 {
        Some("no sample was read: the folder does not hold what the test looks for".to_string())
    } else {
        None
    }
}

/// At the end of a test over the private folder: prints `CORPUS-COUNT <test> read=N unreadable=M` (the line the
/// private run adds up) and fails when no sample was read or one could not be read.
pub fn require_samples(test: &str, read: usize, unreadable: usize) {
    println!("CORPUS-COUNT {test} read={read} unreadable={unreadable}");
    if let Some(problem) = samples_problem(read, unreadable) {
        panic!("{test}: {problem}");
    }
}

/// The most files [`corpus_files`] returns.
pub const MAX_FILES: usize = 5000;

/// The largest file [`corpus_files`] returns, in bytes. A bigger file is skipped, never read whole.
pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// A damaged copy of a sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    /// No bytes at all.
    Empty,
    /// The first half of the bytes.
    TruncatedHalf,
    /// Only the first ten bytes.
    Truncated10,
    /// The first half followed by 4096 zero bytes.
    NulFill,
    /// The whole sample followed by bytes that do not belong to it.
    TrailingGarbage,
    /// The text with a UTF-8 byte order mark in front.
    BomUtf8,
    /// The text with every line ending turned into CR LF.
    Crlf,
    /// The text as UTF-16 little endian with its mark.
    Utf16Le,
    /// The text as UTF-16 big endian with its mark.
    Utf16Be,
    /// The text, a line with accents, in Latin-1.
    Latin1,
}

impl Variant {
    /// The ten variants.
    pub const ALL: [Variant; 10] = [
        Variant::Empty,
        Variant::TruncatedHalf,
        Variant::Truncated10,
        Variant::NulFill,
        Variant::TrailingGarbage,
        Variant::BomUtf8,
        Variant::Crlf,
        Variant::Utf16Le,
        Variant::Utf16Be,
        Variant::Latin1,
    ];

    /// The five variants that make sense for any bytes, text or not.
    pub const FOR_ANY_BYTES: [Variant; 5] = [
        Variant::Empty,
        Variant::TruncatedHalf,
        Variant::Truncated10,
        Variant::NulFill,
        Variant::TrailingGarbage,
    ];

    /// The name the variant has in the file names of the private folder.
    pub fn name(self) -> &'static str {
        match self {
            Variant::Empty => "vacio",
            Variant::TruncatedHalf => "trunc_mitad",
            Variant::Truncated10 => "trunc_10b",
            Variant::NulFill => "nul_relleno",
            Variant::TrailingGarbage => "basura_final",
            Variant::BomUtf8 => "bom_utf8",
            Variant::Crlf => "crlf",
            Variant::Utf16Le => "utf16le",
            Variant::Utf16Be => "utf16be",
            Variant::Latin1 => "latin1",
        }
    }

    /// True for the variants that change the text and only make sense for a text sample.
    pub fn is_text_only(self) -> bool {
        !Self::FOR_ANY_BYTES.contains(&self)
    }
}

/// The sample as text: as UTF-8 when it is, otherwise each byte as the character of the same number.
fn as_text(base: &[u8]) -> String {
    match std::str::from_utf8(base) {
        Ok(text) => text.to_string(),
        Err(_) => base.iter().map(|&byte| byte as char).collect(),
    }
}

/// The damaged copy of `base` for `variant`.
pub fn mutate(base: &[u8], variant: Variant) -> Vec<u8> {
    match variant {
        Variant::Empty => Vec::new(),
        Variant::TruncatedHalf => base[..base.len() / 2].to_vec(),
        Variant::Truncated10 => base[..base.len().min(10)].to_vec(),
        Variant::NulFill => {
            let mut out = base[..base.len() / 2].to_vec();
            out.resize(out.len() + 4096, 0);
            out
        }
        Variant::TrailingGarbage => {
            let mut out = base.to_vec();
            for _ in 0..8 {
                out.extend_from_slice(b"\xff\xfe\x00garbage\x00");
            }
            out
        }
        Variant::BomUtf8 => {
            let mut out = vec![0xEF, 0xBB, 0xBF];
            out.extend_from_slice(as_text(base).as_bytes());
            out
        }
        Variant::Crlf => as_text(base)
            .replace("\r\n", "\n")
            .replace('\n', "\r\n")
            .into_bytes(),
        Variant::Utf16Le => {
            let mut out = vec![0xFF, 0xFE];
            for unit in as_text(base).encode_utf16() {
                out.extend_from_slice(&unit.to_le_bytes());
            }
            out
        }
        Variant::Utf16Be => {
            let mut out = vec![0xFE, 0xFF];
            for unit in as_text(base).encode_utf16() {
                out.extend_from_slice(&unit.to_be_bytes());
            }
            out
        }
        Variant::Latin1 => {
            let mut text = as_text(base);
            text.push_str("\n; caf\u{e9} \u{f1} \u{fc}\n");
            text.chars()
                .map(|c| {
                    if (c as u32) <= 0xFF {
                        c as u32 as u8
                    } else {
                        b'?'
                    }
                })
                .collect()
        }
    }
}

/// A short stable hash of some bytes (FNV-1a, eight hex digits) to name a sample in a message without naming its file.
pub fn short_hash(bytes: &[u8]) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for &byte in bytes {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}

/// The words of a failure that may be shown in public: the variant, a stable code and the hash of the sample.
pub fn redacted_label(variant: Variant, code: &str, base: &[u8]) -> String {
    format!("{}: {} ({})", variant.name(), code, short_hash(base))
}

/// The private folder named by `EH3D_CORPUS`, when the variable is set and names a folder.
pub fn corpus_root() -> Option<PathBuf> {
    let raw = std::env::var_os(ENV_CORPUS)?;
    corpus_root_from(Path::new(&raw))
}

/// The folder `path` when it exists, is a folder and has no `..` in it; its full form.
pub fn corpus_root_from(path: &Path) -> Option<PathBuf> {
    if path.as_os_str().is_empty()
        || path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
    {
        return None;
    }
    let full = path.canonicalize().ok()?;
    full.is_dir().then_some(full)
}

/// The files with the extension `ext` (without the dot, any case) inside the folder `sub` of `root`, sorted,
/// at most [`MAX_FILES`], none larger than [`MAX_FILE_BYTES`]. Links are not followed. A `sub` that is
/// absolute or has `..` gives nothing.
pub fn files_in(root: &Path, sub: &str, ext: &str) -> Vec<PathBuf> {
    let relative = Path::new(sub);
    if relative.is_absolute()
        || relative.components().any(|part| {
            matches!(
                part,
                Component::ParentDir | Component::Prefix(_) | Component::RootDir
            )
        })
    {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut pending = vec![root.join(relative)];
    while let Some(folder) = pending.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            let path = entry.path();
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() {
                let same_ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case(ext));
                let small = entry.metadata().is_ok_and(|m| m.len() <= MAX_FILE_BYTES);
                if same_ext && small {
                    found.push(path);
                }
            }
        }
    }
    found.sort();
    found.truncate(MAX_FILES);
    found
}

/// [`files_in`] on the folder named by `EH3D_CORPUS`; nothing when the variable is missing.
pub fn corpus_files(sub: &str, ext: &str) -> Vec<PathBuf> {
    match corpus_root() {
        Some(root) => files_in(&root, sub, ext),
        None => Vec::new(),
    }
}

/// At the start of a test that needs the private folder: gives the folder, or prints `SKIPPED` and
/// ends the test (it returns from the test function, so the test passes) when `EH3D_CORPUS` does not
/// name a folder. With `EH3D_CORPUS_REQUIRED=1` a missing folder fails the test instead.
#[macro_export]
macro_rules! skip_unless_corpus {
    () => {
        match $crate::corpus_root() {
            Some(root) => root,
            None => {
                assert!(
                    !$crate::corpus_required(),
                    "EH3D_CORPUS_REQUIRED is set but EH3D_CORPUS does not name a folder"
                );
                println!("SKIPPED: EH3D_CORPUS does not name a folder");
                return;
            }
        }
    };
}
