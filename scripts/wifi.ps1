# Menu for the Wi-Fi networks in ~\.config\yoradio\wifi.toml: add, change, delete, send to the board.
# To receive them the board must be running this firmware.
# Usage: wifi.ps1 [port]; without a port the board is searched for.
. "$PSScriptRoot\env.ps1"
Enable-Idf
$menuArguments = $args
Invoke-Checked { python "$PSScriptRoot\wifi_menu.py" @menuArguments }
