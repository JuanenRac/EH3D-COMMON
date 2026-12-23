// =============================================================================
// @PROJECT@ - main/board_p4.cpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - main/board_p4.cpp: the Guition JC8012P4A1C module (ESP32-P4, 10.1" JD9365 800x1280 MIPI-DSI with touch,
// ES8311 codec, NS4150 amplifier). The parts start with their own drivers in module_p4.c; this has not been run on a module
// yet. GPL-3.0-or-later.
#include "board.hpp"

#include <dirent.h>
#include <sys/stat.h>

#include <cstdio>

#include "driver/gpio.h"
#include "esp_lvgl_port.h"
#include "esp_timer.h"
#include "module_p4.h"
#include "sdkconfig.h"

namespace board {

bool display_start() { return module_display_start(); }

void lvgl_lock() { lvgl_port_lock(0); }
void lvgl_unlock() { lvgl_port_unlock(); }

void set_brightness(unsigned percent) {
    if (percent < 10) percent = 10;
    if (percent > 100) percent = 100;
    module_set_brightness(static_cast<int>(percent));
}

static esp_codec_dev_handle_t g_speaker = nullptr;

bool audio_start() {
    g_speaker = module_speaker_start();
    return g_speaker != nullptr;
}

void play(const std::int16_t* samples, std::size_t count, unsigned rate) {
    if (g_speaker == nullptr || samples == nullptr || count == 0) return;
    esp_codec_dev_sample_info_t format = {};
    format.bits_per_sample = 16;
    format.channel = 1;
    format.sample_rate = rate;
    if (esp_codec_dev_open(g_speaker, &format) != ESP_CODEC_DEV_OK) return;
    esp_codec_dev_set_out_vol(g_speaker, 100);  // the level of the notice is in the samples (volume_percent of the settings)
    esp_codec_dev_write(g_speaker, const_cast<std::int16_t*>(samples), static_cast<int>(count * sizeof(std::int16_t)));
    esp_codec_dev_close(g_speaker);
}

bool read_file(const std::string& path, std::string& out, std::size_t max_bytes) {
    FILE* f = std::fopen(path.c_str(), "rb");
    if (f == nullptr) return false;
    out.clear();
    char buf[1024];
    std::size_t n;
    bool ok = true;
    while ((n = std::fread(buf, 1, sizeof buf, f)) > 0) {
        if (out.size() + n > max_bytes) { ok = false; break; }
        out.append(buf, n);
    }
    std::fclose(f);
    return ok;
}

bool read_hardware_stop(bool& wired, bool& closed) {
    static bool configured = false;
    wired = CONFIG_HMI_HW_STOP_GPIO >= 0;
    closed = false;
    if (!wired) return true;
    const gpio_num_t pin = static_cast<gpio_num_t>(CONFIG_HMI_HW_STOP_GPIO);
    if (!configured) {
        gpio_config_t cfg = {};
        cfg.pin_bit_mask = 1ULL << (pin < 0 ? 0 : static_cast<int>(pin));  // `wired` is false for -1: this keeps the compiler quiet
        cfg.mode = GPIO_MODE_INPUT;
#if CONFIG_HMI_HW_STOP_ACTIVE_LOW
        cfg.pull_up_en = GPIO_PULLUP_ENABLE;
#else
        cfg.pull_down_en = GPIO_PULLDOWN_ENABLE;
#endif
        if (gpio_config(&cfg) != ESP_OK) return false;  // asked again on the next read
        configured = true;
    }
    const int level = gpio_get_level(pin);
#if CONFIG_HMI_HW_STOP_ACTIVE_LOW
    closed = level == 0;
#else
    closed = level != 0;
#endif
    return true;
}

void set_rotation(int degrees) {
    lv_display_t* d = lv_display_get_default();
    if (d == nullptr) return;
    lv_display_set_rotation(d, degrees == 90 ? LV_DISPLAY_ROTATION_90 : LV_DISPLAY_ROTATION_0);
}

bool sd_mount() { return module_sd_mount(hmi::kSdMount); }

std::vector<hmi::Entry> sd_list() {
    std::vector<hmi::Entry> out;
    DIR* dir = opendir(hmi::kSdMount);
    if (dir == nullptr) return out;
    while (dirent* e = readdir(dir)) {
        hmi::Entry entry;
        entry.name = e->d_name;
        std::string path = std::string(hmi::kSdMount) + "/" + entry.name;
        struct stat st;
        if (stat(path.c_str(), &st) == 0) {
            entry.folder = S_ISDIR(st.st_mode);
            entry.size = static_cast<std::uint64_t>(st.st_size);
        }
        out.push_back(entry);
    }
    closedir(dir);
    return hmi::sorted_listing(out);
}

bool sd_read(const std::string& name, std::string& out, std::size_t max_bytes) {
    const std::string path = hmi::sd_path(name);
    if (path.empty()) return false;
    FILE* f = std::fopen(path.c_str(), "rb");
    if (f == nullptr) return false;
    out.clear();
    char buf[512];
    std::size_t n;
    bool ok = true;
    while ((n = std::fread(buf, 1, sizeof buf, f)) > 0) {
        if (out.size() + n > max_bytes) { ok = false; break; }
        out.append(buf, n);
    }
    std::fclose(f);
    return ok;
}

bool sd_write(const std::string& name, const std::string& text) {
    const std::string path = hmi::sd_path(name);
    if (path.empty()) return false;
    FILE* f = std::fopen(path.c_str(), "wb");
    if (f == nullptr) return false;
    const bool ok = std::fwrite(text.data(), 1, text.size(), f) == text.size();
    return std::fclose(f) == 0 && ok;
}

std::uint32_t now_ms() { return static_cast<std::uint32_t>(esp_timer_get_time() / 1000); }

}  // namespace board
