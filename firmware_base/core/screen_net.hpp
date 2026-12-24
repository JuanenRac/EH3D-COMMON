// =============================================================================
// @PROJECT@ - core/screen_net.hpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - core/screen_net.hpp: the rules of the network of the screen, with no hardware in them so they are tested on a computer: which link is used (the cable when the board
// has a port and a cable is in it, else Wi-Fi with a stored network), which network names and passwords are accepted, what the `wifi` command of the serial console means and how long the
// screen waits before it tries to join again. Nothing here logs or returns a password.
#pragma once

#include <cstddef>
#include <cstdint>
#include <string>
#include <vector>

namespace hmi {
namespace net {

/// What the board (and the image built for it) can do.
struct Hardware {
    bool ethernet = false;  // a wired port with its driver in this image
    bool radio = false;     // a Wi-Fi radio with its driver in this image
};

enum class Link { None, Ethernet, Wifi };

/// The cable wins while it is in; without it, Wi-Fi when the operator has given a network.
inline Link choose_link(const Hardware& hw, bool cable_in, bool network_stored) {
    if (hw.ethernet && cable_in) return Link::Ethernet;
    if (hw.radio && network_stored) return Link::Wifi;
    return Link::None;
}

enum class Credentials { Ok, BadName, BadPassword };

/// A name of 1 to 32 bytes with no control character. A password of 8 to 63 printable ASCII characters or 64 hex digits (the key itself), or nothing for an open network.
inline Credentials check_credentials(const std::string& name, const std::string& password) {
    if (name.empty() || name.size() > 32) return Credentials::BadName;
    for (const char c : name) {
        const unsigned char u = static_cast<unsigned char>(c);
        if (u < 0x20 || u == 0x7F) return Credentials::BadName;
    }
    if (password.empty()) return Credentials::Ok;
    if (password.size() < 8 || password.size() > 64) return Credentials::BadPassword;
    for (const char c : password) {
        const unsigned char u = static_cast<unsigned char>(c);
        if (u < 0x20 || u > 0x7E) return Credentials::BadPassword;
        if (password.size() == 64 && !((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F'))) return Credentials::BadPassword;
    }
    return Credentials::Ok;
}

enum class Verb { Help, Status, Set, Forget };

struct Command {
    Verb verb = Verb::Help;
    std::string name;
    std::string password;
};

/// The words after `wifi` on the serial console: `status`, `set <name> [password]` or `forget`. Anything else (also too many words: a name with a space goes in quotes) is `Help`.
inline Command parse_command(const std::vector<std::string>& words) {
    Command c;
    if (words.size() == 1 && words[0] == "status") c.verb = Verb::Status;
    else if (words.size() == 1 && words[0] == "forget") c.verb = Verb::Forget;
    else if ((words.size() == 2 || words.size() == 3) && words[0] == "set") {
        c.verb = Verb::Set;
        c.name = words[1];
        if (words.size() == 3) c.password = words[2];
    }
    return c;
}

/// The wait before the next try to join, after `failures` in a row: 1, 2, 4, 8, 16 and then 30 seconds. The screen never gives up.
inline std::uint32_t retry_wait_ms(unsigned failures) {
    if (failures <= 1) return 1000;
    if (failures >= 6) return 30000;
    return 1000u << (failures - 1);
}

/// What the screen says about the network.
enum class Status { NoRadio, NotSet, Joining, Joined, Failed };

}  // namespace net
}  // namespace hmi
