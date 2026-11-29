"""QC Ultra 2 profiles. Convert verified 48-byte reports to 40-byte saves."""

from hashlib import sha256


SUGGESTIONS = {
    "Commute": 7, "Outdoor": 8, "Workout": 9, "Home": 10, "Work": 11,
    "Music": 12, "Focus": 13, "Relax": 14, "Flight": 15, "Gym": 19,
    "Walk": 21, "Podcast": 28,
}
CUSTOM_SLOTS = range(4, 11)


def sound_valid(sound):
    return (len(sound) == 5 and sound[0] <= 10 and sound[2] <= 2
            and all(sound[i] <= 1 for i in (1, 3, 4)))


def saved_sound(report):
    return report[42:45] + report[46:48]


def name_of(report):
    return report[6:38].split(b"\0", 1)[0].decode("utf-8", "replace")


def revision(report):
    return sha256(report).hexdigest()


def editor(reports):
    """Require the complete, current-format catalogue before offering saves."""
    if set(reports) != set(range(11)):
        return None
    for slot, raw in reports.items():
        if (len(raw) != 48 or raw[0] != slot or raw[3] not in (0, 1)
                or raw[4] not in (0, 1) or not sound_valid(saved_sound(raw))):
            return None
    profiles = []
    free = 0
    taken = {name_of(r).casefold() for r in reports.values()}
    for slot in CUSTOM_SLOTS:
        record = reports[slot]
        if record[3] == 1:
            if record[4] == 1:
                profiles.append(dict(slot=slot, name=name_of(record), revision=revision(record)))
            else:
                free += 1
    return dict(free_slots=free, profiles=profiles,
                suggested_names=[s for s in SUGGESTIONS if s.casefold() not in taken])


def save_payload(action, value, reports, sound):
    if not editor(reports) or not sound_valid(sound):
        raise ValueError("The headphones have not reported a writable mode catalogue.")
    if action == "create_mode":
        if not isinstance(value, str):
            raise ValueError("Enter a mode name.")
        name = value.strip()
        encoded = name.encode("utf-8")
        if (not name or len(encoded) > 31 or not name.isprintable()
                or name.casefold() in {"none", "custom"}):
            raise ValueError("Choose a mode name of up to 31 UTF-8 bytes.")
        if any(name_of(r).casefold() == name.casefold() for r in reports.values()):
            raise ValueError("A mode already has this name.")
        slot = next((i for i in CUSTOM_SLOTS if reports[i][3:5] == b"\x01\x00"), None)
        if slot is None:
            raise ValueError("All custom mode slots are in use.")
        prompt = bytes([0, SUGGESTIONS.get(name, 0)])
        name_bytes = encoded.ljust(32, b"\0")
    elif action == "update_mode":
        if not isinstance(value, dict) or type(value.get("slot")) is not int:
            raise ValueError("Select a saved custom mode.")
        slot = value["slot"]
        if slot not in CUSTOM_SLOTS or reports[slot][3:5] != b"\x01\x01":
            raise ValueError("The selected custom mode is unavailable.")
        previous = reports[slot]
        if value.get("name") != name_of(previous) or value.get("revision") != revision(previous):
            raise ValueError("This mode changed on the headphones. Select it again.")
        name_bytes = previous[6:38]
        prompt = previous[1:3]
    else:
        raise ValueError("Unknown mode action.")
    return bytes([slot]) + prompt + name_bytes + sound


def saved_matches(report, payload):
    """Compare the independent catalogue read to every writable field."""
    return (report is not None and len(report) == 48 and report[3:5] == b"\x01\x01"
            and report[:3] == payload[:3] and report[6:38] == payload[3:35]
            and saved_sound(report) == payload[35:40])
