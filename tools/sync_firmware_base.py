#!/usr/bin/env python3
# =============================================================================
# EH3D-COMMON - tools/sync_firmware_base.py
# Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
# GPL-3.0-or-later - see LICENSE
# =============================================================================
"""Keeps the part of the node firmware that the EH3D node projects share (the settings, the network, the panel's server, the log, the
certificate, the JSON reader...) identical in every one of them.

The node projects (EH3D-NODE-BUNGARD today, the next ones tomorrow; the two touch screens, EH3D-NODE-BUNGARD-HMI and EH3D-NODE-HMI-GUI, share their own part) grow from one base, and a fix made in one used to have to be made in each. The files
they share are kept here, once, in `firmware_base/`, with the name of the project written as placeholders; this tool writes them into every project that uses
them, and `check` says when a copy has drifted (a fix made in one project only). A project keeps its own copy in its own tree, so each builds on its own:
nothing is shared at build time.

    python tools/sync_firmware_base.py check     # exit 1 when a copy differs from the base; --strict also fails when a project's folder is missing (CI)
    python tools/sync_firmware_base.py sync      # write the base into every project that uses each file
    python tools/sync_firmware_base.py import    # (re)make the base from the files of a project: python ... import EH3D-NODE-BUNGARD
    python tools/sync_firmware_base.py import EH3D-NODE-HMI-GUI --only core/session.hpp ...   # take only these files (of the group of the project) into the base
    python tools/sync_firmware_base.py status    # which file goes where

The project's name appears in a shared file in four forms, each with a placeholder: EH3D-NODE-BUNGARD (@PROJECT@), eh3d-node-bungard (@project-@),
eh3d_node_bungard (@project_@) and bungard (@kind@, only where a file says it by hand). A file that says something else in one project than in the others
(a route of the panel, a setting of the machine) is not shared: it stays the project's own.
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
BASE_DIR = HERE.parent / "firmware_base"
MANIFEST = BASE_DIR / "manifest.json"
ROOT = HERE.parent.parent                 # the folder that holds the EH3D repositories

# project -> (EH3D-X, eh3d-x, eh3d_x, x); the forms in this order become the placeholders below
PROJECTS = {
    "EH3D-NODE-BUNGARD": ("EH3D-NODE-BUNGARD", "eh3d-node-bungard", "eh3d_node_bungard", "bungard"),
    "EH3D-NODE-BUNGARD-AUX": ("EH3D-NODE-BUNGARD-AUX", "eh3d-node-bungard-aux", "eh3d_node_bungard_aux", "bungard-aux"),
    "EH3D-NODE-PNP-FEEDER": ("EH3D-NODE-PNP-FEEDER", "eh3d-node-pnp-feeder", "eh3d_node_pnp_feeder", "pnp-feeder"),
    "EH3D-NODE-PNP-HEAD": ("EH3D-NODE-PNP-HEAD", "eh3d-node-pnp-head", "eh3d_node_pnp_head", "pnp-head"),
    # the two touch-screen projects share the flow of a job, the link to the server and the rest of the screen's logic
    "EH3D-NODE-BUNGARD-HMI": ("EH3D-NODE-BUNGARD-HMI", "eh3d-node-bungard-hmi", "eh3d_node_bungard_hmi", "bungard-hmi"),
    "EH3D-NODE-HMI-GUI": ("EH3D-NODE-HMI-GUI", "eh3d-node-hmi-gui", "eh3d_node_hmi_gui", "hmi-gui"),
}
PLACEHOLDERS = ("@PROJECT@", "@project-@", "@project_@", "@kind@")

# The files worth sharing, by their place in a project: the generic part of a node (nothing here says what the node controls).
CANDIDATES = [
    "main/api_shared.cpp", "main/api_shared.hpp", "main/board_ethernet.cpp", "main/board_ethernet.hpp", "main/clock_sync.cpp", "main/clock_sync.hpp",
    "main/entropy.cpp", "main/entropy.hpp", "main/improv_serial.cpp", "main/improv_serial.hpp", "main/log_buffer.cpp", "main/log_buffer.hpp",
    "main/network.cpp", "main/network.hpp", "main/node_guard.cpp", "main/node_guard.hpp", "main/node_store.cpp", "main/node_store.hpp",
    "main/psram_mem.cpp", "main/psram_mem.hpp", "main/task_health.cpp", "main/task_health.hpp", "main/tls_cert.cpp", "main/tls_cert.hpp",
    "main/web_server.hpp",
    "core/admin_sources.hpp", "core/auth.hpp", "core/backoff.hpp", "core/board_mark.hpp", "core/board_s3.hpp", "core/civil_time.hpp", "core/config_common.hpp",
    "core/improv.hpp", "core/json.hpp", "core/memory_budget.hpp", "core/net_text.hpp", "core/netplan.hpp", "core/node_guard.hpp", "core/node_id.hpp",
    "core/node_settings.hpp", "core/semver.hpp", "core/stored_load.hpp", "core/task_health.hpp", "core/web_policy.hpp",
    "tools/pack_panel.py", "tools/check_sdkconfig.py",
    "tests/test_base.cpp", "tests/test_shared.cpp", "tests/test_clock.cpp", "tests/check_task_safety.py",
]

# The files the two touch-screen projects (EH3D-NODE-BUNGARD-HMI and EH3D-NODE-HMI-GUI) share. The gate, the texts, the settings and the screens (app_main.cpp, ui.cpp)
# were each project's own; they are shared now, in their union.
# The bar of the tool changer, the stage notices, the notices, the sound files, the link to the server and the flow of a job (the chaining of the changer) are the same in both screens again.
HMI_CANDIDATES = [
    "core/head_status.hpp", "core/job_bar.hpp", "core/job_memory.hpp","core/job_tools.hpp", "core/lang.hpp", "core/notices.hpp", "core/orientation.hpp", "core/quality.hpp",
    "core/rack.hpp", "core/sdfiles.hpp", "core/server_link.hpp", "core/session.hpp", "core/server_errors.hpp", "core/server_errors_gen.hpp", "core/stage_notice.hpp", "core/stop_latch.hpp", "core/voice.hpp", "core/wav.hpp", "core/workflow.hpp",
    "main/board.hpp", "main/board_p4.cpp", "main/module_p4.h", "main/module_p4.c", "main/touch_gsl3680.cpp", "core/gsl3680.hpp", "tests/test_touch.cpp", "main/server_link.cpp", "main/server_link.hpp", "main/tls_pin.hpp", "tests/test_tls_pin.cpp",
    "tests/test_hmi.cpp", "tests/test_notices.cpp", "tests/test_quality.cpp", "tests/test_workflow.cpp", "tests/test_keyboard.cpp", "tests/test_locales.cpp",
    "tests/test_session.cpp", "tools/gen_server_errors.py", "tools/test_gen_server_errors.py", "main/image_confirm.hpp",
    # the settings, the gate, the keyboard, the texts and the kind of machine are one file for both screens: what only one screen has (the panel that moves the machine by hand, the kinds of machine) is in
    # the file for both, and the screen that does not use it ignores it
    "core/hmi_config.hpp", "core/gate.hpp", "core/keyboard.hpp", "core/status.hpp", "core/ui_text.hpp", "core/locales.hpp", "core/machine.hpp", "core/ops.hpp",
    # generated from the names of the eight languages (locales/names.tsv) by tools/make_locales.py and tools/make_fonts.py, with the literals of both screens: one set of fonts and ranges for the two
    "core/locales_gen.hpp", "core/font_ranges.hpp", "main/fonts/eh3d_font_16.c", "main/fonts/eh3d_font_24.c",
    # the network of the screen (Wi-Fi through the radio module): its rules, its task, its page and the component with and without the radio
    "core/screen_net.hpp", "core/screen_net_text.hpp", "main/screen_net.cpp", "main/screen_net.hpp", "main/ui_net.cpp", "main/ui_net.hpp", "tests/test_screen_net.cpp",
    "net/include/eh3d_radio.hpp", "net/hosted/eh3d_radio/CMakeLists.txt", "net/hosted/eh3d_radio/idf_component.yml", "net/hosted/eh3d_radio/radio_hosted.cpp",
    "net/off/eh3d_radio/CMakeLists.txt", "net/off/eh3d_radio/radio_off.cpp",
] + [f"locales/{n}.tsv" for n in "names".split()]
CANDIDATES_OF = {"EH3D-NODE-BUNGARD-HMI": HMI_CANDIDATES, "EH3D-NODE-HMI-GUI": HMI_CANDIDATES}

# The ESP32-P4 layer (the chip is named by the board, a chip with no radio, the internal Ethernet MAC, the pin of the erase button). These files are shared, but only with the
# projects that have taken it: a project takes it by having its own core/board.hpp (the pin table of its chip, `kChip`, `kHasWifi`, `pin_warning`) next to the base, which the
# shared sources include. A project that has not (its sources still include core/board_s3.hpp) keeps the copy it has until it does; add it to the list of the file here when it does.
# `import` gives these files only these targets (and takes the others away), so `check` and `sync` never ask a project that does not carry the layer for it.
P4_CANDIDATES = [
    "main/network.cpp", "main/entropy.cpp", "main/improv_serial.cpp", "main/api_shared.cpp", "main/node_guard.cpp", "main/board_ethernet_p4.cpp",
    "core/board_mark.hpp", "core/board_p4_pins.hpp", "core/config_common.hpp", "core/node_settings.hpp", "core/factory_button.hpp",
    "tools/check_sdkconfig.py", "tests/test_factory_button.cpp",
]
P4_PROJECTS = ["EH3D-NODE-BUNGARD"]
# The head node of the drilling machine and the nodes of the placement head and of the feeders have their own core/board.hpp (an ESP32-S3 board): they take the sources
# that include it, and no file that only a P4 board needs.
BOARD_PROJECTS = ["EH3D-NODE-BUNGARD-AUX", "EH3D-NODE-PNP-FEEDER", "EH3D-NODE-PNP-HEAD"]
BOARD_FILES = ["main/network.cpp", "main/entropy.cpp", "main/api_shared.cpp", "main/node_guard.cpp",
               "core/board_mark.hpp", "core/config_common.hpp", "core/node_settings.hpp"]
RESTRICTED = {rel: P4_PROJECTS + (BOARD_PROJECTS if rel in BOARD_FILES else []) for rel in P4_CANDIDATES}
CANDIDATES.extend(rel for rel in P4_CANDIDATES if rel not in CANDIDATES)

# The update that EH3D-SERVER sends is taken only by the two nodes of the drilling machine.
RESTRICTED["core/server_update.hpp"] = ["EH3D-NODE-BUNGARD", "EH3D-NODE-BUNGARD-AUX"]
CANDIDATES.append("core/server_update.hpp")


def to_base(text: str, names: tuple[str, ...]) -> str:
    # the longest forms first, so that a short one never eats part of a long one
    for name, placeholder in sorted(zip(names, PLACEHOLDERS), key=lambda p: -len(p[0])):
        if placeholder != "@kind@":
            text = text.replace(name, placeholder)
    return text


def from_base(text: str, names: tuple[str, ...]) -> str:
    for name, placeholder in zip(names, PLACEHOLDERS):
        text = text.replace(placeholder, name)
    return text


def read(path: Path) -> str | None:
    try:
        # a working tree checked out with Windows line ends (autocrlf) is the same file as the one Git stores with Unix line ends
        return path.read_bytes().decode("utf-8").replace("\r\n", "\n")
    except FileNotFoundError:
        return None


def load_manifest() -> dict:
    return json.loads(MANIFEST.read_text(encoding="utf-8")) if MANIFEST.exists() else {"files": {}}


def write_text(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(text.encode("utf-8"))


def command_import(project: str, only: list[str] | None = None, widen: bool = False) -> int:
    if project not in PROJECTS:
        print(f"unknown project {project}; known: {', '.join(PROJECTS)}")
        return 2
    names = PROJECTS[project]
    manifest = load_manifest()
    taken = 0
    group = CANDIDATES_OF.get(project, CANDIDATES)
    # the projects that share this list of files all receive what is imported from one of them
    sharing = [p for p in PROJECTS if CANDIDATES_OF.get(p, CANDIDATES) is group]
    if only:
        unknown = [rel for rel in only if rel not in group]
        if unknown:
            print("not in the group of " + project + ": " + ", ".join(unknown))
            return 2
    for rel in group:
        if only and rel not in only:
            continue
        if rel in RESTRICTED and project not in RESTRICTED[rel]:
            continue   # a project that has not taken the layer of the ESP32-P4 does not give its copy to the base
        source = read(ROOT / project / rel)
        if source is None:
            continue
        write_text(BASE_DIR / rel, to_base(source, names))
        entry = manifest["files"].setdefault(rel, {"targets": {}})
        if rel in RESTRICTED:
            entry["targets"] = {target_project: rel for target_project in RESTRICTED[rel]}
        elif widen or not entry["targets"]:
            # a file the base already has keeps its projects: the others do not carry it
            for target_project in sharing:
                entry["targets"][target_project] = rel
        taken += 1
    BASE_DIR.mkdir(parents=True, exist_ok=True)
    MANIFEST.write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(f"imported {taken} files from {project} into firmware_base/")
    return 0


def command_sync(check_only: bool, strict: bool = False) -> int:
    manifest = load_manifest()
    drift = []
    skipped: set[str] = set()
    written = 0
    for rel, entry in sorted(manifest["files"].items()):
        base = read(BASE_DIR / rel)
        if base is None:
            drift.append(f"firmware_base/{rel} is missing")
            continue
        for project, target in entry["targets"].items():
            if not (ROOT / project).is_dir():
                skipped.add(project)   # CI has this repository alone: there is nothing to compare with
                continue
            names = PROJECTS[project]
            want = from_base(base, names)
            path = ROOT / project / target
            have = read(path)
            if have == want:
                continue
            if check_only:
                drift.append(f"{project}/{target} differs from firmware_base/{rel}")
            else:
                write_text(path, want)
                written += 1
    if check_only:
        for line in drift:
            print("  DRIFT", line)
        for project in sorted(skipped):
            print(f"  (skipped {project}: its folder is not next to this repository)")
        if strict and skipped:
            # the CI clones every project next to this repository: a project that is not there is not compared, and that must not pass unseen
            print("  FAIL --strict: " + ", ".join(sorted(skipped)) + " not found next to this repository")
            return 1
        print("FIRMWARE_BASE=" + ("PASS" if not drift else "FAIL"))
        return 0 if not drift else 1
    for line in drift:
        print("  PROBLEM", line)
    print(f"wrote {written} files")
    return 0 if not drift else 1


def command_status() -> int:
    manifest = load_manifest()
    for rel, entry in sorted(manifest["files"].items()):
        print(f"{rel:36s} -> {', '.join(sorted(entry['targets']))}")
    print(f"{len(manifest['files'])} shared files")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Keeps the shared part of the node firmware identical in every project")
    parser.add_argument("command", choices=["check", "sync", "import", "status"])
    parser.add_argument("project", nargs="?", default="EH3D-NODE-BUNGARD", help="for import: the project whose files become the base")
    parser.add_argument("--only", nargs="+", metavar="FILE", help="for import: take only these files of the group of the project (a file that the base has and a project changed alone)")
    parser.add_argument("--widen", action="store_true", help="for import: give a file the base already has to every project of its group too")
    parser.add_argument("--strict", action="store_true", help="for check: a project whose folder is not next to this repository is a failure (CI), not a skip")
    args = parser.parse_args()
    if args.command == "check":
        return command_sync(True, args.strict)
    if args.command == "sync":
        return command_sync(False)
    if args.command == "import":
        return command_import(args.project, args.only, args.widen)
    return command_status()


if __name__ == "__main__":
    sys.exit(main())
