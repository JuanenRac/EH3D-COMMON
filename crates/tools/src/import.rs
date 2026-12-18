// =============================================================================
// EH3D-COMMON - crates/tools/src/import.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The importers of the two formats of tools the programs of the suite already read and write:
//!
//! * [`from_crib_json`]: the JSON file of the tool crib (`schema_version` 1 and a list of `tools`);
//! * [`from_csv`]: the table of the tools (a header row and the columns `name`, `kind` and `diameter_mm`,
//!   with `flutes`, `length_mm`, `tip_angle_deg`, `shank_mm` and `material` when they are there).
//!
//! The wear of a tool (hours, metres, holes and their limits) belongs to the shop that uses it and is not
//! taken. A line that cannot be used does not stop the import: it is listed in [`Imported::skipped`] with
//! its reason. Whatever comes in is marked as not verified and its source says the file it came from.

use serde_json::Value;

use crate::catalog::{Catalog, MergeReport, MAX_BYTES, MAX_TOOLS};
use crate::error::{ToolsCode, ToolsError};
use crate::model::{Kind, Tool, SCHEMA_VERSION};

/// A record of an import that was left out.
#[derive(Debug, Clone, PartialEq)]
pub struct Skipped {
    /// The line of the table or the place in the list of tools (counted from 1).
    pub at: usize,
    /// The reason.
    pub error: ToolsError,
}

/// What an importer read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Imported {
    /// The tools that were read; their identifiers are given when they go in a catalog.
    pub tools: Vec<Tool>,
    /// The records that were left out.
    pub skipped: Vec<Skipped>,
}

impl Imported {
    /// Puts what was read in a catalog.
    pub fn into_catalog(self, catalog: &mut Catalog) -> Result<MergeReport, ToolsError> {
        catalog.merge(self.tools)
    }
}

fn skip(at: usize, code: ToolsCode, reason: impl Into<String>) -> Skipped {
    Skipped {
        at,
        error: ToolsError::new(code, format!("record {at}"), reason),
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

/// A figure the file leaves at zero is a figure it does not give.
fn given(v: f64) -> Option<f64> {
    (v != 0.0).then_some(v)
}

/// Reads the JSON file of the tool crib.
pub fn from_crib_json(text: &str, label: &str) -> Result<Imported, ToolsError> {
    if text.len() > MAX_BYTES {
        return Err(ToolsError::new(
            ToolsCode::TooLarge,
            "import",
            format!("the file has {} bytes, the most is {MAX_BYTES}", text.len()),
        ));
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let root: Value = serde_json::from_str(text)
        .map_err(|e| ToolsError::new(ToolsCode::Parse, "import", e.to_string()))?;
    let version = root.get("schema_version").and_then(Value::as_u64);
    if version != Some(u64::from(SCHEMA_VERSION)) {
        return Err(ToolsError::new(
            ToolsCode::SchemaVersion,
            "import",
            "the crib file has no schema_version 1",
        ));
    }
    let list = root
        .get("tools")
        .and_then(Value::as_array)
        .ok_or_else(|| ToolsError::new(ToolsCode::Parse, "import", "there is no list of tools"))?;
    if list.len() > MAX_TOOLS {
        return Err(ToolsError::new(
            ToolsCode::TooLarge,
            "import",
            format!("{} tools, the most is {MAX_TOOLS}", list.len()),
        ));
    }
    let source = source_of(label);
    let mut out = Imported::default();
    for (n, item) in list.iter().enumerate() {
        let at = n + 1;
        match tool_of_json(item, &source) {
            Ok(tool) => out.tools.push(tool),
            Err(e) => out.skipped.push(Skipped {
                at,
                error: ToolsError::new(e.code, format!("record {at}"), e.reason),
            }),
        }
    }
    Ok(out)
}

fn tool_of_json(item: &Value, source: &str) -> Result<Tool, ToolsError> {
    let bad = |reason: &str| ToolsError::new(ToolsCode::Import, "", reason);
    let obj = item
        .as_object()
        .ok_or_else(|| bad("the record is not an object"))?;
    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| bad("the record has no name"))?;
    let kind_word = obj
        .get("kind")
        .and_then(Value::as_str)
        .ok_or_else(|| bad("the record has no kind"))?;
    let kind = Kind::parse(kind_word).ok_or_else(|| bad("the kind is not a kind of tool"))?;
    let number = |key: &str| obj.get(key).and_then(Value::as_f64);
    let diameter = number("diameter_mm").ok_or_else(|| bad("the record has no diameter_mm"))?;
    let mut tool = Tool::new("import", name, kind, diameter, source);
    tool.flutes = obj
        .get("flutes")
        .and_then(Value::as_u64)
        .map(|f| u32::try_from(f).unwrap_or(u32::MAX));
    tool.length_mm = number("length_mm").and_then(given);
    tool.tip_angle_deg = number("tip_angle_deg").and_then(given);
    tool.shank_mm = number("shank_mm").and_then(given);
    tool.material = obj
        .get("material")
        .and_then(Value::as_str)
        .filter(|m| !m.trim().is_empty())
        .map(|m| m.trim().to_string());
    tool.validate()?;
    Ok(tool)
}

/// The records of a table: commas, double quotes around a text that has a comma, a quote or a line break, `""` for a quote.
fn parse_records(text: &str) -> Result<Vec<(usize, Vec<String>)>, ToolsError> {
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
            ',' => row.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                if !(row.len() == 1 && row[0].is_empty()) {
                    rows.push((start, std::mem::take(&mut row)));
                } else {
                    row.clear();
                }
                line += 1;
                start = line;
            }
            _ => field.push(c),
        }
        if rows.len() > MAX_TOOLS + 1 {
            return Err(ToolsError::new(
                ToolsCode::TooLarge,
                "import",
                format!("more than {MAX_TOOLS} rows"),
            ));
        }
    }
    if in_quotes {
        return Err(ToolsError::new(
            ToolsCode::Parse,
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

/// Reads the table of the tools.
pub fn from_csv(text: &str, label: &str) -> Result<Imported, ToolsError> {
    if text.len() > MAX_BYTES {
        return Err(ToolsError::new(
            ToolsCode::TooLarge,
            "import",
            format!("the file has {} bytes, the most is {MAX_BYTES}", text.len()),
        ));
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let rows = parse_records(text)?;
    let Some((_, header)) = rows.first() else {
        return Err(ToolsError::new(
            ToolsCode::Parse,
            "import",
            "the table is empty",
        ));
    };
    let header: Vec<String> = header
        .iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .collect();
    let col = |name: &str| header.iter().position(|h| h == name);
    let (Some(c_name), Some(c_kind), Some(c_dia)) = (col("name"), col("kind"), col("diameter_mm"))
    else {
        return Err(ToolsError::new(
            ToolsCode::Parse,
            "import",
            "the header needs the columns name, kind and diameter_mm",
        ));
    };
    let (c_flutes, c_len, c_angle, c_shank, c_mat) = (
        col("flutes"),
        col("length_mm"),
        col("tip_angle_deg"),
        col("shank_mm"),
        col("material"),
    );
    let source = source_of(label);
    let mut out = Imported::default();
    for (line, row) in rows.iter().skip(1) {
        let cell = |c: Option<usize>| {
            c.and_then(|c| row.get(c))
                .map(|s| unformula(s.trim()))
                .unwrap_or("")
        };
        let kind_word = cell(Some(c_kind));
        let Some(kind) = Kind::parse(kind_word) else {
            let (code, why) = if kind_word.eq_ignore_ascii_case("sheet") {
                (
                    ToolsCode::Import,
                    "a sheet of stencil material is not a tool",
                )
            } else {
                (ToolsCode::Import, "the kind is not a kind of tool")
            };
            out.skipped.push(skip(*line, code, why));
            continue;
        };
        let number = |c: Option<usize>| -> Result<Option<f64>, ()> {
            let t = cell(c);
            if t.is_empty() {
                Ok(None)
            } else {
                t.parse::<f64>().map(Some).map_err(|_| ())
            }
        };
        let parsed = (|| -> Result<Tool, ToolsError> {
            let bad = |reason: &str| ToolsError::new(ToolsCode::Import, "", reason);
            let diameter = number(Some(c_dia))
                .map_err(|()| bad("diameter_mm is not a number"))?
                .ok_or_else(|| bad("diameter_mm is empty"))?;
            let mut tool = Tool::new("import", cell(Some(c_name)), kind, diameter, &source);
            let flutes = cell(c_flutes);
            if !flutes.is_empty() {
                tool.flutes = Some(
                    flutes
                        .parse::<u32>()
                        .map_err(|_| bad("flutes is not a whole number"))?,
                );
            }
            tool.length_mm = number(c_len)
                .map_err(|()| bad("length_mm is not a number"))?
                .and_then(given);
            tool.tip_angle_deg = number(c_angle)
                .map_err(|()| bad("tip_angle_deg is not a number"))?
                .and_then(given);
            tool.shank_mm = number(c_shank)
                .map_err(|()| bad("shank_mm is not a number"))?
                .and_then(given);
            let material = cell(c_mat);
            if !material.is_empty() {
                tool.material = Some(material.to_string());
            }
            tool.validate()?;
            Ok(tool)
        })();
        match parsed {
            Ok(tool) => out.tools.push(tool),
            Err(e) => out.skipped.push(skip(*line, e.code, e.reason)),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CRIB: &str = r#"{
      "schema_version": 1, "next_id": 3,
      "tools": [
        {"id":1,"name":"Drill 0.8 mm","kind":"drill","diameter_mm":0.8,"flutes":2,"length_mm":12,"tip_angle_deg":null,"shank_mm":3.175,"material":"carbide","hours":2.1,"meters":0,"holes":520,"max_hours":10,"max_holes":2000},
        {"id":2,"name":"V 30","kind":"v-bit","diameter_mm":0.2,"flutes":2,"length_mm":0,"tip_angle_deg":30,"shank_mm":3.175,"material":"carbide","hours":0,"meters":0,"holes":0,"max_hours":0,"max_holes":0},
        {"id":3,"name":"Broken","kind":"v-bit","diameter_mm":0.2},
        {"id":4,"name":"Odd","kind":"saw","diameter_mm":1},
        7
      ]}"#;

    #[test]
    fn the_crib_file_is_read_and_the_wear_is_left() {
        let got = from_crib_json(CRIB, "crib.json").unwrap();
        assert_eq!(got.tools.len(), 2);
        assert_eq!(got.skipped.len(), 3);
        let t = &got.tools[0];
        assert_eq!(t.name, "Drill 0.8 mm");
        assert_eq!(t.length_mm, Some(12.0));
        assert_eq!(t.tip_angle_deg, None);
        assert_eq!(t.source, "imported from crib.json");
        assert!(!t.verified);
        assert_eq!(got.tools[1].length_mm, None);
        assert_eq!(got.skipped[0].at, 3);
        assert_eq!(got.skipped[0].error.code, ToolsCode::Inconsistent);
        assert_eq!(got.skipped[1].error.code, ToolsCode::Import);
        assert_eq!(got.skipped[2].at, 5);
    }

    #[test]
    fn a_crib_file_of_another_version_or_not_json_is_refused() {
        assert_eq!(
            from_crib_json(r#"{"schema_version":2,"tools":[]}"#, "x")
                .unwrap_err()
                .code,
            ToolsCode::SchemaVersion
        );
        assert_eq!(
            from_crib_json("not json", "x").unwrap_err().code,
            ToolsCode::Parse
        );
        assert_eq!(
            from_crib_json(r#"{"schema_version":1}"#, "x")
                .unwrap_err()
                .code,
            ToolsCode::Parse
        );
    }

    const TABLE: &str = "id,name,kind,diameter_mm,flutes,length_mm,tip_angle_deg,shank_mm,material,hours,meters,holes,max_hours,max_holes\r\n\
1,\"Drill, 0.8\",drill,0.8,2,12,,3.175,carbide,2.1,0,520,10,2000\r\n\
2,'=cmd,v-bit,0.2,2,0,30,3.175,carbide,0,0,0,0,0\r\n\
3,Sheet,sheet,,,,,,,,,,,\r\n\
4,Bad,drill,abc,,,,,,,,,,\r\n\
\r\n\
5,\"two\nlines\",end-mill,3,2,15,,3,,0,0,0,0,0\r\n";

    #[test]
    fn the_table_is_read_with_quotes_formulas_and_skipped_rows() {
        let got = from_csv(TABLE, "tools.csv").unwrap();
        assert_eq!(got.tools.len(), 2);
        assert_eq!(got.tools[0].name, "Drill, 0.8");
        assert_eq!(got.tools[1].name, "=cmd");
        assert_eq!(got.tools[1].tip_angle_deg, Some(30.0));
        // the sheet, the diameter that is not a number, and the name with a line break (counted at the line where its row starts)
        let lines: Vec<usize> = got.skipped.iter().map(|s| s.at).collect();
        assert_eq!(lines, vec![4, 5, 7]);
        assert_eq!(got.skipped[2].error.code, ToolsCode::Text);
    }

    #[test]
    fn a_table_needs_its_columns_and_closed_quotes() {
        assert_eq!(
            from_csv("a,b\n1,2\n", "x").unwrap_err().code,
            ToolsCode::Parse
        );
        assert_eq!(from_csv("", "x").unwrap_err().code, ToolsCode::Parse);
        assert_eq!(
            from_csv("name,kind,diameter_mm\n\"open,drill,1\n", "x")
                .unwrap_err()
                .code,
            ToolsCode::Parse
        );
    }

    #[test]
    fn what_was_read_goes_into_a_catalog_once() {
        let mut catalog = Catalog::seed();
        let first = from_csv(TABLE, "tools.csv")
            .unwrap()
            .into_catalog(&mut catalog)
            .unwrap();
        assert_eq!(first.added, 2);
        let second = from_csv(TABLE, "tools.csv")
            .unwrap()
            .into_catalog(&mut catalog)
            .unwrap();
        assert_eq!((second.added, second.duplicates), (0, 2));
        catalog.validate().unwrap();
    }

    #[test]
    fn a_label_cannot_write_lines_of_its_own() {
        let got = from_csv("name,kind,diameter_mm\na,drill,1\n", "x\nforged: yes").unwrap();
        assert_eq!(got.tools[0].source, "imported from xforged: yes");
    }

    #[test]
    fn too_many_rows_are_refused() {
        let mut text = String::from("name,kind,diameter_mm\n");
        for _ in 0..(MAX_TOOLS + 2) {
            text.push_str("a,drill,1\n");
        }
        assert_eq!(from_csv(&text, "x").unwrap_err().code, ToolsCode::TooLarge);
    }
}
