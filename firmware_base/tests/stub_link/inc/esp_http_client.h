// =============================================================================
// EH3D-COMMON - firmware_base/tests/stub_link/inc/esp_http_client.h
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// A host stand-in for esp_http_client: each request takes the next scripted answer. The return values are those of ESP-IDF 5.5.
#pragma once
#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <deque>
#include <string>

typedef int esp_err_t;
#define ESP_OK 0
#define ESP_FAIL (-1)
#define ESP_ERR_HTTP_EAGAIN 0x7007

/// What the far end does with one request.
struct FakeAnswer {
    bool connects = true;
    bool headers = true;       // false: the connection is taken and nothing comes back before the time-out
    int status = 200;
    std::string body;
    bool complete = true;      // false: the connection closes before all the announced bytes have come
};

inline std::deque<FakeAnswer> g_fake_answers;
inline int g_fake_requests = 0;

typedef enum { HTTP_METHOD_GET, HTTP_METHOD_POST, HTTP_METHOD_PUT, HTTP_METHOD_DELETE } esp_http_client_method_t;
typedef enum { HTTP_TRANSPORT_OVER_TCP, HTTP_TRANSPORT_OVER_SSL } esp_http_client_transport_t;
typedef enum { HTTP_EVENT_ERROR, HTTP_EVENT_ON_HEADER } esp_http_client_event_id_t;
struct esp_http_client_event_t {
    esp_http_client_event_id_t event_id;
    void* user_data;
    char* header_key;
    char* header_value;
};
struct esp_http_client_config_t {
    const char* host;
    int port;
    const char* path;
    int timeout_ms;
    esp_http_client_method_t method;
    esp_err_t (*event_handler)(esp_http_client_event_t*);
    void* user_data;
    esp_http_client_transport_t transport_type;
    esp_err_t (*crt_bundle_attach)(void*);
    bool skip_cert_common_name_check;
};
struct FakeClient {
    FakeAnswer answer;
    std::size_t at = 0;
    int status = -1;
};
typedef FakeClient* esp_http_client_handle_t;

inline esp_http_client_handle_t esp_http_client_init(const esp_http_client_config_t*) { return new FakeClient(); }
inline esp_err_t esp_http_client_set_header(esp_http_client_handle_t, const char*, const char*) { return ESP_OK; }
inline esp_err_t esp_http_client_open(esp_http_client_handle_t c, int) {
    ++g_fake_requests;
    if (!g_fake_answers.empty()) {
        c->answer = g_fake_answers.front();
        g_fake_answers.pop_front();
    } else {
        c->answer.headers = false;  // nothing scripted: the far end stays quiet
    }
    return c->answer.connects ? ESP_OK : ESP_FAIL;
}
inline int esp_http_client_write(esp_http_client_handle_t, const char*, int len) { return len; }
inline std::int64_t esp_http_client_fetch_headers(esp_http_client_handle_t c) {
    if (!c->answer.headers) return -ESP_ERR_HTTP_EAGAIN;
    c->status = c->answer.status;
    return static_cast<std::int64_t>(c->answer.body.size());
}
inline int esp_http_client_get_status_code(esp_http_client_handle_t c) { return c->status; }
inline int esp_http_client_read(esp_http_client_handle_t c, char* buffer, int len) {
    const std::size_t n = std::min(static_cast<std::size_t>(len), c->answer.body.size() - c->at);
    std::memcpy(buffer, c->answer.body.data() + c->at, n);
    c->at += n;
    return static_cast<int>(n);
}
inline bool esp_http_client_is_complete_data_received(esp_http_client_handle_t c) { return c->answer.headers && c->answer.complete; }
inline esp_err_t esp_http_client_close(esp_http_client_handle_t) { return ESP_OK; }
inline esp_err_t esp_http_client_cleanup(esp_http_client_handle_t c) {
    delete c;
    return ESP_OK;
}
