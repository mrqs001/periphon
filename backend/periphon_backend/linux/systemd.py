"""Install, refresh and inspect the existing user reconnect service."""
import os
import subprocess
import sys
from pathlib import Path

from . import preferences
from .commands import call
from .preferences import Preferences, atomic_write

SERVICE = "rune-headset-reconnect.service"

def systemd_argument(value):
    return '"' + str(value).replace('\\', '\\\\').replace('"', '\\"').replace('%', '%%').replace('$', '$$') + '"'

def configure_service(enabled, refresh=False):
    path = preferences.CONFIG_HOME / "systemd" / "user" / SERVICE
    ctl = ("systemctl", "--user")
    if not enabled:
        if path.exists():
            call(*ctl, "disable", "--now", SERVICE, timeout=12)
        return
    # Verify that a user manager is reachable before creating a unit.
    call(*ctl, "show", "--property=Version", "--value")
    data_home = Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share")
    installed = data_home / "rune-headset/current/runtime/periphon-worker"
    if installed.is_file():
        program = [installed]
    elif getattr(sys, "frozen", False):
        program = [sys.executable]
    else:
        program = [sys.executable, Path(__file__).resolve().parents[2] / "worker.py"]
    command = " ".join(systemd_argument(arg) for arg in program) + " --reconnect"
    unit = (f"[Unit]\nDescription=Reconnect Bose headphones\n\n[Service]\n"
            f"ExecStart={command}\nRestart=on-failure\nRestartSec=8\n\n[Install]\n"
            "WantedBy=default.target\n")
    atomic_write(path, unit)
    call(*ctl, "daemon-reload", timeout=8)
    if refresh:
        call(*ctl, "restart", SERVICE, timeout=12)
    else:
        call(*ctl, "enable", "--now", SERVICE, timeout=12)

def refresh_installed_service():
    prefs = Preferences()
    if prefs.read().get("autoReconnect") is not True:
        return
    with prefs.service_lock():
        if prefs.read().get("autoReconnect") is not True:
            return
        try:
            enabled = call("systemctl", "--user", "is-enabled", SERVICE)
        except (OSError, RuntimeError, subprocess.TimeoutExpired):
            return
        if enabled == "enabled":
            configure_service(True, refresh=True)

def status(settings):
    enabled = settings.get("autoReconnect") is True
    if not enabled:
        return False, None
    try:
        active = (preferences.CONFIG_HOME / "systemd" / "user" / SERVICE).exists() and (
            call("systemctl", "--user", "is-active", SERVICE) == "active")
    except (OSError, RuntimeError, subprocess.TimeoutExpired):
        active = False
    return active, None if active else settings.get("serviceError") or "Background reconnect is unavailable."
