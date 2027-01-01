//! Generates the Rust bindings to ESP-IDF with the include paths and definitions it compiles
//! `main/bindings.c` with, so that the structures match the configured firmware.
//!
//! Used by the build script of `firmware/idf-sys`.

use std::{collections::HashMap, fs, path::Path, process::Command};

use anyhow::{Context, Result, ensure};
use bindgen::callbacks::{EnumVariantValue, FieldInfo, ItemInfo, ItemKind, ParseCallbacks};

const FUNCTIONS: &[&str] = &[
    "abort",
    "close",
    "closedir",
    "dns_gethostbyname",
    "esp_a2d_audio_buff_alloc",
    "esp_a2d_audio_buff_free",
    "esp_a2d_media_ctrl",
    "esp_a2d_register_callback",
    "esp_a2d_source_audio_data_send",
    "esp_a2d_source_connect",
    "esp_a2d_source_disconnect",
    "esp_a2d_source_init",
    "esp_a2d_source_register_stream_endpoint",
    "esp_bluedroid_enable",
    "esp_bt_config_file_path_update",
    "esp_bt_gap_cancel_discovery",
    "esp_bt_gap_register_callback",
    "esp_bt_gap_remove_bond_device",
    "esp_bt_gap_resolve_eir_data",
    "esp_bt_gap_set_device_name",
    "esp_bt_gap_set_pin",
    "esp_bt_gap_set_scan_mode",
    "esp_bt_gap_set_security_param",
    "esp_bt_gap_ssp_confirm_reply",
    "esp_bt_gap_start_discovery",
    "esp_crt_bundle_attach",
    "esp_crt_verify_callback",
    "esp_err_to_name",
    "esp_event_loop_create_default",
    "esp_lcd_new_rgb_panel",
    "esp_lcd_panel_draw_bitmap",
    "esp_lcd_panel_init",
    "esp_lcd_panel_mirror",
    "esp_lcd_panel_reset",
    "esp_netif_create_default_wifi_ap",
    "esp_netif_create_default_wifi_sta",
    "esp_netif_get_ip_info",
    "esp_netif_init",
    "esp_netif_tcpip_exec",
    "esp_partition_find_first",
    "esp_partition_read",
    "esp_random",
    "esp_sntp_init",
    "esp_sntp_setservername",
    "esp_timer_get_time",
    "esp_tls_conn_destroy",
    "esp_tls_conn_new_async",
    "esp_tls_conn_read",
    "esp_tls_conn_write",
    "esp_tls_get_bytes_avail",
    "esp_tls_get_conn_sockfd",
    "esp_tls_get_conn_state",
    "esp_tls_get_ssl_context",
    "esp_tls_init",
    "esp_vfs_fat_sdcard_unmount",
    "esp_vfs_spiffs_register",
    "esp_wifi_connect",
    "esp_wifi_disconnect",
    "esp_wifi_set_config",
    "esp_wifi_set_mode",
    "esp_wifi_set_ps",
    "esp_wifi_set_storage",
    "esp_wifi_sta_get_ap_info",
    "esp_wifi_start",
    "fclose",
    "ferror",
    "fopen",
    "fread",
    "fwrite",
    "gpio_config",
    "gpio_set_level",
    "heap_caps_aligned_alloc",
    "heap_caps_free",
    "heap_caps_get_free_size",
    "httpd_register_uri_handler",
    "httpd_req_get_hdr_value_str",
    "httpd_req_recv",
    "httpd_resp_send",
    "httpd_resp_set_hdr",
    "httpd_resp_set_status",
    "httpd_resp_set_type",
    "i2c_master_bus_add_device",
    "i2c_master_probe",
    "i2c_master_transmit",
    "i2c_master_transmit_receive",
    "i2c_new_master_bus",
    "i2s_channel_enable",
    "i2s_channel_init_std_mode",
    "i2s_channel_write",
    "i2s_new_channel",
    "ipaddr_ntoa_r",
    "ledc_channel_config",
    "ledc_set_duty",
    "ledc_timer_config",
    "ledc_update_duty",
    "lseek",
    "lwip_poll",
    "mbedtls_ssl_conf_authmode",
    "mbedtls_ssl_conf_verify",
    "mbedtls_ssl_get_verify_result",
    "nvs_commit",
    "nvs_erase_key",
    "nvs_flash_init",
    "nvs_get_blob",
    "nvs_get_u16",
    "nvs_get_u32",
    "nvs_get_u8",
    "nvs_open",
    "nvs_set_blob",
    "nvs_set_u16",
    "nvs_set_u32",
    "nvs_set_u8",
    "open",
    "opendir",
    "printf",
    "read",
    "readdir",
    "remove",
    "rename",
    "spi_bus_free",
    "spi_bus_initialize",
    "time",
    "uart_driver_install",
    "uart_read_bytes",
    "usb_serial_jtag_driver_install",
    "usb_serial_jtag_read_bytes",
    "uxQueueMessagesWaiting",
    "vTaskDelay",
    "xQueueGenericCreate",
    "xQueueGenericSend",
    "xQueueReceive",
    "xTaskCreatePinnedToCore",
    "yoradio_bluetooth_init",
    "yoradio_card_mount",
    "yoradio_http_start",
    "yoradio_wifi_init",
];

const CONSTANTS: &[&str] = &[
    "CONFIG_ESP_CONSOLE_UART_NUM",
    "DT_DIR",
    "ESP_A2D_MCT_SBC",
    "ESP_A2D_SBC_CIE_ALLOC_MTHD_LOUDNESS",
    "ESP_A2D_SBC_CIE_BLOCK_LEN_12",
    "ESP_A2D_SBC_CIE_BLOCK_LEN_16",
    "ESP_A2D_SBC_CIE_BLOCK_LEN_4",
    "ESP_A2D_SBC_CIE_BLOCK_LEN_8",
    "ESP_A2D_SBC_CIE_CH_MODE_JOINT_STEREO",
    "ESP_A2D_SBC_CIE_CH_MODE_MONO",
    "ESP_A2D_SBC_CIE_NUM_SUBBANDS_8",
    "ESP_A2D_SBC_CIE_SF_48K",
    "ESP_BT_EIR_TYPE_CMPL_LOCAL_NAME",
    "ESP_BT_EIR_TYPE_SHORT_LOCAL_NAME",
    "ESP_BT_IO_CAP_NONE",
    "ESP_ERR_INVALID_STATE",
    "ESP_ERR_NVS_NOT_FOUND",
    "ESP_ERR_WIFI_NOT_CONNECT",
    "ESP_FAIL",
    "ESP_OK",
    "ESP_TLS_ERR_SSL_WANT_READ",
    "ESP_TLS_ERR_SSL_WANT_WRITE",
    "MALLOC_CAP_8BIT",
    "MALLOC_CAP_INTERNAL",
    "MALLOC_CAP_SPIRAM",
    "MBEDTLS_SSL_VERIFY_OPTIONAL",
    "MBEDTLS_X509_BADCERT_NOT_TRUSTED",
    "O_RDONLY",
    "POLLERR",
    "POLLHUP",
    "POLLIN",
    "POLLOUT",
    "SEEK_END",
    "SEEK_SET",
    "configTICK_RATE_HZ",
];

/// Enumerations that no function mentions.
const TYPES: &[&str] = &["err_enum_t"];

/// Gives the C types Rust names: `esp_lcd_panel_t` becomes `EspLcdPanel`.
#[derive(Debug)]
struct RustNames;

impl ParseCallbacks for RustNames {
    fn item_name(&self, item: ItemInfo) -> Option<String> {
        match item.kind {
            ItemKind::Type => Some(camel_case(item.name)),
            ItemKind::Function => Some(snake_case(item.name)),
            ItemKind::Var => Some(item.name.to_uppercase()),
            _ => None,
        }
    }

    fn enum_variant_name(
        &self,
        _: Option<&str>,
        name: &str,
        _: EnumVariantValue,
    ) -> Option<String> {
        // Those with a hexadecimal number in them.
        name.contains("_0x").then(|| name.to_uppercase())
    }

    fn field_name(&self, field: FieldInfo<'_>) -> Option<String> {
        // The others may be keywords, which bindgen takes care of.
        let mixed = field.field_name.contains(|c: char| c.is_uppercase());
        mixed.then(|| snake_case(field.field_name))
    }
}

fn camel_case(name: &str) -> String {
    // These would become the same as `FILE`, `off_t` and `ino_t`.
    match name {
        "__FILE" => return "CFile".to_owned(),
        "_off_t" => return "BasicOff".to_owned(),
        "__off_t" => return "PlainOff".to_owned(),
        "__ino_t" => return "PlainIno".to_owned(),
        _ => {}
    }
    name.strip_suffix("_t")
        .unwrap_or(name)
        .split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (first, rest) = part.split_at(1);
            first.to_uppercase() + rest
        })
        .collect()
}

fn snake_case(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push('_');
        }
        out.extend(c.to_lowercase());
    }
    out
}

/// Writes the bindings to the declarations in `header` to `out`; `commands` is the
/// `compile_commands.json` of the firmware.
pub fn generate(commands: &Path, header: &Path, out: &Path) -> Result<()> {
    let mut builder = bindgen::Builder::default()
        .header(header.display().to_string())
        .clang_arg("--target=riscv32-esp-elf")
        .clang_arg("-nostdinc")
        .clang_args(compiler_arguments(commands)?)
        .use_core()
        .derive_default(true)
        .generate_comments(false)
        .layout_tests(false)
        .prepend_enum_name(false)
        .default_macro_constant_type(bindgen::MacroTypeVariation::Signed)
        .parse_callbacks(Box::new(RustNames));
    for name in FUNCTIONS {
        builder = builder.allowlist_function(name);
    }
    for name in CONSTANTS {
        builder = builder.allowlist_var(name);
    }
    for name in TYPES {
        builder = builder.allowlist_type(name);
    }
    builder.generate()?.write_to_file(out)?;
    Ok(())
}

/// Definitions and the complete include path of `bindings.c`.
fn compiler_arguments(commands: &Path) -> Result<Vec<String>> {
    let text = fs::read_to_string(commands).with_context(|| commands.display().to_string())?;
    let entries: Vec<HashMap<String, String>> = serde_json::from_str(&text)?;
    let entry = entries
        .iter()
        .find(|e| e.get("file").is_some_and(|f| Path::new(f).ends_with("main/bindings.c")))
        .context("bindings.c is not in compile_commands.json")?;
    let command = entry.get("command").context("no command")?;
    let words = if cfg!(windows) { windows_words(command) } else { shlex::split(command) }
        .context("unbalanced quotes in the command")?;
    let (compiler, arguments) = words.split_first().context("empty command")?;

    let mut out: Vec<String> = arguments.iter().filter(|a| a.starts_with("-D")).cloned().collect();

    // The compiler itself knows its include path best, including that of the C library.
    let mut query = Command::new(compiler);
    if let Some(directory) = entry.get("directory") {
        query.current_dir(directory);
    }
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            // What the original command compiles and where to
            "-o" | "-c" | "-MF" | "-MT" => {
                arguments.next();
            }
            "-MD" => {}
            _ => {
                query.arg(argument);
            }
        }
    }
    let empty = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let output = query.args(["-E", "-v", "-x", "c", empty]).output()?;
    let log = String::from_utf8(output.stderr)?;
    ensure!(output.status.success(), "the compiler failed: {log}");
    let paths = log
        .lines()
        .skip_while(|line| !line.starts_with("#include"))
        .take_while(|line| !line.starts_with("End of search list"))
        .filter(|line| line.starts_with(' '));
    out.extend(paths.map(|path| format!("-isystem{}", path.trim())));
    ensure!(out.iter().any(|a| a.starts_with("-isystem")), "no include path in: {log}");
    Ok(out)
}

/// Splits a command as the programs of Windows do: a backslash is part of a path unless a quote
/// follows.
fn windows_words(command: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quoted = false;
    let mut backslashes = 0;
    for c in command.chars() {
        if c == '\\' {
            backslashes += 1;
            continue;
        }
        if backslashes > 0 {
            let kept = if c == '"' { backslashes / 2 } else { backslashes };
            word.get_or_insert_default().extend(std::iter::repeat_n('\\', kept));
        }
        let escaped = backslashes % 2 == 1;
        backslashes = 0;
        match c {
            '"' if !escaped => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            ' ' | '\t' if !quoted => words.extend(word.take()),
            _ => word.get_or_insert_default().push(c),
        }
    }
    if backslashes > 0 {
        word.get_or_insert_default().extend(std::iter::repeat_n('\\', backslashes));
    }
    words.extend(word);
    (!quoted).then_some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_get_rust_names() {
        assert_eq!(camel_case("esp_lcd_panel_handle_t"), "EspLcdPanelHandle");
        assert_eq!(camel_case("FILE"), "FILE");
        assert_ne!(camel_case("__FILE"), "FILE");
    }

    #[test]
    fn commands_of_windows_are_split() {
        let command = r#"C:\idf\gcc.exe -DVER=\"v6\"  "-IC:/a b" "@C:\x\\" -c C:\main\bindings.c"#;
        let words = [
            r"C:\idf\gcc.exe",
            r#"-DVER="v6""#,
            "-IC:/a b",
            r"@C:\x\",
            "-c",
            r"C:\main\bindings.c",
        ];
        assert_eq!(windows_words(command), Some(words.map(str::to_owned).to_vec()));
        let words = ["a", "", r"b\"];
        assert_eq!(windows_words(r#"a "" b\"#), Some(words.map(str::to_owned).to_vec()));
        assert_eq!(windows_words(r#"a "b"#), None);
    }

    #[test]
    fn functions_get_rust_names() {
        assert_eq!(snake_case("vTaskDelay"), "v_task_delay");
        assert_eq!(snake_case("nvs_open"), "nvs_open");
    }
}
