"""Sends the Wi-Fi networks to the board over the cable; used by the script `flash` and the menu.

Usage: send_wifi.py [port]
"""

import sys
import time
import zlib

import esptool
import serial

import wifi_file

TIMEOUT_S = 40
# Messages of firmware/app/src/lib.rs.
SAVED = b"Wi-Fi networks saved"
FAILED = b"Wi-Fi networks not saved"


def encode(networks: dict[str, str]) -> bytes:
    """The line `Inbox` in crates/net/src/wifi.rs reads."""
    text = "\t".join(field for network in networks.items() for field in network).encode()
    # The first line break ends whatever the board has received before.
    return b"\nwifi\t%08x\t%s\n" % (zlib.crc32(text), text)


def find_port() -> str:
    esp = esptool.get_default_connected_device(
        serial_list=esptool.get_port_list(),
        port=None,
        connect_attempts=4,
        initial_baud=115200,
        chip="esp32s31",
    )
    if esp is None:
        sys.exit("The board was not found: name the port.")
    # The search leaves the board in the bootloader.
    esp.hard_reset()
    esp._port.close()
    return esp.serial_port


def connect(name: str) -> serial.Serial:
    port = serial.Serial()
    port.port = name
    port.baudrate = 115200
    port.timeout = 1
    port.write_timeout = 1
    # These lines would hold the board in reset.
    port.dtr = False
    port.rts = False
    port.open()
    return port


def send(name: str, message: bytes) -> bool:
    """Repeats the message until the board, which may still be starting, answers."""
    deadline = time.monotonic() + TIMEOUT_S
    port = None
    log = b""
    try:
        while time.monotonic() < deadline:
            try:
                if port is None:
                    port = connect(name)
                port.write(message)
                end = time.monotonic() + 1
                while time.monotonic() < end:
                    log += port.read(port.in_waiting or 1)
            except serial.SerialException:
                # The USB port of the chip disappears for a moment while the board restarts.
                if port is not None:
                    port.close()
                    port = None
                time.sleep(0.5)
                continue
            if SAVED in log:
                return True
            if FAILED in log:
                return False
            log = log[-len(FAILED) :]
    finally:
        if port is not None:
            port.close()
    return False


def send_networks(networks: dict[str, str], ports: list[str]) -> None:
    """Without a port the board is searched for."""
    if not networks:
        print("No Wi-Fi networks to send: add them with the script `wifi`. The board keeps those it has.")
        return
    name = ports[0] if ports else find_port()
    if not send(name, encode(networks)):
        sys.exit("The board did not save the Wi-Fi networks.")
    print(f"Wi-Fi networks saved: {', '.join(networks)}.")


def main() -> None:
    send_networks(wifi_file.load(), sys.argv[1:])


if __name__ == "__main__":
    main()
