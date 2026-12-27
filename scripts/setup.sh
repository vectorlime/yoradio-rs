#!/usr/bin/env bash
# Installs everything the firmware build needs into .espressif (several GB). Safe to repeat.
set -euo pipefail
. "$(dirname "$0")/env.sh"

if [ ! -d "$IDF_PATH" ]; then
    git clone --depth 1 --branch "$IDF_VERSION" \
        https://github.com/espressif/esp-idf.git "$IDF_PATH"
fi
# On its own, so that repeating the script completes an interrupted download.
git -C "$IDF_PATH" submodule update --init --recursive --depth 1
"$IDF_PATH/install.sh" esp32s31
python3 "$IDF_PATH/tools/idf_tools.py" install esp-clang-libs
rustup target add riscv32imafc-unknown-none-elf
