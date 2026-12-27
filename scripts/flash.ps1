# Builds the firmware, writes it to the board, sends the Wi-Fi networks of
# ~\.config\yoradio\wifi.toml and shows the log of the board (Ctrl+] ends).
# Usage: flash.ps1 [port]; without a port the board is searched for.
param([string]$Port)
. "$PSScriptRoot\env.ps1"
Enable-Idf
# Before the long part: asks for networks when there are none, stops at a mistake in the file.
Invoke-Checked { python "$PSScriptRoot\wifi_menu.py" --before-flash }
$portArgument = @(Get-PortArgument $Port)
Invoke-Idf ($portArgument + 'flash')
$portOnly = @($Port | Where-Object { $_ })
Invoke-Checked { python "$PSScriptRoot\send_wifi.py" @portOnly }
Invoke-Idf ($portArgument + 'monitor')
