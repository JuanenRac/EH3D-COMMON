// =============================================================================
// EH3D-COMMON - crates/tools/src/lib.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! # eh3d-tools
//!
//! The catalog of cutting tools of the suite: drills, end mills, V-bits, engravers, the beam of a laser
//! and nozzles. The milling, drilling, laser, pick-and-place and design programs read the same tools
//! from it instead of each keeping its own table.
//!
//! The catalog that comes with the crate is **empty**: the tools are the owner's, and they come in with an
//! importer, never from a table written here.
//!
//! * [`model`]: the record of a [`Tool`] as written in the JSON file (a field the schema does not know is
//!   refused, a figure that is not given is absent, nothing is marked verified by an import);
//! * [`catalog`]: the [`Catalog`], its checks, the lookups and the merge of an import;
//! * [`import`]: the importers of the JSON file and the table of the tool crib;
//! * [`i18n`]: the titles of the codes in the eight languages of the suite;
//! * [`error`]: the typed errors with the stable codes `EH3D-TOOLS-001` to `EH3D-TOOLS-008`.
//!
//! The wear of a tool (hours, metres, holes) is not here: it belongs to the shop that uses the tool.
//! Nothing here opens a window, a file or the network.

#![forbid(unsafe_code)]

pub mod catalog;
pub mod error;
pub mod i18n;
pub mod import;
pub mod model;

pub use catalog::{Catalog, MergeReport};
pub use error::{ToolsCode, ToolsError};
pub use import::{from_crib_json, from_csv, Imported, Skipped};
pub use model::{Kind, Tool, SCHEMA_VERSION};
