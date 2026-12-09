// =============================================================================
// EH3D-COMMON - crates/safepath/tests/paths.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
use eh3d_safepath::{
    check_file_name, check_file_name_with, check_path, check_path_with, is_reserved_name,
    is_safe_path, PathLimits, SafeCode,
};

fn code_of(path: &str) -> SafeCode {
    check_path(path).expect_err(path).code
}

#[test]
fn plain_relative_paths_are_safe() {
    for path in [
        "a",
        "a.txt",
        "dir/file.gcode",
        "dir/sub dir/file name.nc",
        "a/b/c/d/e/f.tar.gz",
        "board-v2_final.brd",
        ".hidden",
        "dir/.hidden",
        "..a",
        "a..b",
        "a...b",
        "NULL",
        "COM",
        "COM0",
        "COM10",
        "LPT10",
        "CONSOLE.txt",
        "xNUL",
        "NUL_x.txt",
        "COM1x",
        " NUL",
        "ñandú/ç/日本語/中文/Ünï.txt",
        "emoji-\u{1F600}.txt",
        "100%",
        "a;b,c=d@e#f&g(h)[i]{j}+k~l!m'n`o^p$q",
    ] {
        assert!(is_safe_path(path), "{path:?} should be safe");
        assert!(check_path(path).is_ok(), "{path:?} should be safe");
    }
}

#[test]
fn every_device_name_of_windows_is_not_safe_alone_and_with_an_extension() {
    let mut names: Vec<String> = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    for digit in [
        '1', '2', '3', '4', '5', '6', '7', '8', '9', '\u{b9}', '\u{b2}', '\u{b3}',
    ] {
        names.push(format!("COM{digit}"));
        names.push(format!("LPT{digit}"));
    }
    assert_eq!(names.len(), 6 + 24);
    for name in &names {
        for spelled in [
            name.clone(),
            name.to_lowercase(),
            name.to_ascii_lowercase(),
            format!("{name}.txt"),
            format!("{name}.tar.gz"),
            format!("{name}."),
            format!("{name}.."),
            format!("{name} "),
            format!("{name} .txt"),
            format!("{name}   .x.y"),
            format!("dir/{name}"),
            format!("dir/{name}.txt/other"),
            format!("{name}/inside"),
        ] {
            assert!(!is_safe_path(&spelled), "{spelled:?} must not be safe");
        }
        assert_eq!(code_of(name), SafeCode::ReservedName, "{name}");
        assert_eq!(code_of(&format!("{name}.txt")), SafeCode::ReservedName);
        assert_eq!(code_of(&format!("a/{name}")), SafeCode::ReservedName);
    }
}

#[test]
fn a_mixed_case_device_name_is_still_a_device() {
    for name in [
        "Nul",
        "nUl",
        "cOn",
        "Prn.TXT",
        "aUx.md",
        "Com3",
        "lpt9.GCODE",
        "Conin$",
        "ConOut$.x",
    ] {
        assert!(is_reserved_name(name), "{name}");
        assert_eq!(code_of(name), SafeCode::ReservedName, "{name}");
    }
}

#[test]
fn names_that_only_look_like_a_device_are_not_one() {
    for name in [
        "NULL",
        "COM",
        "COM0",
        "LPT0",
        "COM10",
        "LPT11",
        "COM1a",
        "XCON",
        "CONN",
        "PRNT",
        "AUXILIARY",
        "CON-1",
        "COM²²",
        "COM1\u{b2}",
    ] {
        assert!(!is_reserved_name(name), "{name}");
    }
}

#[test]
fn a_part_that_ends_in_a_dot_or_a_space_is_not_safe() {
    for path in [
        "a.",
        "a ",
        "a..",
        "a. .",
        "dir./file",
        "dir /file",
        "dir/file.",
        "dir/file ",
        "...",
        "a/b. ",
    ] {
        assert!(!is_safe_path(path), "{path:?}");
    }
    assert_eq!(code_of("a."), SafeCode::TrailingDotOrSpace);
    assert_eq!(code_of("a "), SafeCode::TrailingDotOrSpace);
    assert_eq!(code_of("dir/file."), SafeCode::TrailingDotOrSpace);
    assert_eq!(code_of("..."), SafeCode::TrailingDotOrSpace);
}

#[test]
fn the_characters_that_no_name_may_hold_are_refused_everywhere() {
    for c in ['<', '>', '"', '|', '?', '*'] {
        for path in [
            format!("a{c}b"),
            format!("{c}"),
            format!("dir/{c}x"),
            format!("dir/x{c}/y"),
        ] {
            assert_eq!(code_of(&path), SafeCode::IllegalCharacter, "{path:?}");
        }
    }
    assert_eq!(code_of("a:b"), SafeCode::Colon);
    assert_eq!(code_of("C:/x"), SafeCode::Colon);
    assert_eq!(code_of("file.txt:stream"), SafeCode::Colon);
    assert_eq!(code_of("file.txt::$DATA"), SafeCode::Colon);
    assert_eq!(code_of("a\\b"), SafeCode::Backslash);
    assert_eq!(code_of("..\\x"), SafeCode::Backslash);
    assert_eq!(code_of("\\\\server\\share"), SafeCode::Backslash);
}

#[test]
fn control_characters_are_refused_wherever_they_are() {
    let mut controls: Vec<char> = (0u32..0x20).filter_map(char::from_u32).collect();
    controls.push('\u{7f}');
    controls.extend((0x80u32..0xa0).filter_map(char::from_u32));
    assert_eq!(controls.len(), 32 + 1 + 32);
    for c in controls {
        for path in [
            format!("a{c}b"),
            format!("{c}a"),
            format!("a{c}"),
            format!("d/{c}"),
        ] {
            assert_eq!(code_of(&path), SafeCode::ControlCharacter, "{path:?}");
        }
    }
    assert_eq!(code_of("a\0b"), SafeCode::ControlCharacter);
    assert_eq!(code_of("a\nb"), SafeCode::ControlCharacter);
    assert_eq!(code_of("a\r\nb"), SafeCode::ControlCharacter);
    assert_eq!(code_of("a\tb"), SafeCode::ControlCharacter);
}

#[test]
fn absolute_empty_dot_and_double_slash_paths_are_refused_with_their_code() {
    assert_eq!(code_of(""), SafeCode::EmptyPath);
    assert_eq!(code_of("/"), SafeCode::AbsolutePath);
    assert_eq!(code_of("/etc/passwd"), SafeCode::AbsolutePath);
    assert_eq!(code_of("//server/share"), SafeCode::AbsolutePath);
    assert_eq!(code_of("a//b"), SafeCode::EmptyPart);
    assert_eq!(code_of("a/"), SafeCode::EmptyPart);
    assert_eq!(code_of("a/b/"), SafeCode::EmptyPart);
    assert_eq!(code_of("."), SafeCode::DotPart);
    assert_eq!(code_of(".."), SafeCode::DotPart);
    assert_eq!(code_of("../x"), SafeCode::DotPart);
    assert_eq!(code_of("a/../b"), SafeCode::DotPart);
    assert_eq!(code_of("a/./b"), SafeCode::DotPart);
    assert_eq!(code_of("a/.."), SafeCode::DotPart);
}

#[test]
fn the_first_reason_found_is_the_one_given() {
    // the order is documented: control, backslash, colon, leading slash, then the parts in order
    assert_eq!(code_of("/a\0"), SafeCode::ControlCharacter);
    assert_eq!(code_of("/a\\"), SafeCode::Backslash);
    assert_eq!(code_of("/a:"), SafeCode::Colon);
    assert_eq!(code_of("/NUL"), SafeCode::AbsolutePath);
    assert_eq!(code_of("a//NUL"), SafeCode::EmptyPart);
    assert_eq!(code_of("NUL/.."), SafeCode::ReservedName);
    assert_eq!(code_of("../NUL"), SafeCode::DotPart);
    assert_eq!(code_of("a*./NUL"), SafeCode::IllegalCharacter);
    assert_eq!(code_of("NUL./x"), SafeCode::TrailingDotOrSpace);
}

#[test]
fn the_limits_cut_the_path_and_each_part_and_zero_is_a_mistake() {
    let limits = PathLimits {
        max_path_bytes: 10,
        max_part_bytes: 4,
    };
    assert!(check_path_with("abcd/efgh", &limits).is_ok());
    assert_eq!(
        check_path_with("abcde", &limits).unwrap_err().code,
        SafeCode::PathTooLong
    );
    assert_eq!(
        check_path_with("ab/cd/ef/gh", &limits).unwrap_err().code,
        SafeCode::PathTooLong
    );
    // the length is counted in bytes: two letters of three bytes are six
    assert_eq!(
        check_path_with("日本", &limits).unwrap_err().code,
        SafeCode::PathTooLong
    );
    let exact = PathLimits {
        max_path_bytes: 6,
        max_part_bytes: 6,
    };
    assert!(check_path_with("日本", &exact).is_ok());
    assert_eq!(
        check_path_with("日本x", &exact).unwrap_err().code,
        SafeCode::PathTooLong
    );
    for zero in [
        PathLimits {
            max_path_bytes: 0,
            max_part_bytes: 4,
        },
        PathLimits {
            max_path_bytes: 4,
            max_part_bytes: 0,
        },
        PathLimits {
            max_path_bytes: 0,
            max_part_bytes: 0,
        },
    ] {
        assert_eq!(
            check_path_with("a", &zero).unwrap_err().code,
            SafeCode::InvalidLimit
        );
        assert_eq!(
            check_path_with("", &zero).unwrap_err().code,
            SafeCode::InvalidLimit
        );
        assert_eq!(
            check_file_name_with("a", &zero).unwrap_err().code,
            SafeCode::InvalidLimit
        );
        assert_eq!(
            check_file_name_with("a/b", &zero).unwrap_err().code,
            SafeCode::InvalidLimit
        );
    }
}

#[test]
fn the_default_limits_are_1024_and_255_bytes() {
    let part = "a".repeat(255);
    assert!(check_path(&part).is_ok());
    assert_eq!(code_of(&"a".repeat(256)), SafeCode::PathTooLong);
    let path = [part.as_str(); 4].join("/");
    assert_eq!(path.len(), 255 * 4 + 3);
    assert!(check_path(&path).is_ok());
    let long = [part.as_str(); 5].join("/");
    assert!(long.len() > 1024);
    assert_eq!(code_of(&long), SafeCode::PathTooLong);
}

#[test]
fn a_file_name_is_a_path_of_one_part() {
    assert!(check_file_name("report.json").is_ok());
    assert_eq!(
        check_file_name("dir/report.json").unwrap_err().code,
        SafeCode::SeparatorInName
    );
    assert_eq!(
        check_file_name("/").unwrap_err().code,
        SafeCode::SeparatorInName
    );
    assert_eq!(check_file_name("").unwrap_err().code, SafeCode::EmptyPath);
    assert_eq!(
        check_file_name("NUL.txt").unwrap_err().code,
        SafeCode::ReservedName
    );
    assert_eq!(check_file_name("..").unwrap_err().code, SafeCode::DotPart);
    assert_eq!(check_file_name("a:b").unwrap_err().code, SafeCode::Colon);
}

#[test]
fn the_error_says_its_code_its_words_and_where() {
    let error = check_path("a/NUL.txt").unwrap_err();
    assert_eq!(error.code.code(), "EH3D-SAFE-011");
    assert!(error.to_string().starts_with("EH3D-SAFE-011: "));
    assert!(error
        .localized("es")
        .starts_with("EH3D-SAFE-011: Una parte de la ruta"));
    let error = check_path("ab\ncd").unwrap_err();
    assert!(error.detail.contains("U+000A"), "{}", error.detail);
    assert!(error.detail.contains("byte 2"), "{}", error.detail);
    let error = check_path("x/a|b").unwrap_err();
    assert!(error.detail.contains('|'), "{}", error.detail);
}
