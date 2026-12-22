// =============================================================================
// @PROJECT@ - main/board_ethernet_p4.cpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - the Ethernet hardware of the Waveshare ESP32-P4-ETH: the internal MAC of the chip on RMII with an IP101GRI PHY.
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D). GPL-3.0-or-later.
//
// Same entry as main/board_ethernet.cpp (the W5500 of the ESP32-S3 board), so main/network.cpp does not care which one is built: ethernet_driver_create() makes the driver, gives it
// the node's own MAC address and does not start it. The pins are the table of core/board_p4_pins.hpp (NOT VERIFIED against the drawing of the board, nothing here was built or run on a
// board): the 50 MHz reference clock comes IN from the PHY on GPIO50 (the chip does not make it), MDC 31, MDIO 52, PHY reset 51, PHY address 1; the data pins are the ones the ESP-IDF
// default of the chip uses, which are the ones of the module (TXEN 49, TXD0 34, TXD1 35, CRS_DV 28, RXD0 29, RXD1 30) and are written down again below so a change of the default is seen.
#include "board_ethernet.hpp"

#include <cstdint>
extern "C" {
#include "sdkconfig.h"
#include "esp_eth_mac_esp.h"
#include "esp_eth_phy.h"
#include "esp_log.h"
#include "esp_mac.h"
}
#include "core/board.hpp"

namespace eh3d {
namespace {
constexpr char kTag[] = "eh3d-eth";
}

esp_eth_handle_t ethernet_driver_create() {
  eth_esp32_emac_config_t emac = ETH_ESP32_EMAC_DEFAULT_CONFIG();
  emac.smi_gpio.mdc_num = board::kEthMdc;
  emac.smi_gpio.mdio_num = board::kEthMdio;
  emac.interface = EMAC_DATA_INTERFACE_RMII;
  emac.clock_config.rmii.clock_mode = EMAC_CLK_EXT_IN;      // the PHY gives the 50 MHz
  emac.clock_config.rmii.clock_gpio = board::kEthRefClockIn;
  emac.emac_dataif_gpio.rmii.tx_en_num = board::kEthTxEn;
  emac.emac_dataif_gpio.rmii.txd0_num = board::kEthTxd0;
  emac.emac_dataif_gpio.rmii.txd1_num = board::kEthTxd1;
  emac.emac_dataif_gpio.rmii.crs_dv_num = board::kEthCrsDv;
  emac.emac_dataif_gpio.rmii.rxd0_num = board::kEthRxd0;
  emac.emac_dataif_gpio.rmii.rxd1_num = board::kEthRxd1;

  eth_mac_config_t mac_config = ETH_MAC_DEFAULT_CONFIG();
  eth_phy_config_t phy_config = ETH_PHY_DEFAULT_CONFIG();
  phy_config.phy_addr = board::kEthPhyAddress;
  phy_config.reset_gpio_num = board::kEthPhyReset;
  esp_eth_mac_t* mac = esp_eth_mac_new_esp32(&emac, &mac_config);
  esp_eth_phy_t* phy = esp_eth_phy_new_ip101(&phy_config);
  if (mac == nullptr || phy == nullptr) { ESP_LOGE(kTag, "the MAC or the IP101 driver could not be created"); return nullptr; }

  esp_eth_config_t config = ETH_DEFAULT_CONFIG(mac, phy);
  esp_eth_handle_t handle = nullptr;
  esp_err_t err = esp_eth_driver_install(&config, &handle);
  if (err != ESP_OK) { ESP_LOGE(kTag, "no PHY answers on the RMII bus (check the module, the pins of the table and the clock): %s", esp_err_to_name(err)); return nullptr; }

  // the internal MAC has the address the chip vendor burned in for Ethernet: two nodes never share one
  std::uint8_t address[6]{};
  err = esp_read_mac(address, ESP_MAC_ETH);
  if (err == ESP_OK) err = esp_eth_ioctl(handle, ETH_CMD_S_MAC_ADDR, address);
  if (err != ESP_OK) { ESP_LOGE(kTag, "the address of the cable port could not be set: %s", esp_err_to_name(err)); esp_eth_driver_uninstall(handle); return nullptr; }
  return handle;
}

}  // namespace eh3d
