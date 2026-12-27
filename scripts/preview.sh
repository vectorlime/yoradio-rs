#!/usr/bin/env bash
# Draws the screens to out/preview; with --accept they become the reference check.sh compares with,
# and the pictures of the readme in docs/screenshots.
set -euo pipefail
. "$(dirname "$0")/env.sh"
cd "$ROOT"
target=out/preview
readme=out/preview/readme
if [ "${1:-}" = --accept ]; then
    target=tools/preview/reference
    readme=docs/screenshots
fi
cargo run --locked -p preview -- "$target" "$readme"
