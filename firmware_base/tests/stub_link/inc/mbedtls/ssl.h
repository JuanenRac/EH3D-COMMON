// =============================================================================
// EH3D-COMMON - firmware_base/tests/stub_link/inc/mbedtls/ssl.h
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// A host stand-in for the TLS settings of mbedTLS.
#pragma once
#include <cstdint>

#include "x509_crt.h"

struct mbedtls_ssl_config {};
#define MBEDTLS_SSL_VERIFY_REQUIRED 2
inline void mbedtls_ssl_conf_authmode(mbedtls_ssl_config*, int) {}
inline void mbedtls_ssl_conf_verify(mbedtls_ssl_config*, int (*)(void*, mbedtls_x509_crt*, int, std::uint32_t*), void*) {}
