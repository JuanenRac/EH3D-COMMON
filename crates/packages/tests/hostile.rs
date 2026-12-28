// =============================================================================
// EH3D-COMMON - crates/packages/tests/hostile.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! Hostile input from a fixed seed, so a failure comes back the same: the samples are cut, flipped, repeated and given huge numbers and deep
//! nesting. What is asked: no panic, and no input that takes long.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::{Duration, Instant};

use eh3d_packages::ipc::{compose, parse};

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
    "\n",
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
fn damaged_footprint_names_are_refused_or_read_and_never_panic() {
    let samples: [&[u8]; 3] = [
        b"RESC1608X55N",
        b"SOIC127P600X175-8N",
        b"QFP50P1000X1000X160-48M",
    ];
    hold(0x5EED_C0DE_0000_0005, &samples, |bytes| {
        if let Ok(name) = parse(&String::from_utf8_lossy(bytes)) {
            let _ = compose(&name);
        }
    });
}
