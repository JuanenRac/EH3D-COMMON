// =============================================================================
// @PROJECT@ - main/node_guard.cpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - the node's own watchdog over its health: reads the real values, tells, and restarts once when the rules in core/node_guard.hpp say so. Nothing here has run on a board.
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D). GPL-3.0-or-later.
#include "node_guard.hpp"

#include <atomic>
#include <cstdlib>
#include <mutex>
#include <new>
#include <string>
#include <utility>
#include <vector>
extern "C" {
#include "esp_attr.h"
#include "esp_heap_caps.h"
#include "esp_log.h"
#include "esp_system.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
}
#include "core/board_mark.hpp"
#include "core/board.hpp"
#include "esp_partition.h"
#if __has_include("esp_core_dump.h") && defined(CONFIG_ESP_COREDUMP_ENABLE_TO_FLASH)
#include "esp_core_dump.h"
#define EH3D_HAS_COREDUMP 1
#endif
#include "psram_mem.hpp"
#include "web_server.hpp"

namespace eh3d::nodeguard {
namespace {
constexpr char kTag[] = "eh3d-guard";
constexpr unsigned kLookEveryMs = 2000;
constexpr unsigned kRestartDelayMs = 5000;

std::mutex g_lock;
std::vector<std::string> g_expected;

// Memory that a software reset (esp_restart, a crash) leaves as it was; a power-on leaves garbage there, which the check numbers tell apart.
RTC_NOINIT_ATTR Ledger g_rtc_ledger;
RTC_NOINIT_ATTR std::uint32_t g_rtc_check;
RTC_NOINIT_ATTR OomRecord g_rtc_oom;
RTC_NOINIT_ATTR std::uint32_t g_rtc_deliberate;   // kDeliberateMark when the last restart was asked for on purpose
Ledger g_ledger;
BootInfo g_boot;
OomRecord g_previous_oom;   // what the last boot left (invalid when there was none)
std::once_flag g_boot_once;

std::atomic<bool> g_gate_closed{false};
std::atomic<bool> g_writing_firmware{false};
std::atomic<std::uint32_t> g_subsystems_up{0};

// The mark of the board this image is for: it must be IN the image, where the node that is asked to install it reads it (image_board_ok), and an image without it is refused: a mark that got lost
// would make an image that no node installs. `used` alone does not keep it, because the linker drops a section that nothing references. So start(), which every node runs, reads it through a pointer
// that is volatile: the compiler has to load it, the pointer stays in the image and it keeps the text.
constexpr char kBoardMark[] = EH3D_BOARD_MARK_TEXT;
const char* volatile g_board_mark = kBoardMark;

// The mark and the board of this build must name the same board: a node would refuse every image built for it.
constexpr bool same_text(const char* a, const char* b) { return *a == *b && (*a == '\0' || same_text(a + 1, b + 1)); }
static_assert(same_text(kBoardMark + boardmark::kPrefixLength, board::kId), "the board mark of this build names another board than core/board*.hpp");

// The heartbeats: the count of each task that calls beat(), kept apart from the guard's lock of expected tasks so that a beat never waits for it.
std::mutex g_beat_lock;
std::vector<std::pair<std::string, std::uint32_t>> g_beats;

std::uint64_t now_ms() { return static_cast<std::uint64_t>(esp_timer_get_time()) / 1000ULL; }
std::uint32_t uptime_s() { return static_cast<std::uint32_t>(static_cast<std::uint64_t>(esp_timer_get_time()) / 1000000ULL); }

void save_ledger() {
  g_rtc_ledger = g_ledger;
  g_rtc_check = ledger_check(g_ledger);
}

void load_ledger() {
  const esp_reset_reason_t reason = esp_reset_reason();
  const bool kept = reason == ESP_RST_SW || reason == ESP_RST_PANIC || reason == ESP_RST_INT_WDT || reason == ESP_RST_TASK_WDT || reason == ESP_RST_WDT;
  g_ledger = ledger_at_boot(g_rtc_ledger, g_rtc_check, kept, g_boot);
  save_ledger();   // the "pending" mark is read once
  if (kept && oom_valid(g_rtc_oom)) g_previous_oom = g_rtc_oom;
  g_rtc_oom = OomRecord{};   // read once
  g_boot.deliberate = deliberate_boot(g_rtc_deliberate, kept, g_boot.by_guard);
  g_rtc_deliberate = 0;   // read once
  if (g_boot.deliberate) ESP_LOGW(kTag, "this start follows a restart that was asked for on purpose (the panel), not one of the guard's: it does not count against the guard's limit");
  if (g_boot.by_guard) ESP_LOGW(kTag, "this start follows a restart the node asked for itself (%u in the last hour of running time)", g_boot.restarts_in_hour);
  // The line below says why the last run ended.
  if (oom_valid(g_previous_oom)) ESP_LOGE(kTag, "%s", oom_text(g_previous_oom).c_str());
}

// A failed `new`: nothing here allocates (no string, no log with a buffer from the heap, no lock). The incident is written where the next boot reads it, the ledger counts the restart, and the
// node restarts at once. When it must not (an image is being written, a second one within a minute, the limit of restarts is used up) it aborts, as it would without this handler: a loop of them
// stays visible.
void out_of_memory() {
  static std::atomic<bool> inside{false};
  if (inside.exchange(true)) std::abort();
  const std::uint32_t up = uptime_s();
  const std::uint32_t free_bytes = static_cast<std::uint32_t>(heap_caps_get_free_size(MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT));
  const std::uint32_t largest = static_cast<std::uint32_t>(heap_caps_get_largest_free_block(MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT));
  const std::uint32_t clock = g_ledger.clock(up);
  if (oom_decide(g_previous_oom, clock, g_writing_firmware.load()) == OomAction::kAbort || !g_ledger.may_restart(up)) std::abort();
  g_rtc_oom = make_oom(free_bytes, largest, up, clock);
  g_ledger.note_restart(up);
  save_ledger();
  esp_restart();
}

std::vector<std::string> missing_tasks() {
  std::vector<std::string> expected;
  { std::lock_guard<std::mutex> guard(g_lock); expected = g_expected; }
  std::vector<std::string> missing;
  for (const std::string& name : expected) if (xTaskGetHandle(name.substr(0, configMAX_TASK_NAME_LEN - 1).c_str()) == nullptr) missing.push_back(name);
  return missing;
}

std::vector<std::pair<std::string, std::uint32_t>> beat_counts() {
  std::lock_guard<std::mutex> guard(g_beat_lock);
  return g_beats;
}

// A crash leaves its report in the partition of core dumps; the first thing a person asks after a crash is what it was, so the log tells that one is there.
void report_core_dump() {
#ifdef EH3D_HAS_COREDUMP
  if (esp_core_dump_image_check() == ESP_OK) ESP_LOGE(kTag, "a core dump of the last crash is in the flash (read it with idf.py coredump-info)");
#endif
}

void restart_cleanly() {
  g_ledger.note_restart(uptime_s());
  save_ledger();
  ESP_LOGW(kTag, "restarting once, cleanly, in %u s (%u restarts of this kind in the last hour; the limit is %u)", kRestartDelayMs / 1000, g_ledger.recent(uptime_s()), kMaxRestartsPerHour);
  web::restart_after(kRestartDelayMs);
}

void guard_task(void*) {
  State state;
  Gate gate;
  std::vector<BeatWatch> watches;
  for (;;) {
    vTaskDelay(pdMS_TO_TICKS(kLookEveryMs));
    const membudget::Snapshot memory = memory::snapshot();
    const std::uint64_t now = now_ms();

    // The gate at the door of the panel.
    if (gate.step(memory.internal_free, memory.internal_largest)) {
      g_gate_closed = gate.closed;
      const std::string text = gate_text(gate.closed, memory.internal_free, memory.internal_largest);
      if (gate.closed) ESP_LOGE(kTag, "%s", text.c_str());
      else ESP_LOGW(kTag, "%s", text.c_str());
    }

    // Tasks that are missing and memory that stays low.
    const std::vector<std::string> missing = missing_tasks();
    const std::vector<std::string> stalled = find_stalled(watches, beat_counts(), now);
    Inputs in;
    in.now_ms = now;
    in.internal_free = memory.internal_free;
    in.internal_largest = memory.internal_largest;
    in.missing_tasks = static_cast<unsigned>(missing.size());
    in.stalled_tasks = static_cast<unsigned>(stalled.size());
    const bool may_restart = g_ledger.may_restart(uptime_s());
    const Action action = step(state, in, may_restart);
    if (action == Action::kNone) continue;
    const std::string reason = reason_text(missing, in, state.memory_low, stalled);
    ESP_LOGE(kTag, "%s", reason.c_str());
    if (action == Action::kAlertAndRestart) restart_cleanly();
    else ESP_LOGE(kTag, "no restart: the limit of %u in an hour is used up, the node stays up and says so again in ten minutes", kMaxRestartsPerHour);
  }
}
}  // namespace

void expect_task(const char* name) {
  if (name == nullptr || *name == '\0') return;
  std::lock_guard<std::mutex> guard(g_lock);
  for (const std::string& known : g_expected) if (known == name) return;
  g_expected.push_back(name);
}

void beat(const char* name) {
  if (name == nullptr || *name == '\0') return;
  std::lock_guard<std::mutex> guard(g_beat_lock);
  for (auto& known : g_beats) if (known.first == name) { ++known.second; return; }
  g_beats.emplace_back(name, 1u);
}

void subsystem_up(std::uint32_t bit) { g_subsystems_up.fetch_or(bit); }
std::uint32_t subsystems_up() { return g_subsystems_up.load(); }

bool image_board_ok(const esp_partition_t* partition, std::size_t length) {
  if (partition == nullptr || length == 0) return false;
  // A buffer of its own, not a `new`: while an image is written a failed allocation aborts (see out_of_memory), and the check must answer "no" instead. One image is written at a time.
  constexpr std::size_t kPiece = 2048;
  static std::uint8_t piece[kPiece];
  static std::mutex piece_lock;
  std::lock_guard<std::mutex> guard(piece_lock);
  boardmark::Scanner scan;
  bool read_ok = true;
  for (std::size_t at = 0; at < length && read_ok; at += kPiece) {
    const std::size_t n = length - at < kPiece ? length - at : kPiece;
    read_ok = esp_partition_read(partition, at, piece, n) == ESP_OK;
    if (read_ok) scan.feed(piece, n);
  }
  scan.end();
  if (!read_ok) return false;
  const boardmark::Verdict result = boardmark::verdict(scan, board::kId);
  if (result == boardmark::Verdict::kWrongBoard) ESP_LOGE(kTag, "the image is for the board \"%s\" and this node is a \"%s\": refused", scan.conflict() ? "(two different marks)" : scan.board().c_str(), board::kId);
  else if (result == boardmark::Verdict::kNoMark) ESP_LOGW(kTag, "the image carries no board mark (made before the mark was kept in the image)%s", boardmark::kRequireMark ? ": refused; only the cable can put it on this node" : ": accepted");
  return boardmark::accept(result);
}

BootInfo boot_info() {
  std::call_once(g_boot_once, load_ledger);
  return g_boot;
}

void start() {
  const char* mark = g_board_mark;   // a volatile read: it is what keeps the mark in the image
  ESP_LOGI(kTag, "%s", mark);
  boot_info();
  report_core_dump();
  std::set_new_handler(out_of_memory);
  // No flash is touched here (a log line, a message to the queue, a timer), so the stack can be in the external RAM.
  memory::start_task(guard_task, "node-guard", 4096, nullptr, 3);
}

void note_deliberate_restart() { g_rtc_deliberate = kDeliberateMark; }

void note_firmware_write(bool writing) { g_writing_firmware = writing; }

bool accept_gate_open() { return !g_gate_closed.load(); }
esp_err_t http_open_gate(httpd_handle_t, int) { return g_gate_closed.load() ? ESP_FAIL : ESP_OK; }

}  // namespace eh3d::nodeguard
