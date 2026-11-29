"""Coordinate the headset connection, Bluetooth settings channel and audio output."""
import time

from ...linux.audio import AudioOutput
from .connection import HeadsetConnection, NAME
from .protocol import BoseSession
from .settings import EMPTY_VENDOR, SettingsWorker


class BoseController:
    def __init__(self, mode, prefs, bluez, publish, reply):
        self.mode = mode
        self.publish = publish
        self.reply = reply
        self.audio = AudioOutput()
        self.vendor = SettingsWorker(self.completion) if mode == "window" else None
        self.state = dict(name=NAME, address=None, available=False, connected=False, paired=False,
            battery=None, bluetoothError=None, autoReconnect=False, reconnectPaused=False,
            reconnectStatus="offline", backgroundReconnect=False, backgroundError=None,
            audio=self.audio.state, vendor=EMPTY_VENDOR.copy())
        self.connection = HeadsetConnection(mode, self.state, prefs, bluez, self.tick, self.completion)
        self.last_link = None
        self.due_audio = 0

    def tick(self, poll_vendor=True):
        self.connection.tick()
        link = (self.connection.address, self.state["connected"])
        if self.last_link != link:
            self.last_link = link
            self.due_audio = 0
            if not self.state["connected"]:
                self.audio.clear()
            if self.vendor:
                self.vendor.target(self.connection.address if self.state["connected"] else None)
        now = time.monotonic()
        if self.mode != "daemon" and self.state["connected"] and now >= self.due_audio:
            self.due_audio = now + 8
            self.audio.read(self.connection.address)
        if self.vendor and poll_vendor:
            self.vendor.refresh()
        self.emit()

    def emit(self, force=False):
        self.connection.status()
        self.state["audio"] = self.audio.state
        if self.vendor:
            self.state["vendor"] = self.vendor.state
        if self.mode == "window":
            self.publish({"event": "state", "state": self.state}, force)

    def completion(self, request_id, error=None):
        self.emit(force=request_id is not None)
        self.reply(request_id, error)

    def request(self, request):
        action, value, request_id = request.get("action"), request.get("value"), request["id"]
        if action == "refresh":
            self.connection.due_host = self.connection.due_service = self.due_audio = 0
            self.tick(poll_vendor=False)
            if self.vendor and self.state["connected"]:
                self.vendor.submit(None, None, request_id)
                return
            if self.state["bluetoothError"]:
                raise ValueError(self.state["bluetoothError"])
        elif action == "setAutoReconnect":
            self.connection.set_auto_reconnect(value)
        elif action in ("connect", "disconnect"):
            if self.connection.request_connection(action, request_id):
                return
        elif action in ("setVolume", "setMute"):
            target = self.connection.address if self.state["connected"] else None
            self.audio.change(target, action, value)
        elif action == "setVendor":
            key = request.get("key")
            if self.vendor is None or not isinstance(key, str):
                raise ValueError("This control is unavailable on the current connection.")
            editor = self.vendor.state["info"].get("mode_editor", {})
            profile_action = ((key == "create_mode" and editor.get("free_slots", 0) > 0) or
                              (key == "update_mode" and bool(editor.get("profiles"))))
            if not (profile_action or any(c["id"] == key for c in self.vendor.state["controls"])):
                raise ValueError("This control is unavailable on the current connection.")
            self.vendor.submit(key, value, request_id)
            return
        else:
            raise ValueError("Unknown device command.")
        self.completion(request_id)

    def inspect(self, include_settings):
        self.tick()
        if include_settings and self.state["connected"]:
            session = BoseSession(self.connection.address)
            try:
                self.state["vendor"] = session.snapshot()
            finally:
                session.close()
        return self.state
