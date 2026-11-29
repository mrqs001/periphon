#!/usr/bin/python3
"""Linux host bridge for the Bose QuietComfort Ultra Headphones (2nd Gen)."""
import argparse
import fcntl
import json
import os
import queue
import signal
import subprocess
import sys
import tempfile
import threading
import time
from contextlib import contextmanager
from pathlib import Path

from gi.repository import Gio, GLib
try:
    from gi.repository.GLibUnix import signal_add
except ImportError:  # Older GLib versions expose this under GLib.
    signal_add = GLib.unix_signal_add

NAME = "Bose QC Ultra 2 HP"
SERVICE = "rune-headset-reconnect.service"
CONFIG_HOME = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config")
DEVICE = "org.bluez.Device1"
ADAPTER = "org.bluez.Adapter1"
BATTERY = "org.bluez.Battery1"
MANAGER = "org.freedesktop.DBus.ObjectManager"
EMPTY_AUDIO = dict(available=False, volume=None, muted=None, codec=None, profile=None, error=None)
EMPTY_VENDOR = dict(ready=False, controls=[], info={})


def call(*args, timeout=3):
    result = subprocess.run(args, capture_output=True, text=True, timeout=timeout,
                            env={**os.environ, "LC_ALL": "C"})
    if result.returncode:
        raise RuntimeError(result.stderr.strip() or f"{args[0]} exited with status {result.returncode}")
    return result.stdout.strip()


def atomic_write(path, content):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile("w", dir=path.parent, delete=False) as temp:
        try:
            temp.write(content)
            temp.flush()
            os.fsync(temp.fileno())
            os.replace(temp.name, path)
        finally:
            Path(temp.name).unlink(missing_ok=True)


class Preferences:
    def __init__(self):
        self.directory = CONFIG_HOME / "rune-headset"
        self.path = self.directory / "preferences.json"

    def read(self):
        try:
            value = json.loads(self.path.read_text())
        except FileNotFoundError:
            return {}
        if not isinstance(value, dict):
            raise ValueError("Invalid headphone preferences")
        return value

    def update(self, **updates):
        self.directory.mkdir(parents=True, exist_ok=True)
        with (self.directory / "preferences.lock").open("a") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            merged = {**self.read(), **updates}
            atomic_write(self.path, json.dumps(merged) + "\n")
            return merged

    @contextmanager
    def service_lock(self):
        self.directory.mkdir(parents=True, exist_ok=True)
        with (self.directory / "service.lock").open("a") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            yield

    @contextmanager
    def retry_lock(self, blocking=False):
        # Serialize the decision and D-Bus dispatch against manual changes.
        # The schedule in the file outlives the short critical section.
        self.directory.mkdir(parents=True, exist_ok=True)
        with (self.directory / "reconnect.lock").open("a+") as lock:
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | (0 if blocking else fcntl.LOCK_NB))
            except BlockingIOError:
                yield None
                return
            yield lock


def systemd_argument(value):
    return '"' + str(value).replace('\\', '\\\\').replace('"', '\\"').replace('%', '%%').replace('$', '$$') + '"'


def configure_service(enabled, refresh=False):
    path = CONFIG_HOME / "systemd" / "user" / SERVICE
    ctl = ("systemctl", "--user")
    if not enabled:
        if path.exists():
            call(*ctl, "disable", "--now", SERVICE, timeout=12)
        return
    # Verify that a user manager is reachable before creating a unit.
    call(*ctl, "show", "--property=Version", "--value")
    data_home = Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share")
    installed = data_home / "rune-headset" / "current" / "workers" / "host.py"
    worker = installed if installed.is_file() else Path(__file__).resolve()
    command = f"{systemd_argument(sys.executable)} {systemd_argument(worker)} --reconnect"
    unit = (f"[Unit]\nDescription=Reconnect Bose headphones\n\n[Service]\n"
            f"ExecStart={command}\nRestart=on-failure\nRestartSec=8\n\n[Install]\n"
            "WantedBy=default.target\n")
    atomic_write(path, unit)
    call(*ctl, "daemon-reload", timeout=8)
    if refresh:
        call(*ctl, "restart", SERVICE, timeout=12)
    else:
        call(*ctl, "enable", "--now", SERVICE, timeout=12)


def refresh_installed_service():
    prefs = Preferences()
    if prefs.read().get("autoReconnect") is not True:
        return
    with prefs.service_lock():
        if prefs.read().get("autoReconnect") is not True:
            return
        try:
            enabled = call("systemctl", "--user", "is-enabled", SERVICE)
        except (OSError, RuntimeError, subprocess.TimeoutExpired):
            return
        if enabled == "enabled":
            configure_service(True, refresh=True)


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


def target_sink(sinks, address):
    for sink in sinks:
        props = sink.get("properties", {})
        prefix = "bluez_output." + address.replace(":", "_") + "."
        if (props.get("api.bluez5.address", "").upper() == address or
                (props.get("device.string", "").upper() == address and "bluez" in sink["name"]) or
                sink["name"].startswith(prefix)):
            return sink
    return None


def audio_snapshot(address):
    sink = target_sink(json.loads(call("pactl", "-f", "json", "list", "sinks")), address)
    if not sink:
        return None, EMPTY_AUDIO.copy()
    levels = [v["value"] for v in sink["volume"].values()]
    props = sink.get("properties", {})
    return sink["name"], dict(available=True, muted=sink["mute"],
        volume=round(sum(levels) * 100 / (len(levels) * 65536)) if levels else None,
        codec=props.get("api.bluez5.codec"), profile=props.get("api.bluez5.profile"), error=None)


class Vendor:
    """Serialize the Bose transport on one thread, clear stale values on loss."""
    def __init__(self, complete):
        self.complete = complete
        self.address = None
        self.generation = 0
        self.jobs = queue.Queue()
        self.pending = 0
        self.state = EMPTY_VENDOR.copy()
        self.next_read = 0
        threading.Thread(target=self.run, daemon=True).start()

    def target(self, address):
        if self.address != address:
            self.address = address
            self.generation += 1
            self.pending = 0
            self.state = EMPTY_VENDOR.copy()
            self.next_read = 0
            self.jobs.put((self.generation, address, None, None, None))

    def refresh(self):
        if self.address and not self.pending and time.monotonic() >= self.next_read:
            self.submit(None, None, None)

    def submit(self, key, value, request_id):
        if self.pending >= 12:
            raise ValueError("Headphone controls are busy. Try again in a moment.")
        if not self.address:
            raise ValueError("Connect the headphones first.")
        self.pending += 1
        self.jobs.put((self.generation, self.address, key, value, request_id, True))

    def run(self):
        session = None
        for job in iter(self.jobs.get, None):
            generation, address, key, value, request_id = job[:5]
            if len(job) == 5:
                if session:
                    try:
                        session.close()
                    except OSError:
                        pass
                session = None
                continue
            snapshot, error = EMPTY_VENDOR.copy(), None
            try:
                # A target can leave while a prior request is blocked in Bluetooth.
                if generation != self.generation:
                    raise ValueError("Headphone connection changed.")
                from bose import BoseSession
                if session is None:
                    session = BoseSession(address)
                snapshot = session.snapshot() if key is None else session.set_control(key, value)
            except Exception as exc:
                error = str(exc) or type(exc).__name__
                snapshot["error"] = error
                if session and key is not None and generation == self.generation:
                    # A readback after rejection can retain the other working
                    # controls and remove a setting this firmware declined.
                    try:
                        snapshot = session.snapshot()
                    except Exception:
                        pass
            GLib.idle_add(self.finish, generation, request_id, snapshot, error)

    def finish(self, generation, request_id, snapshot, error):
        if generation == self.generation:
            self.state = snapshot
            self.pending -= 1
            self.next_read = time.monotonic() + (3 if snapshot.get("ready") else 20)
        else:
            error = "Headphone connection changed."
        if request_id is not None and not snapshot.get("ready") and not error:
            error = snapshot.get("error") or "The headphone settings channel is unavailable."
        self.complete(request_id, error)
        return False


class Host:
    def __init__(self, mode):
        self.mode = mode
        self.prefs = Preferences()
        self.settings = {}
        self.bt = None
        self.path = None
        self.address = None
        self.sink = None
        self.powered = False
        self.blocked = False
        self.connection_action = None
        self.connection_serial = 0
        self.joined = {}
        self.peer_retry = {}
        self.closing = False
        self.last_retry_error = None
        self.last_state = None
        self.tick_id = 0
        self.due_host = self.due_audio = self.due_service = 0
        self.vendor = Vendor(self.completion) if mode == "window" else None
        self.pulse = None
        self.loop = GLib.MainLoop()
        self.state = dict(name=NAME, address=None, available=False, connected=False, paired=False,
            battery=None, bluetoothError=None, autoReconnect=False, reconnectPaused=False,
            reconnectStatus="offline", backgroundReconnect=False, backgroundError=None,
            audio=EMPTY_AUDIO.copy(), vendor=EMPTY_VENDOR.copy())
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

    def reschedule(self, *_):
        self.due_host = 0
        if not self.tick_id:
            self.tick_id = GLib.timeout_add(100, self.wake)

    def wake(self):
        self.tick_id = 0
        self.tick()
        return False

    def bluez(self):
        if self.bt is None or self.bt.is_closed():
            self.bt = Gio.bus_get_sync(Gio.BusType.SYSTEM, None)
            if self.mode != "inspect":
                for interface, member, arg0 in (
                        (MANAGER, "InterfacesAdded", None), (MANAGER, "InterfacesRemoved", None),
                        ("org.freedesktop.DBus.Properties", "PropertiesChanged", DEVICE),
                        ("org.freedesktop.DBus.Properties", "PropertiesChanged", BATTERY),
                        ("org.freedesktop.DBus.Properties", "PropertiesChanged", ADAPTER)):
                    self.bt.signal_subscribe("org.bluez", interface, member, None, arg0,
                        Gio.DBusSignalFlags.NONE, self.reschedule, None)
        result = self.bt.call_sync("org.bluez", "/", MANAGER, "GetManagedObjects", None,
                                   None, Gio.DBusCallFlags.NONE, 2500, None)
        return result.unpack()[0]

    def read_host(self):
        before = (self.address, self.state["connected"])
        error = None
        try:
            objects = self.bluez()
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
        if not connected:
            self.sink, self.state["audio"] = None, EMPTY_AUDIO.copy()
        if before != (self.address, connected):
            self.due_audio = 0
            self.last_retry_error = None
            if connected and self.state["autoReconnect"] and self.mode != "inspect":
                self.reset_retry()
        if self.vendor:
            self.vendor.target(self.address if connected else None)

    def read_audio(self):
        try:
            self.sink, self.state["audio"] = audio_snapshot(self.address)
        except (OSError, ValueError, RuntimeError, subprocess.TimeoutExpired) as exc:
            self.sink, self.state["audio"] = None, {**EMPTY_AUDIO, "error": str(exc)}

    def service_status(self):
        unit = CONFIG_HOME / "systemd" / "user" / SERVICE
        if self.state["autoReconnect"] and unit.exists():
            try:
                active = call("systemctl", "--user", "is-active", SERVICE) == "active"
            except (OSError, RuntimeError, subprocess.TimeoutExpired):
                active = False
            self.state["backgroundReconnect"] = active
        else:
            self.state["backgroundReconnect"] = False
        if self.state["autoReconnect"] and not self.state["backgroundReconnect"]:
            self.state["backgroundError"] = self.settings.get("serviceError") or "Background reconnect is unavailable."
        else:
            self.state["backgroundError"] = None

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
        if not self.path or not self.bt or not self.powered:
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
            self.due_host = self.due_audio = 0
            self.tick()
            self.completion(request_id, error)
        try:
            self.bt.call("org.bluez", self.path, DEVICE, "Connect" if connect else "Disconnect",
                None, None, Gio.DBusCallFlags.NONE, 24000, None, done, None)
            self.bt.flush_sync(None)
        except Exception:
            self.connection_action = None
            raise

    def tick(self, poll_vendor=True):
        self.read_prefs()
        now = time.monotonic()
        if now >= self.due_host or self.joined:
            self.due_host = now + 12
            self.read_host()
        if self.mode != "daemon" and self.state["connected"] and now >= self.due_audio:
            self.due_audio = now + 8
            self.read_audio()
        if self.mode != "daemon" and now >= self.due_service:
            self.due_service = now + 12
            self.service_status()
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
        if self.vendor and poll_vendor:
            self.vendor.refresh()
        self.emit()
        return True

    def emit(self, force=False):
        if self.vendor:
            self.state["vendor"] = self.vendor.state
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
        if self.mode == "window" and not self.closing:
            line = json.dumps({"event": "state", "state": state}, separators=(",", ":"))
            if force or line != self.last_state:
                self.last_state = line
                print(line, flush=True)

    def completion(self, request_id, error=None):
        self.emit(force=request_id is not None)
        if request_id is not None and not self.closing:
            result = {"id": request_id, "ok": not error}
            if error:
                result["error"] = error
            print(json.dumps(result, separators=(",", ":")), flush=True)

    def request(self, line):
        request_id = None
        try:
            request = json.loads(line)
            if not isinstance(request, dict) or not isinstance(request.get("id"), (str, int)):
                raise ValueError("A request needs an id.")
            request_id = request["id"]
            action, value = request.get("action"), request.get("value")
            if action == "refresh":
                self.due_host = self.due_audio = self.due_service = 0
                self.tick(poll_vendor=False)
                if self.state["connected"]:
                    self.vendor.submit(None, None, request_id)
                    return False
                if self.state["bluetoothError"]:
                    raise ValueError(self.state["bluetoothError"])
            elif action == "setAutoReconnect":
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
                        configure_service(value)
                    except (OSError, RuntimeError, subprocess.TimeoutExpired) as exc:
                        self.prefs.update(serviceError=str(exc))
                self.read_prefs()
                self.service_status()
                self.tick()
                if not value and self.settings.get("serviceError"):
                    raise ValueError("Reconnect is off, but the login service could not be disabled: "
                                     + self.settings["serviceError"])
                if cancel_error:
                    raise ValueError("Reconnect is off. The previous attempt could not be cancelled: " + cancel_error)
            elif action in ("connect", "disconnect"):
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
                        self.emit()
                        return False
                elif not connect or not self.state["connected"]:
                    self.start_connection(connect, request_id)
                    self.emit()
                    return False
            elif action in ("setVolume", "setMute"):
                if not self.state["connected"]:
                    raise ValueError("Connect the headphones first.")
                self.read_audio()
                if not self.sink:
                    raise ValueError("The Bose audio output is unavailable.")
                if action == "setVolume":
                    if type(value) is not int or not 0 <= value <= 100:
                        raise ValueError("Volume must be a whole number from 0 to 100.")
                    call("pactl", "set-sink-volume", self.sink, f"{value}%")
                else:
                    if type(value) is not bool:
                        raise ValueError("Mute expects a boolean.")
                    call("pactl", "set-sink-mute", self.sink, "1" if value else "0")
                self.read_audio()
                audio = self.state["audio"]
                if not audio["available"]:
                    raise ValueError("The Bose audio output disappeared before it confirmed the change.")
                if action == "setMute" and audio["muted"] != value:
                    raise ValueError("The audio server did not confirm the mute change.")
                if action == "setVolume" and (audio["volume"] is None or abs(audio["volume"] - value) > 1):
                    raise ValueError("The audio server reported a different volume.")
            elif action == "setVendor":
                key = request.get("key")
                editor = self.vendor.state["info"].get("mode_editor", {})
                profile_action = ((key == "create_mode" and editor.get("free_slots", 0) > 0) or
                                  (key == "update_mode" and bool(editor.get("profiles"))))
                if not isinstance(key, str) or not (profile_action or
                        any(c.get("id") == key for c in self.vendor.state["controls"])):
                    raise ValueError("This control is unavailable on the current connection.")
                self.vendor.submit(key, value, request_id)
                return False
            else:
                raise ValueError("Unknown headphone command.")
            self.completion(request_id)
        except (ValueError, OSError, GLib.Error, RuntimeError, subprocess.TimeoutExpired) as exc:
            self.completion(request_id, str(exc))
        return False

    def read_input(self):
        for line in sys.stdin:
            GLib.idle_add(self.request, line)
        self.closing = True
        if self.pulse and self.pulse.poll() is None:
            self.pulse.terminate()
        GLib.idle_add(self.loop.quit)

    def watch_audio(self):
        if self.closing:
            return False
        if self.pulse is not None and self.pulse.poll() is None:
            return True
        # Periodic snapshots remain available if the audio server is absent.
        try:
            self.pulse = subprocess.Popen(["pactl", "subscribe"], stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL, env={**os.environ, "LC_ALL": "C"})
        except OSError:
            return True
        if self.closing:
            self.pulse.terminate()
            return False
        pipe = self.pulse.stdout
        def notified(fd, condition):
            if condition & (GLib.IO_HUP | GLib.IO_ERR):
                pipe.close()
                return False
            data = os.read(fd, 65536)
            if not data:
                pipe.close()
                return False
            if b"on sink #" in data or b"on card #" in data or b"on server" in data:
                self.due_audio = 0
                if not self.tick_id:
                    self.tick_id = GLib.timeout_add(100, self.wake)
            return True
        GLib.io_add_watch(pipe.fileno(), GLib.PRIORITY_DEFAULT, GLib.IO_IN | GLib.IO_HUP | GLib.IO_ERR, notified)
        return True

    def run(self, inspect_vendor=False):
        self.tick()
        if self.mode == "inspect":
            if inspect_vendor and self.state["connected"]:
                from bose import BoseSession
                session = BoseSession(self.address)
                try:
                    self.state["vendor"] = session.snapshot()
                finally:
                    session.close()
            print(json.dumps(self.state, indent=2))
            return
        if self.mode == "window":
            threading.Thread(target=self.read_input, daemon=True).start()
            self.watch_audio()
            GLib.timeout_add_seconds(8, self.watch_audio)
        GLib.timeout_add_seconds(1, self.tick)
        signal_add(GLib.PRIORITY_DEFAULT, signal.SIGTERM, self.loop.quit)
        try:
            self.loop.run()
        finally:
            if self.pulse is not None and self.pulse.poll() is None:
                self.pulse.terminate()
                self.pulse.wait(timeout=2)


BOOT_ID = Path("/proc/sys/kernel/random/boot_id").read_text().strip()

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--inspect", action="store_true", help="read Linux state once and exit")
    mode.add_argument("--inspect-vendor", action="store_true", help="also read Bose settings once and exit")
    mode.add_argument("--reconnect", action="store_true", help="run the user reconnect service")
    mode.add_argument("--refresh-service", action="store_true", help="refresh an enabled login service after install")
    args = parser.parse_args()
    if args.refresh_service:
        refresh_installed_service()
    else:
        role = "inspect" if args.inspect or args.inspect_vendor else "daemon" if args.reconnect else "window"
        Host(role).run(args.inspect_vendor)
