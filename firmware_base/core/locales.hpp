// =============================================================================
// @PROJECT@ - core/locales.hpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - core/locales.hpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D). GPL-3.0-or-later.
// The names of the texts of the screen and of the languages. The eight languages of the project have their texts in the tables of ui_text.hpp and quality.hpp, so no language reads a file of the folder `locales` any more. Every text of the screen has a key (the names below, in the order of the enums T of
// ui_text.hpp and Q of quality.hpp, then the words of the findings of the analyser); locales_gen.hpp holds the name of every language in itself (the selector of the settings).
#pragma once

#include <cstddef>

#include "lang.hpp"

namespace hmi {

constexpr std::size_t kUiKeyCount = 141;
constexpr std::size_t kQualityKeyCount = 19;
constexpr std::size_t kFindingKeyCount = 18;
constexpr std::size_t kKeyCount = kUiKeyCount + kQualityKeyCount + kFindingKeyCount;

/// The name of every key, as the files of `locales` write it: `ui.` for T, `q.` for Q and `f.` for the code of a finding.
inline constexpr const char* const kKeyNames[kKeyCount] = {
    "ui.Viewer", "ui.Job", "ui.Machine", "ui.Settings", "ui.Fleet", "ui.Start", "ui.Pause", "ui.Stop", "ui.Home", "ui.Confirm", "ui.Cancel", "ui.Armed", "ui.NotArmed",
    "ui.StopPressed", "ui.AckRelease", "ui.Language", "ui.Voice", "ui.Brightness", "ui.Volume", "ui.JogX", "ui.JogY", "ui.JogZ", "ui.Spindle", "ui.AskMove", "ui.AskSpindle",
    "ui.WhyHardwareStop", "ui.WhyNotArmed", "ui.WhyVoiceOff", "ui.WhyNoStop", "ui.WhySpindle", "ui.Feed", "ui.Progress", "ui.Tool", "ui.Jog", "ui.Holes", "ui.Cuts", "ui.SpindleCut", "ui.WhySpindleFast", "ui.Resume", "ui.Stopped", "ui.Next", "ui.ResumedFrom", "ui.ToolChanged", "ui.BoardTooBig", "ui.Failed",
    "ui.OrdStart", "ui.OrdPause", "ui.OrdResume", "ui.OrdToolChanged", "ui.OrdHome", "ui.OrdStop", "ui.CancelsIn", "ui.LinkOk", "ui.LinkLost", "ui.LinkOther", "ui.LinkOld", "ui.Firmware", "ui.CfgLine", "ui.CfgMore", "ui.CfgNoFile", "ui.CfgNotPair", "ui.CfgRange", "ui.CfgOnOff", "ui.CfgChoice", "ui.CfgToken", "ui.CfgUnknown", "ui.CfgNotLocal", "ui.CfgNoPin", "ui.SrvNone", "ui.SrvSilent", "ui.SrvOther", "ui.NoteStopFail", "ui.NoteStopRefused", "ui.NoteStopSent", "ui.NoteStopLost", "ui.NoteNoJobToStop", "ui.NoteMoveNoLink", "ui.NoteBusy", "ui.NoteNothingToSend", "ui.NoteOldServer", "ui.NoteOk", "ui.NoteFollowing", "ui.NoteNoJobReady", "ui.NoteGoingOn", "ui.NoteFile", "ui.NoteUnreadable", "ui.NoteAllOff", "ui.NoteStopDropped", "ui.ErrClient", "ui.ErrTooLong", "ui.ErrBroke", "ui.ErrSend", "ui.WfKind", "ui.WfEmpty", "ui.WfOldNoFile", "ui.WfNothing", "ui.OrientAuto", "ui.OrientLandscape", "ui.OrientPortrait", "ui.OverClip", "ui.OverRefuse",
    "ui.Tools", "ui.TimeLeft", "ui.EstTime", "ui.AtcAuto", "ui.AtcByHand", "ui.PutTool", "ui.WarnTiny", "ui.WarnFar", "ui.WarnScale", "ui.WarnCourse", "ui.WfRunning", "ui.Elapsed", "ui.EndsAt", "ui.Routed", "ui.Changes", "ui.StageDone", "ui.FollowRouting", "ui.BoardOut", "ui.JogLimit", "ui.JogRaise", "ui.WhyJobRunning", "ui.Continuous", "ui.RackTitle", "ui.RackNoSlot", "ui.RackShared", "ui.RackUndefined", "ui.RackNotChained", "ui.WhyNoSpindleHere", "ui.SrvDegraded", "ui.ResumeStarts", "ui.ResumeRefused", "ui.PowerStarts", "ui.PlungeStarts", "ui.HeldClear", "ui.HeldPower", "ui.HeldPlunge", "ui.JogUnknown", "ui.CfgLocalTls", "ui.JogNoTable", "ui.JobEndUnknown",
    "q.Title", "q.Light", "q.LightOff", "q.CheckNow", "q.Checking", "q.VerdictOk", "q.VerdictNotOk", "q.VerdictUnknown", "q.NotChecked", "q.HoleWidth", "q.HoleNone", "q.Profile",
    "q.Standard", "q.FinePitch", "q.Prototype", "q.Calibrate", "q.HolesOk", "q.ChannelWidth", "q.NeedServer",
    "f.hole_missing", "f.hole_wrong_size", "f.hole_off_centre", "f.hole_not_round", "f.hole_debris", "f.hole_out_of_view", "f.mill_no_channels", "f.mill_too_narrow", "f.mill_too_wide",
    "f.mill_pinched", "f.mill_uneven", "f.image_too_dark", "f.image_too_bright", "f.image_low_contrast", "f.image_blurry", "f.not_calibrated", "f.nothing_to_check", "f.no_expected_holes",
};

}  // namespace hmi

#include "locales_gen.hpp"

namespace hmi {

/// The text of a key in a language that is read from a file: null for every language of the project (the eight have their texts in the tables) and for a key that does not exist.
inline const char* locale_text(Lang, std::size_t) { return nullptr; }

/// The name of a language in itself, for the selector of the settings (English, Español, ... 日本語).
inline const char* lang_name(Lang l) { return gen::kLangNames[static_cast<std::size_t>(l)]; }

/// A text of the screen: the one of the table of eight for the language (it falls back to itself).
inline const char* translated(Lang l, std::size_t key, const Row& row) {
    if (const char* s = locale_text(l, key)) return s;
    return pick(row, l);
}

}  // namespace hmi
