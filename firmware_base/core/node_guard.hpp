// =============================================================================
// @PROJECT@ - core/node_guard.hpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - the node's own watchdog over its health: a task it needs that is not there, or an internal memory that stays too low, is told and put right by one clean restart - never a loop. No hardware.
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D). GPL-3.0-or-later.
//
// The ESP32-S3 boards keep some 300 KB of internal memory for everything the radio, the network, the drivers and every task stack need. A node that runs short of it can go on for days without
// one of its tasks (xTaskCreate answers "no memory" and nothing notices). The rules below decide, from plain numbers:
//   * when the node is "in trouble": a task it registered as needed is missing, or the internal memory is under `kLowInternalBytes` (and stays so until it is over `kClearInternalBytes`);
//   * what to do once the trouble has lasted a minute: say it (in the log), and, if the node has not already restarted `kMaxRestartsPerHour` times in the last hour of
//     its running time, restart once, cleanly. After the third it stays up and repeats the alarm every ten minutes: a node that restarts for ever is worse than one that is short of memory;
//   * what the node remembers across a restart (a few numbers in memory that survives a software reset), so that the limit holds across the restarts it counts.
// main/node_guard.cpp reads the real values and acts on them; the rules are tested on a computer.
#pragma once
#include <cstddef>
#include <cstdint>
#include <string>
#include <utility>
#include <vector>

namespace eh3d::nodeguard {

// Under 16 KB of internal memory a connection is refused and a task cannot start (the figures of a stuck node were 11 to 20 KB). The memory log warns earlier (40 KB). These are starting values,
// to be compared with the readings of a real board.
constexpr std::uint32_t kLowInternalBytes = 16u * 1024u;
constexpr std::uint32_t kClearInternalBytes = 24u * 1024u;   // the gap keeps a figure that hovers around the line from starting and clearing the trouble all day
constexpr std::uint64_t kTroubleForMs = 60u * 1000u;         // how long the trouble must last before the node acts
constexpr std::uint64_t kRepeatAlarmMs = 10u * 60u * 1000u;  // when it cannot restart, how often it says so again
constexpr unsigned kMaxRestartsPerHour = 3;
constexpr std::uint32_t kWindowS = 3600;                     // "an hour" is an hour of running time: a node that is switched off does not count

struct Inputs {
  std::uint64_t now_ms = 0;
  std::uint32_t internal_free = 0;   // 0 together with internal_largest 0: the heap could not be read, which is not trouble
  std::uint32_t internal_largest = 0;
  unsigned missing_tasks = 0;        // tasks registered as needed that FreeRTOS does not know
  unsigned stalled_tasks = 0;        // tasks that are there but whose heartbeat has not moved for `kStallMs` (see BeatWatch)
};

enum class Action {
  kNone,
  kAlert,            // say it, and do not restart (the limit of restarts is used up, or it is the repeat of the alarm)
  kAlertAndRestart,  // say it and restart once, cleanly
};

struct State {
  bool trouble = false;
  bool memory_low = false;
  bool alerted = false;
  std::uint64_t trouble_since_ms = 0;
  std::uint64_t last_alarm_ms = 0;
};

inline bool memory_is_low(const Inputs& in, bool was_low) {
  if (in.internal_free == 0 && in.internal_largest == 0) return false;
  return was_low ? in.internal_free < kClearInternalBytes : in.internal_free < kLowInternalBytes;
}

// One look. `may_restart` is the answer of the ledger below. The state keeps what a single look cannot know: since when the trouble lasts and whether it was already said.
inline Action step(State& state, const Inputs& in, bool may_restart) {
  const bool low = memory_is_low(in, state.memory_low);
  const bool trouble = low || in.missing_tasks > 0 || in.stalled_tasks > 0;
  state.memory_low = low;
  if (!trouble) {
    state.trouble = false;
    state.alerted = false;
    return Action::kNone;
  }
  if (!state.trouble) {
    state.trouble = true;
    state.alerted = false;
    state.trouble_since_ms = in.now_ms;
    return Action::kNone;
  }
  const std::uint64_t lasted = in.now_ms >= state.trouble_since_ms ? in.now_ms - state.trouble_since_ms : 0;
  if (lasted < kTroubleForMs) return Action::kNone;
  if (!state.alerted) {
    state.alerted = true;
    state.last_alarm_ms = in.now_ms;
    return may_restart ? Action::kAlertAndRestart : Action::kAlert;
  }
  if (!may_restart && in.now_ms >= state.last_alarm_ms && in.now_ms - state.last_alarm_ms >= kRepeatAlarmMs) {
    state.last_alarm_ms = in.now_ms;
    return Action::kAlert;
  }
  return Action::kNone;
}

// What the node tells (the log line; kept short, 90 characters at most).
inline std::string reason_text(const std::vector<std::string>& missing_names, const Inputs& in, bool memory_low, const std::vector<std::string>& stalled_names = {}) {
  std::string text = "guard:";
  auto list = [&text](const std::vector<std::string>& names, const char* what) {
    text += names.size() > 1 ? " tasks " : " task ";
    for (std::size_t i = 0; i < names.size() && i < 3; ++i) text += (i ? "," : "") + names[i];
    if (names.size() > 3) text += ",...";
    text += what;
  };
  if (!missing_names.empty()) list(missing_names, " missing");
  if (!stalled_names.empty()) {
    if (!missing_names.empty()) text += ";";
    list(stalled_names, " stalled");
  }
  if (memory_low) {
    if (!missing_names.empty() || !stalled_names.empty()) text += ";";
    text += " internal memory " + std::to_string((in.internal_free + 512u) / 1024u) + " KB for over a minute";
  }
  if (text.size() > 90) text.resize(90);
  return text;
}

// ---- the heartbeats of the tasks that must keep moving ------------------------------------------------------------------------------------------------------
// A task that is in the list of FreeRTOS but blocked for ever (a lock nobody releases, a wait without a timeout) is not "missing", and the task watchdog only watches the tasks that signed in with it. A
// task that must keep moving counts a beat each time round its loop (`nodeguard::beat(name)`); the guard compares the counts it reads with the ones it saw before and calls a task stalled when its count
// has not changed for `kStallMs`. A task is looked at only after its first beat (one that never started is the "missing" rule's), and a beat that is seen again clears it.
constexpr std::uint64_t kStallMs = 30u * 1000u;   // the slowest loop of a node (the control link waiting for a client) beats every second or two; 30 s is a task that is stuck

struct BeatWatch {
  std::string name;
  std::uint32_t last_count = 0;
  std::uint64_t changed_ms = 0;
};

// `counts` are the (task, beats so far) the node reads now. Returns the names that have not moved for `stall_ms`; `watches` is the memory between two looks.
inline std::vector<std::string> find_stalled(std::vector<BeatWatch>& watches, const std::vector<std::pair<std::string, std::uint32_t>>& counts, std::uint64_t now_ms, std::uint64_t stall_ms = kStallMs) {
  std::vector<std::string> stalled;
  for (const auto& count : counts) {
    BeatWatch* watch = nullptr;
    for (BeatWatch& known : watches) if (known.name == count.first) { watch = &known; break; }
    if (watch == nullptr) {
      watches.push_back(BeatWatch{count.first, count.second, now_ms});
      continue;
    }
    if (watch->last_count != count.second) {
      watch->last_count = count.second;
      watch->changed_ms = now_ms;
    } else if (now_ms >= watch->changed_ms && now_ms - watch->changed_ms >= stall_ms) {
      stalled.push_back(count.first);
    }
  }
  return stalled;
}

// The restarts the guard has made, in seconds of RUNNING time (the sum of the uptimes of the boots), so that the count survives restarts but not a power cut. At most `kMaxRestartsPerHour` are kept.
struct Ledger {
  std::uint32_t base_s = 0;                      // running time before this boot
  std::uint32_t at_s[kMaxRestartsPerHour] = {};  // when each restart was asked, on the running clock
  std::uint32_t count = 0;                       // how many of at_s are used
  bool pending = false;                          // the last restart was asked by the guard (read once, at the next boot)

  std::uint32_t clock(std::uint32_t uptime_s) const { return base_s + uptime_s; }
  unsigned recent(std::uint32_t uptime_s) const {
    unsigned n = 0;
    const std::uint32_t now = clock(uptime_s);
    for (std::uint32_t i = 0; i < count && i < kMaxRestartsPerHour; ++i) if (now >= at_s[i] && now - at_s[i] < kWindowS) ++n;
    return n;
  }
  bool may_restart(std::uint32_t uptime_s) const { return recent(uptime_s) < kMaxRestartsPerHour; }
  // Asks for a restart now: the entries that left the window make room for it.
  void note_restart(std::uint32_t uptime_s) {
    const std::uint32_t now = clock(uptime_s);
    std::uint32_t kept[kMaxRestartsPerHour] = {};
    std::uint32_t n = 0;
    for (std::uint32_t i = 0; i < count && i < kMaxRestartsPerHour; ++i) if (now >= at_s[i] && now - at_s[i] < kWindowS) kept[n++] = at_s[i];
    if (n >= kMaxRestartsPerHour) n = kMaxRestartsPerHour - 1;   // never reached through may_restart(); keeps the list inside its array
    kept[n++] = now;
    for (std::uint32_t i = 0; i < kMaxRestartsPerHour; ++i) at_s[i] = i < n ? kept[i] : 0;
    count = n;
    base_s = now;
    pending = true;
  }
};

// What the next boot learns from the ledger it finds.
struct BootInfo {
  bool by_guard = false;        // this boot follows a restart the guard asked for
  bool deliberate = false;      // this boot follows a restart someone asked for on purpose (the panel): it is not in the ledger and does not count against the limit
  unsigned restarts_in_hour = 0;
};

// A restart that is asked on purpose (from the panel) leaves this mark in the memory that survives a software reset, right before it restarts; the next boot reads it once.
// It only tells the two kinds of restart apart in the log and the diagnostics: the ledger of the guard is not touched by it.
constexpr std::uint32_t kDeliberateMark = 0x44454C31u;
inline bool deliberate_boot(std::uint32_t mark, bool reset_kept_memory, bool by_guard) { return reset_kept_memory && !by_guard && mark == kDeliberateMark; }

// The ledger is kept in memory that survives a software reset, with a check number so that the garbage of a power-on is not taken for a ledger.
inline std::uint32_t ledger_check(const Ledger& l) {
  std::uint32_t h = 2166136261u ^ 0x47524431u;
  auto mix = [&h](std::uint32_t v) { for (int i = 0; i < 4; ++i) { h ^= (v >> (8 * i)) & 0xFFu; h *= 16777619u; } };
  mix(l.base_s);
  for (std::uint32_t v : l.at_s) mix(v);
  mix(l.count);
  mix(l.pending ? 1u : 0u);
  return h;
}

// At boot: the ledger as found (valid only when its check number is right and the reset kept the memory: a software reset or a crash, not a power-on), and what it says about this boot.
inline Ledger ledger_at_boot(const Ledger& found, std::uint32_t found_check, bool reset_kept_memory, BootInfo& info) {
  info = BootInfo{};
  Ledger ledger;
  if (reset_kept_memory && found_check == ledger_check(found) && found.count <= kMaxRestartsPerHour) ledger = found;
  info.by_guard = ledger.pending;
  info.restarts_in_hour = ledger.recent(0);
  ledger.pending = false;   // read once
  return ledger;
}

// ---- the gate at the door of the panel -------------------------------------------------------------------------------------------------------------------------
// While the internal memory is short, a new connection to the panel is refused before anything is allocated for it (the socket is closed at once): a browser that opens six tabs must not take the
// last bytes from the control link and the node's own work. Connections already open, the control link and the inputs are not touched. It closes under 28 KB free or a biggest block under 12 KB and
// opens again over 40 KB and 16 KB (the gap keeps it from flapping). Starting values, to be compared with a real board.
constexpr std::uint32_t kGateCloseFreeBytes = 28u * 1024u;
constexpr std::uint32_t kGateCloseBlockBytes = 12u * 1024u;
constexpr std::uint32_t kGateOpenFreeBytes = 40u * 1024u;
constexpr std::uint32_t kGateOpenBlockBytes = 16u * 1024u;

struct GateThresholds {
  std::uint32_t close_free = kGateCloseFreeBytes, close_block = kGateCloseBlockBytes, open_free = kGateOpenFreeBytes, open_block = kGateOpenBlockBytes;
  // A threshold that makes no sense (the opening level under the closing one) is put right: a gate that opens below where it closes never closes.
  GateThresholds sane() const {
    GateThresholds t = *this;
    if (t.open_free < t.close_free) t.open_free = t.close_free;
    if (t.open_block < t.close_block) t.open_block = t.close_block;
    return t;
  }
};

struct Gate {
  bool closed = false;
  std::uint32_t transitions = 0;
  // True when the state changed. A heap that could not be read (both 0) leaves the gate as it is.
  bool step(std::uint32_t internal_free, std::uint32_t internal_largest, const GateThresholds& levels = GateThresholds{}) {
    if (internal_free == 0 && internal_largest == 0) return false;
    const GateThresholds t = levels.sane();
    const bool low = internal_free < t.close_free || internal_largest < t.close_block;
    const bool recovered = internal_free >= t.open_free && internal_largest >= t.open_block;
    const bool now_closed = closed ? !recovered : low;
    if (now_closed == closed) return false;
    closed = now_closed;
    ++transitions;
    return true;
  }
};

// Streams that stay open (events, long downloads) are capped, and none is opened while the gate is closed. (The panels of the nodes keep no stream open today; the rule is here for the one that does.)
constexpr unsigned kMaxOpenStreams = 4;
inline bool may_open_stream(unsigned open_now, bool gate_closed, unsigned cap = kMaxOpenStreams) { return !gate_closed && open_now < cap; }

inline std::string gate_text(bool closed, std::uint32_t internal_free, std::uint32_t internal_largest) {
  return std::string(closed ? "guard: no new panel connections while the memory is short" : "guard: panel connections accepted again") + " (internal " + std::to_string((internal_free + 512u) / 1024u) + "/" + std::to_string((internal_largest + 512u) / 1024u) + " KB)";
}

// ---- an allocation that failed ------------------------------------------------------------------------------------------------------------------------------------
// A failed `new` is not left to abort: the incident (free memory, biggest block, running time) is written in memory that survives a restart and the node restarts at once. The next boot says it
// ("oom heap=<free>/<largest>"). An out-of-memory in the middle of writing a firmware image, or a second one within a minute of the running time, is NOT turned into a restart: it aborts as
// before, so a loop stays visible instead of hiding behind clean restarts.
constexpr std::uint32_t kOomRepeatWindowS = 60;
constexpr std::uint32_t kOomMagic = 0x4F4F4D31u;

struct OomRecord {
  std::uint32_t magic = 0;          // kOomMagic when a record is there
  std::uint32_t free_bytes = 0;
  std::uint32_t largest_bytes = 0;
  std::uint32_t uptime_s = 0;       // running time of the boot that failed
  std::uint32_t run_clock_s = 0;    // the running clock (Ledger::clock) at the failure
  std::uint32_t check = 0;
};

inline std::uint32_t oom_check(const OomRecord& r) {
  std::uint32_t h = 2166136261u ^ 0x4F4F4D32u;
  for (std::uint32_t v : {r.magic, r.free_bytes, r.largest_bytes, r.uptime_s, r.run_clock_s}) for (int i = 0; i < 4; ++i) { h ^= (v >> (8 * i)) & 0xFFu; h *= 16777619u; }
  return h;
}
inline OomRecord make_oom(std::uint32_t free_bytes, std::uint32_t largest_bytes, std::uint32_t uptime_s, std::uint32_t run_clock_s) {
  OomRecord r;
  r.magic = kOomMagic; r.free_bytes = free_bytes; r.largest_bytes = largest_bytes; r.uptime_s = uptime_s; r.run_clock_s = run_clock_s;
  r.check = oom_check(r);
  return r;
}
inline bool oom_valid(const OomRecord& r) { return r.magic == kOomMagic && r.check == oom_check(r); }

enum class OomAction { kRestart, kAbort };
// `previous` is the record the last boot left (valid or not), `run_clock_s` the running clock now, `writing_firmware` whether an image is being written.
inline OomAction oom_decide(const OomRecord& previous, std::uint32_t run_clock_s, bool writing_firmware) {
  if (writing_firmware) return OomAction::kAbort;
  if (oom_valid(previous) && run_clock_s >= previous.run_clock_s && run_clock_s - previous.run_clock_s < kOomRepeatWindowS) return OomAction::kAbort;
  return OomAction::kRestart;
}
inline std::string oom_text(const OomRecord& r) { return "oom heap=" + std::to_string(r.free_bytes) + "/" + std::to_string(r.largest_bytes) + " after " + std::to_string(r.uptime_s) + " s"; }

// ---- the new firmware's probation and the settings after a start --------------------------------------------------------------------------------------------------
// A new image is confirmed only after it has run `kValidationWindowS` seconds with the panel up and the node reachable. The settings are read again `kSettingsCheckDelayS` seconds after the start and
// compared with what the first read said: a difference is a silent revert (a failed save, a damaged store) and is told.
constexpr std::uint32_t kValidationWindowS = 60;
constexpr std::uint32_t kSettingsCheckDelayS = 15;
inline bool image_may_be_confirmed(std::uint32_t seconds_running_ok, bool panel_up, bool reachable) { return panel_up && reachable && seconds_running_ok >= kValidationWindowS; }

// The subsystems of the machine a node must have running before a new image is confirmed (one bit each; a node says which it needs and each reports itself up when it starts). An image whose
// spindle output or control line did not start goes back to the previous one instead of being confirmed with a machine that cannot be driven.
constexpr std::uint32_t kSubPanel = 1u << 0;
constexpr std::uint32_t kSubNetwork = 1u << 1;
constexpr std::uint32_t kSubControlLink = 1u << 2;
constexpr std::uint32_t kSubSpindle = 1u << 3;
constexpr std::uint32_t kSubUart = 1u << 4;
constexpr std::uint32_t kSubLamps = 1u << 5;
constexpr std::uint32_t kSubCamera = 1u << 6;
constexpr std::uint32_t kSubSensors = 1u << 7;
constexpr std::uint32_t kSubOutputs = 1u << 8;
inline std::uint32_t missing_subsystems(std::uint32_t required, std::uint32_t up) { return required & ~up; }
inline bool image_may_be_confirmed(std::uint32_t seconds_running_ok, bool panel_up, bool reachable, std::uint32_t required, std::uint32_t up) {
  return image_may_be_confirmed(seconds_running_ok, panel_up, reachable) && missing_subsystems(required, up) == 0;
}
inline std::string subsystem_text(std::uint32_t mask) {
  static const char* const kNames[] = {"panel", "network", "control-link", "spindle", "uart", "lamps", "camera", "sensors", "outputs"};
  std::string text;
  for (unsigned bit = 0; bit < sizeof kNames / sizeof kNames[0]; ++bit) if (mask & (1u << bit)) text += (text.empty() ? "" : ",") + std::string(kNames[bit]);
  return text.empty() ? "none" : text;
}
inline bool settings_reverted(std::uint32_t first_read_hash, std::uint32_t later_read_hash) { return first_read_hash != later_read_hash; }

}  // namespace eh3d::nodeguard
