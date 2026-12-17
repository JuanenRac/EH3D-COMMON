// =============================================================================
// EH3D-COMMON - crates/cli-kit/src/exit.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The exit codes of the command-line tools of the suite, as the convention of the repositories writes them, and how a program chooses one.

/// Done, nothing to say.
pub const OK: i32 = 0;
/// Failed: a check found an error, or something could not be read or written.
pub const FAILED: i32 = 1;
/// Done, with warnings (the output exists but something asked for is missing from it).
pub const WARNINGS: i32 = 2;
/// Done, and there is something to do (an update is available).
pub const TODO: i32 = 10;
/// Wrong use: an option or an argument that does not exist or does not make sense (`EX_USAGE`).
pub const USAGE: i32 = 64;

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
        assert_eq!([OK, FAILED, WARNINGS, TODO, USAGE], [0, 1, 2, 10, 64]);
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
