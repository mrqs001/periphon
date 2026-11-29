"""Discovery and transport identity for USB receivers and direct Bluetooth."""
from contextlib import contextmanager
from functools import cached_property
from hashlib import sha256
import logging
import os
import time

from . import models


class LiveDevice:
    """Use hardware reads, without reading or creating Solaar preferences."""
    persister = None

    def __init__(self, device):
        self.device = device

    @cached_property
    def backlight(self):
        # A polling snapshot shares one actual hardware read for all fields.
        # Device.backlight itself can return an indefinitely cached structure.
        from logitech_receiver.hidpp20 import Backlight
        return Backlight(self.device)

    def __getattr__(self, key):
        return getattr(self.device, key)


def transport_name(device):
    if device.bluetooth:
        return "Bluetooth"
    if device.receiver is None:
        return "USB"
    kind = device.receiver.receiver_kind
    return {"bolt": "Logi Bolt", "unifying": "Unifying"}.get(kind, "USB receiver")


def identity(device):
    # Unit ID is shared by the Bolt and Bluetooth endpoints of a mouse. The
    # opaque local lookup key never needs to leave this machine.
    source = device.unitId or device.serial or device.hid_serial
    if not source:
        return None
    return sha256(("hidpp:" + str(source).casefold()).encode()).hexdigest()[:24]


class HidppTransport:
    """Own endpoint handles and invalidate cached capabilities after a transport change."""

    discovery_warning = None

    def __init__(self):
        liblog = logging.getLogger("logitech_receiver")
        if not liblog.handlers:
            liblog.addHandler(logging.NullHandler())
        liblog.propagate = False
        try:
            from logitech_receiver import base, device, hidpp20, receiver, settings_templates
        except ImportError as exc:
            raise RuntimeError("The bundled Logitech driver could not load. Reinstall the Periphon bundle.") from exc
        self.base = base
        try:
            self.open_device = device.create_device
            self.open_receiver = receiver.create_receiver
            self.hidpp = hidpp20.Hidpp20()
        except AttributeError as exc:
            raise RuntimeError("This Solaar installation lacks the required HID++ APIs. "
                               "Periphon was tested with Solaar 1.1.20.") from exc
        self.settings = settings_templates
        self.roots = {}
        self.asleep = {}

    def drop_root(self, path):
        root = self.roots.pop(path, None)
        if root:
            root[0].close()
        for key in tuple(self.asleep):
            if key[0] == path:
                del self.asleep[key]

    @contextmanager
    def devices(self, fresh=False):
        """Cache immutable HID capabilities between polls. Reopen before writes."""
        self.discovery_warning = None
        active, denied = {}, False
        now = time.monotonic()
        endpoints = {e.path: e for e in self.base.receivers_and_devices()
                     if not getattr(e, "centurion", False)}
        for path, (_, born) in list(self.roots.items()):
            if fresh or path not in endpoints or now - born >= 90:
                self.drop_root(path)
        for path, endpoint in endpoints.items():
            try:
                if path not in self.roots:
                    root = (self.open_device if endpoint.isDevice else self.open_receiver)(self.base, endpoint)
                    if root is None:
                        # Solaar 1.1.20's udev backend can exhaust its EACCES
                        # retries and return None instead of raising.
                        if os.path.exists(path) and not os.access(path, os.R_OK | os.W_OK):
                            denied = True
                        continue
                    self.roots[path] = (root, now)
                root = self.roots[path][0]
                reachable = {}
                for device in ([root] if endpoint.isDevice else root):
                    slot = (path, device.number)
                    if now < self.asleep.get(slot, 0):
                        continue
                    if not device.ping():
                        # Do not continually ping a sleeping receiver peer.
                        self.asleep[slot] = now + 30
                        continue
                    self.asleep.pop(slot, None)
                    name = str(device.name)
                    model = models.match(name)
                    if model is None:
                        continue
                    local_id = identity(device)
                    if local_id:
                        reachable[local_id] = (LiveDevice(device), name, model)
                # A receiver that failed during iteration may have closed every
                # handle on that endpoint. Publish only fully enumerated roots.
                for local_id, entry in reachable.items():
                    if local_id not in active or entry[0].bluetooth:
                        active[local_id] = entry
            except PermissionError:
                self.drop_root(path)
                denied = True
            except Exception:
                # A USB unplug or Bluetooth teardown can race enumeration.
                self.drop_root(path)
        if denied:
            self.discovery_warning = ("Linux denied access to a Logitech device. Install Periphon’s supplied udev rule (42-periphon.rules) "
                                      "and reconnect the receiver or Bluetooth device.")
            if not active:
                raise PermissionError(self.discovery_warning)
        yield active

    def battery(self, device):
        try:
            result = self.hidpp.get_battery(device, None)
            if isinstance(result, tuple):
                level = result[1].level
                return (int(level) if level is not None and 0 <= level <= 100 else None,
                        result[1].charging())
        except Exception:
            pass
        return None, False

    def close(self):
        for path in list(self.roots):
            self.drop_root(path)
