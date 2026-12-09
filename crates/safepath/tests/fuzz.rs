// =============================================================================
// EH3D-COMMON - crates/safepath/tests/fuzz.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! Fuzz tests with a fixed seed: the same inputs on every run and on every machine, so a failure can be repeated.

use std::collections::HashSet;
use std::io::{self, Cursor, Read};

use eh3d_safepath::{
    check_path, check_path_with, decode_text, is_reserved_name, is_safe_path, read_text_from,
    PathLimits, SafeCode,
};

const SEED: u64 = 0x5EED_5AFE_0000_0001;

struct Rng(u64);

impl Rng {
    fn step(&mut self) -> u64 {
        // xorshift64*: small, fixed and the same everywhere
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.step() % n as u64) as usize
    }
}

const TOKENS: [&str; 44] = [
    "a",
    "b",
    "dir",
    "file",
    "x.y",
    ".txt",
    ".",
    "..",
    "...",
    "/",
    "//",
    "\\",
    ":",
    "<",
    ">",
    "\"",
    "|",
    "?",
    "*",
    " ",
    "\t",
    "\0",
    "\n",
    "\u{7f}",
    "\u{85}",
    "\u{b9}",
    "\u{b2}",
    "COM",
    "LPT",
    "com",
    "lpt",
    "1",
    "9",
    "0",
    "NUL",
    "nul",
    "Con",
    "PRN",
    "aux",
    "CONIN$",
    "日本",
    "é",
    "\u{1F600}",
    "-_",
];

fn random_path(rng: &mut Rng) -> String {
    let mut path = String::new();
    // half of the paths are put together from friendly parts so that many of them are safe
    let friendly = rng.below(2) == 0;
    for _ in 0..rng.below(9) {
        if friendly && rng.below(4) != 0 {
            path.push_str(
                [
                    "a", "b", "dir", "file.txt", "x.y", "é", "日本", "NULL", "COM0",
                ][rng.below(9)],
            );
            path.push('/');
        } else {
            path.push_str(TOKENS[rng.below(TOKENS.len())]);
        }
    }
    if friendly && path.ends_with('/') && rng.below(4) != 0 {
        path.pop();
    }
    path
}

/// The rule written again, apart from the code of the crate and in a different way, to compare with it.
fn reserved_apart(part: &str) -> bool {
    let mut names: HashSet<String> = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    for digit in [
        "1", "2", "3", "4", "5", "6", "7", "8", "9", "\u{b9}", "\u{b2}", "\u{b3}",
    ] {
        names.insert(format!("COM{digit}"));
        names.insert(format!("LPT{digit}"));
    }
    let first = part.split('.').next().unwrap_or("");
    let mut stem = first.to_owned();
    while stem.ends_with(' ') {
        stem.pop();
    }
    names.contains(&stem.to_ascii_uppercase())
}

fn safe_apart(path: &str, max_path: usize, max_part: usize) -> bool {
    if path.is_empty() || path.len() > max_path || path.starts_with('/') {
        return false;
    }
    if path
        .chars()
        .any(|c| c.is_control() || "\\:<>\"|?*".contains(c))
    {
        return false;
    }
    path.split('/').all(|part| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part.len() <= max_part
            && !part.ends_with('.')
            && !part.ends_with(' ')
            && !reserved_apart(part)
    })
}

#[test]
fn twenty_thousand_random_paths_agree_with_the_rule_written_apart() {
    let mut rng = Rng(SEED);
    let (mut safe, mut unsafe_) = (0, 0);
    let mut codes = HashSet::new();
    for _ in 0..20_000 {
        let path = random_path(&mut rng);
        let expected = safe_apart(&path, 1024, 255);
        let result = check_path(&path);
        assert_eq!(result.is_ok(), expected, "{path:?}");
        assert_eq!(is_safe_path(&path), expected, "{path:?}");
        if expected {
            safe += 1;
        } else {
            unsafe_ += 1;
            codes.insert(result.unwrap_err().code);
        }
    }
    assert!(safe > 500, "only {safe} safe paths were made");
    assert!(unsafe_ > 500, "only {unsafe_} unsafe paths were made");
    // the fuzz reaches every reason a path can be refused for, apart from the ones that need a limit or a file
    for code in [
        SafeCode::EmptyPath,
        SafeCode::ControlCharacter,
        SafeCode::Backslash,
        SafeCode::Colon,
        SafeCode::AbsolutePath,
        SafeCode::EmptyPart,
        SafeCode::DotPart,
        SafeCode::IllegalCharacter,
        SafeCode::TrailingDotOrSpace,
        SafeCode::ReservedName,
    ] {
        assert!(codes.contains(&code), "{code} was never reached");
    }
}

#[test]
fn random_limits_agree_with_the_rule_written_apart() {
    let mut rng = Rng(SEED ^ 0xA5A5);
    for _ in 0..10_000 {
        let path = random_path(&mut rng);
        let limits = PathLimits {
            max_path_bytes: 1 + rng.below(40),
            max_part_bytes: 1 + rng.below(12),
        };
        let expected = safe_apart(&path, limits.max_path_bytes, limits.max_part_bytes);
        assert_eq!(
            check_path_with(&path, &limits).is_ok(),
            expected,
            "{path:?} {limits:?}"
        );
    }
}

#[test]
fn what_is_safe_stays_safe_under_a_prefix_and_a_change_of_case() {
    let mut rng = Rng(SEED ^ 0x1234);
    let mut checked = 0;
    for _ in 0..20_000 {
        let path = random_path(&mut rng);
        if is_safe_path(&path) {
            checked += 1;
            assert!(is_safe_path(&format!("d/{path}")), "{path:?}");
            assert!(is_safe_path(&format!("{path}/e")), "{path:?}");
            assert!(is_safe_path(&path.to_ascii_uppercase()), "{path:?}");
            assert!(is_safe_path(&path.to_ascii_lowercase()), "{path:?}");
        } else if !path.is_empty() && !path.starts_with('/') {
            // what is not safe stays not safe when it is put inside a folder, unless the cause was the start of the path
            assert!(!is_safe_path(&format!("d/{path}")), "{path:?}");
        }
    }
    assert!(checked > 500);
}

#[test]
fn a_device_name_stays_a_device_with_any_extension_or_spaces() {
    let mut rng = Rng(SEED ^ 0x77);
    let names = [
        "CON",
        "PRN",
        "AUX",
        "NUL",
        "COM1",
        "COM9",
        "LPT1",
        "LPT9",
        "COM\u{b9}",
        "LPT\u{b3}",
    ];
    for _ in 0..5_000 {
        let mut name = names[rng.below(names.len())].to_owned();
        // any mix of upper and lower case
        name = name
            .chars()
            .map(|c| {
                if rng.below(2) == 0 {
                    c.to_ascii_lowercase()
                } else {
                    c
                }
            })
            .collect();
        for _ in 0..rng.below(4) {
            name.push(' ');
        }
        for _ in 0..rng.below(3) {
            name.push('.');
            name.push_str(["txt", "tar", "gz", "x y", "é", "日"][rng.below(6)]);
        }
        assert!(is_reserved_name(&name), "{name:?}");
        assert!(!is_safe_path(&name), "{name:?}");
        assert!(!is_safe_path(&format!("some/folder/{name}")), "{name:?}");
    }
}

#[test]
fn every_character_below_the_code_point_300_has_the_verdict_of_the_rule() {
    // every single character as a path, and as the middle of one, against the rule written apart
    for code in 0u32..300 {
        let Some(c) = char::from_u32(code) else {
            continue;
        };
        for path in [
            c.to_string(),
            format!("a{c}b"),
            format!("a/{c}/b"),
            format!("{c}x"),
        ] {
            assert_eq!(
                is_safe_path(&path),
                safe_apart(&path, 1024, 255),
                "U+{code:04X} {path:?}"
            );
        }
    }
}

#[test]
fn a_refusal_always_has_a_code_with_words_in_every_language() {
    let mut rng = Rng(SEED ^ 0x99);
    for _ in 0..3_000 {
        let path = random_path(&mut rng);
        if let Err(error) = check_path(&path) {
            assert!(SafeCode::from_code(error.code.code()).is_some());
            for lang in SafeCode::LANGUAGES {
                let text = error.localized(lang);
                assert!(text.starts_with(error.code.code()), "{text}");
                assert!(text.len() > error.code.code().len() + 2, "{text}");
            }
            // the detail may say what was wrong in the path, never more than the path holds and a few words
            assert!(
                error.detail.len() <= path.len() + 80,
                "{path:?} {}",
                error.detail
            );
        }
    }
}

/// A source that gives its bytes in pieces of random size, as a file on a slow disk does.
struct Pieces {
    data: Vec<u8>,
    at: usize,
    rng: Rng,
}

impl Read for Pieces {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.data.len() - self.at;
        let n = left.min(buf.len()).min(1 + self.rng.below(7));
        buf[..n].copy_from_slice(&self.data[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

fn random_bytes(rng: &mut Rng) -> Vec<u8> {
    let mut bytes = Vec::new();
    if rng.below(3) == 0 {
        bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    }
    for _ in 0..rng.below(30) {
        match rng.below(6) {
            0 => bytes.push(b'a' + rng.below(26) as u8),
            1 => bytes.extend_from_slice("é日\u{1F600}".as_bytes()),
            2 => bytes.push(rng.below(256) as u8),
            3 => bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]),
            4 => bytes.push(0xC0 + rng.below(0x40) as u8),
            _ => bytes.push(b'\n'),
        }
    }
    bytes
}

fn read_apart(bytes: &[u8], max: u64) -> Result<String, SafeCode> {
    if bytes.len() as u64 > max {
        return Err(SafeCode::TooLarge);
    }
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    String::from_utf8(body.to_vec()).map_err(|_| SafeCode::NotUtf8)
}

#[test]
fn twenty_thousand_random_texts_agree_with_the_rule_written_apart() {
    let mut rng = Rng(SEED ^ 0xBEEF);
    let (mut good, mut bad_utf8, mut too_large) = (0, 0, 0);
    for _ in 0..20_000 {
        let bytes = random_bytes(&mut rng);
        let max = 1 + rng.below(45) as u64;
        let expected = read_apart(&bytes, max);
        let whole = read_text_from(Cursor::new(bytes.clone()), max).map_err(|e| e.code);
        assert_eq!(whole, expected, "{bytes:?} {max}");
        let pieces = Pieces {
            data: bytes.clone(),
            at: 0,
            rng: Rng(SEED ^ bytes.len() as u64),
        };
        let split = read_text_from(pieces, max).map_err(|e| e.code);
        assert_eq!(split, expected, "{bytes:?} {max}");
        if bytes.len() as u64 <= max {
            assert_eq!(decode_text(&bytes).map_err(|e| e.code), expected);
        }
        match expected {
            Ok(_) => good += 1,
            Err(SafeCode::NotUtf8) => bad_utf8 += 1,
            Err(_) => too_large += 1,
        }
    }
    assert!(
        good > 500 && bad_utf8 > 500 && too_large > 500,
        "{good} {bad_utf8} {too_large}"
    );
}

#[test]
fn decode_never_panics_on_any_bytes() {
    let mut rng = Rng(SEED ^ 0xFEED);
    for _ in 0..20_000 {
        let length = rng.below(40);
        let bytes: Vec<u8> = (0..length).map(|_| rng.below(256) as u8).collect();
        match decode_text(&bytes) {
            Ok(text) => {
                let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
                assert_eq!(text.as_bytes(), body);
            }
            Err(error) => {
                assert_eq!(error.code, SafeCode::NotUtf8);
                // the offset the error gives is where the text stops being UTF-8, a place inside the bytes
                let at: usize = error.detail.rsplit(' ').next().unwrap().parse().unwrap();
                assert!(at <= bytes.len(), "{bytes:?} {at}");
            }
        }
    }
}
