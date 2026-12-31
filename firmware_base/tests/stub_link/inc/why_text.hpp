// =============================================================================
// EH3D-COMMON - firmware_base/tests/stub_link/inc/why_text.hpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// A host stand-in for core/why_text.hpp, which each screen keeps of its own: the reasons the flow of a job gives.
#pragma once

namespace hmi {
namespace reasons {

inline constexpr const char* kNotAJobFile = "only drilling, routing and G-code files can be sent as a job from the card";
inline constexpr const char* kEmptyFile = "the file is empty";
inline constexpr const char* kNotStopped = "the job is not stopped";
inline constexpr const char* kOldServerNoFile = "the server is an old one and this screen has no file to send again";
inline constexpr const char* kNothingToGoOn = "there is nothing to go on from";
inline constexpr const char* kJobRunning = "a job is running, so the file cannot be changed";

}  // namespace reasons
}  // namespace hmi
