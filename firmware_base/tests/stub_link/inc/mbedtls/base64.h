// =============================================================================
// EH3D-COMMON - firmware_base/tests/stub_link/inc/mbedtls/base64.h
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// A host stand-in for Base64 of mbedTLS.
#pragma once
#include <cstddef>
inline int mbedtls_base64_encode(unsigned char*, std::size_t, std::size_t*, const unsigned char*, std::size_t) { return -1; }
