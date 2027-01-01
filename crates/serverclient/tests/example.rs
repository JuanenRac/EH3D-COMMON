// =============================================================================
// EH3D-COMMON - crates/serverclient/tests/example.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The example of the client runs to its end, so that it stays true.

#[path = "../examples/sim_server.rs"]
mod sim_server;

#[test]
fn the_example_runs_to_its_end() {
    sim_server::main().unwrap();
}
