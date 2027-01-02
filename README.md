# yoradio-rs

**English** | [Русский](README.ru.md)

Internet radio firmware for the **Guition JC8048F550C_I** board: ESP32-S31, 5" touch display
(800×480), ES8389 audio codec. It is a Rust port of the C++ firmware yoRadio-S31-5inch, which is based
on yoRadio-Fusion and
[yoRadio](https://github.com/e2002/yoradio).

The project is written in Rust; the decoders of AAC, MP3, Opus and Vorbis are third-party C and C++
libraries.

![Player screen, drawn with sample data](docs/screenshots/en/player.png)

> **Work in progress.** The firmware builds, but has not been tested on the board yet. The same
> interface, network code and decoders run in the simulator on a computer.

## Status

| Feature | State |
|---|---|
| Display, touch, station list, favorites, volume | written, not tested on the board |
| Wi-Fi, playback of MP3, AAC, FLAC, Opus and Vorbis | written, not tested on the board |
| Clock from the internet, choice of language (English, Russian) and time zone | written, not tested on the board |
| Nine skins, three clocks and the effect of an old CRT monitor | written, not tested on the board |
| Web interface: editing stations, search in a catalogue, import and export, Wi-Fi setup from a phone | written, tested in the simulator, not on the board |
| Equalizer, spectrum and level meter, screensavers | written, tested in the simulator, not on the board |
| Sleep timer, alarm | written, covered by automatic tests, not tested on the board |
| Weather | written, tested in the simulator, not on the board |
| Album covers, station logos | written, tested in the simulator, not on the board |
| Podcasts | written, tested in the simulator, not on the board |
| Music and audiobooks from an SD card | written, tested in the simulator with a folder, not with a card |
| Bluetooth speaker | written, covered by automatic tests, not tested on the board |

IR remotes, rotary encoders, DLNA and other displays are not supported.

## Try it on a computer

The simulator shows the radio in a window and plays sound; the mouse is the finger. No board and no
ESP-IDF needed. It is developed on macOS. On Ubuntu 24.04 and Manjaro the
simulator was tested in a container (ARM). On Windows 11 it was built and
passed the tests, but its window and sound were not tried.

1. Install [Rust](https://rustup.rs) and a C/C++ compiler:
   - macOS: `xcode-select --install`
   - Debian/Ubuntu:
     `sudo apt install build-essential cmake pkg-config libasound2-dev libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev`
   - Arch/Manjaro:
     `sudo pacman -S --needed base-devel cmake alsa-lib libxkbcommon wayland libx11 libxcursor`
   - Windows: agree when the installer of Rust offers the C++ tools of Visual Studio
2. In the project folder run:

   ```sh
   cargo run
   ```

`cargo run -- --card <folder>` takes a folder for the SD card. `cargo run -- --stations` checks which stations of the built-in list are on the air right now.

## Install on the board

### Before you start

- Enter your Wi-Fi networks in a file, see below, or later from a phone.
- **Do not erase the flash** (`erase-flash`): that deletes the Wi-Fi networks, stations and settings.
  Normal flashing keeps them.
- Use a 5 V / 2 A power supply. A USB port of a computer may be too weak at high volume, and the
  board restarts.

### Steps

1. Install Rust as above, plus git and Python 3.11 or newer:
   - Debian/Ubuntu: `sudo apt install git python3-venv ninja-build libusb-1.0-0`
   - Arch/Manjaro: `sudo pacman -S --needed git python ninja libusb`
   - Windows: [Git](https://git-scm.com) and [Python](https://www.python.org) with "Add python.exe to PATH"
2. Install ESP-IDF into the project folder. This is needed once and takes several GB:

   ```sh
   scripts/setup.sh
   ```

3. Linux only: allow access to the serial port, then log out and in again:

   ```sh
   sudo usermod -aG dialout $USER  # Debian/Ubuntu
   sudo usermod -aG uucp $USER     # Arch/Manjaro
   ```

4. Add your Wi-Fi networks, up to 10:

   ```sh
   scripts/wifi.sh
   ```

   The menu adds, changes and deletes networks. You can also write the file
   `~/.config/yoradio/wifi.toml` by hand; the radio tries the networks from top to bottom:

   ```toml
   "Home" = "password"
   "Cafe" = ""  # without a password
   ```

   A `wifi.toml` in the project folder is moved there by the scripts. The passwords do not get into
   git, but they are not encrypted.

5. Connect the board by USB, then build and flash. Without Wi-Fi networks the script opens the menu of
   step 4 first:

   ```sh
   scripts/flash.sh
   ```

   If the board is not found, name the port: `scripts/flash.sh /dev/ttyUSB0`.

To change the networks later, run `scripts/wifi.sh` again and choose `s` to send them to the board. The
list replaces the one on the board, with the networks entered from a phone; an empty one changes nothing.

The log of the board appears after flashing; `Ctrl+]` closes it. To build without flashing, use
`scripts/build.sh`; the result is `firmware/build/yoradio.bin`.

### On Windows

Setup, build and all checks were tested on Windows 11 in a virtual machine; flashing a board was not. Keep the project in a short path without spaces, for example `C:\yoradio-rs`. For every
script `.sh` there is one for PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\setup.ps1
powershell -ExecutionPolicy Bypass -File scripts\flash.ps1 COM3
```

### Work in VS Code

The project brings its own extension for VS Code and VSCodium, with commands as in pioarduino: build,
flash, log of the board, simulator. The pioarduino extension cannot build this project.

**[How to install and use it](.vscode/extensions/yoradio-rs/README.md)**

## Controls

| Action | Result |
|---|---|
| Bottom buttons | stations, podcasts and SD card; previous, play/stop, next |
| Tap the station number | station list |
| Tap the Bluetooth sign | Bluetooth speakers |
| Tap the gear | settings: language, time zone, sleep timer and alarm, equalizer, appearance, same volume for all stations |
| Tap the star | adds the station to the favorites or removes it |
| Tap the star in the station list | shows only the favorites |
| Tap the cover beside the clock | shows it on the whole display; another tap closes it |
| Tap "15 s" or "30 s" while a file plays | goes back or on |
| Tap anywhere else on the player | play/stop |
| Swipe sideways on the player | volume |
| Swipe up or down in a list | turn the page |

A crossed-out shield means that the connection to the station is not protected: plain http or a
certificate that could not be verified. The station plays anyway.

## Web interface

Open the IP address from the display in a browser in the same network, for example
`http://192.168.1.23`. In the simulator it is <http://localhost:8080>.

- **Stations:** play, add, change, move and delete them, mark favorites. Import of M3U, PLS and
  `playlist.csv`, export as M3U.
- **Logos:** "Find logos" looks for them in the catalogue below. The address of a picture can also be
  entered by hand.
- **Search:** by name, genre or country in the catalogue [radio-browser.info](https://www.radio-browser.info).
  It shows the 20 most popular stations that work; you can listen to them on the phone first. The
  phone sends the search to the catalogue, the radio does not.
- **Podcasts:** search in the catalogue of Apple or enter the address of an RSS feed, add and delete.
  Here too the phone sends the search.
- **Weather:** choose the town whose weather the display shows.
- **Wi-Fi:** add and delete networks.

Without a known network, or after a minute without a connection, the radio opens the network
`yoRadio`. The display shows its password and the address of the page. It disappears a minute after
the radio has joined yours.

There is no password for the web interface: everyone in your network can use it. Do not make it
reachable from the internet.

## Skins

Tap the gear, "Appearance", then "Skin": Classic, Matrix, Synthpop, Amber, Aurora, Blueprint, Paper,
Rust, New Year, Space, Sunset, Night city, Vinyl and Sakura. "Old monitor" in "Appearance" adds dark lines and dim corners to any of them.

| | |
|---|---|
| ![Aurora](docs/screenshots/en/aurora.png) | ![Matrix](docs/screenshots/en/matrix.png) |
| ![Rust](docs/screenshots/en/rust.png) | ![Synthpop with the effect of an old monitor](docs/screenshots/en/crt.png) |

The clock is chosen in "Appearance" too: digital, with hands, with cards that flip or with nixie tubes.

| | |
|---|---|
| ![Flip clock](docs/screenshots/en/clock-flip-moving.png) | ![Nixie tube clock](docs/screenshots/en/clock-nixie.png) |

The strip below the clock shows the spectrum or the levels of both channels, or nothing. A screensaver
(clock, large spectrum or a dark display) comes after 1, 5, 15 or 30 minutes without a touch; the
first touch only ends it. It is off at the beginning.

| | |
|---|---|
| ![Screensaver with the spectrum](docs/screenshots/en/saver-spectrum.png) | ![Screensaver with the clock](docs/screenshots/en/saver-clock.png) |

## Equalizer

Tap the gear, then "Equalizer". Move the five sliders by up to 12 dB or choose a ready setting. Each slider
changes only the frequencies around it. Peaks that get too loud are made quieter for a moment, so that nothing is cut off.

## Same volume for all stations

Some stations send their sound quieter, others louder. The radio measures each one and evens out the volume, by
at most 12 dB either way. A new station needs a few seconds; after that its loudness is remembered. Files,
podcasts and the alarm are not changed.

To turn it off, tap the gear, then "Same volume for all stations". The volume corrections
set for stations in the web interface apply then; they are shown in the list below the name.

## Bluetooth speaker

Tap the Bluetooth sign at the top right, turn on pairing mode on the speaker and tap its name in the list.
The sound moves to the speaker, and the built-in loudspeaker is silent.

| Sign | Meaning |
|---|---|
| grey | no speaker is chosen |
| with a blue border | the chosen speaker is not connected |
| blue | the speaker is connected |

The radio remembers the speaker and connects again after it was off; until then the built-in loudspeaker plays.
To disconnect, tap the name of the speaker again. The alarm sounds on the speaker too when it is connected.

![Bluetooth speakers, sample data](docs/screenshots/en/bluetooth.png)

## Sleep timer and alarm

Tap the gear, then "Sleep and alarm".

- **Sleep timer:** stops the radio after 15, 30, 60 or 90 minutes.
- **Alarm:** plays the last station at the chosen volume, on the chosen days. If the station is silent
  for 30 seconds, a built-in tone sounds instead; touch the display to end it.

The radio gets the time from the internet. After a power cut the alarm only works when it has been
online again.

![Sleep timer and alarm](docs/screenshots/en/timers.png)

## Weather

Choose a town on the "Weather" tab of the web interface. The radio asks
[Open-Meteo](https://open-meteo.com/) (CC BY 4.0) every half an hour. Without a town it asks nothing.

## Podcasts and SD card

The first bottom button opens the lists; choose "Podcasts" or "SD card" at the top. Podcasts are added
on the web interface, and the display shows the newest 100 episodes of each.

| | |
|---|---|
| ![Episodes, sample data](docs/screenshots/en/episodes.png) | ![A podcast on the player, sample data](docs/screenshots/en/podcast.png) |

- **Files:** MP3, AAC, M4A, M4B, FLAC, Opus, Vorbis and WAV, up to 2 GB each. Apple Lossless does not
  play.
- **Card:** formatted with FAT32. Cards of 64 GB and more usually come with exFAT, which the radio
  cannot read. Nothing is ever written to the card.
- **Folders:** files play one after the other. A picture in the folder, best named `cover.jpg`,
  appears beside the clock; the limits are those of the logos.
- **Audiobooks and podcasts:** files of 10 minutes or more go on where they were stopped, also after the
  power was off; then up to two minutes may be repeated.

The alarm still plays the last station.

## Covers and logos

![Cover beside the clock, drawn with a sample picture](docs/screenshots/en/cover.png)

The cover of the song appears beside the clock, otherwise the logo of the station. For this the radio
sends the artist and the title to the search of Apple (iTunes). Not every song is found, and some
stations do not send the names of their songs. Logos must be PNG or JPEG files of up to 512 KB and
about one megapixel.

## Stations

The radio starts with the built-in [playlist.csv](crates/ui/assets/playlist.csv). When the web
interface or the star changes the list, it is saved on the board and used from then on. Each line holds
a name, an address and a volume correction, separated by tabs; a fourth field with `*` marks a favorite, a fifth one
is the address of the logo:

```text
Brian FM	http://ais-sa1.streamon.fm/7409_128k.aac	0
```

A list on the board, also one from the yoRadio firmware, is used instead of the built-in one. To change
the built-in list, edit the file and build again.

## Development

| Command | What it does |
|---|---|
| `scripts/check.sh` | all checks: formatting, clippy, tests, screens, dependencies, firmware |
| `scripts/check.sh host` | the same without the firmware |
| `scripts/preview.sh` | draws the screens to `out/preview` |
| `scripts/build.sh` | builds the firmware `firmware/build/yoradio.bin` |
| `scripts/flash.sh [port]` | builds and flashes the board, sends it the Wi-Fi networks and shows its log |
| `scripts/monitor.sh [port]` | restarts the board and shows its log, without flashing |

The checks need `cargo install cargo-deny`. Only stable Rust is used.

| Folder | Contents |
|---|---|
| `crates/ui` | interface |
| `crates/web` | web interface |
| `crates/net` | addresses, HTTP, song titles, choice of Wi-Fi network |
| `crates/weather` | weather from Open-Meteo |
| `crates/extras` | album covers and logos, order of the downloads |
| `crates/codecs` | decoders |
| `crates/player` | playback, shared by the board and the simulator |
| `firmware` | everything that touches the hardware |
| `tools` | simulator, screen previews, generators |

[CLAUDE.md](CLAUDE.md) describes the structure and the rules in more detail.

## License

[GPL-3.0](LICENSE). The bundled decoders are described in
[codecs/cpp](crates/codecs/cpp/README.md) and [codecs/c](crates/codecs/c/README.md). The fonts
have their own licenses: [DejaVu](crates/ui/assets/DejaVu-LICENSE.txt) and, for the digits of the
digital clock, which are made from it, [DSEG](crates/ui/assets/DSEG-LICENSE.txt).

Code from FAAD2 is copyright (c) Nero AG, www.nero.com

The `-rs` in the name means that the project is written in Rust. It is not affiliated with or endorsed
by the Rust Foundation or the Rust Project. The crab in the settings and on
the web interface is Ferris by Karen Rustad Tölva, who has given it to the [public domain](https://rustacean.net).
