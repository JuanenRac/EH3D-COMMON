// =============================================================================
// @PROJECT@ - core/factory_button.hpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - the button that erases the settings and the users of a node: which pin it is and how long it must be held. No hardware.
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D). GPL-3.0-or-later.
//
// The button is a pin of the board that the person holds low for a while soon after power-up. Which pin is a setting of the build (CONFIG_EH3D_FACTORY_RESET_GPIO): the BOOT button
// (GPIO 0) on the ESP32-S3 boards, none (-1) on the ESP32-P4 board, whose BOOT button is a pin of the Ethernet bus; the owner picks the pin of the P4. A pin that the machine uses
// is never taken for the button (a line of the machine pulled low by the button would be a line moved by accident).
#pragma once
#include <cstddef>

namespace eh3d::factory_button {

constexpr int kNoPin = -1;
constexpr unsigned kPollMs = 100;       // how often the pin is read
constexpr unsigned kHoldMs = 8000;      // how long it must be held low
constexpr unsigned kWindowMs = 30000;   // the button counts only in the first seconds after power-up

// The pin the task reads: `configured` when it is a pin of the chip (0 to `last_gpio`) and none of the pins the machine uses; otherwise none (the button is not offered).
inline int usable_pin(int configured, int last_gpio, const int* machine_pins, std::size_t count) {
  if (configured < 0 || configured > last_gpio) return kNoPin;
  for (std::size_t i = 0; i < count; ++i) {
    if (machine_pins[i] == configured) return kNoPin;
  }
  return configured;
}

// Counts the time the pin has been held low, in readings `kPollMs` apart. Pure: the task of the firmware feeds it the level it read.
class HoldTimer {
 public:
  // One reading. True when the button has been held for `kHoldMs` without a break (once: it starts counting again afterwards); false while the window is over.
  bool feed(bool pressed) {
    if (elapsed_ >= kWindowMs) return false;
    elapsed_ += kPollMs;
    held_ = pressed ? held_ + kPollMs : 0;
    if (held_ >= kHoldMs) { held_ = 0; return true; }
    return false;
  }
  bool window_over() const { return elapsed_ >= kWindowMs; }

 private:
  unsigned elapsed_ = 0;
  unsigned held_ = 0;
};

}  // namespace eh3d::factory_button
