// =============================================================================
// EH3D-COMMON - crates/profiles/src/lib.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! # eh3d-profiles
//!
//! The catalog of manufacturer profiles of the suite: what a board house, an assembler, a machine or a
//! supplier can make, as limits that end in their unit (`min_track_width_nm`), yes and no rules, and the
//! tool table of a machine. The design, pick-and-place and stencil programs and the manufacturing-profile
//! program read the same profiles from it.
//!
//! The catalog that comes with the crate is **empty**: the figures of a manufacturer are the owner's to bring
//! in, with an importer, and they are **never verified** until a person says so. No figure is written here
//! from memory.
//!
//! * [`model`]: the record of a [`Profile`] as written in the JSON file (a field the schema does not know is
//!   refused, a minimum above its maximum is refused);
//! * [`catalog`]: the [`Catalog`], its checks, the lookups and the merge of an import;
//! * [`import`]: the importers of the profile of the manufacturing-profile program and of the capability file
//!   of a board house;
//! * [`i18n`]: the titles of the codes in the eight languages of the suite;
//! * [`error`]: the typed errors with the stable codes `EH3D-MFR-001` to `EH3D-MFR-008`.
//!
//! Nothing here opens a window, a file or the network.

#![forbid(unsafe_code)]

pub mod catalog;
pub mod error;
pub mod i18n;
pub mod import;
pub mod model;

pub use catalog::{Catalog, MergeReport};
pub use error::{ProfCode, ProfError};
pub use import::{from_capability_cfg, from_profile_json, Imported, Skipped};
pub use model::{Kind, Limit, Profile, ProfileTool, SCHEMA_VERSION};
