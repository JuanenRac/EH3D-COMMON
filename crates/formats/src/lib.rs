// =============================================================================
// EH3D-COMMON - crates/formats/src/lib.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The files that the Bungard CCD programs read and write: the Excellon drill file ([`ncd`]), the HP-GL routing file ([`hpgl`]), the tool
//! tables of the drilling and of the routing program ([`drill_tools`], [`route_tools`]), the machine configuration ([`config`]) and the
//! outline of a Gerber board ([`gerber`], turned into a routing path). They
//! are read as the machines' own programs read them and written back keeping their layout (the lines that are not understood stay as
//! they were), so that a file edited here still opens in the original program.

pub mod config;
pub mod drill_tools;
pub mod dxf;
pub mod error;
pub mod gerber;
pub mod hpgl;
pub mod limits;
pub mod ncd;
pub mod route_tools;
pub mod selection;
