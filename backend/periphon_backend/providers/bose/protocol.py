"""Local Bose QuietComfort Ultra Headphones (2nd Gen) controls.

Use one BoseSession per connected headset on a single worker thread. snapshot()
returns hardware values; set_control() takes an id and a JSON boolean or integer.
Both methods have bounded socket waits. close() releases the control channel.
Protocol references and model coverage are in docs/bose-protocol.md.
"""

import re
import select
import socket
import time
from . import modes as profile_modes


PRODUCT = (0, 3)
FIRMWARE = (0, 5)
BATTERY = (2, 2)
MODE_LIST = (31, 1)
MODE = (31, 3)
MODE_DETAIL = (31, 6)
FAVORITES = (31, 8)
AUDIO = (31, 10)
SOURCE_LIST = (4, 4)
SOURCE_INFO = (4, 5)
ACTIVE_SOURCE = (5, 1)
PROMPTS = (1, 3)
STANDBY = (1, 4)
SHORTCUT = (1, 9)
MULTIPOINT = (1, 10)
SIDETONE = (1, 11)
AUTO_PAUSE = (1, 24)
AUTO_ANSWER = (1, 27)
REMEMBER = (31, 5)
GET, SETGET, STATUS, ERROR, START, RESULT = 1, 2, 3, 4, 5, 6

PRESETS = {0: "Quiet", 1: "Aware", 2: "Immersion", 3: "Cinema"}
SPATIAL = {0: "Off", 1: "Still", 2: "Motion"}
SHORTCUTS = {1: "Voice assistant", 3: "Battery level", 14: "Off",
             16: "Spotify", 19: "Immersive audio"}
STANDBY_TIMES = {0: "Never", 5: "5 minutes", 20: "20 minutes",
                 40: "40 minutes", 60: "1 hour", 180: "3 hours", 1440: "24 hours"}
CHOICE = "choice"


class Rejected(ValueError):
    """The headset returned a BMAP error for this particular request."""

    def __init__(self, code):
        self.code = code
        super().__init__(f"The headphones declined this request (code {code}).")


class Channel:
    """Framed request/reply on the QC Ultra 2's published RFCOMM service."""

    def __init__(self, address):
        if not hasattr(socket, "AF_BLUETOOTH"):
            raise OSError("Use the system Python with Bluetooth socket support.")
        self.stream = socket.socket(socket.AF_BLUETOOTH, socket.SOCK_STREAM,
                                    socket.BTPROTO_RFCOMM)
        self.buffer = bytearray()
        try:
            self.stream.settimeout(3)
            self.stream.connect((address, 2))
        except OSError:
            self.stream.close()
            raise

    def _discard_queued(self):
        # Discard complete old notifications; retain a partial frame boundary.
        for _ in range(16):
            if not select.select([self.stream], [], [], 0)[0]:
                break
            chunk = self.stream.recv(4096)
            if not chunk:
                raise ConnectionError("Headphone settings channel closed.")
            self.buffer.extend(chunk)
        while len(self.buffer) >= 4 and len(self.buffer) >= self.buffer[3] + 4:
            del self.buffer[:self.buffer[3] + 4]

    def frames(self, address, operator, payload=b"", timeout=1.2):
        self._discard_queued()
        deadline = time.monotonic() + timeout
        self.stream.settimeout(timeout)
        self.stream.sendall(bytes([*address, operator, len(payload)]) + payload)
        while time.monotonic() < deadline:
            if len(self.buffer) >= 4 and len(self.buffer) >= 4 + self.buffer[3]:
                block, function, flags, size = self.buffer[:4]
                data = bytes(self.buffer[4:size + 4])
                del self.buffer[:size + 4]
                target = (block, function)
                if target == address and (flags & 15) == ERROR:
                    raise Rejected(data[0] if data else "unknown")
                yield target, flags & 15, data
                continue
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                break
            self.stream.settimeout(remaining)
            chunk = self.stream.recv(4096)
            if not chunk:
                raise ConnectionError("Headphone settings channel closed.")
            self.buffer.extend(chunk)
        raise TimeoutError("The headphones did not confirm the request.")

    def exchange(self, address, operation=GET, payload=b""):
        expected = RESULT if operation == START else STATUS
        for target, reply, data in self.frames(address, operation, payload):
            if target == address and reply == expected:
                return data

    def modes(self):
        records = {}
        for target, reply, data in self.frames(MODE_LIST, START, timeout=1.7):
            if target == MODE_DETAIL and reply == STATUS and len(data) == 48:
                index = data[0]
                if index <= 10:
                    records[index] = data
            if target == MODE_LIST and reply == RESULT:
                return dict(sorted(records.items()))


def source_names(channel, listing):
    if not listing or (len(listing) - 1) % 6 or len(listing) > 37:
        return {}
    names = {}
    for offset in range(1, len(listing), 6):
        address = listing[offset:offset + 6]
        try:
            record = channel.exchange(SOURCE_INFO, GET, address)
        except (Rejected, TimeoutError):
            continue
        if len(record) > 9 and record[:6] == address:
            name = record[9:].split(b"\0", 1)[0].decode("utf-8", "replace")
            name = "".join(c for c in name if c.isprintable()).strip()
            if name:
                names[address] = name
    return names


def settings(raw, modes):
    """Convert recognized on-device reports into typed controls."""
    controls = []

    def add(ident, group, label, kind, value, **extra):
        controls.append(dict(id=ident, group=group, label=label, type=kind,
                             value=value, **extra))

    def choice(ident, group, label, value, choices):
        options = [dict(value=key, label=name) for key, name in choices.items()]
        add(ident, group, label, CHOICE, value, options=options)

    mode = raw.get(MODE, b"")
    if len(mode) == 1 and (mode[0] in modes or mode[0] == 255) and modes:
        choice("mode", "Listening", "Listening mode", mode[0], modes)

    audio = raw.get(AUDIO, b"")
    if profile_modes.sound_valid(audio):
        choice("spatial", "Listening", "Immersive audio", audio[2], SPATIAL)
        add("noise_control", "Listening", "Noise control", "toggle", bool(audio[4]))
        if audio[4] and not audio[1] and not audio[3]:
            add("noise_level", "Listening", "Noise cancellation", "range",
                10 - audio[0], min=0, max=10)
        add("wind_block", "Listening", "WindBlock", "toggle", bool(audio[3]))

    for addr, key, label in ((AUTO_PAUSE, "auto_pause", "Auto play/pause"),
                             (AUTO_ANSWER, "auto_answer", "Auto-answer calls"),
                             (REMEMBER, "remember_mode", "Remember last mode")):
        if raw.get(addr) in (b"\x00", b"\x01"):
            add(key, "Preferences", label, "toggle", bool(raw[addr][0]))

    multi = raw.get(MULTIPOINT, b"")
    if len(multi) == 1 and multi[0] & 2:
        add("multipoint", "Preferences", "Multipoint", "toggle", bool(multi[0] & 1))

    button = raw.get(SHORTCUT, b"")
    if len(button) in (7, 11) and button[:2] == bytes([128, 9]):
        mask = int.from_bytes(button[3:7], "big") & ~int.from_bytes(button[7:], "big")
        choices = {k: v for k, v in SHORTCUTS.items() if mask & (1 << k)}
        if button[2] in choices:
            choice("shortcut", "Preferences", "Volume strip shortcut", button[2], choices)

    prompts = raw.get(PROMPTS, b"")
    if len(prompts) == 7 and prompts[6] in (0, 1):
        add("voice_prompts", "Preferences", "Connection voice prompts",
            "toggle", bool(prompts[0] & 32))
        add("battery_prompt", "Preferences", "Announce battery at startup",
            "toggle", bool(prompts[6]))

    tone = raw.get(SIDETONE, b"")
    if len(tone) == 3 and tone[0] in (0, 1):
        choices = {k: v for k, v in {0: "Off", 3: "Low", 2: "Medium", 1: "High"}.items()
                   if tone[2] & (1 << k)}
        if tone[1] in choices:
            choice("self_voice", "Preferences", "Self voice on calls", tone[1], choices)

    standby = raw.get(STANDBY, b"")
    if len(standby) in (1, 3):
        minutes = standby[0] + ((standby[2] << 8) if len(standby) == 3 else 0)
        if minutes in STANDBY_TIMES:
            choice("standby", "Preferences", "Automatic power-off", minutes, STANDBY_TIMES)

    favorites = raw.get(FAVORITES, b"")
    if len(favorites) == 3 and favorites[0] == 11:
        mask = int.from_bytes(favorites[1:], "big")
        for slot, name in modes.items():
            add(f"favorite_{slot}", "Preferences", f"Favorite · {name}", "toggle",
                bool(mask & (1 << slot)))
    return controls


FIELDS = {
    "mode": MODE, "spatial": AUDIO, "noise_control": AUDIO, "noise_level": AUDIO,
    "wind_block": AUDIO, "auto_pause": AUTO_PAUSE, "auto_answer": AUTO_ANSWER,
    "remember_mode": REMEMBER, "multipoint": MULTIPOINT, "shortcut": SHORTCUT,
    "voice_prompts": PROMPTS, "battery_prompt": PROMPTS, "self_voice": SIDETONE,
    "standby": STANDBY,
    **{f"favorite_{idx}": FAVORITES for idx in range(11)},
}


def write_payload(key, value, before):
    if key == "mode":
        return START, bytes([value, 1])
    if FIELDS[key] == AUDIO:
        data = bytearray(before)
        index = {"noise_level": 0, "spatial": 2, "wind_block": 3, "noise_control": 4}[key]
        data[index] = 10 - value if key == "noise_level" else value
        return SETGET, data
    if key == "shortcut":
        return SETGET, before[:2] + bytes([value])
    if key in ("voice_prompts", "battery_prompt"):
        flags = before[0] & 63
        battery = before[6]
        if key == "voice_prompts":
            flags = (flags & 31) | (int(value) << 5)
        else:
            battery = value
        return SETGET, bytes([flags, battery])
    if key == "self_voice":
        return SETGET, bytes([before[0], value])
    if key == "standby":
        return SETGET, value.to_bytes(2 if value > 255 else 1, "little")
    if FIELDS[key] == FAVORITES:
        bit = 1 << int(key.removeprefix("favorite_"))
        original = int.from_bytes(before[1:], "big")
        mask = original | bit if value else original & ~bit
        return SETGET, before[:1] + mask.to_bytes(2, "big")
    return SETGET, bytes([value])


class BoseSession:
    def __init__(self, address):
        if not isinstance(address, str) or not re.fullmatch(r"(?:[\dA-Fa-f]{2}:){5}[\dA-Fa-f]{2}", address):
            raise ValueError("Invalid Bluetooth address.")
        self.address = address
        self.channel = None
        self.close()

    def close(self):
        if self.channel:
            self.channel.stream.close()
        self.channel = None
        self.modes = {}
        self.reports = {}
        self.aware_auto = None
        self.modes_at = -float("inf")
        self.names = {}
        self.source_list = None
        self.names_at = -float("inf")
        self.firmware = ""
        self.retry_after = {}
        self.declined = set()

    def _connect(self):
        if not self.channel:
            self.channel = Channel(self.address)
            product = self.channel.exchange(PRODUCT)
            if product[:2] != b"\x40\x82":
                raise OSError("The settings channel belongs to another headphone model.")
            try:
                self.firmware = self.channel.exchange(FIRMWARE).decode("ascii", "replace").strip("\0")
            except Rejected:
                pass

    def _modes(self, force=False):
        if not force and time.monotonic() - self.modes_at < 20:
            return
        try:
            self.reports = self.channel.modes()
        except (Rejected, TimeoutError):
            self.reports = {}
        found = {}
        self.aware_auto = None
        for index, raw in self.reports.items():
            name = profile_modes.name_of(raw)
            if index < 4:
                found[index] = name or PRESETS[index]
                if index == 1 and raw[43] in (0, 1):
                    self.aware_auto = bool(raw[43])
            elif raw[4] == 1 and name:
                found[index] = name
        # These factory modes ship with the model identified by Product ID.
        self.modes = found or PRESETS.copy()
        self.modes_at = time.monotonic()

    def snapshot(self):
        """Refresh all available controls; mark a lost session explicitly."""
        try:
            self._connect()
            self._modes()
            raw = {}
            for addr in dict.fromkeys((BATTERY, *FIELDS.values(), SOURCE_LIST, ACTIVE_SOURCE)):
                if self.retry_after.get(addr, 0) > time.monotonic():
                    continue
                try:
                    raw[addr] = self.channel.exchange(addr)
                except Rejected as exc:
                    # Unsupported functions stay suppressed for this connection.
                    self.retry_after[addr] = (float("inf") if exc.code in (3, 4, 5)
                                              else time.monotonic() + 5)
                except TimeoutError:
                    self.retry_after[addr] = time.monotonic() + 10
            if not raw:
                raise OSError("No settings reports received from the headphones.")
            info = {}
            if self.firmware:
                info["firmware"] = self.firmware
            battery = raw.get(BATTERY, b"")
            if battery and battery[0] <= 100:
                info["battery"] = battery[0]
            if self.aware_auto is not None:
                info["active_sense"] = "On" if self.aware_auto else "Off"
            if profile_modes.sound_valid(raw.get(AUDIO, b"")) and "profiles" not in self.declined:
                editor = profile_modes.editor(self.reports)
                if editor and (editor["free_slots"] or editor["profiles"]):
                    info["mode_editor"] = editor
            listing = raw.get(SOURCE_LIST)
            if listing != self.source_list or time.monotonic() - self.names_at >= 30:
                self.names = source_names(self.channel, listing)
                self.source_list = listing
                self.names_at = time.monotonic()
            if self.names:
                info["sources"] = ", ".join(self.names.values())
            active = raw.get(ACTIVE_SOURCE, b"")
            if len(active) >= 3:
                label = {0: "Idle", 1: "Bluetooth", 2: "AUX"}.get(active[2])
                if active[2] == 1:
                    label = self.names.get(active[3:9], label)
                if label:
                    info["source"] = label
            controls = [c for c in settings(raw, self.modes) if c["id"] not in self.declined]
            return dict(ready=True, info=info, controls=controls)
        except (OSError, Rejected) as exc:
            self.close()
            return dict(ready=False, controls=[], info={}, error=str(exc))

    def set_control(self, key, value):
        """Use a fresh read for shared fields. Success requires a matching readback."""
        if key in ("create_mode", "update_mode"):
            return self._save_mode(key, value)
        if key not in FIELDS or key in self.declined or not self.channel:
            raise ValueError("This setting is unavailable.")
        if key == "mode" or FIELDS[key] == FAVORITES:
            self._modes(force=True)
        addr = FIELDS[key]
        before = self.channel.exchange(addr)
        control = next((c for c in settings({addr: before}, self.modes) if c["id"] == key), None)
        if not control:
            raise ValueError("This setting is unavailable in the current mode.")
        if control["type"] == "toggle":
            valid = type(value) is bool
        elif control["type"] == CHOICE:
            valid = type(value) is int and any(o["value"] == value for o in control["options"])
        else:
            valid = type(value) is int and control["min"] <= value <= control["max"]
        if not valid:
            raise ValueError("Choose a value offered by these headphones.")
        if value != control["value"]:
            operation, payload = write_payload(key, value, before)
            try:
                self.channel.exchange(addr, operation, payload)
            except Rejected as exc:
                if exc.code in (3, 4, 5):
                    self.declined.add(key)
                raise
        result = self.snapshot()
        after = next((c for c in result["controls"] if c["id"] == key), None)
        if not after or after["value"] != value:
            raise OSError("The headphones did not confirm that change. Refreshing settings.")
        return result

    def _save_mode(self, key, value):
        if not self.channel or "profiles" in self.declined:
            raise ValueError("The mode editor is unavailable.")
        sound = self.channel.exchange(AUDIO)
        # Read the slot flags immediately before allocation or replacement.
        self._modes(force=True)
        payload = profile_modes.save_payload(key, value, self.reports, sound)
        slot = payload[0]
        if not profile_modes.saved_matches(self.reports[slot], payload):
            try:
                for addr, reply, data in self.channel.frames(MODE_DETAIL, SETGET, payload):
                    if addr == MODE_DETAIL and reply == STATUS and data[:1] == payload[:1]:
                        break
            except Rejected as exc:
                if exc.code in (3, 4, 5):
                    self.declined.add("profiles")
                raise
        self._modes(force=True)
        if not profile_modes.saved_matches(self.reports.get(slot), payload):
            raise OSError("The headphones did not confirm the saved mode.")
        result = self.snapshot()
        if not result["ready"]:
            raise OSError("The headphones disconnected while confirming the saved mode.")
        return result
