// =============================================================================
// EH3D-COMMON - crates/safepath/tests/corpus_variants.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The ten damaged copies of a small text, made inside the test (no file of any private folder),
//! read with the one text reader of the suite; and, when a private folder is named, the same
//! reader over the damaged samples that folder holds.

use std::io::Cursor;
use std::panic::{catch_unwind, AssertUnwindSafe};

use eh3d_corpus_private::{
    corpus_files, mutate, redacted_label, require_samples, short_hash, skip_unless_corpus, Variant,
};
use eh3d_safepath::{decode_text, read_text_file, read_text_from, SafeCode};

/// A small text with a letter that takes two bytes in UTF-8.
const TEXT: &str = "hola ñ\n";

fn base() -> &'static [u8] {
    TEXT.as_bytes()
}

#[test]
fn the_text_that_is_still_text_is_read_and_the_rest_is_refused_with_not_utf8() {
    for variant in Variant::ALL {
        let bytes = mutate(base(), variant);
        let result = decode_text(&bytes);
        match variant {
            // nothing left: an empty text, not an error
            Variant::Empty => assert_eq!(result.as_deref().ok(), Some(""), "{}", variant.name()),
            // "hola" is what is left of the first half
            Variant::TruncatedHalf => {
                assert_eq!(result.as_deref().ok(), Some("hola"), "{}", variant.name())
            }
            // the text has fewer than ten bytes: the cut changes nothing
            Variant::Truncated10 => {
                assert_eq!(result.as_deref().ok(), Some(TEXT), "{}", variant.name())
            }
            // zeros are valid text
            Variant::NulFill => {
                let text = result.expect("zeros are valid text");
                assert!(text.starts_with("hola"), "{}", variant.name());
                assert!(text.ends_with('\0'), "{}", variant.name());
                assert_eq!(text.len(), 4 + 4096, "{}", variant.name());
            }
            // the mark is taken away
            Variant::BomUtf8 => {
                assert_eq!(result.as_deref().ok(), Some(TEXT), "{}", variant.name())
            }
            Variant::Crlf => assert_eq!(
                result.as_deref().ok(),
                Some("hola ñ\r\n"),
                "{}",
                variant.name()
            ),
            // bytes that are not UTF-8: refused, never guessed
            Variant::TrailingGarbage | Variant::Utf16Le | Variant::Utf16Be | Variant::Latin1 => {
                let error = result.expect_err("must be refused");
                assert_eq!(error.code, SafeCode::NotUtf8, "{}", variant.name());
            }
        }
    }
}

#[test]
fn the_reader_gives_the_same_answer_as_the_decoder_for_every_variant() {
    for variant in Variant::ALL {
        let bytes = mutate(base(), variant);
        let decoded = decode_text(&bytes).map_err(|e| e.code);
        let read = read_text_from(Cursor::new(bytes.clone()), 1 << 20).map_err(|e| e.code);
        assert_eq!(decoded, read, "{}", variant.name());
    }
}

#[test]
fn a_small_limit_wins_over_the_content_for_every_variant() {
    let limit: u64 = 5;
    for variant in Variant::ALL {
        let bytes = mutate(base(), variant);
        let result = read_text_from(Cursor::new(bytes.clone()), limit);
        if bytes.len() as u64 > limit {
            let error = result.expect_err("over the limit");
            assert_eq!(error.code, SafeCode::TooLarge, "{}", variant.name());
        } else {
            // inside the limit the content decides
            let decoded = decode_text(&bytes).map_err(|e| e.code);
            assert_eq!(result.map_err(|e| e.code), decoded, "{}", variant.name());
        }
    }
}

#[test]
fn the_empty_variant_is_an_empty_text_whatever_the_limit() {
    let bytes = mutate(base(), Variant::Empty);
    assert!(bytes.is_empty());
    assert_eq!(
        read_text_from(Cursor::new(bytes), 1).as_deref().ok(),
        Some("")
    );
}

#[test]
fn the_files_with_the_variants_are_read_like_the_bytes() {
    let folder = tempfile::tempdir().unwrap();
    for variant in Variant::ALL {
        let bytes = mutate(base(), variant);
        let file = folder
            .path()
            .join(format!("sample__{}.txt", variant.name()));
        std::fs::write(&file, &bytes).unwrap();
        let from_file = read_text_file(&file, 1 << 20).map_err(|e| e.code);
        let from_bytes = decode_text(&bytes).map_err(|e| e.code);
        assert_eq!(from_file, from_bytes, "{}", variant.name());
    }
}

#[test]
fn a_cut_inside_a_letter_of_two_bytes_is_refused_not_repaired() {
    // "hola " and then only the first byte of the letter
    let cut = &base()[..6];
    assert_eq!(decode_text(cut).unwrap_err().code, SafeCode::NotUtf8);
}

/// The extensions of the folders of damaged samples of the private folder.
const DAMAGED_EXTENSIONS: [&str; 21] = [
    "3mf",
    "bgcode",
    "brd",
    "cfg",
    "csv",
    "dxf",
    "fcstd",
    "gcode",
    "kicad_pcb",
    "kicad_sch",
    "lbrn2",
    "lib",
    "nc",
    "ngc",
    "pwmx",
    "sch",
    "step",
    "stp",
    "svg",
    "xml",
    "zip",
];

/// The words that name a damaged sample in a message: its variant, a stable code and a short hash, never its file name.
fn label_of(stem: &str, code: &str, bytes: &[u8]) -> String {
    match Variant::ALL
        .into_iter()
        .find(|v| stem.ends_with(&format!("__{}", v.name())))
    {
        Some(variant) => redacted_label(variant, code, bytes),
        None => format!("no_variant: {} ({})", code, short_hash(bytes)),
    }
}

#[test]
#[ignore = "needs EH3D_CORPUS"]
fn the_text_reader_does_not_panic_on_the_damaged_samples_of_the_private_folder() {
    let _root = skip_unless_corpus!();
    let mut read = 0usize;
    let mut unreadable = 0usize;
    let mut failures: Vec<String> = Vec::new();
    for ext in DAMAGED_EXTENSIONS {
        for path in corpus_files("rechazo_generados", ext) {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_string();
            let Ok(bytes) = std::fs::read(&path) else {
                unreadable += 1;
                continue;
            };
            let outcome = catch_unwind(AssertUnwindSafe(|| {
                // the answer may be an error: only a panic is a failure
                let _ = read_text_file(&path, 64 * 1024 * 1024);
                let _ = decode_text(&bytes);
            }));
            read += 1;
            if outcome.is_err() {
                failures.push(label_of(&stem, "PANIC", &bytes));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("; "));
    require_samples(
        "the_text_reader_does_not_panic_on_the_damaged_samples_of_the_private_folder",
        read,
        unreadable,
    );
}
