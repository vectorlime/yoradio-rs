# yoRadio-rs

**English** | [Русский](README.ru.md)

Builds and flashes the yoRadio-rs internet radio from VS Code or VSCodium, much like pioarduino does for
its projects. The extension is part of the yoradio-rs project and works only in its folder.

## Install

1. Install the programs listed in the readme of the project.
2. Open the project folder. When the editor offers to install "yoRadio-rs", press "Install".

If the offer does not appear, open Extensions and look under "Recommended".

## First start

1. Click the radio icon at the side to open the commands.
2. Run "Setup" once. It downloads several GB.
3. Connect the board by USB and run "Flash". If there are no Wi-Fi networks yet, it asks for them first.

## Commands

| Command | What it does |
|---|---|
| Port | chooses the port of the board; "Automatic" searches for it |
| Setup | installs ESP-IDF into the project folder, needed once |
| Wi-Fi | edits the Wi-Fi networks and sends them to the board |
| Build | builds the firmware; no board needed |
| Flash | builds, flashes the board, sends the Wi-Fi networks and shows the log |
| Monitor | restarts the board and shows its log, without flashing |
| Simulator | shows the radio in a window on the computer, with sound; no board needed |
| All checks | checks the code and builds everything; meant for developers |

The output appears in the terminal. `Ctrl+]` closes the log of the board.

## If something does not work

- **The board is not found:** choose its port under "Port". On Linux your user also needs access to serial
  ports, see the readme of the project.
- **"ESP-IDF is not installed":** run "Setup".
- **Windows:** the scripts behind Setup, Build and All checks were tested on Windows 11; the extension
  itself and flashing a board were not. Keep the project in a short path without spaces, for example `C:\yoradio-rs`.
