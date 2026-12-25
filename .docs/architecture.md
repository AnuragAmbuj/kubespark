# Architecture

KubeSpark is designed as a hybrid asynchronous application, leveraging the **GPUI** framework for high-performance rendering (UI thread) and **Tokio** as the backing runtime for all asynchronous tasks.

## Core Components

### 1. The Async Boundary
The most critical architectural pattern in KubeSpark is the separation between the **Main Thread (UI)** and the **Background Runtime (Tokio)**.

- **Main Thread (GPUI)**: 
  - Handles all input events (clicks, keypresses).
  - Performs layout and painting.
  - **Must never block**. Blocking here freezes the UI.
  - Manages application state (`KubeSparkApp` struct).

- **Tokio Runtime**:
  - Initialized in `main.rs` before the app starts.
  - Handles all I/O bound operations: Kubernetes API calls, file reading, network requests.
  - Runs `kube-rs` futures.

### 2. State Management
KubeSpark follows a **unidirectional data flow** inspired by The Elm Architecture and React, adapted for Rust's ownership model.

1. **State**: The `KubeSparkApp` struct holds the "source of truth".
   - `resources`: Vector of current Kubernetes items.
   - `current_context`: String identifier for the connected cluster.
   - `connection_status`: Enum state (Disconnected, Connecting, Connected, Error).
   - Overlays: Create Resources, API Catalog, Scale, Exec, Port Forward, Delete confirmation, Command Palette, Settings.
   
2. **View**: The `render` method takes the current State and produces a tree of UI Elements.

3. **Update**: Interactions trigger **Actions** (methods on `KubeSparkApp`).
   - If an action requires I/O (e.g., "Switch Context"), it spawns a task on the Tokio runtime.
   - The task executes asynchronously.
   - On completion, the task passes data back to the Main Thread via a callback or channel (`cx.update`).
   - The Main Thread updates the State and calls `cx.notify()`, triggering a re-render.

### 3. Kubernetes Integration Strategy
We use the `kube` crate (kube-rs) which is a mature, async-first Kubernetes client.

- **KubeClient Wrapper**: We wrap the raw `kube::Client` in our own `KubeClient` struct.
- **Discovery**: We use `Kubeconfig` to discover available contexts and clusters locally (`~/.kube/config`).
- **Dynamic Resource Handling**: 
  - Strong typing (`k8s_openapi`) for 26 built-in resource kinds.
  - Dynamic API calls for arbitrary types (including CRDs) through the API Catalog.

### 4. Windowing System
KubeSpark uses a custom windowing implementation to ensure a consistent, theme-aware look across platforms (Linux, macOS, Windows).

- **Decorations**: System title bars are disabled.
- **Custom Controls**:
  - **macOS**: Native traffic lights centered in 44px title bar; custom background.
  - **Linux/Windows**: Custom window chrome via GPUI window control APIs.
- **Workspace tabs**: Open views live in the title-bar tab strip with back/forward history, a new-tab `+`, and a split-pane toggle; toolbar actions are grouped and the sidebar toggle stays anchored over the sidebar when collapsed.
- **Settings**: A dedicated window opened from the app menu / Command-comma with six topic tabs, 520px grouped forms and persisted last tab.
- **Materials**: Opaque content surfaces with an optional translucent sidebar navigation material; system Reduce Transparency disables it.

## Tech Stack

| Layer | Technology |
|-------|------------|
| UI framework | GPUI via `gpui-kit = "1.0.0"` |
| Components | `gpui-component = "1.0.0"` — inputs, code editor, buttons, title bar, theme integration |
| Editor syntax & completions | `gpui-kit` `syntect` feature for YAML highlighting; local schema-driven completion provider (`lsp-types`) |
| Kubernetes API | `kube` / `k8s-openapi` (kube-rs) for typed resources, dynamic API discovery and watches |
| Async runtime | Tokio multi-thread runtime running alongside GPUI's event loop |
| Serialization | `serde`, `serde_json`, `serde_yaml` |
| Icons | Embedded SVG assets (`rust-embed`) loaded as GPUI vector icons |
| Images | `image` (PNG feature) for the window/app icon |
| Windows resources | `winres` (build dependency) for the `.ico` and version metadata |

## Repository Layout

```
.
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
├── docs/                        # this GitHub Pages site
├── packaging/linux/             # com.kubespark.KubeSpark.desktop
├── scripts/generate-app-icons.sh
├── run-app-mac.sh / run-app-linux.sh / run-app-windows.ps1 / .cmd
├── build.rs                     # Windows icon + metadata embedding
├── Cargo.toml
└── design-system/MASTER.md      # design tokens and rules
```

## Data Flow

1. `main.rs` enters a Tokio runtime, initializes GPUI Kit, syncs the component theme and opens a 1400×900 window (minimum 800×600) with the custom title bar and app icon.
2. `KubeSparkApp` creates a `KubeClient` (kube-rs) and spawns async tasks on the Tokio runtime for listing, metrics and watches; results return to the GPUI entity via channels and trigger re-render.
3. Listing supports every built-in `ResourceKind` plus dynamic discovery: the API Catalog asks the cluster for its API groups/resources (including CRDs) and lists arbitrary objects through dynamic API calls.
4. Mutations (apply YAML, scale, delete, exec, port-forward, node drain, rollout undo) go through `KubernetesAdmin` in `admin.rs`. Errors are mapped to user-facing messages shown inline in dialogs.
5. Watch mode streams cluster changes; the app debounces refreshes so lists stay current while auto-refresh also runs on the configured interval.
6. Settings live in an `Arc<RwLock<AppSettings>>` managed by `SettingsManager`; updates persist atomically to JSON and sync the component theme.

## Design System

`design-system/MASTER.md` defines the visual language:
- **Palette** — dark OLED slate: app `#0F172A`, panel `#1E293B`, element `#334155`, border `#475569`; green accent `#22C55E`.
- **Typography** — UI: SF Pro Display / Inter stack; code & YAML: JetBrains Mono stack.
- **Spacing & shape** — 4px spacing grid, 8px radii, 44px title bar with centered macOS traffic lights, 28px nav rows, 20px content insets.
- **Icons** — custom 75-icon SVG family in `assets/icons/`, drawn on a 24×24 viewBox with a consistent 2px stroke and tinted per state.
- **Themes** — System appearance follows the OS by default; 17 palettes previewed as miniature window cards in the Settings window. Content surfaces are opaque; only the sidebar navigation material may be translucent.
- **Controls** — 28px default buttons, inputs and symbol controls.
- **Tooltips & accessibility** — bounded-width rich tooltips that wrap long descriptions and end with shortcuts; roles/VoiceOver labels on icon-only controls; inactive-window chrome dimming; Reduce Motion/Transparency support.
- **Menus & state** — standard App/View/Window/Help menus plus a Resource menu mirroring context-menu/inspector actions; window frame, workspace tabs, selection and inspector state restore on relaunch.

## Build & Packaging

- **macOS** — `run-app-mac.sh` builds via Cargo, creates `KubeSpark.app` with `Info.plist` (`CFBundleIdentifier com.kubespark.KubeSpark`, `LSApplicationCategoryType public.app-category.developer-tools`, `NSHighResolutionCapable`), copies `AppIcon.icns`, and ad-hoc signs the bundle.
- **Linux** — `run-app-linux.sh` stages the binary alongside a desktop entry and hicolor/scalable icons; `APP_ID` matches the desktop `StartupWMClass` and Wayland app id.
- **Windows** — `build.rs` embeds `kubespark.ico` and metadata through `winres`; `run-app-windows.ps1` copies the binary and icon into a staged folder.
- **Icons** — `scripts/generate-app-icons.sh` rasterizes the SVGs with `rsvg-convert`, builds the `.icns` with `iconutil`, and assembles the multi-size `.ico` with Python.
- **GPUI driver** — the optional `driver` Cargo feature enables scripted UI verification (`GPUI_KIT_DRIVER=stdin cargo run --features driver`).

## Testing

- **Unit tests** — 222 library tests covering manifest parsing/identity validation, YAML completion parsing and suggestions, command-line splitting, quantity parsing/formatting, age formatting, glass style and embedded icons, navigation kinds and titlebar geometry (`cargo test --lib`).
- **Live-cluster tests** — `tests/integration_live_cluster.rs` runs against the current kubeconfig when `KUBESPARK_LIVE_TESTS=1`; tests run single-threaded (8 integration tests).
- **Static checks** — `cargo fmt --check` and `cargo clippy --all-targets` are clean.
- **Scripted UI checks** — the GPUI driver exercises scrolling, divider drag/resize persistence, filtering, namespace picker, palette keyboard navigation, manifest validation, scale/exec/port-forward modals, catalog browsing, settings/theme sync and sidebar collapse.
