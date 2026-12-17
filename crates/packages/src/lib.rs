// =============================================================================
// EH3D-COMMON - crates/packages/src/lib.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! # eh3d-packages
//!
//! The catalog of component packages of the suite: the sizes of a body, the height, the pitch and span of the
//! leads and the tape that holds the part. The design program, the pick-and-place program and the stencil
//! program read the same packages from it instead of each keeping its own table.
//!
//! The catalog that comes with the crate is **empty**: the sizes are the owner's, and they come in with an
//! importer, never from a table written here.
//!
//! * [`model`]: the record of a [`Package`] as written in the JSON file (a field the schema does not know is
//!   refused, a size that is not given is absent, nothing is marked verified by an import);
//! * [`catalog`]: the [`Catalog`], its checks, the lookups and the merge of an import;
//! * [`ipc`]: the names of the footprints by the public convention of IPC-7351B, written and read back;
//! * [`import`]: the importers of the package table of the pick-and-place program and of a list of IPC names;
//! * [`i18n`]: the titles of the codes in the eight languages of the suite;
//! * [`error`]: the typed errors with the stable codes `EH3D-PKGS-001` to `EH3D-PKGS-008`.
//!
//! Nothing here opens a window, a file or the network.

#![forbid(unsafe_code)]

pub mod catalog;
pub mod error;
pub mod i18n;
pub mod import;
pub mod ipc;
pub mod model;

pub use catalog::{Catalog, MergeReport};
pub use error::{PkgCode, PkgError};
pub use import::{from_ipc_names, from_package_table, Imported, Skipped};
pub use model::{Package, SCHEMA_VERSION};
