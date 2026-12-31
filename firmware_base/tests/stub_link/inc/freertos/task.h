// =============================================================================
// EH3D-COMMON - firmware_base/tests/stub_link/inc/freertos/task.h
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// A host stand-in for the tasks of FreeRTOS: a wait takes no time.
#pragma once
inline void vTaskDelay(unsigned) {}
