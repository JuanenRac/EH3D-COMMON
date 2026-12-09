// =============================================================================
// EH3D-COMMON - crates/filekind/tests/corpus_variants.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The ten damaged copies of a small text, made inside the test (no file of any private folder),
//! classified with the name of a text file, of a model and of a program: the classification
//! never panics and what the name says about danger does not depend on the damage.

use eh3d_corpus_private::{mutate, Variant};
use eh3d_filekind::{classify, danger_of, HEAD_BYTES};

const TEXT: &[u8] = "hola ñ\n".as_bytes();

#[test]
fn every_variant_is_classified_under_every_kind_of_name_without_a_panic() {
    let names = [
        "notes.txt",
        "part.step",
        "board.kicad_pcb",
        "drawing.dxf",
        "job.gcode",
        "archive.zip",
        "setup.exe",
        "run.bat",
        "noextension",
        "",
        ".hidden",
    ];
    for variant in Variant::ALL {
        let bytes = mutate(TEXT, variant);
        let head = &bytes[..bytes.len().min(HEAD_BYTES)];
        for name in names {
            let first = classify(name, head);
            // the answer is the same every time
            assert_eq!(first, classify(name, head), "{}", variant.name());
            assert_eq!(
                first.danger,
                danger_of(name, head),
                "{}: danger_of agrees with classify",
                variant.name()
            );
        }
    }
}

#[test]
fn a_text_name_stays_harmless_and_known_under_every_variant() {
    for variant in Variant::ALL {
        let bytes = mutate(TEXT, variant);
        let head = &bytes[..bytes.len().min(HEAD_BYTES)];
        let answer = classify("notes.txt", head);
        assert_eq!(answer.extension, "txt", "{}", variant.name());
        assert_eq!(answer.danger, None, "{}", variant.name());
        assert!(answer.known, "{}", variant.name());
        assert!(!answer.needs_consent(), "{}", variant.name());
    }
}

#[test]
fn a_program_name_stays_dangerous_whatever_the_bytes_behind_it() {
    for variant in Variant::ALL {
        let bytes = mutate(TEXT, variant);
        let head = &bytes[..bytes.len().min(HEAD_BYTES)];
        for name in ["setup.exe", "run.bat"] {
            let answer = classify(name, head);
            assert!(answer.danger.is_some(), "{} {}", variant.name(), name);
            assert!(answer.needs_consent(), "{} {}", variant.name(), name);
        }
    }
}

#[test]
fn the_extension_does_not_depend_on_the_bytes() {
    for variant in Variant::ALL {
        let bytes = mutate(TEXT, variant);
        let head = &bytes[..bytes.len().min(HEAD_BYTES)];
        assert_eq!(classify("Part.STEP", head).extension, "step");
        assert_eq!(classify("a.b.Gcode", head).extension, "gcode");
        assert_eq!(classify("noextension", head).extension, "");
    }
}

#[test]
fn a_head_longer_than_the_limit_and_a_long_run_of_zeros_do_not_panic() {
    let mut base = Vec::new();
    base.resize(3 * HEAD_BYTES, b'a');
    let zeros = mutate(&base, Variant::NulFill);
    assert!(zeros.len() > HEAD_BYTES);
    // the caller is told to give HEAD_BYTES, a longer one must be handled too
    let _ = classify("notes.txt", &zeros);
    let _ = classify("notes.txt", &zeros[..HEAD_BYTES]);
}
