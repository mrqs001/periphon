#!/usr/bin/python3
"""Periphon's Linux hardware worker."""
import argparse
import json
import sys
from pathlib import Path

import gi

# Solaar imports Gdk/Gtk through its settings tables. This hardware worker
# runs those imports on an I/O thread and never needs a display connection.
gi.disable_legacy_autoinit()

from periphon_backend.app import WorkerApp
from periphon_backend.linux.bluez import BlueZ
from periphon_backend.linux.preferences import Preferences
from periphon_backend.linux.systemd import refresh_installed_service
from periphon_backend.peripherals import inspect_peripherals


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--inspect", action="store_true", help="read Linux state once and exit")
    mode.add_argument("--inspect-vendor", action="store_true", help="also read Bose settings once and exit")
    mode.add_argument("--inspect-peripherals", action="store_true", help="read registered input providers once and exit")
    mode.add_argument("--reconnect", action="store_true", help="run the user reconnect service")
    mode.add_argument("--refresh-service", action="store_true", help="refresh an enabled login service after install")
    mode.add_argument("--install", action="store_true", help="install this release bundle")
    parser.add_argument("--autostart", action="store_true", help="start the installed app in the tray at login")
    args = parser.parse_args()
    if args.install:
        from periphon_backend.installer import install
        install(Path(sys.executable).resolve().parents[1], args.autostart)
        return
    if args.refresh_service:
        refresh_installed_service()
    elif args.inspect_peripherals:
        print(json.dumps(inspect_peripherals(Preferences(), BlueZ()), indent=2))
    else:
        role = "inspect" if args.inspect or args.inspect_vendor else "daemon" if args.reconnect else "window"
        WorkerApp(role).run(args.inspect_vendor)


if __name__ == "__main__":
    main()
