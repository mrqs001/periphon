"""MX Keys family function row, platform layout and backlight controls."""

from ..controls import read_setting

NAME_PREFIX = "mx keys"
KIND = "keyboard"
MANUAL_BACKLIGHT_MODE = 3
FEATURES = {
    "fn-swap": ("Keys", "Use media keys without Fn"),
    "multiplatform": ("Keys", "Operating system layout"),
    "backlight": ("Backlight", "Backlight mode"),
    "backlight_level": ("Backlight", "Manual brightness"),
    "backlight_duration_hands_out": ("Backlight", "Timeout with hands away"),
    "backlight_duration_hands_in": ("Backlight", "Timeout with hands near"),
    "backlight_duration_powered": ("Backlight", "Timeout on external power"),
}


def controls(device, templates):
    manual_light = False
    for key, (group, label) in FEATURES.items():
        if key == "backlight_level" and not manual_light:
            continue
        # Backlight2 durations are encoded in five-second ticks.
        display = {"step": 5, "unit": "s"} if key.startswith("backlight_duration_") else {}
        result = read_setting(device, templates, key, group, label, **display)
        if result:
            if key == "backlight":
                manual_light = result[0]["value"] == MANUAL_BACKLIGHT_MODE
            yield result
