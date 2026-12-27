"""The file with the Wi-Fi networks. Edited by wifi_menu.py or by hand, so comments are kept."""

import json
import os
import shutil
import sys
import tomllib
from pathlib import Path

# Outside the project, so that the passwords are not passed on with its folder.
FILE = Path.home() / ".config/yoradio/wifi.toml"
IN_PROJECT = Path(__file__).resolve().parent.parent / "wifi.toml"
TEMPLATE = """\
# Wi-Fi networks of the radio, tried from top to bottom; up to 10.
# Edit them here or with the script `wifi`, which also sends them to the board.
#
# "Home" = "password"
# "Cafe" = ""
"""
# The limits of crates/net/src/wifi.rs.
MAX_NETWORKS = 10
MAX_NAME = 32


def name_error(name: str) -> str | None:
    if 1 <= len(name.encode()) <= MAX_NAME and name.isprintable():
        return None
    return f"the name must have 1 to {MAX_NAME} bytes"


def password_error(password: object) -> str | None:
    if not isinstance(password, str):
        return "the password must be in quotes"
    latin = password.isascii() and password.isprintable()
    if not password or (latin and 8 <= len(password) <= 63):
        return None
    return "the password must have 8 to 63 Latin characters"


def move_out_of_project() -> None:
    if not IN_PROJECT.exists():
        return
    if FILE.exists():
        sys.exit(f"There are two lists of networks, delete one: {IN_PROJECT} or {FILE}")
    shutil.move(IN_PROJECT, FILE)
    print(f"Moved wifi.toml out of the project: {FILE}")


def load() -> dict[str, str]:
    """The networks; ends the program when something is wrong with the file."""
    FILE.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    move_out_of_project()
    try:
        descriptor = os.open(FILE, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    except FileExistsError:
        # Only for the owner: the passwords are not encrypted.
        FILE.chmod(0o600)
    else:
        with open(descriptor, "w", encoding="utf-8") as file:
            file.write(TEMPLATE)
        print(f"Created {FILE}")
    try:
        networks = tomllib.loads(FILE.read_text(encoding="utf-8"))
    except ValueError as error:
        sys.exit(f"{FILE}: {error}")
    if len(networks) > MAX_NETWORKS:
        sys.exit(f"{FILE}: more than {MAX_NETWORKS} networks")
    for name, password in networks.items():
        if error := name_error(name) or password_error(password):
            sys.exit(f"{FILE}: {name!r}: {error}")
    return networks


def store(name: str, password: str | None) -> None:
    """Adds the network or changes its password; without a password it is deleted."""
    lines = FILE.read_text(encoding="utf-8").splitlines()
    expected = tomllib.loads("\n".join(lines))
    new = []
    if password is None:
        del expected[name]
    else:
        expected[name] = password
        # What JSON writes for printable text is also valid TOML.
        new = [" = ".join(json.dumps(text, ensure_ascii=False) for text in (name, password))]
    place = next((i for i, line in enumerate(lines) if defines(line, name)), len(lines))
    lines[place : place + 1] = new
    text = "".join(f"{line}\n" for line in lines)
    if not is_list(text, expected):
        sys.exit(f"{FILE} is too unusual for this menu: edit it by hand. Nothing was changed.")
    # Replaced at once, so that an interruption does not lose the passwords.
    new = FILE.with_suffix(".new")
    new.unlink(missing_ok=True)
    with open(os.open(new, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w", encoding="utf-8") as file:
        file.write(text)
    new.replace(FILE)


def defines(line: str, name: str) -> bool:
    try:
        return name in tomllib.loads(line)
    except tomllib.TOMLDecodeError:
        return False


def is_list(text: str, expected: dict[str, str]) -> bool:
    try:
        return tomllib.loads(text) == expected
    except tomllib.TOMLDecodeError:
        return False
