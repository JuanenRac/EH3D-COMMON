// =============================================================================
// EH3D-COMMON - crates/auxnode/tests/hostile.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! Hostile input from a fixed seed, so a failure comes back the same: an answer of the auxiliary node is cut, flipped, repeated and given huge numbers and deep
//! nesting. What is asked: no panic, and no input that takes long.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::{Duration, Instant};

use eh3d_auxnode::{parse_response, Light, Measure, Status};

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

const STATUS: &str = r#"{"node":"aux","version":"0.1","camera":true,"camera_model":"ov2640","laser":true,"rpm_sensor":true,"rpm":12000.0,"temp_c":31.5,"heat":"ok","protect_open":false,"uptime_s":12,"light":true,"light_on":false,"light_level":10}"#;
const LIGHT: &str = r#"{"on":true,"level":10,"max_level":255,"tone":"white","sectors":4,"leds":24,"auto_off_s":60,"color":"ffffff","cue":"none"}"#;
const MEASURE: &str =
    r#"{"ok":true,"distance_mm":12.5,"sigma_mm":0.1,"asked":5,"used":5,"rejected":0}"#;
const ANSWER: &str =
    "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}";

#[test]
fn a_damaged_answer_of_the_node_is_an_error_or_a_value_and_never_a_panic() {
    assert!(Status::from_json(STATUS).is_ok());
    assert!(Light::from_json(LIGHT).is_ok());
    assert!(Measure::from_json(MEASURE).is_ok());
    assert!(parse_response(ANSWER.as_bytes()).is_ok());
    let samples: [&[u8]; 4] = [
        STATUS.as_bytes(),
        LIGHT.as_bytes(),
        MEASURE.as_bytes(),
        ANSWER.as_bytes(),
    ];
    hold(0x5EED_0A01, &samples, |bytes| {
        let _ = parse_response(bytes);
        let text = String::from_utf8_lossy(bytes);
        let _ = Status::from_json(&text);
        let _ = Light::from_json(&text);
        let _ = Measure::from_json(&text);
    });
}
