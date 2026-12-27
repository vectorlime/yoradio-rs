# Sourced by the other PowerShell scripts, which do on Windows what the .sh files next to them do on
# macOS and Linux: change both together. They must run in Windows PowerShell 5.1 and hold only ASCII.
$ErrorActionPreference = 'Stop'
$Root = Split-Path -Parent $PSScriptRoot
$IdfVersion = 'v6.1.1' # as in env.sh
$env:IDF_TOOLS_PATH = Join-Path $Root '.espressif'
$env:IDF_PATH = Join-Path $env:IDF_TOOLS_PATH "esp-idf\$IdfVersion"

# PowerShell goes on after a program that failed; this ends the script. The program has said why.
function Invoke-Checked([scriptblock]$Command) {
    & $Command
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

function Exit-WithError([string]$Message) {
    [Console]::Error.WriteLine($Message)
    exit 1
}

# Without Python, Windows has a `python` that only opens the store.
function Assert-Python {
    if (Get-Command python -ErrorAction SilentlyContinue) {
        python -c 'import sys; sys.exit(sys.version_info < (3, 11))'
        if ($LASTEXITCODE -eq 0) { return }
    }
    Exit-WithError 'Python 3.11 or newer is needed: install it from python.org with "Add python.exe to PATH".'
}

# Puts the compilers and the Python of ESP-IDF on the PATH.
function Enable-Idf {
    if (-not (Test-Path "$env:IDF_PATH\export.ps1")) {
        Exit-WithError 'ESP-IDF is not installed: run scripts\setup.ps1'
    }
    Assert-Python
    . "$env:IDF_PATH\export.ps1" | Out-Null
    $libclang = Get-ChildItem "$env:IDF_TOOLS_PATH\tools\esp-clang-libs" -Recurse -Filter libclang.dll |
        Select-Object -First 1
    if (-not $libclang) { Exit-WithError 'libclang.dll is missing: run scripts\setup.ps1' }
    $env:LIBCLANG_PATH = $libclang.DirectoryName
    # The libraries it needs lie next to it.
    $env:PATH += ";$env:LIBCLANG_PATH"
}

# Runs idf.py in the folder of the firmware.
function Invoke-Idf([string[]]$Arguments) {
    Push-Location (Join-Path $Root 'firmware')
    try {
        Invoke-Checked { python "$env:IDF_PATH\tools\idf.py" --preview @Arguments }
    } finally {
        Pop-Location
    }
}

function Get-PortArgument([string]$Port) {
    if ($Port) { '-p', $Port }
}
