# Linux bundle

Build with Rust, Cargo and a Linux desktop development environment suitable for Rune. The release builder also needs the PipeWire and PulseAudio clients, systemd client tools and GLib's gio. Run `./packaging/build` to create the release under `dist/`. The installer accepts `--autostart` for tray startup at login.

The bundle includes the Rust UI, Rust worker and clients for the desktop's Bluetooth, audio and service APIs. The desktop provides the Bluetooth and audio servers, graphics drivers, a session bus and installed applications. Devices use Periphon’s first-party drivers. A user-install upgrade keeps reconnect preferences. Installation switches an atomic symlink and retains previous versions.

## Device access

If Linux denies access to a supported hidraw device, an administrator can install the supplied narrowly scoped udev rule. Reconnect the affected device afterwards.

```sh
sudo install -m644 42-periphon.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules
```

## Audio integration test

On a Linux development machine with PipeWire, WirePlumber, PulseAudio clients, jq and D-Bus, run `tests/playback-session`. It starts a separate audio session and sends silence to a virtual sink to test gain repair and channel balance.
