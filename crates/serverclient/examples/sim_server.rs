// =============================================================================
// EH3D-COMMON - crates/serverclient/examples/sim_server.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The client against the server simulated in memory: a login, a read, an order and a refusal. Nothing goes to the network.
//!
//! `cargo run -p eh3d-serverclient --example sim_server`

use eh3d_serverclient::sim::SimServer;
use eh3d_serverclient::{Client, ClientError, Settings};

pub fn main() -> Result<(), Box<dyn std::error::Error>> {
    let sim = SimServer::new();
    let mut settings = Settings::default();
    settings.set("server_address", "127.0.0.1:18200")?;
    let mut client = Client::new(settings, Box::new(sim.clone()));
    client.login("viewer", "viewer-password", "example")?;

    let read = client.get("/api/v1/echo")?;
    println!("read: {}", read.status);

    let order = client.post("/api/v1/echo", Some("{\"action\":\"start\"}"))?;
    println!("order: {}", order.status);

    // an account that may not: the refusal comes back as an error with the code of the server
    match client.get("/api/v1/admin/only") {
        Err(ClientError::Server { status, code, .. }) => {
            println!("refused: {status} {}", code.unwrap_or_default());
        }
        other => return Err(format!("a refusal was expected: {other:?}").into()),
    }

    client.logout()?;
    Ok(())
}
