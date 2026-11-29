# Periphon

Periphon is a modular peripheral manager for Linux. Switch between connected devices in one native window, adjust the settings each device reports, and check battery levels from the system tray.

## How device support works

A **provider** discovers devices, reads their controls and writes settings back to the hardware. It describes each control as a switch, a list of choices or a stepped range. The Rust interface, built with [Rune](https://github.com/anomalyco/rune), turns those descriptions into controls and shows the values confirmed by the device.

To support another model, add it to an existing provider. For a new protocol, implement a Python provider and register it. Both paths reuse the device picker, standard controls and installer. [Guide to adding a device](docs/devices.md) · [Browse providers](backend/periphon_backend/providers/)

## Supported devices

| Device | Tested connection | Controls include |
| --- | --- | --- |
| Bose QuietComfort Ultra Headphones (2nd Gen) | Bluetooth | Listening modes, noise cancellation, auto-reconnect |
| Logitech MX Master 3S | Bluetooth, Logi Bolt | Pointer sensitivity (DPI), SmartShift, scroll direction |
| Logitech MX Keys S | Logi Bolt | Function row, backlight mode, brightness and timeouts |

<details>
<summary>Screenshots</summary>

<a href="docs/images/headphones.png"><img src="docs/images/headphones.png" width="29%" alt="Headphone listening modes"></a>
<a href="docs/images/mouse.png"><img src="docs/images/mouse.png" width="29%" alt="Mouse pointer and scrolling controls"></a>
<a href="docs/images/keyboard.png"><img src="docs/images/keyboard.png" width="29%" alt="Keyboard backlight controls"></a>

</details>

## Install

[Download Periphon for Linux x86-64](https://github.com/mrqs001/periphon/releases/latest/download/periphon-linux-x86_64.tar.gz) (glibc 2.44 or newer). Extract the archive and run the installer from the extracted directory.

```sh
./install --autostart
```

The bundle includes its Python runtime, Logitech HID++ driver and audio client. Open **Periphon** from your applications menu. Use `--autostart` to launch in the system tray at login. Bluetooth and audio use your desktop’s existing services.

[Build a bundle from source or enable device access](docs/packaging.md)

Periphon is licensed under [GPL-3.0-or-later](LICENSE). Bundled components retain their upstream licenses.
