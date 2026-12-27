# Restarts the board and shows its log (Ctrl+] ends), without building or flashing.
# Usage: monitor.ps1 [port]; without a port the board is searched for.
param([string]$Port)
. "$PSScriptRoot\env.ps1"
Enable-Idf
Invoke-Idf (@(Get-PortArgument $Port) + 'monitor')
