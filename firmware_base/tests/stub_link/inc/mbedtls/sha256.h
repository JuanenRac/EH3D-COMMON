// =============================================================================
// EH3D-COMMON - firmware_base/tests/stub_link/inc/mbedtls/sha256.h
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// A host stand-in for SHA-256 of mbedTLS.
#pragma once
#include <cstddef>
inline int mbedtls_sha256(const unsigned char*, std::size_t, unsigned char*, int) { return -1; }
