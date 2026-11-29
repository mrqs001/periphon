"""MX Master 3S pointer, scrolling and firmware-routed button controls."""

from functools import partial

from ..controls import read_setting

NAME_PREFIX = "mx master 3s"
KIND = "mouse"
FEATURES = {
    "dpi": ("Pointer", "Pointer sensitivity"),
    "scroll-ratchet": ("Scrolling", "Wheel mode"),
    "smart-shift": ("Scrolling", "SmartShift sensitivity"),
    "hires-smooth-resolution": ("Scrolling", "High-resolution scrolling"),
    "hires-smooth-invert": ("Scrolling", "Reverse vertical scrolling"),
    "thumb-scroll-invert": ("Scrolling", "Reverse thumb wheel"),
}
# Auxiliary MX Master buttons. Primary click and keyboard input remain under
# the desktop's control. Mappings are device-session actions, never macros.
AUX_BUTTONS = {82: "Middle button", 83: "Back button", 86: "Forward button",
               195: "Gesture button", 196: "Wheel mode button"}


def remap_button(button, value):
    # This Solaar call has no return value. Provider.set_control performs a
    # separate read of GetCidReporting to confirm the requested mapping.
    button.remap(value)
    return True


def button_controls(device):
    from logitech_receiver.hidpp20 import MappingFlag
    from logitech_receiver.hidpp20_constants import SupportedFeature
    feature = SupportedFeature.REPROG_CONTROLS_V4
    if feature not in device.features or device.keys is None:
        return
    for button in device.keys:
        if button is None or int(button.key) not in AUX_BUTTONS or not hasattr(button, "remap"):
            continue
        number = int(button.key)
        choices = [dict(value=int(t), label=str(t)) for t in button.remappable_to]
        if len(choices) < 2:
            continue
        # Solaar's mapped_to property substitutes the default on an unanswered
        # read. Here acknowledgement comes from a fresh GetCidReporting reply.
        data = device.feature_request(feature, 0x20, number.to_bytes(2, "big"))
        if not data or len(data) < 5 or int.from_bytes(data[:2], "big") != number:
            continue
        if data[2] & (MappingFlag.DIVERTED.value | MappingFlag.PERSISTENTLY_DIVERTED.value):
            continue
        value = int.from_bytes(data[3:5], "big") or number
        if any(o["value"] == value for o in choices):
            ctl = dict(id=f"button-{number}", label=AUX_BUTTONS[number], group="Button actions",
                       type="choice", value=value, options=choices)
            yield ctl, partial(remap_button, button)


def controls(device, templates):
    for key, (group, label) in FEATURES.items():
        display = {"numeric_choices": True, "unit": "DPI"} if key == "dpi" else {}
        result = read_setting(device, templates, key, group, label, **display)
        if result:
            yield result
    try:
        yield from button_controls(device)
    except Exception:
        # Other mouse controls continue working when a mapping read is refused.
        pass
