// =============================================================================
// @PROJECT@ - main/server_link.cpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - main/server_link.cpp: one request to EH3D-SERVER over HTTP with the login or the access token of the settings. This has not been
// built or run against a server from a module yet (the requests and the answers are tested on a computer). GPL-3.0-or-later.
#include "server_link.hpp"

#include <atomic>
#include <mutex>
#include <strings.h>

#include "esp_http_client.h"
#include "mbedtls/ssl.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"

#include "../core/server_errors.hpp"
#include "../core/session.hpp"
#include "../core/settings_contract.hpp"
#include "tls_pin.hpp"

namespace srvlink {

namespace {
std::string g_client;                           // `name/version`, set once at the start
std::atomic<int> g_verdict{static_cast<int>(hmi::Health::Silent)};  // what the last health check found
hmi::SessionTracker g_session;                  // the login of the screen (guarded by g_session_mutex: the stop is sent from another task)
std::mutex g_session_mutex;

// ---- HTTPS with the pinned key (server_tls = on) --------------------------------------------------------------------------------------------------
// The certificate of the server is trusted only when the pin of hmi.cfg proves it (server_pin, the base64 SHA-256 of the SubjectPublicKeyInfo of the server's certificate or of its authority,
// as the QR code of Studio gives it): main/tls_pin.hpp. The chain is still built and its signatures checked by mbedTLS; the name is not checked: the pin is.
std::string g_pin;            // the pin of the request being made (one request at a time: the calls are serialised by the caller)

esp_err_t attach_pin(void* conf) {
    auto* ssl = static_cast<mbedtls_ssl_config*>(conf);
    mbedtls_ssl_conf_authmode(ssl, MBEDTLS_SSL_VERIFY_REQUIRED);
    mbedtls_ssl_conf_verify(ssl, hmi::verify_pinned_chain, &g_pin);
    return ESP_OK;
}

esp_http_client_method_t method_of(const std::string& m) {
    if (m == "POST") return HTTP_METHOD_POST;
    if (m == "DELETE") return HTTP_METHOD_DELETE;
    if (m == "PUT") return HTTP_METHOD_PUT;
    return HTTP_METHOD_GET;
}

/// Keeps the ETag of the answer: the client tells each header as it reads them (the names come in any case).
esp_err_t on_http_event(esp_http_client_event_t* evt) {
    if (evt->event_id == HTTP_EVENT_ON_HEADER && evt->user_data != nullptr && evt->header_key != nullptr && evt->header_value != nullptr && strcasecmp(evt->header_key, "ETag") == 0)
        static_cast<std::string*>(evt->user_data)->assign(evt->header_value);
    return ESP_OK;
}

/// One try: the request goes out once and the answer is read. False with `error` when no whole answer came.
bool call_once(const hmi::Settings& s, const hmi::Request& r, hmi::Response& out, hmi::CallError& error, int timeout_ms, const std::string& if_none_match, std::string& etag) {
    error = hmi::CallError::None;
    etag.clear();
    esp_http_client_config_t cfg = {};
    cfg.event_handler = on_http_event;
    cfg.user_data = &etag;
    cfg.host = s.server_host.c_str();
    cfg.port = s.server_port;
    cfg.path = r.path.c_str();
    if (s.server_tls) {
        g_pin = s.server_pin;
        cfg.transport_type = HTTP_TRANSPORT_OVER_SSL;
        cfg.crt_bundle_attach = attach_pin;
        cfg.skip_cert_common_name_check = true;
    } else {
        cfg.transport_type = HTTP_TRANSPORT_OVER_TCP;   // only to the local network (hmi.cfg refuses another host without TLS)
    }
    cfg.timeout_ms = timeout_ms;
    cfg.method = method_of(r.method);
    esp_http_client_handle_t c = esp_http_client_init(&cfg);
    if (c == nullptr) {
        error = hmi::CallError::Client;
        return false;
    }
    if (!g_client.empty()) {
        esp_http_client_set_header(c, "User-Agent", g_client.c_str());
        esp_http_client_set_header(c, "X-EH3D-Client", g_client.c_str());
    }
    if (hmi::request_carries_token(r)) {
        std::string token;
        {
            std::lock_guard<std::mutex> lock(g_session_mutex);
            token = g_session.effective_token(s);
        }
        if (!token.empty()) {
            const std::string bearer = "Bearer " + token;
            esp_http_client_set_header(c, "Authorization", bearer.c_str());
        }
    }
    if (r.method == "GET" && hmi::etag_ok(if_none_match)) esp_http_client_set_header(c, "If-None-Match", if_none_match.c_str());
    if (!r.body.empty()) esp_http_client_set_header(c, "Content-Type", "application/json");
    bool ok = false;
    if (esp_http_client_open(c, static_cast<int>(r.body.size())) == ESP_OK) {
        if (r.body.empty() || esp_http_client_write(c, r.body.data(), static_cast<int>(r.body.size())) == static_cast<int>(r.body.size())) {
            // negative: no headers in time, or the connection closed before them; the status is then not one of HTTP and nobody has answered
            const bool heard = esp_http_client_fetch_headers(c) >= 0;
            out.status = esp_http_client_get_status_code(c);
            out.body.clear();
            if (!hmi::etag_ok(etag)) etag.clear();
            if (heard && out.status >= 100) {
                char buf[512];
                int n;
                ok = true;
                while ((n = esp_http_client_read(c, buf, sizeof buf)) > 0) {
                    if (out.body.size() + static_cast<std::size_t>(n) > hmi::answer_limit(r)) {  // 256 KiB; the contract of the settings has 1 MiB
                        error = hmi::CallError::TooLong;
                        ok = false;
                        break;
                    }
                    out.body.append(buf, static_cast<std::size_t>(n));
                }
                // a connection that closes early can end the reading like a whole answer does: all the announced bytes (or the last chunk) must have come
                if (ok && (n < 0 || !esp_http_client_is_complete_data_received(c))) {
                    error = hmi::CallError::Broke;
                    ok = false;
                }
            } else {
                error = hmi::CallError::Broke;
                out.status = 0;
            }
        } else {
            error = hmi::CallError::Send;
        }
    } else {
        error = hmi::CallError::NoAnswer;
    }
    esp_http_client_close(c);
    esp_http_client_cleanup(c);
    return ok;
}
}  // namespace

void set_verdict(hmi::Health verdict) { g_verdict.store(static_cast<int>(verdict)); }

void set_client(const std::string& client) { g_client = client; }

bool call(const hmi::Settings& s, const hmi::Request& r, hmi::Response& out, hmi::CallError& error, int timeout_ms, int retries, const std::string& if_none_match, std::string* etag, const std::function<bool()>& given_up) {
    error = hmi::CallError::None;
    if (s.server_host.empty()) {
        error = hmi::CallError::NoServer;
        return false;
    }
    // whatever answers on the address is not known to be the server: nothing with the token or a body goes to it (the stop is the exception)
    if (!hmi::may_send(static_cast<hmi::Health>(g_verdict.load()), r)) {
        error = hmi::CallError::NoAnswer;
        return false;
    }
    if (timeout_ms <= 0) timeout_ms = static_cast<int>(s.server_timeout_s) * 1000;
    if (retries < 0) retries = static_cast<int>(s.server_retries);
    bool ok = false;
    for (int attempt = 0;; ++attempt) {
        if (given_up && given_up()) {
            // only a try that never connected may be followed by this end without a reason: after a connection that was made and broke, the reason stays
            if (attempt == 0 || error == hmi::CallError::NoAnswer) error = hmi::CallError::None;
            return false;
        }
        out = hmi::Response();
        std::string tag;
        ok = call_once(s, r, out, error, timeout_ms, if_none_match, tag);
        if (etag != nullptr) *etag = tag;
        const bool again = ok ? hmi::retry_allowed(r.method, hmi::CallError::None, out.status) : hmi::retry_allowed(r.method, error, 0);
        if (!again || attempt >= retries) break;
        vTaskDelay(pdMS_TO_TICKS(hmi::retry_wait_ms(static_cast<unsigned>(attempt) + 1)));
    }
    // a 401 means the token of the login no longer works: it is forgotten and the next round logs in again
    if (ok && out.status == 401) {
        std::lock_guard<std::mutex> lock(g_session_mutex);
        g_session.on_status(out.status);
    }
    return ok;
}

std::string keep_login(const hmi::Settings& s, std::uint32_t now_ms) {
    hmi::AuthStep step = hmi::AuthStep::None;
    std::string code;  // the code of the second step, when the person just typed it
    {
        std::lock_guard<std::mutex> lock(g_session_mutex);
        step = g_session.next_step(s, now_ms);
        if (step == hmi::AuthStep::Login) code = g_session.take_code();
    }
    if (step == hmi::AuthStep::None) return "";
    hmi::Response r;
    hmi::CallError error = hmi::CallError::None;
    if (step == hmi::AuthStep::Login) {
        // a login is never sent twice by the link (no retries): the next one waits, see SessionTracker::on_login_failed
        const bool reached = call(s, hmi::login_request(s.server_user, s.server_password, s.server_station_key, code), r, error, 0, 0);
        hmi::LoginView view;
        const bool good = reached && r.status == 200 && hmi::parse_login(r.body, view);
        std::lock_guard<std::mutex> lock(g_session_mutex);
        if (good) {
            g_session.on_login(view, now_ms);
            return "";
        }
        if (reached && hmi::login_wants_code(r)) g_session.on_code_needed();
        else g_session.on_login_failed(now_ms);
        return reached ? hmi::error_note(r, s.language) : hmi::call_error_text(error, s, s.language);
    }
    const bool reached = call(s, hmi::refresh_request(), r, error, 0, 0);
    long left = 0;
    std::lock_guard<std::mutex> lock(g_session_mutex);
    if (reached && r.status == 200 && hmi::parse_refresh(r.body, left)) g_session.on_refresh(left, now_ms);
    else g_session.on_refresh_failed(reached ? r.status : 0, now_ms);
    return "";
}

bool logged_in() {
    std::lock_guard<std::mutex> lock(g_session_mutex);
    return g_session.logged_in();
}

bool code_asked() {
    std::lock_guard<std::mutex> lock(g_session_mutex);
    return g_session.code_asked();
}

bool code_ready() {
    std::lock_guard<std::mutex> lock(g_session_mutex);
    return g_session.code_ready();
}

void give_code(const std::string& code) {
    std::lock_guard<std::mutex> lock(g_session_mutex);
    g_session.give_code(code);
}

void dismiss_code(std::uint32_t now_ms) {
    std::lock_guard<std::mutex> lock(g_session_mutex);
    g_session.dismiss_code(now_ms);
}

std::string role() {
    std::lock_guard<std::mutex> lock(g_session_mutex);
    return g_session.role();
}

void logout(const hmi::Settings& s) {
    if (!logged_in()) return;
    hmi::Response r;
    hmi::CallError error = hmi::CallError::None;
    call(s, hmi::logout_request(), r, error, 0, 0);
    std::lock_guard<std::mutex> lock(g_session_mutex);
    g_session.forget();
}

}  // namespace srvlink
