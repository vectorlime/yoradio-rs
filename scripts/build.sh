#!/usr/bin/env bash
# Builds the firmware; the result is firmware/build/yoradio.bin.
set -euo pipefail
. "$(dirname "$0")/env.sh"
activate_idf
cd "$ROOT/firmware"
idf.py --preview build "$@"
