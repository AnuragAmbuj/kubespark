# Developer Guide

## Development Workflow

### Adding a New Resource Type
Current support covers 26 built-in kinds. To add a new one:

1. **Update Enum**:
   Edit `src/kubernetes/resources.rs` and add the variant to `ResourceKind`.

2. **Update Client**:
   In `src/kubernetes/client.rs`:
   - Import the `k8s_openapi` type.
   - Add a typed lister method.
   - Update `list_resources(kind)` to dispatch to it.

3. **Update UI**:
   - `src/ui/sidebar.rs`: Add to the appropriate group in `resource_groups()`.
   - `src/ui/resource_list.rs`: Add special columns in `render_table_header`/`render_row` if needed.
   - `src/ui/detail_view.rs`: Add kind-specific actions in `render_summary_tab`.
   - `src/ui/yaml_schema.rs`: Add completion entries in `fields_for`, `choices_for`, `scalar_item_choices`, `KINDS`, `API_VERSIONS`.

### Debugging

**Logs** are your best friend.
- We use `log` crate macros: `info!`, `warn!`, `error!`, `debug!`.
- Logs are output to `stdout/stderr`.
- Running `RUST_LOG=debug cargo run` shows exactly when KubeSpark tries to connect or fetch data.

**GPUI Debugging**:
- If the UI isn't updating: Check if you called `cx.notify()`.
- If an event isn't firing: Check if `on_click` is attached to a hit-testable element (needs a background or size).
- "Reactor not running": You are trying to `await` a Future on the main thread or without entering the Tokio runtime. Use `cx.spawn` or `tokio::spawn`.

### Running the GPUI Driver
For scripted UI verification:
```bash
CARGO_PROFILE_DEV_DEBUG=0 cargo build --features driver
GPUI_KIT_DRIVER=stdin GPUI_KIT_DRIVER_SIZE=1400x900 ./target/debug/kubespark < script.txt
```
Driver commands: `wait <ms>`, `click x y`, `move x y`, `key <keys>`, `type "text"`, `screenshot "path.png"`, `find <selector>`, `scroll dx dy`, `drag from to`, `resize WxH`, `frame <n>`, `quit`.

### Style Guide
- **Rust**: Follow standard `cargo fmt` (rustfmt).
- **Imports**: Group imports `std`, then external crates (`gpui`, `kube`), then internal modules (`crate::app`).
- **Dead Code**: Use `#[allow(dead_code)]` sparingly. Prefer cleaning up unused methods before merging.

### Contribution Checklist
- [ ] Code builds: `cargo build`
- [ ] No warnings: `cargo check`
- [ ] Lints pass: `cargo fmt --check && cargo clippy --all-targets -- -D warnings`
- [ ] Tests pass: `cargo test --lib`
- [ ] Documentation updated if features changed.
- [ ] Screenshots updated if UI changed (see `docs/assets/screenshots/`).
