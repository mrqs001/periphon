"""Translate live Solaar settings into the shared Periphon control schema."""
from functools import partial


def setting_control(setting, name, group, label, *, numeric_choices=False, step=1, unit=""):
    value = setting.read(cached=False)
    if value is None:
        return None
    ctl = dict(id=name, group=group, label=label)
    kind = setting.kind.name
    if kind == "TOGGLE" and isinstance(value, (bool, int)) and value in (0, 1):
        return dict(ctl, type="toggle", value=bool(value))
    if kind == "CHOICE":
        choices = [dict(value=int(item), label=str(item)) for item in setting.choices]
        values = [o["value"] for o in choices]
        if int(value) not in values or len(values) < 2:
            return None
        if numeric_choices:
            values = sorted(values)
            step = values[1] - values[0]
            if values == list(range(values[0], values[-1] + 1, step)):
                return dict(ctl, type="range", min=values[0], max=values[-1],
                            step=step, unit=unit, value=int(value))
        return dict(ctl, type="choice", value=int(value), options=choices)
    if kind == "RANGE":
        low, high = setting.range
        low = ((low + step - 1) // step) * step
        high = high // step * step
        if low <= value <= high and (value - low) % step == 0:
            return dict(ctl, type="range", min=low, max=high, value=int(value), step=step, unit=unit)
    return None


def read_setting(device, templates, key, group, label, **display):
    """Return a UI descriptor and a device-bound writer, or None if unavailable."""
    try:
        setting = templates.check_feature_setting(device, key)
        if setting:
            descriptor = setting_control(setting, key, group, label, **display)
            if descriptor:
                return descriptor, partial(setting.write, save=False)
    except Exception:
        # Firmware can advertise an interface but decline a specific getter.
        pass
    return None
