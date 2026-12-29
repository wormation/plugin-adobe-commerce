# Adobe Commerce plugin

## Changing operations

- In `src/ops.rs`, update both `OPERATIONS` and the `match op` dispatch. The catalog’s `params` and `extra` control both runtime setting reads and form visibility. Define new fields in `src/schema.rs`.
- Exercise each new operation through the mock in `tests/operations.rs` using its literal ID. `every_operation_is_exercised` only scans the test source for quoted IDs; assert the actual request and result.
- Keep HTTP behind `client::Transport`. `HostTransport` in `src/lib.rs` delegates origin checks and credential injection to Wormation.

## Verification

- Focus one mock test: `cargo test --locked --test operations orders -- --exact`. CI runs `cargo test --locked --workspace`; `just test` skips `fixtures/order-sync`.
- `just validate` rebuilds `plugin.wasm` and runs `check.py` (Python 3.11+). CI uses Rust 1.99.0 with `wasm32-unknown-unknown`, `wasm-tools` 1.264.0 and a `wormation-server` newer than v0.77.0 for OAuth 1.0a. Set `WORMATION_SERVER` to the CLI path if unavailable on `PATH` or at `../wormation/target/debug/wormation-server`.
- Offline host checks expect HTTP denial for valid requests and match stderr fragments for invalid settings. Check `check.py` when changing errors. Native tests cover HTTP behavior.

## Packaging

- `just package` builds the node bundle. `sh fixtures/build-shared.sh` packs the provider and both consumers into `target/shared/`.
- The release manifest defines all credential types directly. `check.py` verifies the standalone bundle. Only `fixtures/commerce.toml` and `fixtures/order-sync/manifest.toml` pin the legacy provider. When changing `fixtures/provider.toml`, verify both pins.
