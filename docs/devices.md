# Add a device

Start in `src/devices/`. The build discovers each folder containing `model.rs` or `provider.rs`. Folder names use lowercase Rust identifiers. Adding a normal device needs no edit to a central list, the IPC worker or the Rune UI.

## Another HID++ model

Use the MX Master 3S folder as a small example. Name the model exactly as the HID++ device-name feature reports it. Select a kind and a reader and writer. Reuse shared mouse or keyboard controls only for features the target actually advertises. Keep model-specific features and their tests beside the model descriptor. [MX Master 3S](../src/devices/mx_master_3s/model.rs) · [MX Master 4 model](../src/devices/mx_master_4/model.rs)

## A new protocol

Add `src/devices/<family>/provider.rs` and export `pub fn create() -> Box<dyn Provider>`. Implement these two methods.

| Method | Contract |
| --- | --- |
| `discover(listen)` | Return connected devices. Each has a stable local ID, name, kind and controls. Reading with `listen == false` must leave the hardware unchanged. A live provider may subscribe to device events. |
| `set(local_id, key, value)` | Recheck the device identity, validate against its current capabilities, write the setting and read it back. Return an error if confirmation fails. |

Periphon assigns each provider its own polling thread and namespaces its IDs. Receiver slots and transient OS node numbers can change. Prefer an identity reported by the hardware. A provider owns its listeners and releases any temporary device settings when it stops. [Provider contract](../src/devices/mod.rs) · [Logitech provider](../src/devices/logitech/provider.rs)

Periphon hides a device after three consecutive misses in its own provider’s scans. A successful reading resets the count. During the first two misses the UI keeps the last readings visible and pauses writes. Report only devices that responded to the current scan. The worker handles the grace period.

The shared UI renders toggle, choice and stepped range controls. For example, a device can report this control on a fresh read.

```json
{"id":"brightness","group":"Lighting","label":"Brightness","type":"range","value":40,"min":0,"max":100,"step":5,"unit":"%"}
```

Controls appear under **Controls** by default. Add `"page": "actions"` to a control for button assignments, shortcut settings or feedback. The **Actions** tab appears automatically when a provider reports an action. Range controls use the device’s reported step for both dragging and the − and + buttons.

The Bose headset has a dedicated BMAP driver and a custom listening-mode editor. New device families can use the general provider interface. A new kind of interaction, such as a custom mode editor, may also need a UI component. [Bose driver](../src/devices/bose_qc_ultra_2/) · [Shared control renderer](../src/ui/widgets.rs)

## Validate

Run `cargo test --locked`. With hardware connected, `periphon-worker --inspect-peripherals` reads a snapshot without taking over buttons. For a setting write, capture the original value first, test a reversible change through the app and confirm the restored value. Redact network addresses, unit IDs and personal device names from published logs.
