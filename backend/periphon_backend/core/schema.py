"""Validate provider descriptors before sending them over the shared JSON stream."""
import json

def has_labels(item, keys):
    return isinstance(item, dict) and all(isinstance(item.get(k), str) and item[k] for k in keys)


def valid_value(control, value):
    """Match the advertised options or stepped range without coercing types."""
    if control["type"] == "toggle":
        return type(value) is bool
    if control["type"] == "choice":
        return any(type(opt["value"]) is type(value) and opt["value"] == value for opt in control.get("options", ()))
    if control["type"] == "range":
        low, high, step = control.get("min"), control.get("max"), control.get("step", 1)
        return (type(value) is int and low is not None and high is not None and
                step is not None and step > 0 and low <= value <= high and high-low < 2**31 and
                (value-low) % step == 0)
    return False


def valid_control(control):
    if not has_labels(control, ("id", "label", "group", "type")) or "value" not in control:
        return False
    for k in ("min", "max", "step"):
        number = control.get(k)
        if number is not None and not (type(number) is int and -(2**31) <= number < 2**31):
            return False
    if control.get("unit") is not None and not isinstance(control["unit"], str):
        return False
    options = control.get("options", [])
    if not isinstance(options, list) or not all(has_labels(opt, ("label",)) and "value" in opt for opt in options):
        return False
    return valid_value(control, control["value"])


def valid_device(device):
    if not has_labels(device, ("id", "name", "kind")):
        raise ValueError("Discovery returned an incomplete device identity.")
    for key in ("transport", "error", "bluetooth_address"):
        if device.get(key) is not None and not isinstance(device[key], str):
            raise ValueError("Discovery returned an invalid connection description.")
    battery = device.get("battery")
    if battery is not None and not (type(battery) is int and 0 <= battery <= 100):
        raise ValueError("Discovery returned an invalid battery percentage.")
    if (type(device.get("connected")) is not bool or not isinstance(device.get("info", {}), dict)
            or not isinstance(device.get("controls"), list)):
        raise ValueError("Discovery returned an incomplete device state.")
    controls = device["controls"]
    if not all(valid_control(c) for c in controls) or len({c["id"] for c in controls}) != len(controls):
        raise ValueError("Discovery returned an invalid control description.")
    # Reject malformed JSON in this provider before it reaches the shared IPC stream.
    device = {k: device[k] for k in ("id", "name", "kind", "connected", "battery", "transport",
                                      "error", "controls", "info", "bluetooth_address") if k in device}
    json.dumps(device, allow_nan=False)
    return device
