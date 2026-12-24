// =============================================================================
// @PROJECT@ - main/screen_net.cpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - main/screen_net.cpp: see screen_net.hpp. The name and the password of the network are kept in NVS (not encrypted), never in hmi.cfg, the repository or the log.
// The module has no wired port (its schematic has no Ethernet PHY), so the only link is Wi-Fi. It has never been run on a module.
#include "screen_net.hpp"

#include <cstdio>
#include <mutex>
#include <vector>

#include "eh3d_radio.hpp"
#include "esp_console.h"
#include "esp_event.h"
#include "esp_log.h"
#include "esp_netif.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "linenoise/linenoise.h"
#include "nvs.h"
#include "sdkconfig.h"

#include "../core/screen_net_text.hpp"

namespace screen_net {

namespace {
const char* TAG = "net";
const char* kSpace = "eh3d_net";

std::mutex g_mutex;
std::string g_name, g_password;  // guarded by g_mutex
bool g_changed = false;          // guarded by g_mutex: the stored network changed and the task has not acted on it

std::string read_text(nvs_handle_t h, const char* key) {
    std::size_t n = 0;
    if (nvs_get_str(h, key, nullptr, &n) != ESP_OK || n < 1 || n > 65) return "";
    std::string text(n, '\0');
    if (nvs_get_str(h, key, &text[0], &n) != ESP_OK) return "";
    text.resize(n - 1);
    return text;
}

void load() {
    nvs_handle_t h;
    if (nvs_open(kSpace, NVS_READONLY, &h) != ESP_OK) return;
    const std::string name = read_text(h, "name");
    const std::string password = read_text(h, "pass");
    nvs_close(h);
    if (hmi::net::check_credentials(name, password) != hmi::net::Credentials::Ok) return;
    std::lock_guard<std::mutex> lock(g_mutex);
    g_name = name;
    g_password = password;
    g_changed = true;
}

// Joins the stored network and tries again, with a growing wait, while it cannot be reached. It is a task of its own so that a radio that does not answer never stops the screen.
void net_task(void*) {
    unsigned failures = 0;
    std::uint32_t waited_ms = 0;
    for (;;) {
        std::string name, password;
        bool changed = false;
        {
            std::lock_guard<std::mutex> lock(g_mutex);
            name = g_name;
            password = g_password;
            changed = g_changed;
            g_changed = false;
        }
        const hmi::net::Link link = hmi::net::choose_link({false, radio::available()}, false, !name.empty());
        if (changed) {
            failures = 0;
            waited_ms = 0;
        }
        if (link != hmi::net::Link::Wifi) {
            if (changed) radio::leave();
        } else if (!radio::begin()) {
            if (failures++ == 0) ESP_LOGW(TAG, "the radio does not answer");
            vTaskDelay(pdMS_TO_TICKS(hmi::net::retry_wait_ms(failures)));
            std::lock_guard<std::mutex> lock(g_mutex);
            g_changed = true;
            continue;
        } else if (changed) {
            radio::join(name, password);
        } else if (radio::state() == radio::State::Joined) {
            failures = 0;
            waited_ms = 0;
        } else if (radio::state() == radio::State::Failed) {
            waited_ms += 500;
            if (waited_ms >= hmi::net::retry_wait_ms(failures + 1)) {
                ++failures;
                waited_ms = 0;
                radio::join(name, password);
            }
        }
        vTaskDelay(pdMS_TO_TICKS(500));
    }
}

int wifi_command(int argc, char** argv) {
    linenoiseHistoryFree();  // the line may hold a password: it is not kept in the history of the console
    const std::vector<std::string> words(argv + 1, argv + argc);
    const hmi::net::Command c = hmi::net::parse_command(words);
    switch (c.verb) {
        case hmi::net::Verb::Status: {
            std::string name, address;
            const hmi::net::Status s = status(name, address);
            std::printf("%s\n", hmi::net::status_line(s, name, address, hmi::Lang::En).c_str());
            return 0;
        }
        case hmi::net::Verb::Set: {
            const hmi::net::Credentials r = save(c.name, c.password);
            if (r == hmi::net::Credentials::Ok) std::printf("saved\n");
            else std::printf("%s\n", hmi::net::net_text(r == hmi::net::Credentials::BadName ? hmi::net::N::BadName : hmi::net::N::BadPassword, hmi::Lang::En));
            return r == hmi::net::Credentials::Ok ? 0 : 1;
        }
        case hmi::net::Verb::Forget:
            forget();
            std::printf("forgotten\n");
            return 0;
        case hmi::net::Verb::Help:
            break;
    }
    std::printf("wifi status | wifi set \"name\" \"password\" | wifi forget\n");
    return 1;
}

void console_start() {
#if CONFIG_ESP_CONSOLE_UART_DEFAULT || CONFIG_ESP_CONSOLE_UART_CUSTOM
    esp_console_repl_t* repl = nullptr;
    esp_console_repl_config_t repl_config = ESP_CONSOLE_REPL_CONFIG_DEFAULT();
    repl_config.prompt = "hmi>";
    repl_config.task_stack_size = 6144;
    esp_console_dev_uart_config_t uart_config = ESP_CONSOLE_DEV_UART_CONFIG_DEFAULT();
    if (esp_console_new_repl_uart(&uart_config, &repl_config, &repl) != ESP_OK) return;
    esp_console_cmd_t cmd = {};
    cmd.command = "wifi";
    cmd.help = "wifi status | wifi set \"name\" \"password\" | wifi forget";
    cmd.func = wifi_command;
    if (esp_console_cmd_register(&cmd) != ESP_OK) return;
    esp_console_start_repl(repl);
#endif
}
}  // namespace

void start() {
    if (esp_netif_init() != ESP_OK) ESP_LOGE(TAG, "the network stack does not start");
    const esp_err_t loop = esp_event_loop_create_default();
    if (loop != ESP_OK && loop != ESP_ERR_INVALID_STATE) ESP_LOGE(TAG, "no event loop");
    if (!radio::available()) {
        ESP_LOGW(TAG, "this firmware has no network interface");
        return;
    }
    load();
    xTaskCreate(net_task, "net", 6144, nullptr, 3, nullptr);
    console_start();
}

hmi::net::Credentials save(const std::string& name, const std::string& password) {
    const hmi::net::Credentials r = hmi::net::check_credentials(name, password);
    if (r != hmi::net::Credentials::Ok) return r;
    nvs_handle_t h;
    if (nvs_open(kSpace, NVS_READWRITE, &h) == ESP_OK) {
        if (nvs_set_str(h, "name", name.c_str()) == ESP_OK && nvs_set_str(h, "pass", password.c_str()) == ESP_OK) nvs_commit(h);
        nvs_close(h);
    }
    std::lock_guard<std::mutex> lock(g_mutex);
    g_name = name;
    g_password = password;
    g_changed = true;
    return r;
}

void forget() {
    nvs_handle_t h;
    if (nvs_open(kSpace, NVS_READWRITE, &h) == ESP_OK) {
        nvs_erase_key(h, "name");
        nvs_erase_key(h, "pass");
        nvs_commit(h);
        nvs_close(h);
    }
    std::lock_guard<std::mutex> lock(g_mutex);
    g_name.clear();
    g_password.clear();
    g_changed = true;
}

hmi::net::Status status(std::string& name, std::string& address) {
    address.clear();
    {
        std::lock_guard<std::mutex> lock(g_mutex);
        name = g_name;
    }
    if (!radio::available()) return hmi::net::Status::NoRadio;
    if (name.empty()) return hmi::net::Status::NotSet;
    switch (radio::state()) {
        case radio::State::Joined:
            address = radio::address();
            return hmi::net::Status::Joined;
        case radio::State::Failed: return hmi::net::Status::Failed;
        default: return hmi::net::Status::Joining;
    }
}

}  // namespace screen_net
