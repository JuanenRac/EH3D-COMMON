// =============================================================================
// @PROJECT@ - tests/test_tls_pin.cpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - host test of the pinned key of HTTPS (main/tls_pin.hpp) with real certificate chains and the real chain check of mbedTLS, as the TLS
// handshake calls it (no authority list, the pin decides). The certificates below are public ones made only for this test; no private key is kept.
#include <cstdio>
#include <cstring>
#include <initializer_list>
#include <string>

#include "../main/tls_pin.hpp"

static const char kCert_ca[] =
    "-----BEGIN CERTIFICATE-----\n"
    "MIIBiDCCAS+gAwIBAgIUC8CzbH2P+6xmSrQ4BzpLrAiUdRswCgYIKoZIzj0EAwIw\n"
    "GTEXMBUGA1UEAwwOVGVzdCBBdXRob3JpdHkwIBcNMjYxMjIzMDU0MjIwWhgPMjEw\n"
    "MDExMjUwNTQyMjBaMBkxFzAVBgNVBAMMDlRlc3QgQXV0aG9yaXR5MFkwEwYHKoZI\n"
    "zj0CAQYIKoZIzj0DAQcDQgAENkbg+Mj8VKKDcEm1Gh/xlsiQOW0gqPs3u1MIZ+PC\n"
    "0ILjYMIDic3U1o53X3qHT2MT5+Tszu0gqzG7Cdg58nJe4qNTMFEwHQYDVR0OBBYE\n"
    "FN8Sp/BtSzdZruPWXkTx9R5fEL0MMB8GA1UdIwQYMBaAFN8Sp/BtSzdZruPWXkTx\n"
    "9R5fEL0MMA8GA1UdEwEB/wQFMAMBAf8wCgYIKoZIzj0EAwIDRwAwRAIgeK5mZDHC\n"
    "LJ/MIHbE4HtfsR6/ymZ+M6n0l6lBjYMl4eUCIF3P5scRbelT2cjsjOM/fQFTeN2a\n"
    "mzJCSom0VFZCm3lV\n"
    "-----END CERTIFICATE-----\n";
static const char kCert_inter[] =
    "-----BEGIN CERTIFICATE-----\n"
    "MIIBjDCCATKgAwIBAgIUfIojqtmDAfdA4/mIEQJxNfsFKzgwCgYIKoZIzj0EAwIw\n"
    "GTEXMBUGA1UEAwwOVGVzdCBBdXRob3JpdHkwIBcNMjYxMjIzMDU0MjIwWhgPMjEw\n"
    "MDExMjUwNTQyMjBaMBwxGjAYBgNVBAMMEVRlc3QgSW50ZXJtZWRpYXRlMFkwEwYH\n"
    "KoZIzj0CAQYIKoZIzj0DAQcDQgAEsGDAZchCqGJGyVAoQE1HmsTvqlPuyKGKS1Sz\n"
    "10b9rT9qiV1yA8atdxfAi2DnPBTWBUVwcVnZsgutXvkqROmJnqNTMFEwDwYDVR0T\n"
    "AQH/BAUwAwEB/zAdBgNVHQ4EFgQUqEpgSmZpFMrKij8+7n8UFzT6ReUwHwYDVR0j\n"
    "BBgwFoAU3xKn8G1LN1mu49ZeRPH1Hl8QvQwwCgYIKoZIzj0EAwIDSAAwRQIhAPJH\n"
    "KjUa676bBjT403L+72GAaMlelsbppqeI73/7btpUAiB2UHsAqzzEDfDiRYrQvdS1\n"
    "aMMkSX6XN2CL8ca9I8IKdQ==\n"
    "-----END CERTIFICATE-----\n";
static const char kCert_leaf[] =
    "-----BEGIN CERTIFICATE-----\n"
    "MIIBkjCCATmgAwIBAgIUfIojqtmDAfdA4/mIEQJxNfsFKzkwCgYIKoZIzj0EAwIw\n"
    "GTEXMBUGA1UEAwwOVGVzdCBBdXRob3JpdHkwIBcNMjYxMjIzMDU0MjIwWhgPMjEw\n"
    "MDExMjUwNTQyMjBaMBQxEjAQBgNVBAMMCWVoM2QudGVzdDBZMBMGByqGSM49AgEG\n"
    "CCqGSM49AwEHA0IABJ8WUcPlD/48s/Huky0+YqRApI2e2qTZZzh7WtNz5kBbsViA\n"
    "a4ALLqkKDkDZDfmiz9Yci5+khM49AkeAQsWCUZSjYjBgMAkGA1UdEwQCMAAwEwYD\n"
    "VR0lBAwwCgYIKwYBBQUHAwEwHQYDVR0OBBYEFA4++qenAJu10YhSNS7cs9zXPW5v\n"
    "MB8GA1UdIwQYMBaAFN8Sp/BtSzdZruPWXkTx9R5fEL0MMAoGCCqGSM49BAMCA0cA\n"
    "MEQCIClvFQ430RR0BOo4v96EqdB5W7UlMl97PIsW4xVkiFmhAiBgXFa7nyT40dJU\n"
    "fq9Fe71pR1jX5KYbO8eB8EEjghQ+Zw==\n"
    "-----END CERTIFICATE-----\n";
static const char kCert_deep[] =
    "-----BEGIN CERTIFICATE-----\n"
    "MIIBljCCATygAwIBAgIURcOZWfNF7hQYjuYULFemKGluRgYwCgYIKoZIzj0EAwIw\n"
    "HDEaMBgGA1UEAwwRVGVzdCBJbnRlcm1lZGlhdGUwIBcNMjYxMjIzMDU0MjIxWhgP\n"
    "MjEwMDExMjUwNTQyMjFaMBQxEjAQBgNVBAMMCWVoM2QudGVzdDBZMBMGByqGSM49\n"
    "AgEGCCqGSM49AwEHA0IABLH82yX0cUvn0erXWapg8KwL8kgZfm2h+xbhVDoNshn+\n"
    "crpJmhCOV8EHonU1MT1vgpCUtDNJxZ6cqEisqa+hz8KjYjBgMAkGA1UdEwQCMAAw\n"
    "EwYDVR0lBAwwCgYIKwYBBQUHAwEwHQYDVR0OBBYEFH/X7KcwPf5Eu95+ShkyJI6q\n"
    "F2EYMB8GA1UdIwQYMBaAFKhKYEpmaRTKyoo/Pu5/FBc0+kXlMAoGCCqGSM49BAMC\n"
    "A0gAMEUCIQDHQ+lFlIiVP5iCLq59moNW9XO1CvTGvevQJNPCnRptOAIgF+c2dkrm\n"
    "PZu1kJXu7NIRY9Xdl6Ik+QffQDry+67yH+8=\n"
    "-----END CERTIFICATE-----\n";
static const char kCert_self[] =
    "-----BEGIN CERTIFICATE-----\n"
    "MIIBfzCCASWgAwIBAgIUe9URQEw+LkWqF6XQdpZbzvCBnpgwCgYIKoZIzj0EAwIw\n"
    "FDESMBAGA1UEAwwJZWgzZC50ZXN0MCAXDTI2MTIyMzA1NDIyMVoYDzIxMDAxMTI1\n"
    "MDU0MjIxWjAUMRIwEAYDVQQDDAllaDNkLnRlc3QwWTATBgcqhkjOPQIBBggqhkjO\n"
    "PQMBBwNCAASSOLuH9Szfr1qCQh54zXZapLCZ/uHnsCpqQa3eyPQsz+tLDfpQbtXb\n"
    "ZLi1OKo8nqTQO7cRn3fUmRJn1BihH8Cgo1MwUTAdBgNVHQ4EFgQUzHaXQ6XqZIEo\n"
    "IefVFuGS+M/9e0MwHwYDVR0jBBgwFoAUzHaXQ6XqZIEoIefVFuGS+M/9e0MwDwYD\n"
    "VR0TAQH/BAUwAwEB/zAKBggqhkjOPQQDAgNIADBFAiAegg7RPuFopV3+/VK5zqSJ\n"
    "s8kxQbc55S8dQmX5anWEhAIhAMbE8u70eUabsq9c8VwMuW47v1n2/gJGlwq4hHbQ\n"
    "PXf5\n"
    "-----END CERTIFICATE-----\n";
static const char kCert_other[] =
    "-----BEGIN CERTIFICATE-----\n"
    "MIIBizCCATGgAwIBAgIUW9f5pGmQ2QRqJMV5upkp4BDo3WEwCgYIKoZIzj0EAwIw\n"
    "GjEYMBYGA1UEAwwPT3RoZXIgQXV0aG9yaXR5MCAXDTI2MTIyMzA1NDIyMVoYDzIx\n"
    "MDAxMTI1MDU0MjIxWjAaMRgwFgYDVQQDDA9PdGhlciBBdXRob3JpdHkwWTATBgcq\n"
    "hkjOPQIBBggqhkjOPQMBBwNCAATqGjpkJ37n+SuT9bDNlaBhXVRXNpC6Yl5pdgcX\n"
    "kYDiGHeV1Hq+DdyAGyc8kD8SFOR1tGmTJYFmSid9TevHXurpo1MwUTAdBgNVHQ4E\n"
    "FgQUpe/rU0ny3Wss58QWZltEAYlpplwwHwYDVR0jBBgwFoAUpe/rU0ny3Wss58QW\n"
    "ZltEAYlpplwwDwYDVR0TAQH/BAUwAwEB/zAKBggqhkjOPQQDAgNIADBFAiEAnzzw\n"
    "cSSQxTO4SthXSoMMT/aFWRPUnMTpDehHPpriQ3QCIBypOTJCRlCLi1RE0+iUX1zt\n"
    "1Q1l5boiFX8C9QP23W91\n"
    "-----END CERTIFICATE-----\n";
static const char kCert_forged[] =
    "-----BEGIN CERTIFICATE-----\n"
    "MIIBkzCCATmgAwIBAgIUFJ6eTcI1lHakw1/AiGIlp31iwYUwCgYIKoZIzj0EAwIw\n"
    "GTEXMBUGA1UEAwwOVGVzdCBBdXRob3JpdHkwIBcNMjYxMjIzMDU0MjIxWhgPMjEw\n"
    "MDExMjUwNTQyMjFaMBQxEjAQBgNVBAMMCWVoM2QudGVzdDBZMBMGByqGSM49AgEG\n"
    "CCqGSM49AwEHA0IABAw1fBOvvRWOuFGpgeQNY6GEpbbWeDOszpbJX6wPiNCzzOv4\n"
    "WSCdfKf3vcu1COdId4/EV7xAt1ZFZQazyO3RCuijYjBgMAkGA1UdEwQCMAAwEwYD\n"
    "VR0lBAwwCgYIKwYBBQUHAwEwHQYDVR0OBBYEFMcFveVfxchXhmfk6CE2mtqwXac0\n"
    "MB8GA1UdIwQYMBaAFNHACeI0dIf9RYILLy3WrkgkZ4yjMAoGCCqGSM49BAMCA0gA\n"
    "MEUCIQDlozUFyphgr+VKybkmFKjG5QmqGrSiYMTFvIpPdIMa9wIgT3LW4bjD4lU/\n"
    "JgXxb8RLZxijU9C2ygsO8Jl23DwL3qw=\n"
    "-----END CERTIFICATE-----\n";
static const char kCert_forged_self[] =
    "-----BEGIN CERTIFICATE-----\n"
    "MIIBjTCCATSgAwIBAgIUFJ6eTcI1lHakw1/AiGIlp31iwYYwCgYIKoZIzj0EAwIw\n"
    "FDESMBAGA1UEAwwJZWgzZC50ZXN0MCAXDTI2MTIyMzA1NDIyMloYDzIxMDAxMTI1\n"
    "MDU0MjIyWjAUMRIwEAYDVQQDDAllaDNkLnRlc3QwWTATBgcqhkjOPQIBBggqhkjO\n"
    "PQMBBwNCAATVWqitjndkrCIaBxZDyppM4m16v8BQ+dZRFq8cc3sawHD5EK7H4ZCS\n"
    "/N0Ts0CjWgo+UclBjcamCXZQmUViF4eyo2IwYDAJBgNVHRMEAjAAMBMGA1UdJQQM\n"
    "MAoGCCsGAQUFBwMBMB0GA1UdDgQWBBTDSdxCqNbwS1a2zUPSuAXql+9w2TAfBgNV\n"
    "HSMEGDAWgBTRwAniNHSH/UWCCy8t1q5IJGeMozAKBggqhkjOPQQDAgNHADBEAiA1\n"
    "dM/eBvsFeCjPgEXr+7LHCQmvVOekOqEM7zMrnfse8AIgQEM1lsRhbNM3cinTsKjL\n"
    "XPVL1orfaMjTWgOCMkZ3gdI=\n"
    "-----END CERTIFICATE-----\n";
static const char kCert_old[] =
    "-----BEGIN CERTIFICATE-----\n"
    "MIIBJzCBzgIUfIojqtmDAfdA4/mIEQJxNfsFKzowCgYIKoZIzj0EAwIwGTEXMBUG\n"
    "A1UEAwwOVGVzdCBBdXRob3JpdHkwHhcNMjYxMjIzMDU0MjIyWhcNMjYxMjIyMDU0\n"
    "MjIyWjAUMRIwEAYDVQQDDAllaDNkLnRlc3QwWTATBgcqhkjOPQIBBggqhkjOPQMB\n"
    "BwNCAARd3PsQpzKA7IizFa9xvKTYwMGXlVBG/Jx6zsrZu5l5cCJN5pPsII6OY5Np\n"
    "ebIs+u2/5Fh3JazroVBIwbTZraMMMAoGCCqGSM49BAMCA0gAMEUCIHz5/q/xdg4G\n"
    "gbcDF2R4UmpJabwRpeBqncbRQxAryLkSAiEA41ImXxeLTf1e2HqrxOjaB6EOunhf\n"
    "XMGFD0vYJXwuxhY=\n"
    "-----END CERTIFICATE-----\n";
static const char* const kPin_ca = "WWCizZFrzVWhOXwVBJBIoVup/FX9vMI39o/SlWeOMpE=";
static const char* const kPin_leaf = "bvhvcxwJYQFfgVTyiE7g8p88LLfBJ1cJgdXFl5j/rCU=";
static const char* const kPin_self = "Iu7+uW1hubZLdt6fthrvl/uRqSRMV6x3hMJmNxb+f4Q=";

static int failures = 0;

/// The chain a server sends (the leaf first), checked the way the screen checks it: true when the connection would go on.
static bool accepted(const char* pin, std::initializer_list<const char*> chain) {
    mbedtls_x509_crt crt;
    mbedtls_x509_crt_init(&crt);
    for (const char* pem : chain) {
        if (mbedtls_x509_crt_parse(&crt, reinterpret_cast<const unsigned char*>(pem), std::strlen(pem) + 1) != 0) {
            std::printf("FAIL a test certificate could not be read\n");
            ++failures;
        }
    }
    std::string pinned = pin;
    std::uint32_t flags = 0;
    const int rc = mbedtls_x509_crt_verify(&crt, nullptr, nullptr, nullptr, &flags, hmi::verify_pinned_chain, &pinned);
    mbedtls_x509_crt_free(&crt);
    return rc == 0 && flags == 0;
}

static void expect(const char* what, bool got, bool want) {
    if (got != want) {
        ++failures;
        std::printf("FAIL %s: %s\n", what, got ? "accepted" : "refused");
    }
}

int main() {
    expect("a certificate of the pinned authority", accepted(kPin_ca, {kCert_leaf, kCert_ca}), true);
    expect("through an intermediate of the pinned authority", accepted(kPin_ca, {kCert_deep, kCert_inter, kCert_ca}), true);
    expect("the pinned certificate of the server itself", accepted(kPin_self, {kCert_self}), true);
    expect("the pinned key of a server certificate sent without its authority", accepted(kPin_leaf, {kCert_leaf}), true);
    expect("a forged certificate alone", accepted(kPin_ca, {kCert_forged}), false);
    expect("a forged certificate followed by the real authority", accepted(kPin_ca, {kCert_forged, kCert_ca}), false);
    expect("a forged certificate followed by the real server certificate", accepted(kPin_self, {kCert_forged_self, kCert_self}), false);
    expect("a forged certificate followed by the real server certificate that has another pin", accepted(kPin_leaf, {kCert_forged, kCert_leaf, kCert_ca}), false);
    expect("a forged certificate followed by an unrelated one", accepted(kPin_ca, {kCert_forged, kCert_other}), false);
    expect("a chain with nothing pinned", accepted(kPin_self, {kCert_leaf, kCert_ca}), false);
    expect("an expired certificate of the pinned authority", accepted(kPin_ca, {kCert_old, kCert_ca}), false);
    expect("no pin", accepted("", {kCert_self}), false);
    if (failures != 0) return 1;
    std::printf("tls_pin: ok\n");
    return 0;
}
