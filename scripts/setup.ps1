# Installs everything the firmware build needs into .espressif (several GB). Safe to repeat.
. "$PSScriptRoot\env.ps1"

# The compilers of ESP-IDF fail with longer paths and with spaces.
if ($Root.Length -gt 60 -or $Root -match '\s') {
    Exit-WithError "Move the project to a short path without spaces, for example C:\yoradio-rs. Now it is in $Root"
}
Assert-Python
if (-not (Test-Path $env:IDF_PATH)) {
    Invoke-Checked {
        git clone -c core.longpaths=true --depth 1 --branch $IdfVersion `
            https://github.com/espressif/esp-idf.git $env:IDF_PATH
    }
}
# On its own, so that repeating the script completes an interrupted download.
Invoke-Checked { git -C $env:IDF_PATH submodule update --init --recursive --depth 1 }
Invoke-Checked { & "$env:IDF_PATH\install.ps1" esp32s31 }
Invoke-Checked { python "$env:IDF_PATH\tools\idf_tools.py" install esp-clang-libs }
Invoke-Checked { rustup target add riscv32imafc-unknown-none-elf }
