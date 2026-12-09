// =============================================================================
// EH3D-COMMON - crates/safepath/tests/codes.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
use std::collections::HashSet;

use eh3d_safepath::{SafeCode, SafeError};

#[test]
fn the_seventeen_codes_are_numbered_without_gaps() {
    assert_eq!(SafeCode::ALL.len(), 17);
    for (index, code) in SafeCode::ALL.iter().enumerate() {
        assert_eq!(code.number() as usize, index + 1);
        assert_eq!(code.code(), format!("EH3D-SAFE-{:03}", index + 1));
        assert_eq!(code.to_string(), code.code());
        assert_eq!(SafeCode::from_code(code.code()), Some(*code));
    }
    assert_eq!(SafeCode::from_code("EH3D-SAFE-018"), None);
    assert_eq!(SafeCode::from_code("EH3D-SAFE-000"), None);
    assert_eq!(SafeCode::from_code("EH3D-PKG-001"), None);
    assert_eq!(SafeCode::from_code(""), None);
}

#[test]
fn the_codes_keep_their_numbers_for_ever() {
    // a code is never renumbered and never reused: this list is the contract the programs and the registry rely on
    let pairs = [
        (SafeCode::EmptyPath, 1),
        (SafeCode::PathTooLong, 2),
        (SafeCode::ControlCharacter, 3),
        (SafeCode::Backslash, 4),
        (SafeCode::Colon, 5),
        (SafeCode::AbsolutePath, 6),
        (SafeCode::EmptyPart, 7),
        (SafeCode::DotPart, 8),
        (SafeCode::IllegalCharacter, 9),
        (SafeCode::TrailingDotOrSpace, 10),
        (SafeCode::ReservedName, 11),
        (SafeCode::InvalidLimit, 12),
        (SafeCode::NotRegularFile, 13),
        (SafeCode::TooLarge, 14),
        (SafeCode::NotUtf8, 15),
        (SafeCode::Unreadable, 16),
        (SafeCode::SeparatorInName, 17),
    ];
    assert_eq!(pairs.len(), SafeCode::ALL.len());
    for (code, number) in pairs {
        assert_eq!(code.number(), number);
    }
}

#[test]
fn every_code_has_words_in_the_eight_languages_and_they_are_different() {
    assert_eq!(
        SafeCode::LANGUAGES,
        ["en", "es", "de", "fr", "it", "ja", "zh", "pt"]
    );
    for lang in SafeCode::LANGUAGES {
        let mut seen = HashSet::new();
        for code in SafeCode::ALL {
            let words = code.message(lang);
            assert!(!words.trim().is_empty(), "{code} {lang}");
            assert_eq!(words, words.trim(), "{code} {lang}");
            assert!(!words.contains('\n'), "{code} {lang}");
            assert!(seen.insert(words), "{lang}: two codes say {words:?}");
            if lang != "en" {
                assert_ne!(
                    words,
                    code.message("en"),
                    "{code} {lang} is the English text"
                );
            }
        }
    }
}

#[test]
fn the_words_of_the_japanese_and_chinese_are_not_latin_text() {
    for code in SafeCode::ALL {
        for lang in ["ja", "zh"] {
            assert!(
                code.message(lang).chars().any(|c| u32::from(c) >= 0x3000),
                "{code} {lang}"
            );
        }
        // Spanish, German, French, Italian and Portuguese all use accents or their own words, never the English text
        for lang in ["es", "de", "fr", "it", "pt"] {
            assert_ne!(code.message(lang), code.title(), "{code} {lang}");
        }
    }
}

#[test]
fn portuguese_is_the_european_one() {
    for code in SafeCode::ALL {
        let words = code.message("pt");
        for brazilian in [
            "arquivo",
            "Arquivo",
            "pasta de",
            "caractere",
            "Caractere",
            "usuário",
            "tela",
        ] {
            assert!(!words.contains(brazilian), "{code}: {words}");
        }
    }
    assert!(SafeCode::NotUtf8.message("pt").contains("ficheiro"));
    assert!(SafeCode::TooLarge.message("pt").contains("ficheiro"));
    assert!(SafeCode::ControlCharacter
        .message("pt")
        .contains("carácter"));
    // the same ideas in Spanish say archivo
    assert!(SafeCode::NotUtf8.message("es").contains("archivo"));
}

#[test]
fn the_formal_register_is_used_in_german_and_french() {
    for code in SafeCode::ALL {
        for word in code.message("de").split(|c: char| !c.is_alphabetic()) {
            assert!(
                !matches!(word, "du" | "dir" | "dich" | "dein" | "deine"),
                "{code}: {word}"
            );
        }
        for word in code.message("fr").split(|c: char| !c.is_alphabetic()) {
            assert!(
                !matches!(word, "tu" | "toi" | "ton" | "ta" | "tes" | "utilise"),
                "{code}: {word}"
            );
        }
    }
    assert!(SafeCode::Backslash.message("de").contains("verwenden Sie"));
    assert!(SafeCode::Backslash.message("fr").contains("utilisez"));
}

#[test]
fn a_region_or_the_case_of_the_language_does_not_matter_and_unknown_gives_english() {
    assert_eq!(
        SafeCode::EmptyPath.message("pt-PT"),
        SafeCode::EmptyPath.message("pt")
    );
    assert_eq!(
        SafeCode::EmptyPath.message("PT_pt"),
        SafeCode::EmptyPath.message("pt")
    );
    assert_eq!(
        SafeCode::EmptyPath.message("zh-CN"),
        SafeCode::EmptyPath.message("zh")
    );
    assert_eq!(
        SafeCode::EmptyPath.message(" ES "),
        SafeCode::EmptyPath.message("es")
    );
    assert_eq!(
        SafeCode::EmptyPath.message("ja-JP"),
        SafeCode::EmptyPath.message("ja")
    );
    for unknown in [
        "", "xx", "klingon", "e", "-", "en-US", "english", "ru", "pl", "nl", "\0",
    ] {
        assert_eq!(
            SafeCode::EmptyPath.message(unknown),
            "The path is empty",
            "{unknown:?}"
        );
    }
    assert_eq!(SafeCode::EmptyPath.title(), "The path is empty");
}

#[test]
fn the_error_prints_its_code_its_english_title_and_the_detail() {
    let bare = SafeError::new(SafeCode::EmptyPath, "");
    assert_eq!(bare.to_string(), "EH3D-SAFE-001: The path is empty");
    let with_detail = SafeError::new(SafeCode::TooLarge, "12 bytes, the limit is 10");
    assert_eq!(
        with_detail.to_string(),
        "EH3D-SAFE-014: The file is larger than the limit (12 bytes, the limit is 10)"
    );
    assert_eq!(
        with_detail.localized("de"),
        "EH3D-SAFE-014: Die Datei ist größer als die Grenze"
    );
    assert!(!with_detail.localized("ja").contains("12"));
    let as_dyn: &dyn std::error::Error = &with_detail;
    assert!(as_dyn.to_string().contains("EH3D-SAFE-014"));
}
