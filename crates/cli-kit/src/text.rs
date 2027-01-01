// =============================================================================
// EH3D-COMMON - crates/cli-kit/src/text.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! Reading the input of a command and printing what came from a file.

use eh3d_safepath::SafeError;
use std::path::Path;

/// Reads a text file of at most `limit` bytes with the rule of the suite: only a regular file, never more than the limit even when the file grows
/// while it is read, UTF-8 (a byte order mark at the start is taken away) and nothing else.
pub fn read_text(path: &Path, limit: u64) -> Result<String, SafeError> {
    eh3d_safepath::read_text_file(path, limit)
}

/// A text of an input file, fit to print on one line: a control character (a line feed above all), the Unicode line and paragraph separators and the
/// marks that turn the reading direction become spaces, so that a file cannot write lines of its own into the output nor show them reversed. Only what is printed goes through here; what is compared or hashed does not.
pub fn one_line(text: &str) -> String {
    text.chars()
        .map(|c| {
            let turns = matches!(
                c,
                '\u{061c}'
                    | '\u{200e}'
                    | '\u{200f}'
                    | '\u{202a}'..='\u{202e}'
                    | '\u{2066}'..='\u{2069}'
            );
            if c.is_control() || turns || matches!(c, '\u{2028}' | '\u{2029}') {
                ' '
            } else {
                c
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use eh3d_safepath::SafeCode;

    #[test]
    fn a_line_of_a_file_cannot_write_lines_of_its_own() {
        assert_eq!(one_line("a\nb\r\nc\u{2028}d\u{2029}e\tf"), "a b  c d e f");
        assert_eq!(one_line("plain 日本語"), "plain 日本語");
    }

    #[test]
    fn a_name_cannot_be_shown_reversed() {
        assert_eq!(one_line("a\u{202e}b\u{2066}c\u{200f}"), "a b c ");
    }

    #[test]
    fn a_file_is_read_up_to_its_limit_and_no_further() {
        let work = tempfile::tempdir().unwrap();
        let file = work.path().join("in.json");
        std::fs::write(&file, "{\"a\":1}").unwrap();
        assert_eq!(read_text(&file, 100).unwrap(), "{\"a\":1}");
        assert_eq!(read_text(&file, 3).unwrap_err().code, SafeCode::TooLarge);
        assert_eq!(
            read_text(&file, 0).unwrap_err().code,
            SafeCode::InvalidLimit
        );
    }

    #[test]
    fn a_folder_and_a_missing_file_are_refused() {
        let work = tempfile::tempdir().unwrap();
        assert_eq!(
            read_text(work.path(), 100).unwrap_err().code,
            SafeCode::NotRegularFile
        );
        assert_eq!(
            read_text(&work.path().join("none"), 100).unwrap_err().code,
            SafeCode::Unreadable
        );
    }

    #[test]
    fn a_file_that_is_not_utf8_is_refused() {
        let work = tempfile::tempdir().unwrap();
        let file = work.path().join("latin1.txt");
        std::fs::write(&file, [0x63, 0x61, 0x66, 0xE9]).unwrap();
        assert_eq!(read_text(&file, 100).unwrap_err().code, SafeCode::NotUtf8);
    }
}
