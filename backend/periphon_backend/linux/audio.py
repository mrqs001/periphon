"""PulseAudio/PipeWire output tracking scoped to the headset Bluetooth address."""
import json
import os
import subprocess
import sys
from pathlib import Path
from gi.repository import GLib
from .commands import call

PACTL = str(Path(sys._MEIPASS) / "bin/pactl") if getattr(sys, "frozen", False) else "pactl"

EMPTY_AUDIO = dict(available=False, volume=None, muted=None, codec=None, profile=None, error=None)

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
    sink = target_sink(json.loads(call(PACTL, "-f", "json", "list", "sinks")), address)
    if not sink:
        return None, EMPTY_AUDIO.copy()
    levels = [v["value"] for v in sink["volume"].values()]
    props = sink.get("properties", {})
    return sink["name"], dict(available=True, muted=sink["mute"],
        volume=round(sum(levels) * 100 / (len(levels) * 65536)) if levels else None,
        codec=props.get("api.bluez5.codec"), profile=props.get("api.bluez5.profile"), error=None)

class AudioOutput:
    def __init__(self):
        self.clear()

    def clear(self):
        self.sink = None
        self.state = EMPTY_AUDIO.copy()

    def read(self, address):
        try:
            self.sink, self.state = audio_snapshot(address)
        except (OSError, ValueError, RuntimeError, subprocess.TimeoutExpired) as exc:
            self.sink, self.state = None, {**EMPTY_AUDIO, "error": str(exc)}

    def change(self, address, action, value):
        if not address:
            raise ValueError("Connect the headphones first.")
        self.read(address)
        if not self.sink:
            raise ValueError("The Bose audio output is unavailable.")
        if action == "setVolume":
            if type(value) is not int or not 0 <= value <= 100:
                raise ValueError("Volume must be a whole number from 0 to 100.")
            call(PACTL, "set-sink-volume", self.sink, f"{value}%")
        else:
            if type(value) is not bool:
                raise ValueError("Mute expects a boolean.")
            call(PACTL, "set-sink-mute", self.sink, "1" if value else "0")
        self.read(address)
        audio = self.state
        if not audio["available"]:
            raise ValueError("The Bose audio output disappeared before it confirmed the change.")
        if action == "setMute" and audio["muted"] != value:
            raise ValueError("The audio server did not confirm the mute change.")
        if action == "setVolume" and (audio["volume"] is None or abs(audio["volume"] - value) > 1):
            raise ValueError("The audio server reported a different volume.")

class AudioMonitor:
    def __init__(self, changed):
        self.changed = changed
        self.pulse = None
        self.closing = False

    def close(self):
        self.closing = True
        if self.pulse is not None and self.pulse.poll() is None:
            self.pulse.terminate()

    def wait(self):
        self.close()
        if self.pulse is not None:
            self.pulse.wait(timeout=2)

    def watch(self):
        if self.closing:
            return False
        if self.pulse is not None and self.pulse.poll() is None:
            return True
        # Periodic snapshots remain available if the audio server is absent.
        try:
            self.pulse = subprocess.Popen([PACTL, "subscribe"], stdout=subprocess.PIPE,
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
                self.changed()
            return True
        GLib.io_add_watch(pipe.fileno(), GLib.PRIORITY_DEFAULT, GLib.IO_IN | GLib.IO_HUP | GLib.IO_ERR, notified)
        return True
