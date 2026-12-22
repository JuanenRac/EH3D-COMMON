// =============================================================================
// @PROJECT@ - tests/test_factory_button.cpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - host tests of the button that erases the settings (which pin, how long it is held) and of the board mark of the ESP32-P4. No hardware.
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D). GPL-3.0-or-later.
// Built twice (tests/CMakeLists.txt): with and without EH3D_BOARD_P4_ETH, which only changes the board mark.
#include <cstdio>
#include <cstring>

#include "../core/board_mark.hpp"
#include "../core/factory_button.hpp"

static int failures = 0;
static int checks = 0;
#define CHECK(condition)                                                              \
  do {                                                                                \
    ++checks;                                                                         \
    if (!(condition)) {                                                               \
      ++failures;                                                                     \
      std::printf("FAIL %s:%d  %s\n", __FILE__, __LINE__, #condition);                \
    }                                                                                 \
  } while (0)

using namespace eh3d::factory_button;

static void test_pin() {
  const int machine[] = {17, 18, 15};
  CHECK(usable_pin(0, 54, machine, 3) == 0);                  // the BOOT button of the ESP32-S3 boards
  CHECK(usable_pin(kNoPin, 54, machine, 3) == kNoPin);        // none: the ESP32-P4 board until the owner picks a pin
  CHECK(usable_pin(-5, 54, machine, 3) == kNoPin);
  CHECK(usable_pin(55, 54, machine, 3) == kNoPin);            // not a pin of the chip
  CHECK(usable_pin(54, 54, machine, 3) == 54);
  CHECK(usable_pin(17, 54, machine, 3) == kNoPin);            // a line of the machine is never the button
  CHECK(usable_pin(0, 54, nullptr, 0) == 0);
}

static void test_hold() {
  HoldTimer timer;
  // held 7.9 s: nothing; one reading more: erase
  for (unsigned t = 0; t < kHoldMs - kPollMs; t += kPollMs) CHECK(!timer.feed(true));
  CHECK(timer.feed(true));
  CHECK(!timer.feed(true));                                   // starts counting again after the erase

  HoldTimer broken;
  for (unsigned t = 0; t < kHoldMs - kPollMs; t += kPollMs) CHECK(!broken.feed(true));
  CHECK(!broken.feed(false));                                 // a break starts the count again
  for (unsigned t = 0; t < kHoldMs - kPollMs; t += kPollMs) CHECK(!broken.feed(true));
  CHECK(broken.feed(true));

  HoldTimer never;
  for (unsigned t = 0; t < kWindowMs; t += kPollMs) CHECK(!never.feed(false));
  CHECK(never.window_over());
  CHECK(!never.feed(true));                                   // after the window a hold does nothing

  HoldTimer late;
  for (unsigned t = 0; t < kWindowMs - kHoldMs + kPollMs; t += kPollMs) CHECK(!late.feed(false));
  bool erased = false;
  for (unsigned t = 0; t < kHoldMs; t += kPollMs) erased = late.feed(true) || erased;
  CHECK(!erased);                                             // the hold must end inside the window
}

static void test_mark() {
#if defined(EH3D_BOARD_P4_ETH)
  CHECK(std::strcmp(EH3D_BOARD_MARK_TEXT, "EH3D-BOARD-MARK:p4-eth") == 0);
#else
  CHECK(std::strncmp(EH3D_BOARD_MARK_TEXT, "EH3D-BOARD-MARK:s3-", 19) == 0);
#endif
}

int main() {
  test_pin();
  test_hold();
  test_mark();
  std::printf("%d checks, %d failures\n", checks, failures);
  return failures == 0 ? 0 : 1;
}
