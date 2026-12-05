# Contributing to Periphon

Device drivers, the worker and the Rune interface are written in Rust. Each model or protocol family lives in its own folder under `src/devices/`. Start with the [device contributor guide](docs/devices.md).

Use `cargo fmt --all` and `cargo test --locked`. Include the model, connection type, firmware if known, settings tested and readback results in a change. Replace hardware addresses, unit IDs, hostnames and personal aliases in examples.
