#!/usr/bin/env bash
# All checks: interface and tools, dependencies, firmware. The parts run at the same time; the
# output of a part is shown when it fails. `check.sh host` leaves out the firmware.
set -euo pipefail
. "$(dirname "$0")/env.sh"
cd "$ROOT"

host() {
    cargo fmt --all --check
    cargo clippy --locked --workspace --all-targets
    cargo clippy --locked -p yoradio-ui --target riscv32imafc-unknown-none-elf
    cargo test --locked --workspace
    cargo run --locked -p preview -- --check tools/preview/reference docs/screenshots
    readme_pictures
}

# Every picture the readmes show must exist.
readme_pictures() {
    local file picture missing=0
    for file in README.md README.ru.md; do
        while read -r picture; do
            if [ ! -f "$picture" ]; then
                echo "$file: no picture $picture"
                missing=1
            fi
        done < <(grep -oE '\]\([^)]+\.png\)' "$file" | sed 's/^](//; s/)$//')
    done
    return "$missing"
}

dependencies() {
    cargo deny --locked check
    cargo deny --locked --manifest-path firmware/Cargo.toml --config deny.toml check
}

firmware() {
    (cd firmware && cargo fmt --all --check)
    scripts/build.sh
    activate_idf
    cd firmware
    # Only our own code: idf-sys is generated, its generator is checked in `host`.
    IDF_COMPILE_COMMANDS="$PWD/build/compile_commands.json" \
        cargo clippy --release --locked -p yoradio-app --no-deps
}

logs="$(mktemp -d)"
trap 'rm -rf "$logs"' EXIT
parts=(host dependencies)
if [ "${1:-all}" = all ]; then
    parts+=(firmware)
fi

pids=()
for part in "${parts[@]}"; do
    # A subshell of its own, so that `set -e` stops the part at its first failure.
    (set -e; "$part") >"$logs/$part" 2>&1 &
    pids+=($!)
done

failed=0
for i in "${!parts[@]}"; do
    if wait "${pids[$i]}"; then
        echo "ok      ${parts[$i]}"
    else
        failed=1
        echo "FAILED  ${parts[$i]}"
        cat "$logs/${parts[$i]}"
    fi
done
exit "$failed"
