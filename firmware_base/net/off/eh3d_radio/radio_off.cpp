// =============================================================================
// @PROJECT@ - net/off/eh3d_radio/radio_off.cpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - the default image has no radio: nothing is started and no pin of the module is driven.
#include "eh3d_radio.hpp"

namespace radio {

bool available() { return false; }
bool begin() { return false; }
bool join(const std::string&, const std::string&) { return false; }
void leave() {}
State state() { return State::Off; }
std::string address() { return ""; }

}  // namespace radio
