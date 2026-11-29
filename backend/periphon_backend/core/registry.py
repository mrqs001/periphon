"""Isolate provider errors and namespace per-device identifiers."""
from collections.abc import Callable, Mapping

from .provider import DeviceProvider
from .schema import valid_device, valid_value
from ..providers import PROVIDERS

class DeviceRegistry:
    """One instance per bridge. A provider owns its own device IDs and transports."""

    def __init__(self, factories: Mapping[str, Callable[[], DeviceProvider]] | None = None):
        self.factories = PROVIDERS if factories is None else factories
        self.providers = {}
        self.devices = {}
        self.errors = {}

    def _read_provider(self, prefix):
        try:
            if prefix not in self.providers:
                self.providers[prefix] = self.factories[prefix]()
            found = {}
            for descriptor in self.providers[prefix].discover():
                descriptor = valid_device(descriptor)
                local_id = descriptor["id"]
                if local_id in found:
                    raise ValueError("Discovery returned ambiguous device IDs.")
                found[local_id] = descriptor
            self.devices[prefix] = found
            warning = getattr(self.providers[prefix], "discovery_warning", None)
            if isinstance(warning, str) and warning:
                self.errors[prefix] = warning
            else:
                self.errors.pop(prefix, None)
        except Exception as exc:
            # A failing extension must never leave stale controls available.
            self.devices.pop(prefix, None)
            self.errors[prefix] = str(exc) or type(exc).__name__

    def discover(self):
        for prefix in self.factories:
            self._read_provider(prefix)

    def event(self):
        devices = [dict(item, id=f"{prefix}:{local_id}")
                   for prefix, found in self.devices.items() for local_id, item in found.items()]
        devices.sort(key=lambda device: (device["name"].casefold(), device["id"]))
        errors = [f"{prefix}: {reason}" for prefix, reason in self.errors.items()]
        return {"event": "peripherals", "devices": devices, "error": "; ".join(errors) or None,
                "_uncertainProviders": list(self.errors)}

    def set_control(self, device_id, key, value):
        if not isinstance(device_id, str) or not isinstance(key, str):
            raise ValueError("A device and setting are required.")
        prefix, _, local_id = device_id.partition(":")
        device = self.devices.get(prefix, {}).get(local_id)
        if device is None or not device.get("connected"):
            raise ValueError("The selected device is unavailable.")
        current = next((c for c in device["controls"] if c["id"] == key), None)
        if current is None:
            raise ValueError("The selected device does not offer that setting.")
        if not valid_value(current, value):
            raise ValueError("Choose a value currently offered by this device.")
        try:
            updated = valid_device(self.providers[prefix].set_control(local_id, key, value))
            if updated["id"] != local_id or not updated["connected"]:
                raise ValueError("Device connection changed before confirmation.")
            control = next((c for c in updated["controls"] if c["id"] == key), None)
            if control is None or type(control["value"]) is not type(value) or control["value"] != value:
                raise ValueError("The device did not confirm the requested value.")
            self.devices[prefix][local_id] = updated
        except Exception:
            self._read_provider(prefix)
            raise

    def close(self):
        for provider in self.providers.values():
            close = getattr(provider, "close", None)
            if close:
                close()
