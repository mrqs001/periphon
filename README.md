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

Build from a clone with Rust, Cargo, a C toolchain and pkg-config. At runtime, Periphon uses system Python 3.11+, PyGObject and a Vulkan-capable driver. For Logitech devices, install Solaar (tested with 1.1.20). For Bose headphones, install BlueZ and `pactl` with PipeWire-Pulse or PulseAudio.

```sh
cargo build --release --locked
./install --autostart
```

Open **Periphon** from the applications menu. The `--autostart` option also starts it in a StatusNotifier-compatible tray at login. For a fresh menu-only installation, run `./install`.
