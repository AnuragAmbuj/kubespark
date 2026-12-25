# Project Structure

The project is organized as a standard Rust binary crate with a modular structure separating UI, logic, and configuration.

## File Tree

```
kubespark/
├── src/
│   ├── main.rs                  # GPUI bootstrap, window options, actions, keybindings
│   ├── lib.rs                   # module exports and shared actions
│   ├── app.rs                   # root app entity: state, overlays, titlebar, actions
│   ├── theme.rs                 # ThemeColors, ThemeExt, component-theme sync
│   ├── ui/
│   │   ├── sidebar.rs           # scrolling navigation, context picker, collapse rail
│   │   ├── dashboard.rs         # cluster overview cards, events, metrics
│   │   ├── resource_list.rs     # resource table + filter input
│   │   ├── detail_view.rs       # Summary / YAML / Logs inspector + actions
│   │   ├── logs.rs              # pod log viewer
│   │   ├── yaml_completion.rs   # YAML language completion engine + provider
│   │   ├── yaml_schema.rs       # Kubernetes field and enum completion tables
│   │   ├── glass.rs             # translucent surface styling
│   │   ├── components.rs        # shared widgets
│   │   └── icons.rs             # embedded SVG icon set
│   ├── kubernetes/
│   │   ├── client.rs            # kube-rs connection, listing, watch, logs
│   │   ├── admin.rs             # apply/delete/scale/exec/port-forward/drain/discovery/metrics
│   │   └── resources.rs         # resource abstraction
│   └── settings/
│       ├── config.rs            # settings structs, Theme enum, defaults
│       ├── manager.rs           # JSON persistence (dirs::config_dir)
│       └── ui.rs                # settings panel
├── tests/
│   └── integration_live_cluster.rs  # opt-in live cluster tests
├── assets/
│   ├── app-icon/                # SVG sources, AppIcon.icns, kubespark.ico, PNGs
│   ├── icons/                   # UI SVG icons
│   └── screenshots/             # README screenshots
├── docs/                        # GitHub Pages site
├── packaging/linux/             # com.kubespark.KubeSpark.desktop
├── scripts/generate-app-icons.sh
├── run-app-mac.sh / run-app-linux.sh / run-app-windows.ps1 / .cmd
├── build.rs                     # Windows icon + metadata embedding
├── Cargo.toml
└── design-system/MASTER.md      # design tokens and rules
```

## Module Descriptions

### `src/main.rs`
The bootstrap file. It:
1. Initializes `env_logger`.
2. Sets up the main `tokio` runtime to enable async operations globally.
3. Registers the YAML language config for smart indentation.
4. Configures the GPUI `Application` and opens the main window (1400×900, min 800×600) with the custom title bar and app icon.
5. Registers global actions and keybindings (Quit, Settings, Command Palette, Double Shift, Ctrl+Space).

### `src/app.rs`
The heart of the application. It defines the `KubeSparkApp` struct which stores:
- `kube_client`: Shared reference to the Kubernetes client.
- `resources`: The list of items currently being displayed.
- `current_context`: The specific cluster context we are connected to.
- `is_sidebar_collapsed`: UI state.
- Overlays: Create Resources, API Catalog, Scale, Exec, Port Forward, Delete confirmation, Command Palette, Settings.
- `settings_manager`: `Arc<SettingsManager>` for persisted settings.
It implements `impl Render for KubeSparkApp`, composing the titlebar, resizable sidebar, main content, and overlay shell.

### `src/kubernetes/`
- **`client.rs`**: `KubeClient` — kubeconfig contexts, namespaces, cluster overview, resource listing, pod logs (fetch and follow), delete, restart, watch.
- **`admin.rs`**: `KubernetesAdmin` — manifest application (multi-document, per-document validation), dynamic resource list/delete, YAML round-tripping for editing, workload scaling, node cordon/drain, rollout undo, exec, pod/service port-forward, metrics top pods/nodes, API discovery, quantity parsing/formatting.
- **`resources.rs`**: `ResourceKind` enum (26 built-in kinds), `ResourceItem` display struct, `ObservabilitySnapshot`.

### `src/ui/`
- **`sidebar.rs`**: Navigation with context picker, resource groups, collapsible icon rail, footer with connection status/Refresh/Settings (all with tooltips).
- **`dashboard.rs`**: Cluster overview — health gauges, usage trend, Top Pods/Node Usage charts (metrics-server), recent events, application telemetry (Prometheus/Loki/direct pod scrape).
- **`resource_list.rs`**: Filterable, sortable table with alternating rows, status badges, namespace/age columns.
- **`detail_view.rs`**: Inspector tabs (Summary, YAML, Logs, Telemetry, plus Flows for Pods with Cilium Hubble) with context-aware SVG icon actions and inactive-window chrome dimming.
- **`yaml_completion.rs`**: Pure completion engine (`completions_at`), `KubernetesYamlProvider` (`CompletionProvider`), 18 unit tests.
- **`yaml_schema.rs`**: Kubernetes schema tables — `fields_for`, `choices_for`, `scalar_item_choices`, `KINDS`, `API_VERSIONS`, kind/apiVersion builders.
- **`glass.rs`**: `GlassStyle`, `GlassExt` for translucent panels/sidebar/cards.
- **`components.rs`**: `ui_button`, `ui_button_with_icon`, `ui_kv_row`, `ui_badge`, `ui_section_header`, `ui_icon_button`, `RichTooltip`, `modal_shell`.
- **`icons.rs`**: Embedded 75-icon SVG family via `rust-embed` (24px grid, 2px stroke).

### `src/settings/`
- **`config.rs`**: `AppSettings` with Appearance, Kubernetes, Observability, Editor, Window categories (26+ options).
- **`manager.rs`**: `SettingsManager` — JSON persistence to platform config dir, atomic updates, defaults.
- **`ui.rs`**: Dedicated `SettingsWindow` with six topic tabs (Appearance, Kubernetes, Observability, DVR, FinOps, Editor), 520px grouped forms, System appearance, visual theme preview cards, confirmation-gated reset, shortcut reference and no Done button.
