# Quietcoil

A native Linux controller for **Bose QuietComfort Ultra Headphones (2nd Gen)**. Switch noise-cancelling modes, adjust immersive audio, and reconnect automatically over Bluetooth. Hover over the system tray icon to see the battery level and active mode.

![Quietcoil on Linux showing listening modes, noise cancellation and headset preferences](docs/images/overview.png)

## Controls

- Switch between Quiet, Aware, Immersion, and Cinema. Adjust noise cancellation and WindBlock, or save the current sound as a custom mode.
- Set the volume-strip shortcut, multipoint, auto play/pause, call answering, and voice prompts. Changes are read back from the headphones.
- Check the battery and active source. Enable **Settings → Auto-reconnect** for background retries. Choosing **Disconnect** pauses retries until you reconnect.

## Install

Pair the headphones in your Linux Bluetooth settings first. Build from the repository root with Rust, Cargo, a C toolchain, and pkg-config. Quietcoil uses BlueZ, system Python 3.11+ with PyGObject, a Vulkan-capable driver, and `pactl` with PipeWire-Pulse or PulseAudio. Background reconnect uses a systemd user service.

```sh
cargo build --release --locked
./install --autostart
```

Open **Quietcoil** from the applications menu. The login option starts it in the tray. For a menu-only install, run `./install`.

Quietcoil is an independent app built with [Rune](https://github.com/anomalyco/rune). This version supports the second-generation over-ear model. Firmware updates and editing ActiveSense still require the Bose app. [Bluetooth protocol notes](workers/bose-sources.md)
