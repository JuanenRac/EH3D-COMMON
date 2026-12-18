// =============================================================================
// EH3D-COMMON - crates/cli-kit/src/exit.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The exit codes of the command-line tools of the suite, as the convention of the repositories writes them, and how a program chooses one.
//!
//! The convention of the suite: `1` is a check that did not pass (a finding, a difference, a refusal), `2` is a wrong use (an option or an argument that does
//! not exist or does not make sense, an input that cannot be used) and `3` is a result that was reached but not fully judged (a warning). Every program ends with these.

/// Done, nothing to say.
pub const OK: i32 = 0;
/// A check did not pass: a finding, a difference or a refusal; also something that could not be read or written.
pub const FAILED: i32 = 1;
/// Wrong use: an option or an argument that does not exist or does not make sense, or an input that cannot be used.
pub const USAGE: i32 = 2;
/// Done, with warnings (the output exists but something asked for is missing from it, or was compared and not judged).
pub const WARNINGS: i32 = 3;
/// Done, and there is something to do (an update is available).
pub const TODO: i32 = 10;

/// The code of a run that has an output, with the checks `--strict` may turn into failures: `findings` is how many errors the checks found,
/// `warnings` how many things were left out. With `strict` a warning is a failure.
pub fn of_run(findings: usize, warnings: usize, strict: bool) -> i32 {
    if findings > 0 || (strict && warnings > 0) {
        FAILED
    } else if warnings > 0 {
        WARNINGS
    } else {
        OK
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_codes_are_the_ones_of_the_convention() {
        assert_eq!([OK, FAILED, USAGE, WARNINGS, TODO], [0, 1, 2, 3, 10]);
    }

    #[test]
    fn a_wrong_use_is_not_a_check_that_did_not_pass() {
        assert_ne!(USAGE, FAILED);
        assert_eq!(USAGE, 2);
        assert_eq!(FAILED, 1);
    }

    #[test]
    fn a_run_ends_with_the_code_its_result_asks_for() {
        assert_eq!(of_run(0, 0, false), OK);
        assert_eq!(of_run(0, 3, false), WARNINGS);
        assert_eq!(of_run(0, 3, true), FAILED);
        assert_eq!(of_run(2, 0, false), FAILED);
        assert_eq!(of_run(0, 0, true), OK);
    }
}
