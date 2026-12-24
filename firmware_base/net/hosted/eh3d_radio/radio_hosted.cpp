// =============================================================================
// @PROJECT@ - net/hosted/eh3d_radio/radio_hosted.cpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - the Wi-Fi station of the module: the ESP32-C6 does the radio, the ESP32-P4 calls the usual esp_wifi functions through ESP-Hosted. The pins are in
// sdkconfig.board.p4. It compiles; it has never been run on a module.
#include "eh3d_radio.hpp"

#include <atomic>
#include <cstdio>
#include <cstring>
#include <mutex>

#include "esp_event.h"
#include "esp_netif.h"
#include "esp_wifi.h"

namespace radio {

namespace {
std::atomic<int> g_state{static_cast<int>(State::Off)};
std::mutex g_address_mutex;
std::string g_address;

void set_address(const std::string& a) {
    std::lock_guard<std::mutex> lock(g_address_mutex);
    g_address = a;
}

void on_wifi(void*, esp_event_base_t, int32_t id, void*) {
    if (id == WIFI_EVENT_STA_DISCONNECTED && g_state.load() != static_cast<int>(State::Off)) {
        set_address("");
        g_state.store(static_cast<int>(State::Failed));
    }
}

void on_ip(void*, esp_event_base_t, int32_t, void* data) {
    const auto* got = static_cast<ip_event_got_ip_t*>(data);
    char text[16];
    std::snprintf(text, sizeof text, IPSTR, IP2STR(&got->ip_info.ip));
    set_address(text);
    g_state.store(static_cast<int>(State::Joined));
}
}  // namespace

bool available() { return true; }

bool begin() {
    static bool started = false;
    if (started) return true;
    static esp_netif_t* netif = esp_netif_create_default_wifi_sta();
    if (netif == nullptr) return false;
    wifi_init_config_t cfg = WIFI_INIT_CONFIG_DEFAULT();
    const esp_err_t init = esp_wifi_init(&cfg);
    if (init != ESP_OK && init != ESP_ERR_INVALID_STATE) return false;
    // the name and the password are kept by the screen only (main/screen_net.cpp), not a second time by the driver
    if (esp_wifi_set_storage(WIFI_STORAGE_RAM) != ESP_OK || esp_wifi_set_mode(WIFI_MODE_STA) != ESP_OK) return false;
    static bool hooked = false;
    if (!hooked) {
        if (esp_event_handler_register(WIFI_EVENT, ESP_EVENT_ANY_ID, on_wifi, nullptr) != ESP_OK) return false;
        if (esp_event_handler_register(IP_EVENT, IP_EVENT_STA_GOT_IP, on_ip, nullptr) != ESP_OK) return false;
        hooked = true;
    }
    if (esp_wifi_start() != ESP_OK) return false;
    started = true;
    return true;
}

bool join(const std::string& name, const std::string& password) {
    if (g_state.load() == static_cast<int>(State::Joined)) leave();
    wifi_config_t wc = {};
    // the two fields are not ended by a zero when they are full
    std::memcpy(wc.sta.ssid, name.data(), name.size() < sizeof wc.sta.ssid ? name.size() : sizeof wc.sta.ssid);
    std::memcpy(wc.sta.password, password.data(), password.size() < sizeof wc.sta.password ? password.size() : sizeof wc.sta.password);
    wc.sta.threshold.authmode = password.empty() ? WIFI_AUTH_OPEN : WIFI_AUTH_WPA2_PSK;
    if (esp_wifi_set_config(WIFI_IF_STA, &wc) != ESP_OK) return false;
    set_address("");
    g_state.store(static_cast<int>(State::Joining));
    if (esp_wifi_connect() != ESP_OK) {
        g_state.store(static_cast<int>(State::Failed));
        return false;
    }
    return true;
}

void leave() {
    g_state.store(static_cast<int>(State::Off));
    set_address("");
    esp_wifi_disconnect();
}

State state() { return static_cast<State>(g_state.load()); }

std::string address() {
    std::lock_guard<std::mutex> lock(g_address_mutex);
    return g_address;
}

}  // namespace radio
