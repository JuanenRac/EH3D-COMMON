# @PROJECT@ - the radio of the board profile p4: the ESP32-C6 of the module over ESP-Hosted. GPL-3.0-or-later.
idf_component_register(SRCS "radio_hosted.cpp" INCLUDE_DIRS "../../include" PRIV_REQUIRES esp_wifi esp_netif esp_event)
