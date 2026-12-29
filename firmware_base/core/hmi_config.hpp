// =============================================================================
// @PROJECT@ - core/hmi_config.hpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - core/hmi_config.hpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D). GPL-3.0-or-later.
// Every tuned value of the screen lives in one settings file (hmi.cfg), never in the code. The file is `key = value` lines with `#`
// comments; a value out of range or a key nobody knows is reported and the default stays, so a typing mistake never opens a safety switch.
#pragma once

#include <cstdint>
#include <cstdlib>
#include <string>
#include <vector>

#include "lang.hpp"
#include "notices.hpp"
#include "orientation.hpp"
#include "rack.hpp"
#include "machine.hpp"

namespace hmi {

/// What the gate does with a spindle order that asks for more turns than the spindle gives: cut it to the top speed and say so (the default), or refuse it.
enum class SpindleOver { Clip, Refuse };

/// How fast the panel that moves the machine by hand goes: slow, medium or fast.
enum class JogSpeed { Slow, Medium, Fast };

struct Settings {
    // the kind of machine: what the screen may order on it (a CNC machine has a spindle and the camera of the drill head, a laser and a pick and place machine do not)
    MachineKind machine = MachineKind::Cnc;

    // the screen
    Lang language = Lang::En;
    std::string theme = "forge";
    Orientation orientation = Orientation::Auto;  // auto, landscape or portrait
    std::uint16_t brightness_percent = 80;  // 10..100
    std::uint32_t idle_dim_s = 120;         // 0 (never) .. 3600

    // where the machine is: the EH3D server (or the Bungard node) the screen controls
    std::string server_host;                // empty: nothing is controlled yet
    std::uint16_t server_port = 18200;      // 1..65535
    bool server_tls = false;                // HTTPS to the server, accepted only with the key pinned below; off: plain HTTP, only to a private address of the local network (see server_plain_local)
    bool server_plain_local = false;        // SAFETY: off, a name ending in .local needs HTTPS (server_tls); on, plain HTTP may go to it and the token and the password travel in the clear
    std::string server_pin;                 // the base64 SHA-256 of the public key of the server's certificate or of its authority (the QR code of Studio, or the pairing)
    std::string server_machine;             // the machine of the server this screen controls
    std::string token;                      // write-only: never shown, never logged
    std::string server_user;                // the name to log in with (application `hmi`); empty: the screen uses the `token` and never logs in
    std::string server_password;            // write-only: never shown, never logged; the login needs both the name and the password
    std::string server_station_key;         // write-only: the key of the station of this screen (eh3dst_...), sent with the login so it counts as made at the machine
    std::uint32_t server_timeout_s = 15;    // how long one try of a request may take, 1..120
    std::uint32_t server_retries = 2;       // how many more tries after a failure on the network (a POST is never sent twice after a time-out), 0..5
    bool server_mdns = false;               // look for the server on the local network: off; this screen has no resolver yet, so on only keeps the switch (see the documentation)
    std::uint32_t poll_s = 3;               // how often the screen asks the server for the fleet, 1..60
    std::uint32_t table_width_mm = 0;       // the table of the machine, for the warning of a board that does not fit: 0 = the one the server says, 0..5000
    std::uint32_t table_depth_mm = 0;       // (the course of the machine less the offset); both are used only when the server does not say it

    // the safety switches; every default is the conservative one
    bool confirm_moves = true;              // a move or a spindle order asks for a confirmation on the screen
    std::uint32_t confirm_timeout_ms = 8000;  // 1000..60000
    std::uint32_t jog_max_mm = 20;          // the longest single jog the screen sends, 1..200
    std::uint32_t spindle_max_rpm = 24000;  // the highest speed the screen asks for, 0..65535 (0: the screen never starts the spindle)
    std::uint32_t spindle_rpm = 12000;     // the turns the spindle button asks for, 0..65535 (0: the speed the job says); the gate cuts it to what the spindle gives
    std::string drill_format;               // how a drilling file that declares no number format is read (`drill_format` of the job); empty: nobody chose, the server refuses such a file
    SpindleOver spindle_over = SpindleOver::Clip;  // clip: an order for more turns than the spindle gives is cut to its top speed and the screen says so; refuse: it is refused
    bool hw_stop_required = true;           // the screen controls the machine only while the hardware stop input is wired and released
    bool hw_stop_normally_open = false;     // the contact of the stop button: false (factory) normally closed, so a press or a broken wire reads as pressed; true normally open (a broken wire is not seen)
    std::uint32_t link_idle_ms = 3000;      // the link is lost when the machine stays quiet this long, 200..60000
    std::uint32_t stale_after_s = 15;       // the data shown (the fleet, the progress) are marked old when the server has not updated them for this long, 2..3600
    std::uint32_t stop_retries = 10;        // a stop the server could not be reached for is tried again this many times (0: only the first), 0..100
    std::uint32_t stop_retry_ms = 1000;     // the wait between those tries, 200..10000
    bool tool_bar = true;                   // the machine page says the model, the tool at work with its holes (cuts) done, the next tool, the tools finished and the time left

    // the panel that moves the machine by hand (the values come from the file; the three switches are safety switches and every default is the conservative one)
    std::vector<double> jog_steps = {0.01, 0.1, 1, 10, 50};  // the distances of the step buttons, mm, from the finest to the coarsest (up to 8, each above 0 and up to 500)
    double jog_step = 1;                    // the step chosen when the panel opens (one of the list, or the nearest to it)
    bool jog_continuous = false;            // a press of an arrow moves until it is let go instead of one step
    double jog_speed_slow = 300, jog_speed_medium = 1200, jog_speed_fast = 3000;  // mm per minute, 1..20000
    JogSpeed jog_speed = JogSpeed::Medium;
    double jog_chunk_mm = 2;                // while an arrow is held in the continuous mode the head moves in stretches of this length, 0.1..20
    double jog_clearance_mm = 5;            // the head crosses the board only when it is at least this far above the surface, 0..100
    double jog_board_z_mm = 0;              // how far below home the surface of the board is, 0..500 (0: not known, so Z does not move by hand)
    double jog_below_board_mm = 0;          // how far below the surface the tool may go by hand, 0..50
    bool jog_block_running = true;          // SAFETY: no move by hand while a job runs or waits
    bool jog_limits = true;                 // SAFETY: the head stays inside the table and above the board (a move that would pass the end goes to the end)
    bool jog_safe_z = true;                 // SAFETY: Z goes up to the clearance before the head crosses the board
    bool jog_send = false;                  // SAFETY: off, the moves of the panel are worked out and refused ("not sent"); on, each one goes to EH3D-SERVER as a jog of the machine (a step, never a held arrow)
    std::string rack_places = "1-14";       // the places of the bar of the tool changer that the machine defines
    bool rack_check = true;                 // SAFETY: a job on a machine with the tool changer does not start while a tool has no place, a place is not defined or two tools share one
    bool rack_chain = true;                 // the request of the job carries the places of the tools and the chaining of the drilling and the routing (the server may turn it down)
    bool stage_window = true;               // the window between the drilling and the routing, with the buttons to follow the routing or to abort
    std::int32_t clock_utc_offset_min = 0;  // the local time of the hour a job is expected to end at, minutes from UTC, -720..840 (the chip has no time zones)

    // the settings of the server drawn from its contract (see settings_contract.hpp and settings_page.hpp); reading them changes nothing, changing one needs all of the three SAFETY lines
    bool settings_contract = true;          // read the contract of the server now and then and show its settings (read only)
    std::uint32_t settings_poll_s = 600;    // how often the contract is read again, 30..86400 seconds
    bool settings_values = true;            // a login that is not an administrator reads the light view of the values in force (GET /api/v1/settings/values) instead of showing only the copy
    std::uint32_t settings_values_poll_s = 30;  // how often the light view is asked for (an ETag answer is a few bytes when nothing changed), 5..3600 seconds
    bool settings_write = false;            // SAFETY: this screen may change a setting of the server (it also needs an administrator login); off
    std::string settings_write_keys;        // SAFETY: the keys this screen may change, from the seven it can ever send (keep_jobs, keep_tasks, work_keep, notifications_keep, events_ping_s, printer_poll_s, tasks_enabled), up to 32 names; empty: none
    bool settings_block_running = true;     // SAFETY: no change of a setting of the server while a job runs or waits

    // voice
    bool voice_alerts = true;               // spoken alerts (the end of a job, a tool change, an error)
    bool voice_orders = false;              // spoken orders; off until the operator turns it on
    bool voice_confirm = false;             // a spoken "yes" confirms a move; off: only a touch on the screen confirms
    std::uint16_t volume_percent = 60;      // 0..100
    std::uint16_t mic_gain_percent = 50;    // 0..100
    NoticeSetting sound_finish;             // the notice when a job ends: off, the tone or a recorded voice (voice:es:f)
    NoticeSetting sound_tool_change;        // the notice when the machine asks for a tool
    NoticeSetting sound_check_ok;           // the notice when the visual check of the board (the camera of the drill head) is correct
    NoticeSetting sound_check_bad;          // and when it is not correct
    NoticeSetting sound_stage;              // the notice at the end of the drilling when the routing comes next
};

/// Why a line of the settings file cannot be used: the screen says it in the language of the operator (the English `what` is for the log).
enum class CfgReason { NotPair, Range, OnOff, Choice, Token, Unknown, NotLocal, NoPin, LocalNeedsTls };

/// Whether `host` is a name of the local network (`*.local`). Such a name is answered by whoever is on the network, so plain HTTP to it needs `server_plain_local`.
inline bool local_name(const std::string& host) {
    if (host.size() <= 6) return false;
    const char* tail = ".local";
    for (std::size_t i = 0; i < 6; ++i) {
        char c = host[host.size() - 6 + i];
        if (c >= 'A' && c <= 'Z') c = static_cast<char>(c - 'A' + 'a');
        if (c != tail[i]) return false;
    }
    return true;
}

/// Whether `host` belongs to the local network (plain HTTP may never go anywhere else): only the local network carries the token of the screen in the clear. True for a private IPv4 address written as four decimal numbers
/// (10.x, 172.16-31.x, 192.168.x, 127.x and 169.254.x), for `localhost` and for a name of the local network (`*.local`); false for anything else, which would need HTTPS.
inline bool local_host(const std::string& host) {
    if (host.empty()) return false;
    std::string h;
    for (char c : host) h += static_cast<char>((c >= 'A' && c <= 'Z') ? c - 'A' + 'a' : c);
    if (h == "localhost") return true;
    if (h.size() > 6 && h.compare(h.size() - 6, 6, ".local") == 0) {
        for (char c : h) if (!((c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '-' || c == '.')) return false;
        return true;
    }
    unsigned octet[4] = {0, 0, 0, 0};
    std::size_t at = 0;
    for (int i = 0; i < 4; ++i) {
        if (at >= h.size() || h[at] < '0' || h[at] > '9') return false;
        if (h[at] == '0' && at + 1 < h.size() && h[at + 1] >= '0' && h[at + 1] <= '9') return false;   // no leading zero: it could be read as octal
        unsigned v = 0;
        int digits = 0;
        while (at < h.size() && h[at] >= '0' && h[at] <= '9') { v = v * 10 + static_cast<unsigned>(h[at] - '0'); ++at; if (++digits > 3) return false; }
        if (v > 255) return false;
        octet[i] = v;
        if (i < 3) { if (at >= h.size() || h[at] != '.') return false; ++at; }
    }
    if (at != h.size()) return false;
    return octet[0] == 10 || octet[0] == 127 || (octet[0] == 172 && octet[1] >= 16 && octet[1] <= 31) || (octet[0] == 192 && octet[1] == 168) || (octet[0] == 169 && octet[1] == 254);
}


/// The number formats a drilling file that declares none can be read with. The first entry is no choice: nothing is chosen until a person does.
inline constexpr const char* kDrillFormats[] = {"", "mils", "inch-2.4-tz", "inch-2.4-lz", "metric-3.3-tz", "metric-3.3-lz"};
inline constexpr std::size_t kDrillFormatCount = sizeof(kDrillFormats) / sizeof(kDrillFormats[0]);
/// The place of a format in the list; 0 (no choice) for a text that is none of them.
inline std::size_t drill_format_index(const std::string& name) {
    for (std::size_t i = 1; i < kDrillFormatCount; ++i)
        if (name == kDrillFormats[i]) return i;
    return 0;
}

struct Problem {
    int line = 0;
    std::string key;
    std::string what;
    CfgReason reason = CfgReason::Unknown;
};

namespace detail {

inline std::string trim(const std::string& s) {
    std::size_t a = 0, b = s.size();
    while (a < b && (s[a] == ' ' || s[a] == '\t' || s[a] == '\r')) ++a;
    while (b > a && (s[b - 1] == ' ' || s[b - 1] == '\t' || s[b - 1] == '\r')) --b;
    return s.substr(a, b - a);
}

inline bool to_uint(const std::string& v, std::uint32_t lo, std::uint32_t hi, std::uint32_t& out) {
    if (v.empty() || v.size() > 10) return false;
    std::uint64_t n = 0;
    for (char c : v) {
        if (c < '0' || c > '9') return false;
        n = n * 10 + static_cast<unsigned>(c - '0');
    }
    if (n < lo || n > hi) return false;
    out = static_cast<std::uint32_t>(n);
    return true;
}

inline bool to_bool(const std::string& v, bool& out) {
    if (v == "on" || v == "true" || v == "yes" || v == "1") { out = true; return true; }
    if (v == "off" || v == "false" || v == "no" || v == "0") { out = false; return true; }
    return false;
}

/// A number with a point or without ("0.01", "50", "-3"), within `lo`..`hi`.
inline bool to_double(const std::string& v, double lo, double hi, double& out) {
    if (v.empty() || v.size() > 16) return false;
    char* end = nullptr;
    const double x = std::strtod(v.c_str(), &end);
    if (end != v.c_str() + v.size() || !(x >= lo && x <= hi)) return false;
    out = x;
    return true;
}

/// A list of steps ("0.01, 0.1, 1, 10, 50"): up to 8, each above 0 and up to 500, in increasing order, once each.
inline bool to_steps(const std::string& v, std::vector<double>& out) {
    std::vector<double> list;
    std::size_t pos = 0;
    while (pos <= v.size()) {
        std::size_t comma = v.find(',', pos);
        if (comma == std::string::npos) comma = v.size();
        double x = 0;
        if (!to_double(trim(v.substr(pos, comma - pos)), 0.001, 500, x)) return false;
        list.push_back(x);
        pos = comma + 1;
    }
    if (list.empty() || list.size() > 8) return false;
    for (std::size_t i = 1; i < list.size(); ++i)
        if (!(list[i] > list[i - 1])) return false;
    out = list;
    return true;
}

/// A list of key names ("slice_enabled, design_run", or nothing): up to 32 names of lower-case letters, digits and underscores of up to 48 characters, once each.
inline bool to_key_list(const std::string& v, std::vector<std::string>& out) {
    std::vector<std::string> keys;
    if (trim(v).empty()) { out.clear(); return true; }
    std::size_t pos = 0;
    while (pos <= v.size()) {
        std::size_t comma = v.find(',', pos);
        if (comma == std::string::npos) comma = v.size();
        const std::string item = trim(v.substr(pos, comma - pos));
        pos = comma + 1;
        if (item.empty() || item.size() > 48) return false;
        for (char c : item)
            if (!((c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '_')) return false;
        for (const std::string& k : keys)
            if (k == item) return false;
        keys.push_back(item);
        if (keys.size() > 32) return false;
    }
    out = std::move(keys);
    return true;
}

}  // namespace detail

/// Reads a settings file. The result starts from the defaults; every line that cannot be used is listed in `problems` and changes nothing.
/// Whether `pin` has the form of a pin: the SHA-256 of the public key (SubjectPublicKeyInfo) of a certificate in base64, 44 characters ending in one "=".
inline bool pin_well_formed(const std::string& pin) {
    if (pin.size() != 44 || pin.back() != '=') return false;
    for (std::size_t i = 0; i + 1 < pin.size(); ++i) {
        const char c = pin[i];
        if (!((c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '+' || c == '/')) return false;
    }
    return true;
}

/// The checks that need more than one line of hmi.cfg: plain HTTP goes only to the local network (to a `.local` name only with `server_plain_local`), and TLS needs the pin of the server's key. A host that may not be used is cleared,
/// so nothing is sent (the screen says that no server is set).
inline void check_server_link(Settings& s, std::vector<Problem>& problems) {
    if (s.server_host.empty()) return;
    if (s.server_tls) {
        if (!pin_well_formed(s.server_pin)) { problems.push_back({0, "server_pin", "missing or not a pin", CfgReason::NoPin}); s.server_host.clear(); }
    } else if (local_name(s.server_host) && !s.server_plain_local) {
        problems.push_back({0, "server_host", "a .local name needs server_tls and server_pin", CfgReason::LocalNeedsTls});
        s.server_host.clear();
    } else if (!local_host(s.server_host)) {
        problems.push_back({0, "server_host", "not an address of the local network", CfgReason::NotLocal});
        s.server_host.clear();
    }
}

inline Settings parse_settings(const std::string& text, std::vector<Problem>& problems) {
    Settings s;
    std::size_t pos = 0;
    int line_no = 0;
    while (pos <= text.size()) {
        std::size_t end = text.find('\n', pos);
        if (end == std::string::npos) end = text.size();
        std::string line = detail::trim(text.substr(pos, end - pos));
        pos = end + 1;
        ++line_no;
        if (line.empty() || line[0] == '#') continue;
        std::size_t eq = line.find('=');
        if (eq == std::string::npos) {
            problems.push_back({line_no, line, "not a key = value line", CfgReason::NotPair});
            continue;
        }
        std::string key = detail::trim(line.substr(0, eq));
        std::string val = detail::trim(line.substr(eq + 1));
        std::uint32_t n = 0;
        bool b = false;
        auto bad = [&](const char* why, CfgReason reason = CfgReason::Choice) { problems.push_back({line_no, key, why, reason}); };
        auto num = [&](std::uint32_t lo, std::uint32_t hi) {
            if (detail::to_uint(val, lo, hi, n)) return true;
            bad("out of range or not a number", CfgReason::Range);
            return false;
        };
        auto flag = [&]() {
            if (detail::to_bool(val, b)) return true;
            bad("expected on or off", CfgReason::OnOff);
            return false;
        };
        if (key == "language") {
            Lang l;
            if (lang_from_code(val, l)) s.language = l; else bad("not one of the language codes of the screen (en, es, it, de, fr, pt, zh, ja)");
        } else if (key == "theme") {
            s.theme = val;
        } else if (key == "orientation") {
            Orientation o;
            if (orientation_from_text(val, o)) s.orientation = o; else bad("not auto, landscape or portrait");
        } else if (key == "poll_s") {
            if (num(1, 60)) s.poll_s = n;
        } else if (key == "table_width_mm") {
            if (num(0, 5000)) s.table_width_mm = n;
        } else if (key == "table_depth_mm") {
            if (num(0, 5000)) s.table_depth_mm = n;
        } else if (key == "brightness_percent") {
            if (num(10, 100)) s.brightness_percent = static_cast<std::uint16_t>(n);
        } else if (key == "idle_dim_s") {
            if (num(0, 3600)) s.idle_dim_s = n;
        } else if (key == "server_host") {
            s.server_host = val;   // judged with server_tls when the whole file is read (check_server_link)
        } else if (key == "server_plain_local") {
            if (flag()) s.server_plain_local = b;
        } else if (key == "server_tls") {
            if (flag()) s.server_tls = b;
        } else if (key == "server_pin") {
            if (val.empty() || pin_well_formed(val)) s.server_pin = val; else bad("not the base64 SHA-256 of a key", CfgReason::NoPin);
        } else if (key == "server_port") {
            if (num(1, 65535)) s.server_port = static_cast<std::uint16_t>(n);
        } else if (key == "server_machine") {
            s.server_machine = val;
        } else if (key == "server_user") {
            if (val.size() <= 64) s.server_user = val; else bad("up to 64 characters", CfgReason::Range);
        } else if (key == "server_password") {
            if (val.size() <= 128) s.server_password = val; else bad("up to 128 characters", CfgReason::Range);
        } else if (key == "server_station_key") {
            if (val.empty() || (val.size() <= 128 && val.rfind("eh3dst_", 0) == 0)) s.server_station_key = val; else bad("eh3dst_ and up to 128 characters", CfgReason::Range);
        } else if (key == "server_timeout_s") {
            if (num(1, 120)) s.server_timeout_s = n;
        } else if (key == "server_retries") {
            if (num(0, 5)) s.server_retries = n;
        } else if (key == "server_mdns") {
            if (flag()) s.server_mdns = b;
        } else if (key == "token") {
            if (val.empty() || (val.size() >= 8 && val.size() <= 64)) s.token = val; else bad("8 to 64 characters", CfgReason::Token);
        } else if (key == "confirm_moves") {
            if (flag()) s.confirm_moves = b;
        } else if (key == "confirm_timeout_ms") {
            if (num(1000, 60000)) s.confirm_timeout_ms = n;
        } else if (key == "jog_max_mm") {
            if (num(1, 200)) s.jog_max_mm = n;
        } else if (key == "spindle_max_rpm") {
            if (num(0, 65535)) s.spindle_max_rpm = n;
        } else if (key == "spindle_rpm") {
            if (num(0, 65535)) s.spindle_rpm = n;
        } else if (key == "drill_format") {
            if (val == "ask") s.drill_format.clear();
            else if (drill_format_index(val) != 0) s.drill_format = val;
            else bad("not ask, mils, inch-2.4-tz, inch-2.4-lz, metric-3.3-tz or metric-3.3-lz");
        } else if (key == "spindle_over") {
            if (val == "clip") s.spindle_over = SpindleOver::Clip;
            else if (val == "refuse") s.spindle_over = SpindleOver::Refuse;
            else bad("not clip or refuse");
        } else if (key == "hw_stop_required") {
            if (flag()) s.hw_stop_required = b;
        } else if (key == "hw_stop_normally_open") {
            if (flag()) s.hw_stop_normally_open = b;
        } else if (key == "link_idle_ms") {
            if (num(200, 60000)) s.link_idle_ms = n;
        } else if (key == "stale_after_s") {
            if (num(2, 3600)) s.stale_after_s = n;
        } else if (key == "stop_retries") {
            if (num(0, 100)) s.stop_retries = n;
        } else if (key == "stop_retry_ms") {
            if (num(200, 10000)) s.stop_retry_ms = n;
        } else if (key == "machine_kind") {
            MachineKind k;
            if (machine_kind_from_text(val, k)) s.machine = k; else bad("not cnc, laser or pnp");
        } else if (key == "tool_bar") {
            if (flag()) s.tool_bar = b;
        } else if (key == "voice_alerts") {
            if (flag()) s.voice_alerts = b;
        } else if (key == "voice_orders") {
            if (flag()) s.voice_orders = b;
        } else if (key == "voice_confirm") {
            if (flag()) s.voice_confirm = b;
        } else if (key == "volume_percent") {
            if (num(0, 100)) s.volume_percent = static_cast<std::uint16_t>(n);
        } else if (key == "sound_finish") {
            if (!parse_notice(val, s.sound_finish)) bad("not off, default or voice:LANG:f|m");
        } else if (key == "sound_tool_change") {
            if (!parse_notice(val, s.sound_tool_change)) bad("not off, default or voice:LANG:f|m");
        } else if (key == "sound_check_ok") {
            if (!parse_notice(val, s.sound_check_ok)) bad("not off, default or voice:LANG:f|m");
        } else if (key == "sound_check_bad") {
            if (!parse_notice(val, s.sound_check_bad)) bad("not off, default or voice:LANG:f|m");
        } else if (key == "sound_stage") {
            if (!parse_notice(val, s.sound_stage)) bad("not off, default or voice:LANG:f|m");
        } else if (key == "jog_steps") {
            if (!detail::to_steps(val, s.jog_steps)) bad("up to 8 distances above 0 and up to 500, increasing", CfgReason::Range);
        } else if (key == "jog_step") {
            double x = 0;
            if (detail::to_double(val, 0.001, 500, x)) s.jog_step = x; else bad("out of range or not a number", CfgReason::Range);
        } else if (key == "jog_continuous") {
            if (flag()) s.jog_continuous = b;
        } else if (key == "jog_speed_slow" || key == "jog_speed_medium" || key == "jog_speed_fast") {
            double x = 0;
            if (!detail::to_double(val, 1, 20000, x)) bad("out of range or not a number", CfgReason::Range);
            else if (key == "jog_speed_slow") s.jog_speed_slow = x;
            else if (key == "jog_speed_medium") s.jog_speed_medium = x;
            else s.jog_speed_fast = x;
        } else if (key == "jog_speed") {
            if (val == "slow") s.jog_speed = JogSpeed::Slow;
            else if (val == "medium") s.jog_speed = JogSpeed::Medium;
            else if (val == "fast") s.jog_speed = JogSpeed::Fast;
            else bad("not slow, medium or fast");
        } else if (key == "jog_chunk_mm") {
            double x = 0;
            if (detail::to_double(val, 0.1, 20, x)) s.jog_chunk_mm = x; else bad("out of range or not a number", CfgReason::Range);
        } else if (key == "jog_clearance_mm") {
            double x = 0;
            if (detail::to_double(val, 0, 100, x)) s.jog_clearance_mm = x; else bad("out of range or not a number", CfgReason::Range);
        } else if (key == "jog_board_z_mm") {
            double x = 0;
            if (detail::to_double(val, 0, 500, x)) s.jog_board_z_mm = x; else bad("out of range or not a number", CfgReason::Range);
        } else if (key == "jog_below_board_mm") {
            double x = 0;
            if (detail::to_double(val, 0, 50, x)) s.jog_below_board_mm = x; else bad("out of range or not a number", CfgReason::Range);
        } else if (key == "jog_block_running") {
            if (flag()) s.jog_block_running = b;
        } else if (key == "jog_limits") {
            if (flag()) s.jog_limits = b;
        } else if (key == "jog_safe_z") {
            if (flag()) s.jog_safe_z = b;
        } else if (key == "jog_send") {
            if (flag()) s.jog_send = b;
        } else if (key == "rack_places") {
            std::vector<int> places;
            if (parse_places(val, places) && !places.empty()) s.rack_places = val; else bad("places from 1 to 14, like 1-14 or 1,2,5-8", CfgReason::Range);
        } else if (key == "rack_check") {
            if (flag()) s.rack_check = b;
        } else if (key == "rack_chain") {
            if (flag()) s.rack_chain = b;
        } else if (key == "stage_window") {
            if (flag()) s.stage_window = b;
        } else if (key == "clock_utc_offset_min") {
            const bool neg = !val.empty() && val[0] == '-';
            if (detail::to_uint(neg ? val.substr(1) : val, 0, neg ? 720u : 840u, n)) s.clock_utc_offset_min = neg ? -static_cast<std::int32_t>(n) : static_cast<std::int32_t>(n);
            else bad("out of range or not a number", CfgReason::Range);
        } else if (key == "settings_contract") {
            if (flag()) s.settings_contract = b;
        } else if (key == "settings_poll_s") {
            if (num(30, 86400)) s.settings_poll_s = n;
        } else if (key == "settings_values") {
            if (flag()) s.settings_values = b;
        } else if (key == "settings_values_poll_s") {
            if (num(5, 3600)) s.settings_values_poll_s = n;
        } else if (key == "settings_write") {
            if (flag()) s.settings_write = b;
        } else if (key == "settings_write_keys") {
            std::vector<std::string> keys;
            if (detail::to_key_list(val, keys)) s.settings_write_keys = val; else bad("up to 32 key names of lower-case letters, digits and underscores, separated by commas", CfgReason::Choice);
        } else if (key == "settings_block_running") {
            if (flag()) s.settings_block_running = b;
        } else if (key == "mic_gain_percent") {
            if (num(0, 100)) s.mic_gain_percent = static_cast<std::uint16_t>(n);
        } else {
            bad("unknown key", CfgReason::Unknown);
        }
    }
    check_server_link(s, problems);
    return s;
}

}  // namespace hmi
