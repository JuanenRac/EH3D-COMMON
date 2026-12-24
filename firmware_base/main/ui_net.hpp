// =============================================================================
// @PROJECT@ - main/ui_net.hpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - main/ui_net.hpp: the network of the settings page: what the Wi-Fi is doing and the window to give its name and password.
#pragma once

#include "lvgl.h"

#include "../core/lang.hpp"

namespace ui_net {

/// Adds the network lines to `parent` (with the LVGL lock taken). Call it again each time the screens are built.
void add(lv_obj_t* parent, hmi::Lang lang);

}  // namespace ui_net
