// =============================================================================
// EH3D-COMMON - crates/packages/src/import.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The importers of the formats of packages the programs of the suite already read:
//!
//! * [`from_package_table`]: the table of packages of the pick-and-place program: a header row with a `package`
//!   column and, as the file has them, `height_mm`, `tape_mm`, `body_long_mm` and `body_short_mm` (commas or
//!   semicolons); the columns that belong to the machine (bin, nozzle tip, retries, rank, offsets) are not taken;
//! * [`from_ipc_names`]: a list of names of IPC-7351B, one on each line (a line that starts with `#` is a note);
//!   every size the name writes is taken, and nothing else.
//!
//! A line that cannot be used does not stop the import: it is listed in [`Imported::skipped`] with its reason.
//! Whatever comes in is marked as not verified and its source says the file it came from.

use crate::catalog::{Catalog, MergeReport, MAX_BYTES, MAX_PACKAGES};
use crate::error::{PkgCode, PkgError};
use crate::ipc::{self, Shape};
use crate::model::Package;

/// A record of an import that was left out.
#[derive(Debug, Clone, PartialEq)]
pub struct Skipped {
    /// The line (counted from 1).
    pub at: usize,
    /// The reason.
    pub error: PkgError,
}

/// What an importer read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Imported {
    /// The packages that were read; their identifiers are given when they go in a catalog.
    pub packages: Vec<Package>,
    /// The lines that were left out.
    pub skipped: Vec<Skipped>,
}

impl Imported {
    /// Puts what was read in a catalog.
    pub fn into_catalog(self, catalog: &mut Catalog) -> Result<MergeReport, PkgError> {
        catalog.merge(self.packages)
    }
}

fn skip(at: usize, e: PkgError) -> Skipped {
    Skipped {
        at,
        error: PkgError::new(e.code, format!("line {at}"), e.reason),
    }
}

fn source_of(label: &str) -> String {
    let label: String = label
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect();
    format!("imported from {}", label.trim())
}

fn check_size(text: &str) -> Result<(), PkgError> {
    if text.len() > MAX_BYTES {
        return Err(PkgError::new(
            PkgCode::TooLarge,
            "import",
            format!("the file has {} bytes, the most is {MAX_BYTES}", text.len()),
        ));
    }
    Ok(())
}

/// The records of a table, with the delimiter given: double quotes around a text that has the delimiter, a quote or a line break, `""` for a quote.
fn parse_records(text: &str, delimiter: char) -> Result<Vec<(usize, Vec<String>)>, PkgError> {
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut line = 1usize;
    let mut start = 1usize;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => in_quotes = false,
                '\n' => {
                    line += 1;
                    field.push(c);
                }
                _ => field.push(c),
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => in_quotes = true,
            c if c == delimiter => row.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                if row.len() == 1 && row[0].is_empty() {
                    row.clear();
                } else {
                    rows.push((start, std::mem::take(&mut row)));
                }
                line += 1;
                start = line;
            }
            _ => field.push(c),
        }
        if rows.len() > MAX_PACKAGES + 1 {
            return Err(PkgError::new(
                PkgCode::TooLarge,
                "import",
                format!("more than {MAX_PACKAGES} rows"),
            ));
        }
    }
    if in_quotes {
        return Err(PkgError::new(
            PkgCode::Parse,
            "import",
            "a quote that is never closed",
        ));
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push((start, row));
    }
    Ok(rows)
}

/// A text a spreadsheet would run as a formula carries one quote mark in front in the table; this takes it away.
fn unformula(text: &str) -> &str {
    match text.strip_prefix('\'') {
        Some(rest)
            if rest
                .trim_start_matches('\'')
                .starts_with(['=', '+', '-', '@', '\t', '\r']) =>
        {
            rest
        }
        _ => text,
    }
}

/// Reads the table of packages of the pick-and-place program.
pub fn from_package_table(text: &str, label: &str) -> Result<Imported, PkgError> {
    check_size(text)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let first = text.lines().next().unwrap_or("");
    let delimiter = if first.contains(';') && !first.contains(',') {
        ';'
    } else {
        ','
    };
    let rows = parse_records(text, delimiter)?;
    let Some((_, header)) = rows.first() else {
        return Err(PkgError::new(
            PkgCode::Parse,
            "import",
            "the table is empty",
        ));
    };
    let header: Vec<String> = header
        .iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .collect();
    let col = |name: &str| header.iter().position(|h| h == name);
    let Some(c_name) = col("package") else {
        return Err(PkgError::new(
            PkgCode::Parse,
            "import",
            "the header needs a package column",
        ));
    };
    let (c_height, c_tape, c_long, c_short) = (
        col("height_mm"),
        col("tape_mm"),
        col("body_long_mm"),
        col("body_short_mm"),
    );
    let source = source_of(label);
    let mut out = Imported::default();
    for (line, row) in rows.iter().skip(1) {
        let cell = |c: Option<usize>| {
            c.and_then(|c| row.get(c))
                .map(|s| unformula(s.trim()))
                .unwrap_or("")
        };
        let number = |c: Option<usize>| -> Result<Option<f64>, PkgError> {
            let t = cell(c);
            if t.is_empty() {
                Ok(None)
            } else {
                t.parse::<f64>().map(Some).map_err(|_| {
                    PkgError::new(PkgCode::Import, "", format!("'{t}' is not a number"))
                })
            }
        };
        let built = (|| -> Result<Package, PkgError> {
            let mut p = Package::new("import", cell(Some(c_name)), &source);
            p.height_mm = number(c_height)?;
            p.tape_mm = number(c_tape)?;
            p.body_long_mm = number(c_long)?;
            p.body_short_mm = number(c_short)?;
            if p.body_long_mm.is_some() != p.body_short_mm.is_some() {
                return Err(PkgError::new(
                    PkgCode::Import,
                    "",
                    "body_long_mm and body_short_mm are given together or not at all",
                ));
            }
            p.validate()?;
            Ok(p)
        })();
        match built {
            Ok(p) => out.packages.push(p),
            Err(e) => out.skipped.push(skip(*line, e)),
        }
    }
    Ok(out)
}

/// Reads a list of names of IPC-7351B.
pub fn from_ipc_names(text: &str, label: &str) -> Result<Imported, PkgError> {
    check_size(text)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let source = source_of(label);
    let mut out = Imported::default();
    for (n, line) in text.lines().enumerate() {
        let at = n + 1;
        let name = line.trim();
        if name.is_empty() || name.starts_with('#') {
            continue;
        }
        if out.packages.len() + out.skipped.len() >= MAX_PACKAGES {
            return Err(PkgError::new(
                PkgCode::TooLarge,
                "import",
                format!("more than {MAX_PACKAGES} names"),
            ));
        }
        match ipc::parse(name) {
            Ok(parsed) => {
                let mut p = Package::new("import", name, &source);
                match parsed.shape {
                    Shape::Chip {
                        long,
                        short,
                        height,
                    } => {
                        p.body_long_mm = Some(ipc::mm(long));
                        p.body_short_mm = Some(ipc::mm(short));
                        p.height_mm = Some(ipc::mm(height));
                    }
                    Shape::TwoSided {
                        pitch,
                        span,
                        height,
                        pins,
                    } => {
                        p.pitch_mm = Some(ipc::mm(pitch));
                        p.span_mm = Some(ipc::mm(span));
                        p.height_mm = Some(ipc::mm(height));
                        p.pins = Some(pins);
                    }
                    Shape::FourSided {
                        pitch,
                        long,
                        short,
                        height,
                        pins,
                    } => {
                        p.pitch_mm = Some(ipc::mm(pitch));
                        p.body_long_mm = Some(ipc::mm(long));
                        p.body_short_mm = Some(ipc::mm(short));
                        p.height_mm = Some(ipc::mm(height));
                        p.pins = Some(pins);
                    }
                }
                match p.validate() {
                    Ok(()) => out.packages.push(p),
                    Err(e) => out.skipped.push(skip(at, e)),
                }
            }
            Err(reason) => out
                .skipped
                .push(skip(at, PkgError::new(PkgCode::Import, "", reason))),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "package,height_mm,tape_mm,body_long_mm,body_short_mm,bin,nozzle_tip\r\n\
0402,0.35,8,1.0,0.5,1,N1\r\n\
\"SOIC, 8\",1.75,12,,,,\r\n\
BAD,x,,,,,\r\n\
HALF,1,,2.0,,,\r\n\
,1,,,,,\r\n";

    #[test]
    fn the_package_table_is_read_and_the_machine_columns_are_left() {
        let got = from_package_table(TABLE, "packages.csv").unwrap();
        assert_eq!(got.packages.len(), 2);
        let p = &got.packages[0];
        assert_eq!(
            (p.name.as_str(), p.height_mm, p.tape_mm),
            ("0402", Some(0.35), Some(8.0))
        );
        assert_eq!((p.body_long_mm, p.body_short_mm), (Some(1.0), Some(0.5)));
        assert_eq!(p.source, "imported from packages.csv");
        assert!(!p.verified);
        assert_eq!(got.packages[1].name, "SOIC, 8");
        assert_eq!(got.skipped.len(), 3);
        assert_eq!(got.skipped[0].at, 4);
        assert_eq!(got.skipped[1].at, 5);
        assert_eq!(got.skipped[2].at, 6);
    }

    #[test]
    fn a_table_with_semicolons_is_read() {
        let got = from_package_table("package;height_mm\n0603;0.5\n", "x").unwrap();
        assert_eq!(got.packages.len(), 1);
        assert_eq!(got.packages[0].height_mm, Some(0.5));
    }

    #[test]
    fn a_table_needs_its_column_and_closed_quotes() {
        assert_eq!(
            from_package_table("name,height_mm\na,1\n", "x")
                .unwrap_err()
                .code,
            PkgCode::Parse
        );
        assert_eq!(
            from_package_table("", "x").unwrap_err().code,
            PkgCode::Parse
        );
        assert_eq!(
            from_package_table("package\n\"open\n", "x")
                .unwrap_err()
                .code,
            PkgCode::Parse
        );
    }

    #[test]
    fn the_names_of_ipc_are_read_and_the_notes_and_bad_names_are_left() {
        let text =
            "# chips\nRESC1608X55N\n\nSOIC127P600X175-8N\nQFP50P1000X1000X160-48N\nnot a name\n";
        let got = from_ipc_names(text, "names.txt").unwrap();
        assert_eq!(got.packages.len(), 3);
        assert_eq!(got.packages[0].body_long_mm, Some(1.6));
        assert_eq!(got.packages[0].height_mm, Some(0.55));
        assert_eq!(got.packages[1].pins, Some(8));
        assert_eq!(got.packages[1].span_mm, Some(6.0));
        assert_eq!(got.packages[2].body_short_mm, Some(10.0));
        assert_eq!(got.skipped.len(), 1);
        assert_eq!(got.skipped[0].at, 6);
    }

    #[test]
    fn what_was_read_goes_into_a_catalog_once() {
        let mut catalog = Catalog::seed();
        let first = from_ipc_names("RESC1608X55N\nSOIC127P600X175-8N\n", "n").unwrap();
        assert_eq!(first.into_catalog(&mut catalog).unwrap().added, 2);
        let again = from_ipc_names("RESC1608X55N\nSOIC127P600X175-8N\n", "n").unwrap();
        let r = again.into_catalog(&mut catalog).unwrap();
        assert_eq!((r.added, r.duplicates), (0, 2));
        catalog.validate().unwrap();
        assert_eq!(catalog.packages[0].id, "resc1608x55n");
    }

    #[test]
    fn too_large_a_file_is_refused() {
        let big = "a".repeat(MAX_BYTES + 1);
        assert_eq!(
            from_ipc_names(&big, "x").unwrap_err().code,
            PkgCode::TooLarge
        );
        assert_eq!(
            from_package_table(&big, "x").unwrap_err().code,
            PkgCode::TooLarge
        );
    }
}
