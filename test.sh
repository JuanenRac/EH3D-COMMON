#!/usr/bin/env bash
# =============================================================================
# EH3D-COMMON - test.sh
# Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
# GPL-3.0-or-later - see LICENSE
# =============================================================================
# The checks of the Rust CI: the format, the lints and the tests. The version is never changed.
cd "$(dirname "$0")" || exit 1
cargo fmt --all --check && cargo ci-lint && cargo ci-test
