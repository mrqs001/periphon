"""Model-independent lifecycle, hardware readback and registry interface."""
import re

from ...core.schema import valid_value
from .hidpp import HidppTransport, transport_name


class LogitechProvider:
    id = "logitech"

    def __init__(self):
        self.hardware = HidppTransport()
        self.known = {}

    @property
    def discovery_warning(self):
        return self.hardware.discovery_warning

    def sample(self, local_id, entry):
        device, name, model = entry
        info = {"Protocol": f"HID++ {device.protocol:g}"}
        if device.receiver is not None:
            info["Reconnect"] = "Managed by receiver"
        controls, writers = [], {}
        for descriptor, writer in model.controls(device, self.hardware.settings):
            controls.append(descriptor)
            writers[descriptor["id"]] = writer
        if any(c["group"] == "Button actions" for c in controls):
            info["Button actions"] = "Apply to the current device session"
        battery, charging = self.hardware.battery(device)
        if charging:
            info["Power"] = "Charging"
        report = dict(id=local_id, name=name, kind=model.KIND, connected=True,
                      battery=battery, transport=transport_name(device), info=info, controls=controls)
        address = device.hid_serial or ""
        if device.bluetooth and re.fullmatch(r"(?:[0-9A-Fa-f]{2}:){5}[0-9A-Fa-f]{2}", address):
            report["bluetooth_address"] = address.upper()
        return report, writers

    def discover(self):
        try:
            with self.hardware.devices() as active:
                reports = {key: self.sample(key, entry)[0] for key, entry in active.items()}
        except PermissionError:
            raise
        except Exception as exc:
            raise OSError("Cannot read the Logitech connection. Wake the device and refresh.") from exc
        # While a Bluetooth device sleeps its HID node disappears. The previous
        # identity remains useful for an explicit BlueZ reconnect action.
        for key, previous in self.known.items():
            if key not in reports:
                reports[key] = dict(previous, connected=False, battery=None, controls=[], info={})
        self.known = reports
        return list(reports.values())

    def set_control(self, local_id, key, value):
        # Rediscover identity and read choices before every write. Refuse stale
        # intents after a device sleeps, changes transports or changes mode.
        try:
            with self.hardware.devices(fresh=True) as active:
                if local_id not in active:
                    raise ValueError("This device is offline. Wake it and refresh.")
                before, writers = self.sample(local_id, active[local_id])
                control = next((c for c in before["controls"] if c["id"] == key), None)
                if control is None or not valid_value(control, value):
                    raise ValueError("Choose a value currently offered by this device.")
                if control["value"] == value:
                    return before
                result = writers[key](value)
                if result is None:
                    raise OSError("The device did not acknowledge the write.")
            # Reopen the hardware; Solaar may cache even a noncached feature
            # read (notably Backlight2). Never confirm a write from that cache.
            with self.hardware.devices(fresh=True) as active:
                if local_id not in active:
                    raise OSError("The device disconnected before confirming the change.")
                after, _ = self.sample(local_id, active[local_id])
            actual = next((c for c in after["controls"] if c["id"] == key), None)
            if actual is None or actual["value"] != value:
                raise OSError("The device did not confirm the requested value.")
            self.known[local_id] = after
            return after
        except (ValueError, PermissionError):
            raise
        except Exception as exc:
            raise OSError("The device did not confirm the change. Refresh to read its current setting.") from exc

    def close(self):
        self.hardware.close()
        self.known.clear()
