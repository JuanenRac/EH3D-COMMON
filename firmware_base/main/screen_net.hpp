// =============================================================================
// @PROJECT@ - main/screen_net.hpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - main/screen_net.hpp: the network of the screen on the module: the stack, the stored Wi-Fi network, the task that joins it and the `wifi` command of the serial console.
#pragma once

#include <string>

#include "../core/screen_net.hpp"

namespace screen_net {

/// Starts the network stack (also with no interface: a request then fails as "no answer") and, in an image with a radio, the join task and the console. Call once, after NVS.
void start();
/// Keeps a network and joins it. The password is never logged or given back.
hmi::net::Credentials save(const std::string& name, const std::string& password);
/// Forgets the stored network and leaves it.
void forget();
/// What the network is doing, with the stored name and the address.
hmi::net::Status status(std::string& name, std::string& address);

}  // namespace screen_net
