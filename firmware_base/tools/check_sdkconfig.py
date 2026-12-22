#!/usr/bin/env python3
# =============================================================================
# @PROJECT@ - tools/check_sdkconfig.py
# Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
# GPL-3.0-or-later - see LICENSE
# =============================================================================
# @PROJECT@ - says whether the sdkconfig a build produced really carries what sdkconfig.defaults asks for.
# Copyright (C) 2026 JuanenRac (Electro Hobby 3D). GPL-3.0-or-later.
#
# ESP-IDF reads sdkconfig.defaults only for the symbols that its generated sdkconfig does not have yet: a build directory (.compile/<profile>/sdkconfig, build/<profile>/sdkconfig) made before a
# line was added or changed keeps the old value, and nothing says so. Run this after a build (or before: it reads what is there):
#
#     python tools/check_sdkconfig.py                 # every generated sdkconfig under .compile/ and build/
#     python tools/check_sdkconfig.py path/to/sdkconfig
#     python tools/check_sdkconfig.py --self-test
#
# Exit 0 when every line of sdkconfig.defaults (and of sdkconfig.board.<board> of the profile) holds in the generated file; 1 with the lines that differ (delete that build directory and build
# again); 2 when there is nothing to check. A symbol that the generated file does not mention at all is reported too: the Kconfig that defines it was not part of that build, or it was dropped.
from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SET = re.compile(r"^(CONFIG_[A-Za-z0-9_]+)=(.*)$")
UNSET = re.compile(r"^# (CONFIG_[A-Za-z0-9_]+) is not set$")


def wanted(path: Path) -> dict[str, str]:
    """The symbols a defaults file asks for: value as written (`n` is kept as `n`)."""
    found: dict[str, str] = {}
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        line = line.strip()
        match = SET.match(line)
        if match:
            found[match.group(1)] = match.group(2).strip()
    return found


def generated(path: Path) -> dict[str, str]:
    """The symbols of a generated sdkconfig: the value, or `n` for "is not set"."""
    found: dict[str, str] = {}
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        line = line.strip()
        match = SET.match(line)
        if match:
            found[match.group(1)] = match.group(2).strip()
            continue
        match = UNSET.match(line)
        if match:
            found[match.group(1)] = "n"
    return found


def differences(asked: dict[str, str], made: dict[str, str]) -> list[str]:
    out = []
    for symbol, value in sorted(asked.items()):
        if symbol not in made:
            if value != "n":
                out.append(f"{symbol}={value}: not in the generated file")
        elif made[symbol] != value:
            out.append(f"{symbol}: asked {value}, generated {made[symbol]}")
    return out


def profile_of(sdkconfig: Path) -> str:
    """`s3-eth` -> `s3-eth`; `s3-wifi` -> `s3-wifi`; `p4-eth` -> `p4-eth`; anything else -> ''."""
    match = re.search(r"(s3-eth|s3-wifi|p4-eth)$", sdkconfig.parent.name)
    return match.group(1) if match else ""


def chip_of(board: str) -> str:
    """The chip of a board comes from its name: `s3-*` is the ESP32-S3, `p4-*` the ESP32-P4 (the same rule as tools/build_node.sh and the firmware workflow)."""
    return {"s3": "esp32s3", "p4": "esp32p4"}.get(board[:2], "")


def defaults_files(board: str) -> list[Path]:
    """The files of defaults of a board, in the order the build reads them: the common ones, those of its chip, those of the board."""
    files = [ROOT / "sdkconfig.defaults"]
    chip = chip_of(board)
    if chip:
        files.append(ROOT / f"sdkconfig.defaults.{chip}")
    if board:
        files.append(ROOT / f"sdkconfig.board.{board}")
    return [path for path in files if path.exists()]


def check(sdkconfig: Path) -> list[str]:
    asked: dict[str, str] = {}
    for path in defaults_files(profile_of(sdkconfig)):
        asked.update(wanted(path))
    return differences(asked, generated(sdkconfig))


def self_test() -> int:
    asked = {"CONFIG_A": "y", "CONFIG_B": "n", "CONFIG_C": "4096", "CONFIG_D": "y"}
    made = {"CONFIG_A": "y", "CONFIG_B": "n", "CONFIG_C": "16384"}
    got = differences(asked, made)
    assert got == ["CONFIG_C: asked 4096, generated 16384", "CONFIG_D=y: not in the generated file"], got
    assert differences({"CONFIG_X": "n"}, {}) == []   # an unset symbol that the build never heard of is the same thing
    assert profile_of(Path("x/.compile/s3-eth/sdkconfig")) == "s3-eth"
    assert profile_of(Path("x/build/foo/sdkconfig")) == ""
    assert profile_of(Path("x/build/p4-eth/sdkconfig")) == "p4-eth"
    assert chip_of("s3-wifi") == "esp32s3" and chip_of("p4-eth") == "esp32p4" and chip_of("") == ""
    print("check_sdkconfig self-test passed")
    return 0


def main(argv: list[str]) -> int:
    if "--self-test" in argv:
        return self_test()
    paths = [Path(a) for a in argv if not a.startswith("--")]
    if not paths:
        for folder in (".compile", "build"):
            paths += sorted((ROOT / folder).glob("*/sdkconfig")) if (ROOT / folder).is_dir() else []
    if not paths:
        print("no generated sdkconfig found (build first, or give its path)")
        return 2
    failed = False
    for path in paths:
        problems = check(path)
        if problems:
            failed = True
            print(f"{path}: {len(problems)} line(s) of sdkconfig.defaults are not what was built (delete this build directory and build again):")
            for problem in problems:
                print("  " + problem)
        else:
            print(f"{path}: every line of sdkconfig.defaults holds")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
