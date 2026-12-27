"""Shows, adds, changes and deletes the Wi-Fi networks and sends them to the board; see wifi.sh and wifi.ps1.

Usage: wifi_menu.py [port]
       wifi_menu.py --before-flash    only opens when there are no networks; `flash` sends them later
"""

import getpass
import sys

import send_wifi
import wifi_file

if sys.platform != "win32":
    import readline  # Makes the arrow keys work in input(). The console of Windows does it itself.


def ask_name(networks: dict[str, str]) -> str | None:
    if len(networks) == wifi_file.MAX_NETWORKS:
        print(f"There can be {wifi_file.MAX_NETWORKS} networks: delete one first.")
        return None
    name = input("Name (Enter to cancel): ")
    if not name:
        return None
    error = "this network is in the list already" if name in networks else wifi_file.name_error(name)
    if error:
        print(f"Not added: {error}.")
        return None
    return name


def ask_password() -> str:
    while True:
        password = getpass.getpass("Password (not shown; Enter for an open network): ")
        error = wifi_file.password_error(password)
        if error is None:
            return password
        print(f"Try again: {error}.")


def choose(networks: dict[str, str]) -> str | None:
    """The network whose number the user enters."""
    number = input("Number (Enter to cancel): ").strip()
    if not number:
        return None
    names = dict(zip(map(str, range(1, len(networks) + 1)), networks))
    if number not in names:
        print("There is no such network.")
    return names.get(number)


def main() -> None:
    before_flash = sys.argv[1:] == ["--before-flash"]
    if before_flash and wifi_file.load():
        return
    actions = "[a] add  [p] change password  [d] delete  "
    actions += "[q] continue: " if before_flash else "[s] send to the board  [q] quit: "
    if sys.platform != "win32":
        readline.set_auto_history(False)
    unsent = False
    while True:
        networks = wifi_file.load()
        print("\nWi-Fi networks:" if networks else "\nNo Wi-Fi networks yet.")
        for number, (name, password) in enumerate(networks.items(), 1):
            print(f"  {number}. {name}{'' if password else ' (open)'}")
        choice = input(actions)
        match choice.strip().lower():
            case "a":
                if name := ask_name(networks):
                    wifi_file.store(name, ask_password())
                    unsent = True
            case "p":
                if name := choose(networks):
                    wifi_file.store(name, ask_password())
                    unsent = True
            case "d":
                if name := choose(networks):
                    wifi_file.store(name, None)
                    unsent = True
            case "s" if not before_flash:
                send_wifi.send_networks(networks, sys.argv[1:])
                unsent = False
            case "q":
                break
    if unsent and not before_flash:
        print("The board does not have the changes yet: send them with [s] or the script `flash`.")


if __name__ == "__main__":
    try:
        main()
    except EOFError:
        print()
    except KeyboardInterrupt:
        # Also ends the script `flash`.
        print()
        sys.exit(130)
