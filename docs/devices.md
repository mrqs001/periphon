# Add a device

A provider discovers physical devices, reports their controls and confirms edits against the hardware. The Rune device picker and settings view consume those reports. Register the provider with a normal Python import. The bundle builder follows those imports and packages the registered models.

## Another Logitech model

1. Add a module next to [mx_keys.py](../backend/periphon_backend/providers/logitech/models/mx_keys.py). Give it a case-folded `NAME_PREFIX`, a `KIND` such as `"keyboard"`, and a `controls(device, templates)` generator.
2. Use [read_setting](../backend/periphon_backend/providers/logitech/controls.py) to read a named Solaar setting. Yield the descriptor and its writer only when the device returns a usable value. For firmware-specific commands, see the [MX Master 3S button mapping](../backend/periphon_backend/providers/logitech/models/mx_master_3s.py).
3. Add the module to [MODELS](../backend/periphon_backend/providers/logitech/models/__init__.py). Keep a more specific name prefix ahead of an overlapping family prefix.
4. Add synthetic cases for missing features and model-specific behavior to [the Logitech tests](../tests/backend/test_logitech.py). Note which firmware and transports you checked in your pull request.

The shared Logitech code opens HID++ devices on Bluetooth and receivers, resolves their identity across transports, validates writes and reopens the device for readback.

## A new provider

Create a package under `backend/periphon_backend/providers/`. Implement the [DeviceProvider contract](../backend/periphon_backend/core/provider.py) and register its factory under a unique prefix in [PROVIDERS](../backend/periphon_backend/providers/__init__.py). Load optional hardware libraries inside the factory or provider so each integration can start independently.

| Method | Responsibility |
| --- | --- |
| `discover()` | Return a list of descriptors. Give each physical device a stable local ID across polls and transports. Return an empty list when nothing is present. |
| `set_control(local_id, key, value)` | Resolve the selected device, validate the requested value against its current capabilities, write it and return a freshly read descriptor. Raise an error when the device goes offline or rejects a change. |
| `close()` | Release open transports and other resources. |

For example, a synthetic device reporting one stepped setting could return this descriptor from `discover()`.

```json
{
  "id": "example-mouse",
  "name": "Example Mouse",
  "kind": "mouse",
  "connected": true,
  "battery": null,
  "transport": "Bluetooth",
  "controls": [
    {"id": "dpi", "label": "Pointer sensitivity", "group": "Pointer",
     "type": "range", "value": 1200, "min": 200, "max": 8000, "step": 50, "unit": "DPI"}
  ],
  "info": {}
}
```

Use `toggle` with a Boolean or `choice` with a list of `{"label": "...", "value": ...}` options for other controls. Omit capabilities the hardware cannot read. Report an unknown battery as `null` and clear writable controls when the device is offline. Use opaque IDs and keep addresses and serial numbers out of display fields.

A provider that can read only part of its inventory may set an optional `discovery_warning` string and still return reachable devices. Clear it on the next complete scan.

The registry prefixes local IDs, checks descriptors, rejects values outside the reported capabilities before dispatch, and verifies that a write returns the requested value for the same connected device. Its constructor accepts a factory mapping for tests. Exercise discovery, disconnects, rejected writes and readback using simulated hardware. The separate [Bose integration](../backend/periphon_backend/providers/bose/) also handles unsolicited Bluetooth protocol events and the dedicated listening-mode editor.
