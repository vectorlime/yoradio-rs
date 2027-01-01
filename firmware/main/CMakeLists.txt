set(components bt esp_lcd esp_driver_gpio esp_driver_i2c esp_driver_i2s
    esp_driver_ledc esp_driver_uart esp_driver_sdspi esp_driver_spi esp_driver_usb_serial_jtag
    fatfs nvs_flash spiffs esp_timer esp_psram
    esp_event esp_partition esp_http_server esp_netif esp_wifi esp-tls lwip mbedtls sdmmc)

# The C and C++ decoders are built here and not by cargo, because only ESP-IDF knows the right
# flags. The definitions are those of crates/codecs/build.rs.
get_filename_component(codecs "../../crates/codecs" ABSOLUTE)
set(decoders "${codecs}/cpp")
set(opus "${codecs}/c/opus")
set(tremor "${codecs}/c/tremor")
file(GLOB opus_sources "${opus}/celt/*.c" "${opus}/silk/*.c" "${opus}/src/*.c")
list(APPEND opus_sources "${codecs}/c/opus.c")
file(GLOB tremor_sources "${tremor}/*.c")
list(APPEND tremor_sources "${codecs}/c/vorbis.c")

# bindings.c compiles the header the Rust bindings are generated from; the generator takes its
# compiler flags from the entry of this file in compile_commands.json.
idf_component_register(
    SRCS "bindings.c"
        "${decoders}/decoders.cpp"
        "${decoders}/aac_decoder/libfaad/neaacdec.cpp"
        "${codecs}/c/mp3.c"
        ${opus_sources}
        ${tremor_sources}
    PRIV_INCLUDE_DIRS "${decoders}"
    PRIV_REQUIRES ${components})
# Damaged frames make the integers of the AAC decoder overflow.
target_compile_options(${COMPONENT_LIB} PRIVATE $<$<COMPILE_LANGUAGE:CXX>:-fwrapv>)
if(NOT CMAKE_BUILD_EARLY_EXPANSION)
    set_source_files_properties(${opus_sources} PROPERTIES
        COMPILE_DEFINITIONS
            "OPUS_BUILD;PACKAGE_VERSION=\"1.6.1\";VAR_ARRAYS;FIXED_POINT;DISABLE_FLOAT_API;HAVE_LRINT;HAVE_LRINTF"
        INCLUDE_DIRECTORIES "${opus}/include;${opus}/celt;${opus}/silk;${opus}")
    set_source_files_properties(${tremor_sources} PROPERTIES
        COMPILE_OPTIONS "-fwrapv"
        INCLUDE_DIRECTORIES "${tremor}")

    set(rust_dir "${CMAKE_SOURCE_DIR}")
    set(rust_lib "${rust_dir}/target/riscv32imafc-unknown-none-elf/release/libyoradio_app.a")

    # Cargo knows by itself whether there is anything to do.
    add_custom_target(rust_app
        COMMAND ${CMAKE_COMMAND} -E env
            "IDF_COMPILE_COMMANDS=${CMAKE_BINARY_DIR}/compile_commands.json"
            cargo build --release --locked
        WORKING_DIRECTORY "${rust_dir}"
        BYPRODUCTS "${rust_lib}"
        USES_TERMINAL
        VERBATIM)

    add_prebuilt_library(yoradio_app "${rust_lib}" PRIV_REQUIRES ${components})
    add_dependencies(${COMPONENT_LIB} rust_app)
    # The libraries call each other, so the linker has to be told what to take from which.
    set(functions app_main yoradio_bluetooth_init yoradio_card_mount yoradio_http_start yoradio_wifi_init yoradio_mp3_new yoradio_aac_new
        yoradio_opus_new yoradio_vorbis_new)
    list(TRANSFORM functions PREPEND "-u ")
    target_link_libraries(${COMPONENT_LIB} INTERFACE yoradio_app ${functions})
endif()
