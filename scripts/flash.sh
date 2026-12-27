#!/usr/bin/env bash
# Builds the firmware, writes it to the board, sends the Wi-Fi networks of
# ~/.config/yoradio/wifi.toml and shows the log of the board (Ctrl+] ends).
# Usage: flash.sh [port]; without a port the board is searched for.
set -euo pipefail
. "$(dirname "$0")/env.sh"
activate_idf
# Before the long part: asks for networks when there are none, stops at a mistake in the file.
python "$ROOT/scripts/wifi_menu.py" --before-flash
cd "$ROOT/firmware"
port=()
if [ $# -gt 0 ]; then
    port=(-p "$1")
fi
idf.py --preview ${port[@]+"${port[@]}"} flash
python "$ROOT/scripts/send_wifi.py" "$@"
idf.py --preview ${port[@]+"${port[@]}"} monitor
