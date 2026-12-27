# All checks: interface and tools, dependencies, firmware. Stops at the first failure.
# `check.ps1 host` leaves out the firmware.
param([ValidateSet('all', 'host')][string]$Parts = 'all')
. "$PSScriptRoot\env.ps1"
Set-Location $Root

Invoke-Checked { cargo fmt --all --check }
Invoke-Checked { cargo clippy --locked --workspace --all-targets }
Invoke-Checked { cargo clippy --locked -p yoradio-ui --target riscv32imafc-unknown-none-elf }
Invoke-Checked { cargo test --locked --workspace }
Invoke-Checked { cargo run --locked -p preview -- --check tools/preview/reference docs/screenshots }

# Every picture the readmes show must exist.
$missing = Select-String -Path README.md, README.ru.md -Pattern '\]\(([^)]+\.png)\)' -AllMatches |
    ForEach-Object { $_.Matches } | ForEach-Object { $_.Groups[1].Value } |
    Where-Object { -not (Test-Path $_) }
if ($missing) { Exit-WithError "No picture: $($missing -join ', ')" }

Invoke-Checked { cargo deny --locked check }
Invoke-Checked { cargo deny --locked --manifest-path firmware/Cargo.toml --config deny.toml check }

if ($Parts -eq 'all') {
    Enable-Idf
    Set-Location "$Root\firmware"
    Invoke-Checked { cargo fmt --all --check }
    Invoke-Idf 'build'
    # Only our own code: idf-sys is generated, its generator is checked above.
    $env:IDF_COMPILE_COMMANDS = "$Root\firmware\build\compile_commands.json"
    Invoke-Checked { cargo clippy --release --locked -p yoradio-app --no-deps }
}
Write-Output 'All checks passed.'
