#!/usr/bin/env bash
# Restarts the board and shows its log (Ctrl+] ends), without building or flashing.
# Usage: monitor.sh [port]; without a port the board is searched for.
set -euo pipefail
. "$(dirname "$0")/env.sh"
activate_idf
cd "$ROOT/firmware"
port=()
if [ $# -gt 0 ]; then
    port=(-p "$1")
fi
idf.py --preview ${port[@]+"${port[@]}"} monitor
