# Sourced by the other scripts: paths of the project's own ESP-IDF.
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IDF_VERSION=v6.1.1
export IDF_TOOLS_PATH="$ROOT/.espressif"
export IDF_PATH="$IDF_TOOLS_PATH/esp-idf/$IDF_VERSION"

# Puts the compilers and idf.py on the PATH.
activate_idf() {
    if [ ! -f "$IDF_PATH/export.sh" ]; then
        echo "ESP-IDF is not installed: run scripts/setup.sh" >&2
        return 1
    fi
    # shellcheck source=/dev/null
    . "$IDF_PATH/export.sh" >/dev/null
    LIBCLANG_PATH="$(dirname "$(find "$IDF_TOOLS_PATH/tools/esp-clang-libs" -name 'libclang.dylib' -o -name 'libclang.so' | head -n 1)")"
    export LIBCLANG_PATH
}
