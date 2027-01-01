# yoradio-rs

Internet radio firmware for the Guition JC8048F550C_I board (ESP32-S31, 5" display, 800×480). A port
of the C++ project yoRadio-S31-5inch, which is the reference for behaviour and wiring; do not change it. It is not
part of this repository; the copy is in `~/Downloads/yoRadio-S31-5inch-main`. If it is not there, ask for it.

## Hard rules

- **Stable Rust only.** No nightly, `build-std` or `RUSTC_BOOTSTRAP`. Hence no `std` and no
  `esp-idf-svc` / `esp-idf-hal` / `esp-idf-sys` crates: they need `std`, which can only be built for
  this chip on nightly.
- The firmware is `no_std` + `alloc`. ESP-IDF functions are called through `firmware/idf-sys`.
- The board only boots with a **DIO / 40 MHz** image header; do not change it in
  `sdkconfig.defaults`.
- NVS and SPIFFS hold the settings, Wi-Fi networks and stations of the user: never erase the
  partitions. Only a SPIFFS partition that is completely blank is formatted. In NVS write only to the namespace `yoradio-rs`, on SPIFFS only through `storage.rs`.
- The numbers of `Skin`, `ClockFace`, `Language` and other choices stored on the board never change: a new variant gets
  a new number.
- The C++ firmware will not be used any more: no code for compatibility with it.

## Commands

| Command | What it does |
|---|---|
| `scripts/setup.sh` | once: installs ESP-IDF into `.espressif` (several GB) |
| `scripts/check.sh` | all checks, with `cargo deny` for both `Cargo.lock` files; required before saying "done" |
| `scripts/check.sh host` | the same without the firmware, for interface changes |
| `scripts/build.sh` | builds `firmware/build/yoradio.bin` |
| `cargo run` | simulator: the radio in a window, with sound, the mouse as the finger |
| `cargo run -- --card <folder>` | the same with a folder in place of the SD card |
| `cargo run -- --stations` | checks which stations of the built-in list play right now |
| `scripts/preview.sh` | draws the screens to `out/preview/*.png` |
| `scripts/preview.sh --accept` | makes the current pictures the reference and redraws `docs/screenshots`; look at them first |
| `scripts/flash.sh [port]` | flashes the board, sends it the Wi-Fi networks and shows its log; needs a terminal, run by a human |
| `scripts/monitor.sh [port]` | restarts the board and shows its log; needs a terminal, run by a human |

For Windows every script except `preview.sh` has a twin `.ps1`: change both together. The twins run in Windows
PowerShell 5.1 and hold only ASCII. Setup, build, check and the Wi-Fi menu were tested in a virtual machine with
Windows 11; sending to a board, flashing and the log were **not tested on Windows**.

`scripts/wifi.sh [port]` is a menu that edits the Wi-Fi networks in `~/.config/yoradio/wifi.toml` and
sends them to the board over the cable; it needs a terminal, run by a human. That file holds passwords: never print it or copy it into the project.

## Structure

- `crates/ui` — the whole interface: screens, gestures, station list, parsing of GT911 data. Knows
  nothing about the hardware and is tested on the computer. Texts live only in `l10n.rs`.
  Colours come from the palette of the skin (`skin.rs`), never from constants in a screen. The
  backgrounds are drawn by `scenery.rs`; `crt.rs` changes the finished pixels. A new skin: a variant
  with a palette, a background, a name and a picture in `tools/preview`.
- `crates/memory` — taking memory in a way that can fail. Everything between the network and the
  loudspeaker takes it with this crate only: `vec!`, `format!`, `to_owned` and the like restart the radio when
  there is none (`crates/codecs/tests/exhaustion.rs`, which runs on macOS only).
- `crates/net` — addresses, HTTP, song titles, receiving and joining the Wi-Fi networks. The connection itself
  comes from the user of the crate: the firmware or the simulator.
- `crates/web` — the web interface: answers requests, page in `page/`. Its texts live only in
  `page/texts.js`, in the languages of the display. Never send passwords to the page. The servers are in
  `firmware/app/src/http.rs` and `tools/simulator/src/web.rs`. The browser itself asks the catalogue and
  loads the logos.
- `crates/weather` — when to ask Open-Meteo, its address and its answer.
- `crates/extras` — weather, album covers (search of Apple), logos, episodes of podcasts (RSS) and folders of the card: what to load next,
  decoding and scaling of JPEG and PNG. `fetcher.rs` of the firmware and of the simulator carries out
  one order at a time. A panic on a damaged picture would restart the radio again and again.
- `crates/codecs` — MP3, AAC, FLAC, Opus, Vorbis, WAV. FLAC, WAV and the Ogg container are in Rust. AAC is
  C++ from the old firmware (`cpp/README.md`) with memory errors fixed. MP3, Opus and Vorbis are the
  libraries minimp3, libopus and Tremor (`c/README.md`). After changes in `c` or `cpp`, run damaged data
  through them under AddressSanitizer. Cargo builds them for the computer (`build.rs`), ESP-IDF for
  the board (`firmware/main/CMakeLists.txt`); the definitions in both places must match, except where the compiler of Microsoft lacks something.
- `crates/bluetooth` — the Bluetooth speaker: `link.rs` decides when to search, connect and start the stream,
  `sbc.rs` encodes the sound (48 kHz, joint stereo). After a change of the encoder decode its stream with ffmpeg
  before the sum in its test is changed.
- `crates/player` — playback shared by the board and the simulator: receiving, decoding, resampling
  to 48 kHz, equalizer, spectrum, volume, retry after an interruption, what to show on the display.
  `track.rs` plays files from any moment, `layout.rs` and `mp4.rs` find the moment in them; damaged files
  must not panic (`tests/tracks.rs`). `leveler.rs` makes all stations equally loud, `known.rs` remembers how
  loud each one was.
- `firmware/app` — the hardware: display, backlight, touch, settings, Wi-Fi, sound, main loop. Pins
  are in `board.rs`. Sound runs in two tasks on the second core (`player.rs`): receiver with decoder,
  and output to I2S. The SD card is in `card.rs`; the fetcher mounts it when a folder is opened. `bluetooth.rs` starts
  Bluetooth when a speaker is saved or its screen is opened, and never stops it.
- `firmware/idf-sys` — bindings generated during the build; clippy does not check them, so put no
  code of our own there. To use another ESP-IDF function: its header goes into
  `firmware/main/bindings.h`, its name into the list in `tools/idf-bindings/src/lib.rs`, its
  component into `firmware/main/CMakeLists.txt`.
- `firmware/main` — the CMake side: runs cargo and links the library. C is only for what ESP-IDF
  offers as a macro and nothing else.
- `tools/preview` — draws the screens as PNG and compares them with `tools/preview/reference`.
  The pictures of the readmes are drawn along with them into `docs/screenshots`, in `en` and `ru`.
- `tools/simulator` — the same interface, network code and decoders in a window; sound through
  `rodio`. Does not test the hardware. There is no ESP32-S31 emulator: the QEMU of ESP-IDF does not
  support this chip.
- `tools/import-assets` — converts the DejaVu fonts of the C++ project into `crates/ui/assets`.
  `cyrillic.py` next to it draws what those fonts lack: Cyrillic letters and the digits of the flip clock.
  `clock.py` draws the digits of the digital clock from DSEG7 Modern.
- `.vscode/extensions/yoradio-rs` — extension with a panel (port, Setup, Wi-Fi, Build, Flash, Monitor,
  Simulator, All checks); the commands only run the scripts. VS Code offers it by itself when the folder is opened. Its texts
  are in `package.nls*.json` and `l10n/`, its manual in `README.md` and `README.ru.md`: change both together.

`firmware` is a cargo workspace of its own because it builds for another target.

`sdkconfig` is created from `sdkconfig.defaults` once. After changing the defaults, delete
`firmware/sdkconfig` and build again.

The version of ESP-IDF is in `scripts/env.sh` and `scripts/env.ps1`: change both together.

`README.md` is the main readme, `README.ru.md` its Russian translation: change both together.

## How to verify

- Interface change: `scripts/preview.sh`, open the PNG files, then `scripts/check.sh host`.
- A build and pictures do not prove that the board works. If it was not tested on the board, say so.

## State

Everything planned is code complete and **nothing was tested on the board**. What was tested without it:

- With the simulator: web page, equalizer, spectrum, screensavers, weather, album covers, station logos, podcasts,
  music and audiobooks from the SD card (a folder in place of the card; the driver of the card was never run).
- Only by unit tests: sleep timer, alarm, Bluetooth speaker. The simulator has no Bluetooth.

The AAC decoder stays in C++ for now.

Not ported: IR remote, encoders, DLNA, drivers of other displays.

## Hardware

Sound on the board: ES8389, I2C 0x10 on the bus shared with touch; I2S BCLK 54, WS 47, DOUT 56; a
high level on GPIO 42 turns the amplifier on. The codec is clocked by BCLK: configure it only 300 ms
after I2S has started. The rate is always 48 kHz, the volume is applied in software.

Bluetooth: A2DP with the external codec of ESP-IDF, because the internal one knows only 44.1 kHz and will be removed.
Bluedroid keeps the keys of the speakers in our NVS namespace (`bt_cfg_key…`). Callbacks run in its task and only
put events into a queue.

SD card: over SPI (CLK 24, MOSI 25, MISO 20, CS 23), because the C++ firmware found that the SDMMC driver
hangs on this chip. 10 MHz: at 20 MHz the card stopped answering once. Low on GPIO 19 turns it on.
Only read, never format it.

A station plays with any certificate: it is checked only for the crossed-out shield icon, which is also
shown for plain http. Connections that carry passwords must verify the certificate.
