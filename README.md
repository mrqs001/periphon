# Periphon

A native Linux app for **Logitech MX mice and keyboards** and **Bose QuietComfort Ultra headphones**. Pick a device from one window, change its settings, and check its battery in the system tray. Periphon reads settings directly from the hardware over **Logi Bolt** or **Bluetooth**.

| Bose QuietComfort Ultra (2nd Gen) | Logitech MX Master 3S | Logitech MX Keys S |
| --- | --- | --- |
| [![Headphone listening modes and noise cancellation](docs/images/headphones.png)](docs/images/headphones.png) | [![Mouse DPI, SmartShift and scrolling controls](docs/images/mouse.png)](docs/images/mouse.png) | [![Keyboard Fn-row and backlight controls](docs/images/keyboard.png)](docs/images/keyboard.png) |
| Quiet, Aware, Immersion, Cinema, custom modes, multipoint and Bluetooth auto-reconnect. | 200–8,000 DPI, MagSpeed wheel mode, SmartShift, thumb-wheel direction and auxiliary button actions. | Fn-row behavior, OS layout, backlight mode, brightness and timeouts. |

Controls appear when the device reports support. Bolt peripherals reconnect through the receiver when they wake. For direct Bluetooth, pair in your desktop’s Bluetooth settings. Bose firmware updates and ActiveSense editing use the Bose app.

## Install

From a clone of this repository, build with Rust, Cargo, a C toolchain and pkg-config. The app uses system Python 3.11+ with PyGObject and a Vulkan-capable driver. Install **Solaar** for Logitech HID++ controls (tested with 1.1.20). Bose support uses **BlueZ** and **pactl** with PipeWire-Pulse or PulseAudio.

```sh
cargo build --release --locked
./install --autostart
```

Open **Periphon** from the applications menu. The login option starts it in a StatusNotifier-compatible tray. For a fresh menu-only install, use `./install`. Enable Bose background reconnect in **Settings → Auto-reconnect** on a desktop with a systemd user session.

Built with [Rune](https://github.com/anomalyco/rune). [Contributing](CONTRIBUTING.md) · [Device providers](docs/devices.md) · [Bose protocol notes](docs/bose-protocol.md) · [Solaar device support](https://pwr-solaar.github.io/Solaar/devices/)
