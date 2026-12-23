// =============================================================================
// @PROJECT@ - main/tls_pin.hpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - main/tls_pin.hpp: the certificate check of HTTPS with a pinned key. It needs mbedTLS and no hardware, so it is tested on a computer
// with real certificate chains (tests/test_tls_pin.cpp). GPL-3.0-or-later.
#pragma once
#include <cstdint>
#include <string>

#include "mbedtls/base64.h"
#include "mbedtls/pk.h"
#include "mbedtls/sha256.h"
#include "mbedtls/x509_crt.h"

#include "../core/session.hpp"

namespace hmi {

/// Whether the SubjectPublicKeyInfo of `crt` has the SHA-256 `pin` (base64).
inline bool cert_key_is(mbedtls_x509_crt& crt, const std::string& pin) {
    unsigned char der[600];   // an RSA-4096 key takes 550 bytes
    const int n = mbedtls_pk_write_pubkey_der(&crt.pk, der, sizeof der);   // written at the END of the buffer
    if (n <= 0) return false;
    unsigned char hash[32];
    mbedtls_sha256(der + sizeof der - n, static_cast<size_t>(n), hash, 0);
    unsigned char b64[48];
    size_t len = 0;
    if (mbedtls_base64_encode(b64, sizeof b64, &len, hash, sizeof hash) != 0) return false;
    return pin.size() == len && pin.compare(0, len, reinterpret_cast<const char*>(b64), len) == 0;
}

/// Whether the certificate a server presents (`leaf`, followed by the others it sent) is proved by the pin. A certificate of the chain that only CARRIES the pinned key proves nothing: it is
/// public and anybody can send it after a certificate of their own. So the key of the server's certificate is the pinned one (the handshake proves that the server holds it), or its signatures
/// lead to a certificate of the chain with the pinned key, taken as the only authority.
inline bool chain_proves_pin(mbedtls_x509_crt& leaf, const std::string& pin) {
    if (cert_key_is(leaf, pin)) return true;
    for (mbedtls_x509_crt* c = leaf.next; c != nullptr; c = c->next) {
        if (!cert_key_is(*c, pin)) continue;
        mbedtls_x509_crt anchor;   // a copy of that one certificate: the list the server sent stays untrusted
        mbedtls_x509_crt_init(&anchor);
        std::uint32_t found = 0;
        const bool proved = mbedtls_x509_crt_parse_der(&anchor, c->raw.p, c->raw.len) == 0 && mbedtls_x509_crt_verify(&leaf, &anchor, nullptr, nullptr, &found, nullptr, nullptr) == 0;
        mbedtls_x509_crt_free(&anchor);
        if (proved) return true;
    }
    return false;
}

/// The verify callback of mbedTLS (`context` is the std::string of the pin). It is called from the top of the chain down to the leaf (depth 0). The pin takes the place of the trust in an
/// authority and of the name; what else mbedTLS found (expired, weak signature or key, wrong use of the key) still refuses the chain, and the leaf is trusted only if the pin proves it.
inline int verify_pinned_chain(void* context, mbedtls_x509_crt* crt, int depth, std::uint32_t* flags) {
    const std::string& pin = *static_cast<const std::string*>(context);
    const bool proved = depth == 0 && chain_proves_pin(*crt, pin);
    *flags = pin_flags(*flags, MBEDTLS_X509_BADCERT_NOT_TRUSTED | MBEDTLS_X509_BADCERT_CN_MISMATCH, MBEDTLS_X509_BADCERT_NOT_TRUSTED, depth == 0, proved);
    return 0;
}

}  // namespace hmi
