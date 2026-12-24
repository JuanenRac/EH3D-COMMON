// =============================================================================
// @PROJECT@ - main/ui_net.cpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - main/ui_net.cpp: see ui_net.hpp. The password is typed hidden and is cleared when the window closes. This has not been run on a module yet.
#include "ui_net.hpp"

#include <string>

#include "screen_net.hpp"
#include "../core/screen_net_text.hpp"

extern "C" {
LV_FONT_DECLARE(eh3d_font_16)
}

namespace ui_net {

namespace {
using hmi::net::N;

hmi::Lang g_lang = hmi::Lang::En;
lv_obj_t* g_status = nullptr;
lv_obj_t* g_window = nullptr;
lv_obj_t* g_name = nullptr;
lv_obj_t* g_password = nullptr;
lv_obj_t* g_problem = nullptr;
lv_obj_t* g_keys = nullptr;
lv_timer_t* g_timer = nullptr;

lv_obj_t* button(lv_obj_t* parent, const char* text, lv_event_cb_t cb) {
    lv_obj_t* b = lv_button_create(parent);
    lv_obj_set_size(b, 180, 56);
    lv_obj_set_style_bg_color(b, lv_color_make(0x37, 0x47, 0x4f), 0);
    lv_obj_add_event_cb(b, cb, LV_EVENT_CLICKED, nullptr);
    lv_obj_t* l = lv_label_create(b);
    lv_label_set_text(l, text);
    lv_obj_center(l);
    return b;
}

void refresh(lv_timer_t*) {
    if (g_status == nullptr) return;
    std::string name, address;
    const hmi::net::Status s = screen_net::status(name, address);
    const std::string line = hmi::net::status_line(s, name, address, g_lang);
    lv_label_set_text(g_status, line.c_str());
}

void close_window(lv_event_t*) {
    lv_textarea_set_text(g_password, "");
    lv_obj_add_flag(g_window, LV_OBJ_FLAG_HIDDEN);
}

void open_window(lv_event_t*) {
    std::string name, address;
    screen_net::status(name, address);
    lv_textarea_set_text(g_name, name.c_str());
    lv_textarea_set_text(g_password, "");
    lv_label_set_text(g_problem, "");
    lv_keyboard_set_textarea(g_keys, g_name);
    lv_obj_remove_flag(g_window, LV_OBJ_FLAG_HIDDEN);
    lv_obj_move_foreground(g_window);
}

void on_save(lv_event_t* e) {
    const hmi::net::Credentials r = screen_net::save(lv_textarea_get_text(g_name), lv_textarea_get_text(g_password));
    if (r == hmi::net::Credentials::Ok) {
        close_window(e);
        refresh(nullptr);
    } else {
        lv_label_set_text(g_problem, hmi::net::net_text(r == hmi::net::Credentials::BadName ? N::BadName : N::BadPassword, g_lang));
    }
}

void on_forget(lv_event_t* e) {
    screen_net::forget();
    close_window(e);
    refresh(nullptr);
}

void on_field(lv_event_t* e) { lv_keyboard_set_textarea(g_keys, static_cast<lv_obj_t*>(lv_event_get_target(e))); }

lv_obj_t* field(const char* hint, std::uint32_t max_length) {
    lv_obj_t* label = lv_label_create(g_window);
    lv_label_set_text(label, hint);
    lv_obj_t* t = lv_textarea_create(g_window);
    lv_textarea_set_one_line(t, true);
    lv_textarea_set_max_length(t, max_length);
    lv_obj_set_width(t, LV_PCT(100));
    lv_obj_add_event_cb(t, on_field, LV_EVENT_CLICKED, nullptr);
    return t;
}
}  // namespace

void add(lv_obj_t* parent, hmi::Lang lang) {
    g_lang = lang;
    // the screens were cleaned before this call: the objects and the timer of the last build are gone or are removed here
    if (g_timer != nullptr) lv_timer_delete(g_timer);
    g_timer = nullptr;
    g_window = nullptr;

    g_status = lv_label_create(parent);
    lv_obj_set_width(g_status, LV_PCT(100));
    lv_label_set_long_mode(g_status, LV_LABEL_LONG_WRAP);
    refresh(nullptr);
    std::string name, address;
    if (screen_net::status(name, address) == hmi::net::Status::NoRadio) return;

    button(parent, (std::string("Wi-Fi: ") + hmi::net::net_text(N::SetUp, lang)).c_str(), open_window);

    g_window = lv_obj_create(lv_screen_active());
    lv_obj_add_flag(g_window, LV_OBJ_FLAG_FLOATING);
    lv_obj_add_flag(g_window, LV_OBJ_FLAG_HIDDEN);
    lv_obj_set_size(g_window, LV_PCT(100), LV_PCT(100));
    lv_obj_set_style_bg_color(g_window, lv_color_make(0x18, 0x14, 0x10), 0);
    lv_obj_set_style_text_font(g_window, &eh3d_font_16, 0);
    lv_obj_set_flex_flow(g_window, LV_FLEX_FLOW_COLUMN);
    g_name = field(hmi::net::net_text(N::Name, lang), 32);
    g_password = field(hmi::net::net_text(N::Password, lang), 64);
    lv_textarea_set_password_mode(g_password, true);
    g_problem = lv_label_create(g_window);
    lv_obj_set_style_text_color(g_problem, lv_color_make(0xff, 0x52, 0x52), 0);
    lv_obj_t* row = lv_obj_create(g_window);
    lv_obj_remove_style_all(row);
    lv_obj_set_size(row, LV_PCT(100), LV_SIZE_CONTENT);
    lv_obj_set_flex_flow(row, LV_FLEX_FLOW_ROW_WRAP);
    lv_obj_set_style_pad_gap(row, 12, 0);
    button(row, hmi::net::net_text(N::Save, lang), on_save);
    button(row, hmi::net::net_text(N::Forget, lang), on_forget);
    button(row, hmi::net::net_text(N::Cancel, lang), close_window);
    g_keys = lv_keyboard_create(g_window);
    lv_obj_set_width(g_keys, LV_PCT(100));
    lv_obj_set_flex_grow(g_keys, 1);
    g_timer = lv_timer_create(refresh, 1000, nullptr);
}

}  // namespace ui_net
