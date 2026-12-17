// =============================================================================
// EH3D-COMMON - crates/gui-kit/src/lib.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The scaffold of a window of the suite, without a screen in it.
//!
//! Six programs of the CAM chain (AUTOLEVEL, CAM-DEBUGGER, GERBERVIEWER, ISOCAM, STENCILCAM and the laser one) each carried the same three files. They are
//! here once, in plain numbers and plain text, so they are tested without a window and any program can use them, with egui or without it:
//!
//! * [`viewport`]: zoom and pan of a drawing (the part of the board in the middle of the picture and how much it is magnified).
//! * [`browse`]: the list of files of the window that opens a file, with its folders first and the files of the kinds the program reads.
//! * [`shot`]: the command line of the window (`--open`, `--lang`) and of its picture mode (`--shot FILE.png --size WxH --theme --wait --replace`), read and checked.
//!
//! The drawing itself stays in each program. The language of the window is [`eh3d_i18n::Lang`].

pub mod browse;
pub mod shot;
pub mod viewport;
