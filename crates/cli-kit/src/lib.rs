// =============================================================================
// EH3D-COMMON - crates/cli-kit/src/lib.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The scaffold of a command-line program of the suite.
//!
//! The satellites (design history, verifier, explorer, passport, manufacturing profile, component intelligence, laboratory bridge, thermal laboratory and
//! validation laboratory) each wrote the same pieces: read an input file with a limit, print one line of text that came from a file, take the options out of
//! the arguments, make sure a result that was cut short is not taken for a whole one, and print canonical JSON with its hash. They are here once:
//!
//! * [`exit`]: the exit codes of the convention of the suite (`0` done, `1` a check that did not pass, `2` wrong use, `3` done with warnings, `10` something to do).
//! * [`text`]: [`text::read_text`] (a file read with a limit by the rule of `eh3d-safepath`) and [`text::one_line`] (a text of a file fit to print on one line).
//! * [`args`]: [`args::take_flag`] and [`args::take_value`] take an option out of the arguments; a wrong use is a [`args::Usage`].
//! * [`out`]: [`out::CheckedOut`] keeps the first error of a write, so a result cut short ends with a failure.
//! * [`json`]: [`json::canonical_with_hash`] prints a value as canonical JSON with the SHA-256 of that text.
//!
//! What a command does stays in each program; here is only what every command needs.

pub mod args;
pub mod exit;
pub mod json;
pub mod out;
pub mod text;
