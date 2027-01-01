// The parts of ESP-IDF the firmware calls; see idf-sys/build.rs for the list of functions.
#pragma once

#include <dirent.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <unistd.h>

#include "driver/gpio.h"
#include "driver/i2c_master.h"
#include "driver/i2s_std.h"
#include "driver/ledc.h"
#include "driver/sdspi_host.h"
#include "driver/spi_common.h"
#include "driver/uart.h"
#include "driver/usb_serial_jtag.h"
#include "esp_a2dp_api.h"
#include "esp_bt.h"
#include "esp_bt_device.h"
#include "esp_bt_main.h"
#include "esp_crt_bundle.h"
#include "esp_err.h"
#include "esp_event.h"
#include "esp_gap_bt_api.h"
#include "esp_heap_caps.h"
#include "esp_http_server.h"
#include "esp_lcd_panel_ops.h"
#include "esp_lcd_panel_rgb.h"
#include "esp_netif.h"
#include "esp_partition.h"
#include "esp_random.h"
#include "esp_sntp.h"
#include "esp_spiffs.h"
#include "esp_timer.h"
#include "esp_tls.h"
#include "esp_vfs_fat.h"
#include "esp_wifi.h"
#include "freertos/FreeRTOS.h"
#include "freertos/queue.h"
#include "freertos/task.h"
#include "lwip/dns.h"
#include "lwip/sockets.h"
#include "mbedtls/ssl.h"
#include "nvs.h"
#include "nvs_flash.h"

// Belongs to esp_crt_bundle.c, but its header leaves it out.
int esp_crt_verify_callback(void *buf, mbedtls_x509_crt *crt, int depth, uint32_t *flags);

// Prepares the Bluetooth controller and the stack above it, for the same reason as below.
esp_err_t yoradio_bluetooth_init(void);

// Mounts the card with the default configuration of the driver, for the same reason as below.
esp_err_t yoradio_card_mount(const char *path, spi_host_device_t host, int cs, int khz,
                             const esp_vfs_fat_mount_config_t *config, sdmmc_card_t **card);

// Starts a server that lets handlers use patterns, for the same reason as below.
esp_err_t yoradio_http_start(httpd_handle_t *server);

// Prepares Wi-Fi with the default configuration, which ESP-IDF only offers as a C macro.
esp_err_t yoradio_wifi_init(void);
