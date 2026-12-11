# Periphon

Periphon is a modular peripheral manager for Linux. Switch between connected devices in one native window, adjust the settings each device reports, and check battery levels from the system tray.

Click a device icon in the tray panel to switch controls. The icons show current battery levels. Click **Periphon** for the full list of connected devices. Device drivers and the [Rune](https://github.com/anomalyco/rune) interface are written in Rust. Contributors can add a model or a new protocol in its own directory. [Add a device](docs/devices.md) · [Browse drivers](src/devices/)

## Supported devices

| Device | Tested connection | Controls include |
| --- | --- | --- |
| Bose QuietComfort Ultra Headphones (2nd Gen) | Bluetooth | Listening modes, noise cancellation, auto-reconnect |
| Logitech MX Master 3S | Bluetooth, Logi Bolt | Pointer sensitivity (DPI), SmartShift, scroll direction |
| [Logitech MX Master 4](docs/mx-master-4.md) | Bluetooth, Logi Bolt | DPI, scrolling, button assignments, per-app Actions Ring, keyboard shortcuts and haptics |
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

Open **Periphon** from your applications menu. The installer bundles its hardware worker and desktop clients. Bluetooth and audio use your existing Linux services.

[Build a bundle from source or enable device access](docs/packaging.md)

Periphon is licensed under [GPL-3.0-or-later](LICENSE). Bundled components retain their upstream licenses.
