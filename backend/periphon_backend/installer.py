#!/usr/bin/python3
"""Install Periphon into the current user's applications menu."""
import fcntl
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory

DESKTOP_ID = "io.github.headset.Control.desktop"


def runtime_files(source):
    fixed = ["periphon", "assets/periphon.svg", "LICENSE", "THIRD-PARTY.txt", "42-periphon.rules"]
    if not (source / "runtime/periphon-worker").is_file():
        raise OSError("Periphon's bundled hardware runtime is missing.")
    return fixed + sorted(p.relative_to(source).as_posix() for p in (source / "runtime").rglob("*")
                          if p.is_file() or p.is_symlink())


def xdg_home(variable, default):
    configured = os.environ.get(variable)
    if configured and Path(configured).is_absolute():
        return Path(configured)
    return Path.home() / default


def desktop_entry(binary, *, start_in_tray=False):
    # Desktop entries apply string escaping before Exec argument quoting.
    name = str(binary.parent)
    if any(ch in name for ch in "\n\r\t"):
        raise ValueError("Choose an XDG data path without line breaks or tabs.")
    escaped = "".join("\\" + ch if ch in '\\"$`' else ch for ch in name)
    escaped = escaped.replace("\\", "\\\\").replace("%", "%%")
    icon = str(binary.parent / "assets" / "periphon.svg").replace("\\", "\\\\")
    argument = " --tray" if start_in_tray else ""
    return (f'[Desktop Entry]\nType=Application\nName=Periphon\n'
            f'Comment=Control Bose headphones and Logitech MX mice and keyboards\n'
            f'Exec=/usr/bin/env -C "{escaped}" ./periphon{argument}\nIcon={icon}\nTerminal=false\n'
            f'Categories=Settings;HardwareSettings;\n'
            f'Keywords=Bose;Logitech;MX;Bluetooth;headphones;mouse;keyboard;\n')


def write_entry(directory, content):
    directory.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=directory) as tmp:
        entry = Path(tmp) / DESKTOP_ID
        entry.write_text(content, encoding="utf-8")
        entry.chmod(0o644)
        entry.replace(directory / DESKTOP_ID)


def install(source, autostart=False):
    data = xdg_home("XDG_DATA_HOME", ".local/share")
    root = data / "rune-headset"
    current = root / "current"
    desktop = desktop_entry(current / "periphon")
    versions = root / "versions"
    apps = data / "applications"
    versions.mkdir(parents=True, exist_ok=True)
    with (root / ".install.lock").open("a") as lock, TemporaryDirectory(dir=root) as tmp:
        fcntl.flock(lock, fcntl.LOCK_EX)
        staging = Path(tmp) / "bundle"
        staging.mkdir()
        digest = hashlib.sha256()
        for relative in runtime_files(source):
            dest = staging / relative
            dest.parent.mkdir(parents=True, exist_ok=True)
            original = source / relative
            digest.update(relative.encode() + b"\0")
            if original.is_symlink():
                target = original.readlink()
                if target.is_absolute() or not original.resolve().is_relative_to(source.resolve()):
                    raise ValueError("Unexpected external link in Periphon bundle")
                dest.symlink_to(target)
                digest.update(b"link\0" + os.fsencode(target))
                continue
            shutil.copy2(original, dest)
            with dest.open("rb") as stream:
                digest.update(hashlib.file_digest(stream, "sha256").digest())
        # Previously installed login entries still point to these names.
        for old_name in ("headset", "quietcoil"):
            (staging / old_name).symlink_to("periphon")
            (staging / (old_name + ".svg")).symlink_to("assets/periphon.svg")
        (staging / "periphon.svg").symlink_to("assets/periphon.svg")
        version = versions / digest.hexdigest()[:24]
        if not version.exists():
            staging.rename(version)
        # Already-running windows keep their executable and worker from the same build.
        link = Path(tmp) / "current"
        link.symlink_to(version.relative_to(root))
        link.replace(current)
        write_entry(apps, desktop)
        print("Installed Periphon in the applications menu.", flush=True)
        config = xdg_home("XDG_CONFIG_HOME", ".config")
        if autostart:
            write_entry(config / "autostart", desktop_entry(current / "periphon", start_in_tray=True))
            print("Enabled Periphon tray startup at login.", flush=True)
        if (config / "systemd/user/rune-headset-reconnect.service").is_file():
            subprocess.run([str(current / "runtime/periphon-worker"), "--refresh-service"],
                           check=True, env={**os.environ, "PYINSTALLER_RESET_ENVIRONMENT": "1"})
