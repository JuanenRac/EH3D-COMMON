// =============================================================================
// @PROJECT@ - net/include/eh3d_radio.hpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - net/include/eh3d_radio.hpp: the Wi-Fi radio as the screen uses it. Two components give it, both named eh3d_radio: net/off (the default image: no radio, no pin is
// driven) and net/hosted (the ESP32-C6 of the module over SDIO, only in the board profile p4). The project CMakeLists.txt takes one of the two. Never run on a module.
#pragma once

#include <string>

namespace radio {

enum class State { Off, Joining, Joined, Failed };

/// Whether this image carries the driver of a radio.
bool available();
/// Starts the driver (once); false when the radio does not answer.
bool begin();
/// Joins a network (leaving the one before); false when the request is not taken.
bool join(const std::string& name, const std::string& password);
/// Leaves the network.
void leave();
State state();
/// The IPv4 address while joined, else empty.
std::string address();

}  // namespace radio
