// =============================================================================
// EH3D-COMMON - firmware_base/tests/stub_link/inc/mbedtls/x509_crt.h
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// A host stand-in for the certificates of mbedTLS: the link test never opens HTTPS.
#pragma once
#include <cstddef>
#include <cstdint>

struct mbedtls_pk_context {};
struct mbedtls_x509_buf {
    unsigned char* p;
    std::size_t len;
};
struct mbedtls_x509_crt {
    mbedtls_x509_buf raw;
    mbedtls_pk_context pk;
    mbedtls_x509_crt* next;
};
#define MBEDTLS_X509_BADCERT_CN_MISMATCH 0x04
#define MBEDTLS_X509_BADCERT_NOT_TRUSTED 0x08
inline void mbedtls_x509_crt_init(mbedtls_x509_crt*) {}
inline void mbedtls_x509_crt_free(mbedtls_x509_crt*) {}
inline int mbedtls_x509_crt_parse_der(mbedtls_x509_crt*, const unsigned char*, std::size_t) { return -1; }
inline int mbedtls_x509_crt_verify(mbedtls_x509_crt*, mbedtls_x509_crt*, void*, const char*, std::uint32_t*, void*, void*) { return -1; }
