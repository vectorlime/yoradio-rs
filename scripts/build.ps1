# Builds the firmware; the result is firmware\build\yoradio.bin.
. "$PSScriptRoot\env.ps1"
Enable-Idf
Invoke-Idf (@('build') + $args)
