// =============================================================================
// EH3D-COMMON - crates/printmaterials/tests/hostile.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! Hostile input from a fixed seed, so a failure comes back the same: a data file of filaments or resins is cut, flipped, repeated and given huge numbers and deep
//! nesting. What is asked: no panic, and no input that takes long.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::{Duration, Instant};

use eh3d_printmaterials::data::{FILAMENT_FILES, RESIN_FILES};
use eh3d_printmaterials::query::MAX_FILE_BYTES;
use eh3d_printmaterials::{parse_filament_file, parse_resin_file, Database};

/// The pieces a damaged copy may be given in the middle.
const PIECES: [&str; 12] = [
    "99999999999999999999999999999",
    "-9223372036854775808",
    "18446744073709551615",
    "4294967296",
    "1e999",
    "-1e308",
    "nan",
    "[[[[[[[[[[[[[[[[",
    "{\"a\":",
    "\"",
    "\\uD800",
    "\r\n\r\n",
];

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// A damaged copy of `base`, with one to eight damages.
fn damage(rng: &mut Rng, base: &[u8]) -> Vec<u8> {
    let mut out = base.to_vec();
    for _ in 0..=rng.below(8) {
        let at = rng.below(out.len() + 1);
        match rng.below(6) {
            0 if !out.is_empty() => {
                let i = at.min(out.len() - 1);
                out[i] ^= 1 << rng.below(8);
            }
            1 => out.truncate(at),
            2 => {
                let end = (at + rng.below(64)).min(out.len());
                out.drain(at.min(end)..end);
            }
            3 => {
                let end = (at + rng.below(200)).min(out.len());
                let piece = out[at.min(end)..end].to_vec();
                for _ in 0..=rng.below(20) {
                    out.splice(at..at, piece.clone());
                }
            }
            4 => {
                let piece = PIECES[rng.below(PIECES.len())].repeat(1 + rng.below(40));
                out.splice(at..at, piece.bytes());
            }
            _ => {
                let byte = rng.next() as u8;
                out.insert(at, byte);
            }
        }
    }
    out
}

/// Runs `read` over the damaged copies of every sample.
fn hold(seed: u64, samples: &[&[u8]], read: impl Fn(&[u8])) {
    let mut rng = Rng(seed);
    for (n, sample) in samples.iter().enumerate() {
        for round in 0..400 {
            let copy = damage(&mut rng, sample);
            let start = Instant::now();
            let done = catch_unwind(AssertUnwindSafe(|| read(&copy)));
            assert!(done.is_ok(), "sample {n} round {round}: panic");
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "sample {n} round {round}: slow"
            );
        }
    }
}

#[test]
fn a_damaged_data_file_is_an_error_or_data_and_never_a_panic() {
    // one small file of each kind: the rounds are many and the files are tens of kilobytes
    let filaments = FILAMENT_FILES
        .iter()
        .min_by_key(|(_, text)| text.len())
        .expect("a file of filaments");
    let resins = RESIN_FILES.first().expect("a file of resins");
    let samples: [&[u8]; 2] = [filaments.1.as_bytes(), resins.1.as_bytes()];
    hold(0x5EED_0A04, &samples, |bytes| {
        let text = String::from_utf8_lossy(bytes);
        let _ = Database::from_texts(&[("f.json", &text)], &[]);
        let _ = Database::from_texts(&[], &[("r.json", &text)]);
    });
}

#[test]
fn a_data_file_larger_than_the_limit_is_refused_before_it_is_read() {
    let big = " ".repeat(MAX_FILE_BYTES + 1);
    for why in [
        parse_filament_file("big.json", &big).unwrap_err(),
        parse_resin_file("big.json", &big).unwrap_err(),
    ] {
        let why = why.to_string();
        assert!(why.contains("larger than"), "{why}");
    }
}
