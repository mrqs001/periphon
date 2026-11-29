"""JSON-line IPC and event loop for the desktop and reconnect processes."""
import json
import signal
import subprocess
import sys
import threading

from gi.repository import GLib
try:
    from gi.repository.GLibUnix import signal_add
except ImportError:
    signal_add = GLib.unix_signal_add

from .linux.audio import AudioMonitor
from .linux.bluez import BlueZ
from .linux.preferences import Preferences
from .peripherals import PeripheralController
from .providers.bose.controller import BoseController


class WorkerApp:
    def __init__(self, mode):
        self.mode = mode
        self.closing = False
        self.loop = GLib.MainLoop()
        self.wake_id = 0
        self.last_events = {}
        prefs = Preferences()
        self.bluez = BlueZ(self.bluetooth_changed if mode != "inspect" else None)
        self.headset = BoseController(mode, prefs, self.bluez, self.publish, self.reply)
        self.peripherals = None
        self.audio_monitor = None
        if mode == "window":
            links = self.headset.connection.settings.get("peripheralLinks")
            self.peripherals = PeripheralController(prefs, self.bluez, self.publish, self.reply, links)
            self.audio_monitor = AudioMonitor(self.audio_changed)

    def publish(self, event, force=False):
        if self.closing:
            return
        kind = event["event"]
        line = json.dumps(event, separators=(",", ":"))
        if force or line != self.last_events.get(kind):
            self.last_events[kind] = line
            print(line, flush=True)

    def reply(self, request_id, error=None):
        if request_id is not None and not self.closing:
            result = {"id": request_id, "ok": not error}
            if error:
                result["error"] = error
            print(json.dumps(result, separators=(",", ":")), flush=True)

    def request(self, line):
        request_id = None
        try:
            request = json.loads(line)
            if not isinstance(request, dict) or type(request.get("id")) not in (str, int):
                raise ValueError("A request needs an id.")
            request_id = request["id"]
            if request.get("action") in ("refreshPeripherals", "setPeripheral", "connectPeripheral"):
                if self.peripherals is None:
                    raise ValueError("Device controls are available in the desktop app.")
                self.peripherals.request(request)
            else:
                self.headset.request(request)
        except (ValueError, OSError, GLib.Error, RuntimeError, subprocess.TimeoutExpired) as exc:
            self.headset.emit(force=True)
            self.reply(request_id, str(exc))
        return False

    def tick(self):
        self.headset.tick()
        if self.peripherals:
            self.peripherals.tick()
        return True

    def bluetooth_changed(self, *_):
        self.headset.connection.due_host = 0
        self.schedule_tick()

    def audio_changed(self):
        self.headset.due_audio = 0
        self.schedule_tick()

    def schedule_tick(self):
        if not self.wake_id:
            def wake():
                self.wake_id = 0
                self.tick()
                return False
            self.wake_id = GLib.timeout_add(100, wake)

    def read_input(self):
        for line in sys.stdin:
            GLib.idle_add(self.request, line)
        self.closing = True
        self.audio_monitor.close()
        GLib.idle_add(self.loop.quit)

    def run(self, inspect_vendor=False):
        if self.mode == "inspect":
            print(json.dumps(self.headset.inspect(inspect_vendor), indent=2))
            return
        self.tick()
        if self.mode == "window":
            threading.Thread(target=self.read_input, daemon=True).start()
            self.peripherals.watch()
            self.audio_monitor.watch()
            GLib.timeout_add_seconds(8, self.audio_monitor.watch)
        GLib.timeout_add_seconds(1, self.tick)
        signal_add(GLib.PRIORITY_DEFAULT, signal.SIGTERM, self.loop.quit)
        try:
            self.loop.run()
        finally:
            self.closing = True
            if self.peripherals:
                self.peripherals.close()
            if self.audio_monitor:
                self.audio_monitor.wait()
