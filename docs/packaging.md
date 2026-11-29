# Linux bundle

The release directory contains the native Rune app, a frozen hardware worker, the audio client, the installer and a udev rule. Move or extract the whole directory together. Its installer uses the bundled interpreter. Installing Periphon creates a versioned copy under the user’s XDG data directory.

The host supplies Linux HID access, a graphical session and graphics driver, D-Bus, BlueZ for Bluetooth, and a PulseAudio-compatible audio server. Background headphone reconnect uses the user systemd manager. The bundle targets the architecture and glibc baseline of its build machine.

## Build

On a Linux build machine, install a Rust toolchain, C compiler, pkg-config, system Python 3.11+ with venv and pip, PyGObject, Pycairo, python-dbus, python-evdev, the GTK 3 introspection data and pactl. Run:

```sh
./packaging/build
```

The build fetches the pinned upstream HID++ library into a private environment and verifies its wheel hash. The freeze step copies the interpreter, native libraries and imported Python modules into the bundle. The output is `dist/periphon-linux-<architecture>.tar.gz`. Extract it and run `./install --autostart` as the desktop user.

## Logitech device access

If the desktop reports denied HID access, install the rule supplied inside the archive, then reconnect the USB receiver or Bluetooth mouse.

```sh
sudo install -m 644 42-periphon.rules /etc/udev/rules.d/42-periphon.rules
sudo udevadm control --reload-rules
```

The rule grants the active local user access to Logi Bolt and the Bluetooth MX Master 3S. Additional HID devices may need their own match.


## Logitech integration

Periphon defines the MX models, selects the controls each device supports, validates changes and reads values back. Its Python worker calls the upstream Solaar HID++ library to discover Logitech receivers and devices and exchange protocol messages. Solaar’s desktop app and command-line interface are excluded from the bundle. [Periphon model code](../backend/periphon_backend/providers/logitech/) · [Solaar source](https://github.com/pwr-Solaar/Solaar)
