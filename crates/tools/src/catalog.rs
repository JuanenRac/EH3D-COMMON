// =============================================================================
// EH3D-COMMON - crates/tools/src/catalog.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The [`Catalog`]: the tools the owner keeps, read from and written to one JSON file. The catalog
//! that comes with the crate is empty: the tools are the owner's, and they come in by an importer.

use serde::{Deserialize, Serialize};

use crate::error::{ToolsCode, ToolsError};
use crate::model::{Kind, Tool, SCHEMA_VERSION};

/// The largest file read, in bytes.
pub const MAX_BYTES: usize = 4 * 1024 * 1024;
/// The most tools a catalog holds.
pub const MAX_TOOLS: usize = 10_000;

const SEED: &str = include_str!("../data/tools.json");

/// What a merge did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MergeReport {
    /// Tools that were new and went in.
    pub added: usize,
    /// Tools that were already there (same kind, diameter, name, flutes and angle) and were left out.
    pub duplicates: usize,
}

/// The tools of the owner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    /// The version of the schema.
    pub schema_version: u32,
    /// The tools, in the order they came in.
    pub tools: Vec<Tool>,
}

fn microns(mm: f64) -> i64 {
    (mm * 1000.0).round() as i64
}

fn same_tool(a: &Tool, b: &Tool) -> bool {
    a.kind == b.kind
        && microns(a.diameter_mm) == microns(b.diameter_mm)
        && a.name.eq_ignore_ascii_case(&b.name)
        && a.flutes == b.flutes
        && a.tip_angle_deg.map(microns) == b.tip_angle_deg.map(microns)
}

impl Catalog {
    /// A catalog with no tool.
    pub fn empty() -> Catalog {
        Catalog {
            schema_version: SCHEMA_VERSION,
            tools: Vec::new(),
        }
    }

    /// The catalog that comes with the crate: no tool at all (the data is the owner's).
    pub fn seed() -> Catalog {
        Catalog::parse(SEED).unwrap_or_else(|_| Catalog::empty())
    }

    /// Reads and checks a catalog.
    pub fn parse(text: &str) -> Result<Catalog, ToolsError> {
        if text.len() > MAX_BYTES {
            return Err(ToolsError::new(
                ToolsCode::TooLarge,
                "catalog",
                format!("the file has {} bytes, the most is {MAX_BYTES}", text.len()),
            ));
        }
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let catalog: Catalog = serde_json::from_str(text)
            .map_err(|e| ToolsError::new(ToolsCode::Parse, "catalog", e.to_string()))?;
        catalog.validate()?;
        Ok(catalog)
    }

    /// The catalog as JSON, ready to keep.
    pub fn to_json(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).unwrap_or_default();
        text.push('\n');
        text
    }

    /// The rules of the data: the version, the number of tools, unique identifiers and every tool valid.
    pub fn validate(&self) -> Result<(), ToolsError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(ToolsError::new(
                ToolsCode::SchemaVersion,
                "catalog",
                format!(
                    "schema version {} is not the {SCHEMA_VERSION} this crate reads",
                    self.schema_version
                ),
            ));
        }
        if self.tools.len() > MAX_TOOLS {
            return Err(ToolsError::new(
                ToolsCode::TooLarge,
                "catalog",
                format!("{} tools, the most is {MAX_TOOLS}", self.tools.len()),
            ));
        }
        let mut seen = std::collections::HashSet::new();
        for tool in &self.tools {
            tool.validate()?;
            if !seen.insert(tool.id.as_str()) {
                return Err(ToolsError::new(
                    ToolsCode::DuplicateId,
                    tool.id.as_str(),
                    "two tools have this identifier",
                ));
            }
        }
        Ok(())
    }

    /// The tool with an identifier.
    pub fn get(&self, id: &str) -> Option<&Tool> {
        self.tools.iter().find(|t| t.id == id)
    }

    /// The tools of a kind, in the order of the catalog.
    pub fn of_kind(&self, kind: Kind) -> Vec<&Tool> {
        self.tools.iter().filter(|t| t.kind == kind).collect()
    }

    /// The tool of a kind whose diameter is nearest to `diameter_mm` and within `tolerance_mm`.
    pub fn nearest(&self, kind: Kind, diameter_mm: f64, tolerance_mm: f64) -> Option<&Tool> {
        self.tools
            .iter()
            .filter(|t| t.kind == kind)
            .map(|t| (t, (t.diameter_mm - diameter_mm).abs()))
            .filter(|(_, d)| d.is_finite() && *d <= tolerance_mm)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(t, _)| t)
    }

    /// An identifier for a tool that is free in this catalog: the kind and the diameter in microns, then `-2`, `-3`...
    pub fn free_id(&self, kind: Kind, diameter_mm: f64) -> String {
        let base = format!("{}-{}", kind.key(), microns(diameter_mm));
        let mut id = base.clone();
        let mut n = 2;
        while self.get(&id).is_some() {
            id = format!("{base}-{n}");
            n += 1;
        }
        id
    }

    /// Puts the tools of an import in the catalog: the ones already there are left out, the others get a free identifier.
    pub fn merge(&mut self, tools: Vec<Tool>) -> Result<MergeReport, ToolsError> {
        // all or nothing: a tool that is refused half way does not leave the ones before it in the catalog
        let before = self.tools.len();
        let done = self.merge_each(tools);
        if done.is_err() {
            self.tools.truncate(before);
        }
        done
    }

    fn merge_each(&mut self, tools: Vec<Tool>) -> Result<MergeReport, ToolsError> {
        let mut report = MergeReport {
            added: 0,
            duplicates: 0,
        };
        for mut tool in tools {
            if self.tools.iter().any(|t| same_tool(t, &tool)) {
                report.duplicates += 1;
                continue;
            }
            if self.tools.len() >= MAX_TOOLS {
                return Err(ToolsError::new(
                    ToolsCode::TooLarge,
                    "catalog",
                    format!("the catalog is full: the most is {MAX_TOOLS} tools"),
                ));
            }
            tool.id = self.free_id(tool.kind, tool.diameter_mm);
            tool.validate()?;
            self.tools.push(tool);
            report.added += 1;
        }
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str, d: f64) -> Tool {
        Tool::new("import", name, Kind::Drill, d, "test")
    }

    #[test]
    fn an_import_that_fails_half_way_adds_nothing() {
        let mut c = Catalog::empty();
        assert!(c
            .merge(vec![tool("good", 0.8), tool("bad", f64::NAN)])
            .is_err());
        assert!(c.tools.is_empty());
    }

    #[test]
    fn the_seed_is_empty() {
        let seed = Catalog::seed();
        assert!(seed.tools.is_empty());
        assert_eq!(seed.schema_version, SCHEMA_VERSION);
        assert_eq!(Catalog::parse(SEED).unwrap(), seed);
    }

    #[test]
    fn a_merge_gives_identifiers_and_leaves_out_repeats() {
        let mut c = Catalog::empty();
        let r = c
            .merge(vec![tool("A", 0.8), tool("a", 0.8), tool("B", 0.8)])
            .unwrap();
        assert_eq!(
            r,
            MergeReport {
                added: 2,
                duplicates: 1
            }
        );
        assert_eq!(c.tools[0].id, "drill-800");
        assert_eq!(c.tools[1].id, "drill-800-2");
        let r = c.merge(vec![tool("A", 0.8)]).unwrap();
        assert_eq!(r.duplicates, 1);
    }

    #[test]
    fn the_catalog_round_trips_through_json() {
        let mut c = Catalog::empty();
        c.merge(vec![tool("A", 1.0)]).unwrap();
        let again = Catalog::parse(&c.to_json()).unwrap();
        assert_eq!(again, c);
    }

    #[test]
    fn refusals() {
        assert_eq!(Catalog::parse("{").unwrap_err().code, ToolsCode::Parse);
        assert_eq!(
            Catalog::parse(r#"{"schema_version":2,"tools":[]}"#)
                .unwrap_err()
                .code,
            ToolsCode::SchemaVersion
        );
        assert_eq!(
            Catalog::parse(r#"{"schema_version":1,"tools":[],"x":1}"#)
                .unwrap_err()
                .code,
            ToolsCode::Parse
        );
        let big = " ".repeat(MAX_BYTES + 1);
        assert_eq!(Catalog::parse(&big).unwrap_err().code, ToolsCode::TooLarge);
        let dup = r#"{"schema_version":1,"tools":[
            {"id":"a","name":"x","kind":"drill","diameter_mm":1.0,"source":"s"},
            {"id":"a","name":"y","kind":"drill","diameter_mm":2.0,"source":"s"}]}"#;
        assert_eq!(
            Catalog::parse(dup).unwrap_err().code,
            ToolsCode::DuplicateId
        );
    }

    #[test]
    fn a_bom_in_front_is_accepted() {
        let text = format!("\u{feff}{SEED}");
        assert!(Catalog::parse(&text).is_ok());
    }

    #[test]
    fn the_nearest_tool_is_found_within_the_tolerance() {
        let mut c = Catalog::empty();
        c.merge(vec![tool("A", 0.8), tool("B", 1.0)]).unwrap();
        assert_eq!(c.nearest(Kind::Drill, 0.95, 0.1).unwrap().name, "B");
        assert!(c.nearest(Kind::Drill, 0.95, 0.01).is_none());
        assert!(c.nearest(Kind::Laser, 0.95, 1.0).is_none());
        assert_eq!(c.of_kind(Kind::Drill).len(), 2);
    }
}
