#!/usr/bin/env bash
# Menu for the Wi-Fi networks in ~/.config/yoradio/wifi.toml: add, change, delete, send to the board.
# To receive them the board must be running this firmware.
# Usage: wifi.sh [port]; without a port the board is searched for.
set -euo pipefail
. "$(dirname "$0")/env.sh"
activate_idf
python "$ROOT/scripts/wifi_menu.py" "$@"
