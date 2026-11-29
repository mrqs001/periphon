# Contributing to Periphon

Start with the feature the device reports and the transport you tested. Two devices sold under similar names can expose different controls. In an issue or pull request, include the product model, connection type and the behavior you verified. Remove device addresses, receiver serial numbers, hostnames and personal device aliases from diagnostics.

## Where code belongs

| Change | Location |
| --- | --- |
| Support another Logitech HID++ model | `backend/periphon_backend/providers/logitech/` |
| Read or write a Bose feature | `backend/periphon_backend/providers/bose/` |
| Integrate a new manufacturer or device protocol | A new package in `backend/periphon_backend/providers/` |
| Change the provider contract, validation or scheduling | `backend/periphon_backend/core/` |
| Work with Linux Bluetooth, audio or user services | `backend/periphon_backend/linux/` |
| Change desktop controls or the device picker | `src/ui/` |
| Add hardware-independent tests | `tests/backend/` or `tests/packaging/` |

See the [device provider guide](docs/devices.md) for the registration point, descriptor format and confirmation rules. Each device supplies its own options and bounds. The shared UI already handles toggles, choices and stepped ranges.

## Run the checks

```sh
cargo fmt --check
cargo test --locked
/usr/bin/python3 -B -m unittest discover -s tests/backend -p 'test_*.py'
/usr/bin/python3 -B -m unittest discover -s tests/packaging -p 'test_*.py'
```

The backend tests use synthetic devices. The installer test also uses `desktop-file-validate` and the GIO desktop application introspection bindings. For a hardware change, report the transport you used and whether you observed a read, a write with independent readback, or both.
