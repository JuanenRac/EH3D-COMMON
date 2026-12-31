// =============================================================================
// EH3D-COMMON - firmware_base/tests/stub_link/inc/mbedtls/pk.h
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// A host stand-in for the keys of mbedTLS.
#pragma once
#include "x509_crt.h"
inline int mbedtls_pk_write_pubkey_der(const mbedtls_pk_context*, unsigned char*, std::size_t) { return -1; }
