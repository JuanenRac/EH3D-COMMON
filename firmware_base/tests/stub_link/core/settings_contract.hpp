// =============================================================================
// EH3D-COMMON - firmware_base/tests/stub_link/core/settings_contract.hpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// A host stand-in for the one thing the link takes from the settings contract of a screen: the longest answer it reads.
#pragma once
#include <cstddef>

#include "../../../core/server_link.hpp"

namespace hmi {
inline std::size_t answer_limit(const Request&) { return 256u * 1024u; }
}  // namespace hmi
