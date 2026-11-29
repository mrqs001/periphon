"""Bose Bluetooth connection state, manual pause, and cross-process reconnect backoff."""
import json
import subprocess
import time
from pathlib import Path

from gi.repository import Gio, GLib

from ...linux import systemd
from ...linux.bluez import ADAPTER, BATTERY, DEVICE

NAME = "Bose QC Ultra 2 HP"
BOOT_ID = Path("/proc/sys/kernel/random/boot_id").read_text().strip()

def find_headset(objects, address):
    candidates = []
    for path, interfaces in objects.items():
        device = interfaces.get(DEVICE)
        if not device:
            continue
        modalias = device.get("Modalias", "").lower()
        matches = "v009ep4082" in modalias if modalias else device.get("Name") == NAME
        if matches and (not address or device.get("Address") == address):
            candidates.append((path, interfaces))
    if candidates:
        return max(candidates, key=lambda row: (row[1][DEVICE].get("Connected", False),
                       row[1][DEVICE].get("Paired", False), row[0]))
    return None, {}

class HeadsetConnection:
    def __init__(self, mode, state, prefs, bluez, changed, completion):
        self.mode = mode
        self.state = state
        self.prefs = prefs
        self.bluez = bluez
        self.changed = changed
        self.completion = completion
        self.path = self.address = None
        self.powered = self.blocked = False
        self.connection_action = self.last_retry_error = None
        self.connection_serial = 0
        self.joined = {}
        self.peer_retry = {}
        self.due_host = self.due_service = 0
        self.read_prefs()

    def read_prefs(self):
        try:
            self.settings = self.prefs.read()
            self.state["preferencesError"] = None
        except (ValueError, OSError) as exc:
            self.settings = {}
            self.state["preferencesError"] = str(exc)
        self.state["autoReconnect"] = self.settings.get("autoReconnect") is True
        self.state["reconnectPaused"] = self.settings.get("paused") is True

    def read_host(self):
        before = (self.address, self.state["connected"])
        error = None
        try:
            objects = self.bluez.objects()
            self.path, interfaces = find_headset(objects, self.settings.get("address") or self.address)
        except (GLib.Error, OSError) as exc:
            self.path, interfaces, objects = None, {}, {}
            error = str(exc)
        device = interfaces.get(DEVICE, {})
        if device:
            self.address = device["Address"]
        else:
            self.address = self.settings.get("address") or self.address
        connected = device.get("Connected", False)
        self.powered = objects.get(device.get("Adapter"), {}).get(ADAPTER, {}).get("Powered", False)
        self.blocked = device.get("Blocked", False)
        self.state.update(name=device.get("Alias") or NAME, address=self.address,
            connected=connected, available=bool(self.path), paired=device.get("Paired", False),
            battery=interfaces.get(BATTERY, {}).get("Percentage") if connected else None,
            bluetoothError=error)
        if before != (self.address, connected):
            self.last_retry_error = None
            if connected and self.state["autoReconnect"] and self.mode != "inspect":
                self.reset_retry()


    @staticmethod
    def retry_state(lock):
        lock.seek(0)
        try:
            data = json.loads(lock.read())
            return data if data.get("boot") == BOOT_ID else {}
        except (ValueError, AttributeError):
            return {}

    @staticmethod
    def save_retry(lock, **state):
        lock.seek(0)
        lock.truncate()
        lock.write(json.dumps(dict(boot=BOOT_ID, **state)))
        lock.flush()

    def reset_retry(self):
        try:
            with self.prefs.retry_lock() as lock:
                if lock:
                    self.save_retry(lock)
        except OSError:
            pass

    def auto_tick(self):
        state = self.state
        if not state["autoReconnect"] or state["reconnectPaused"] or self.connection_action:
            return
        if state["connected"] or not (self.powered and state["paired"]) or self.blocked:
            return
        try:
            with self.prefs.retry_lock() as lock:
                if not lock:
                    return
                prefs = self.prefs.read()
                if not prefs.get("autoReconnect") or prefs.get("paused") or prefs.get("address") != self.address:
                    return
                now = time.monotonic()
                schedule = self.retry_state(lock)
                if now < schedule.get("next", 0):
                    return
                self.dispatch_connect(lock, None, min(180, schedule.get("delay", 6) * 2))
        except (OSError, ValueError, RuntimeError, GLib.Error) as exc:
            self.last_retry_error = str(exc)

    def dispatch_connect(self, lock, request_id, delay):
        now = time.monotonic()
        self.start_connection(True, request_id, now)
        self.save_retry(lock, attempt=now, activeUntil=now+25, next=now+25+delay,
                        delay=delay, automatic=request_id is None)

    def finish_attempt(self, attempt, error):
        with self.prefs.retry_lock(blocking=True) as lock:
            current = self.retry_state(lock)
            if current.get("attempt") == attempt:
                current.pop("boot", None)
                current.update(activeUntil=0, error=error)
                self.save_retry(lock, **current)

    def start_connection(self, connect, request_id, attempt=None):
        if not self.path or not self.bluez.connection or not self.powered:
            raise ValueError("Power on Bluetooth and pair the Bose headphones first.")
        # BlueZ allows Disconnect to cancel a pending Connect. Preserve the
        # newer action's state if the two callbacks arrive in reverse order.
        if self.connection_action and (connect or self.connection_action == "disconnecting"):
            raise ValueError("A Bluetooth connection change is already in progress.")
        self.connection_action = "connecting" if connect else "disconnecting"
        self.connection_serial += 1
        serial = self.connection_serial
        def done(connection, result, _):
            error = None
            try:
                connection.call_finish(result)
            except GLib.Error as exc:
                remote = Gio.DBusError.get_remote_error(exc)
                if remote != ("org.bluez.Error.AlreadyConnected" if connect else "org.bluez.Error.NotConnected"):
                    error = exc.message
            if serial == self.connection_serial:
                self.connection_action = None
                self.last_retry_error = error
            if attempt is not None:
                try:
                    self.finish_attempt(attempt, error)
                except OSError as exc:
                    self.last_retry_error = str(exc)
            self.due_host = 0
            self.changed()
            self.completion(request_id, error)
        try:
            self.bluez.connection.call("org.bluez", self.path, DEVICE, "Connect" if connect else "Disconnect",
                None, None, Gio.DBusCallFlags.NONE, 24000, None, done, None)
            self.bluez.connection.flush_sync(None)
        except Exception:
            self.connection_action = None
            raise

    def tick(self):
        self.read_prefs()
        now = time.monotonic()
        if now >= self.due_host or self.joined:
            self.due_host = now + 12
            self.read_host()
        if self.mode != "inspect":
            self.auto_tick()
        schedule_read = True
        if self.joined or (self.mode == "window" and self.state["autoReconnect"] and not self.state["connected"]):
            with self.prefs.retry_lock() as lock:
                if lock:
                    self.peer_retry = self.retry_state(lock)
                else:
                    schedule_read = False
        else:
            self.peer_retry = {}
        if self.joined and schedule_read:
            shared = self.peer_retry
            for request_id, deadline in list(self.joined.items()):
                if self.state["connected"]:
                    error = None
                elif min(deadline, shared.get("activeUntil", 0)) > now:
                    continue
                else:
                    error = shared.get("error") or "Bluetooth did not confirm the connection."
                del self.joined[request_id]
                self.completion(request_id, error)
        if self.mode != "daemon" and now >= self.due_service:
            self.due_service = now + 12
            self.service_status()


    def status(self):
        state = self.state
        state["lastReconnectError"] = self.last_retry_error or self.peer_retry.get("error")
        peer_connecting = self.peer_retry.get("activeUntil", 0) > time.monotonic()
        if (self.joined or peer_connecting) and not self.connection_action:
            status = "connecting"
        elif self.connection_action:
            status = self.connection_action
        elif state["connected"]:
            status = "connected"
        elif state["reconnectPaused"] and state["autoReconnect"]:
            status = "paused"
        elif not self.path or not self.powered:
            status = "offline"
        elif state["autoReconnect"]:
            status = "waiting"
        else:
            status = "idle"
        state["reconnectStatus"] = status

    def service_status(self):
        self.state["backgroundReconnect"], self.state["backgroundError"] = systemd.status(self.settings)

    def set_auto_reconnect(self, value):
        if type(value) is not bool:
            raise ValueError("Auto reconnect expects a boolean.")
        if value and not (self.address and self.state["paired"]):
            raise ValueError("Pair the headphones before enabling auto reconnect.")
        cancel_error = None
        with self.prefs.service_lock():
            with self.prefs.retry_lock(blocking=True) as lock:
                prior = self.retry_state(lock)
                old = self.prefs.read()
                changed = (old.get("autoReconnect") is True) != value
                self.prefs.update(address=self.address, autoReconnect=value,
                                  paused=False if changed else old.get("paused", False), serviceError=None)
                if changed:
                    self.save_retry(lock)
                if not value and prior.get("automatic") and prior.get("activeUntil", 0) > time.monotonic():
                    self.read_host()
                    if self.path and self.powered and not self.state["connected"] and self.connection_action != "disconnecting":
                        try:
                            self.start_connection(False, None)
                        except (ValueError, OSError, GLib.Error) as exc:
                            cancel_error = str(exc)
            try:
                systemd.configure_service(value)
            except (OSError, RuntimeError, subprocess.TimeoutExpired) as exc:
                self.prefs.update(serviceError=str(exc))
        self.read_prefs()
        self.service_status()
        self.changed()
        if not value and self.settings.get("serviceError"):
            raise ValueError("Reconnect is off, but the login service could not be disabled: "
                             + self.settings["serviceError"])
        if cancel_error:
            raise ValueError("Reconnect is off. The previous attempt could not be cancelled: " + cancel_error)

    def request_connection(self, action, request_id):
        connect = action == "connect"
        self.read_prefs()
        self.read_host()
        if self.state["autoReconnect"]:
            with self.prefs.retry_lock(blocking=True) as lock:
                prior = self.retry_state(lock)
                self.prefs.update(paused=not connect)
                if not connect:
                    self.save_retry(lock)
                    self.start_connection(False, request_id)
                elif not self.state["connected"]:
                    if prior.get("activeUntil", 0) > time.monotonic():
                        self.joined[request_id] = prior["activeUntil"]
                    else:
                        self.dispatch_connect(lock, request_id, 6)
            self.read_prefs()
            if not connect or not self.state["connected"]:
                self.changed()
                return True
        elif not connect or not self.state["connected"]:
            self.start_connection(connect, request_id)
            self.changed()
            return True
        return False
