#include "bindings.h"

esp_err_t yoradio_wifi_init(void)
{
    const wifi_init_config_t config = WIFI_INIT_CONFIG_DEFAULT();
    return esp_wifi_init(&config);
}

esp_err_t yoradio_http_start(httpd_handle_t *server)
{
    httpd_config_t config = HTTPD_DEFAULT_CONFIG();
    config.stack_size = 8192;
    // Browsers keep connections open; the station needs sockets too.
    config.max_open_sockets = 4;
    config.lru_purge_enable = true;
    config.uri_match_fn = httpd_uri_match_wildcard;
    return httpd_start(server, &config);
}

esp_err_t yoradio_bluetooth_init(void)
{
    esp_bt_controller_config_t controller = BT_CONTROLLER_INIT_CONFIG_DEFAULT();
    esp_err_t error = esp_bt_controller_init(&controller);
    if (error == ESP_OK) {
        error = esp_bt_controller_enable(ESP_BT_MODE_CLASSIC_BT);
    }
    if (error == ESP_OK) {
        esp_bluedroid_config_t stack = BT_BLUEDROID_INIT_CONFIG_DEFAULT();
        error = esp_bluedroid_init_with_cfg(&stack);
    }
    return error;
}

esp_err_t yoradio_card_mount(const char *path, spi_host_device_t host, int cs, int khz,
                             const esp_vfs_fat_mount_config_t *config, sdmmc_card_t **card)
{
    sdmmc_host_t spi = SDSPI_HOST_DEFAULT();
    spi.slot = host;
    spi.max_freq_khz = khz;
    sdspi_device_config_t slot = SDSPI_DEVICE_CONFIG_DEFAULT();
    slot.host_id = host;
    slot.gpio_cs = cs;
    return esp_vfs_fat_sdspi_mount(path, &spi, &slot, config, card);
}
